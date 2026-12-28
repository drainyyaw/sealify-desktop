pub mod alignment;
mod extra;
pub(crate) mod genius_window;
pub(crate) use extra::genius_page;

use crate::{catalog, soundcloud::SearchClient, storage};
use futures_util::future::{Either, join, select};
use reqwest::{Client, StatusCode, Url};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Read},
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    time::Duration,
};
use tauri::{Manager, State, WebviewWindow};

const LIMIT: usize = 512 * 1024;
const INVALID: &str = "Не удалось прочитать текст песни.";
const NETWORK: &str = "Сервис текстов недоступен.";
const TRANSFER: &str = "Соединение с сервисом текстов прервалось.";
const DISK: &str = "Не удалось сохранить текст на компьютере.";

#[derive(Default)]
pub struct Lyrics {
    #[cfg(test)]
    pub selection: std::sync::Mutex<Option<PathBuf>>,
    requests: tokio::sync::Mutex<Option<futures_util::future::AbortHandle>>,
    home_requests: tokio::sync::Mutex<Option<futures_util::future::AbortHandle>>,
    alignment: std::sync::Arc<std::sync::atomic::AtomicU64>,
    recent: std::sync::Mutex<Option<alignment::Recent>>,
}

#[derive(Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Query {
    artist: String,
    title: String,
    album: Option<String>,
    duration_ms: Option<u64>,
    #[serde(default)]
    aliases: Vec<String>,
    isrc: Option<String>,
    #[serde(default)]
    catalog: bool,
}

fn label(s: &str) -> bool {
    !s.trim().is_empty()
        && s.chars().count() <= 250
        && !s.chars().any(char::is_control)
        && !s.contains("://")
        && !s.contains('\\')
        && !matches!(s.trim(), "." | "..")
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Source {
    Lrclib,
    Lyrica,
    Genius,
    SoundCloud,
    Paste,
    Amll,
    Ovh,
    File,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Format {
    Lrc,
    Lyricsfile,
    Ttml,
    Plain,
    Instrumental,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Sheet {
    source: Source,
    format: Format,
    text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    fallback: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    origin: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    manual: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    checked_at: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    genius_checked_at: Option<u64>,
    #[serde(default)]
    shift_ms: i32,
    #[serde(default)]
    lines_only: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    marks: Vec<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    order: Vec<Option<usize>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    skipped: Vec<usize>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    line_edits: Vec<(usize, u64, u64)>,
}

impl Sheet {
    fn new(source: Source, format: Format, text: String) -> Self {
        Self {
            source,
            format,
            text,
            fallback: None,
            origin: None,
            manual: false,
            checked_at: None,
            genius_checked_at: None,
            shift_ms: 0,
            lines_only: false,
            marks: Vec::new(),
            order: Vec::new(),
            skipped: Vec::new(),
            line_edits: Vec::new(),
        }
    }
    fn valid_order(&self) -> bool {
        if self.order.is_empty() && self.skipped.is_empty() {
            return true;
        }
        if self.format != Format::Plain
            || self.order.len() > 2000
            || self.marks.len() > self.order.len()
            || self.order.first().is_none_or(Option::is_none)
            || self.skipped.len() > 3
            || self.skipped.windows(2).any(|p| p[0] >= p[1])
            || self
                .order
                .windows(2)
                .any(|p| p[0].is_none() && p[1].is_none())
        {
            return false;
        }
        let rows = self
            .text
            .split(['\r', '\n'])
            .filter(|s| !s.trim().is_empty())
            .count();
        self.skipped.iter().all(|&i| i < rows)
            && self
                .order
                .iter()
                .flatten()
                .all(|&index| index < rows && !self.skipped.contains(&index))
    }
    fn valid(&self) -> bool {
        self.shift_ms.unsigned_abs() <= 10000
            && self.valid_order()
            && (self.line_edits.is_empty()
                || (matches!(self.format, Format::Lrc | Format::Ttml | Format::Lyricsfile)
                    && self.line_edits.len() <= 2000
                    && self.line_edits.iter().all(|&(index, old, new)| {
                        index < 2000 && old <= 86_400_000 && new <= 86_400_000
                    })
                    && self
                        .line_edits
                        .windows(2)
                        .all(|p| p[0].0 < p[1].0 && p[0].2 < p[1].2)))
            && (self.source != Source::SoundCloud
                || matches!(self.format, Format::Plain | Format::Lrc))
            && self
                .origin
                .as_deref()
                .is_none_or(|url| self.source == Source::Genius && genius_page(url))
            && self.marks.len() <= 2000
            && self.marks.last().is_none_or(|ms| *ms <= 86_400_000)
            && self.marks.windows(2).all(|m| m[0] < m[1])
            && self.text.len() <= LIMIT
            && !self.text.contains('\0')
            && (self.format == Format::Instrumental || !self.text.trim().is_empty())
            && self
                .fallback
                .as_ref()
                .is_none_or(|s| s.len() <= LIMIT && !s.contains('\0'))
    }
}

fn normal(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
        .replace(['\u{200b}', '\u{feff}'], "")
        .replace(['’', '‘'], "'")
}

fn primary(artist: &str) -> &str {
    let lower = artist.to_ascii_lowercase();
    [
        ", ",
        " & ",
        " feat. ",
        " ft. ",
        " feat ",
        " ft ",
        " featuring ",
    ]
    .into_iter()
    .filter_map(|s| lower.find(s))
    .min()
    .map(|i| &artist[..i])
    .unwrap_or(artist)
    .trim()
}

fn version_marker(part: &str) -> bool {
    matches!(
        part,
        "live"
            | "remix"
            | "mix"
            | "edit"
            | "version"
            | "slowed"
            | "sped"
            | "reverb"
            | "acoustic"
            | "instrumental"
            | "demo"
            | "ремикс"
            | "версия"
            | "лайв"
            | "cover"
            | "radio"
            | "remaster"
            | "remastered"
            | "clean"
            | "extended"
            | "speed"
            | "acapella"
            | "unplugged"
            | "reprise"
    )
}

fn credit_suffix(s: &str) -> bool {
    let Some((tag, names)) = s.split_once(' ') else {
        return false;
    };
    matches!(
        tag.trim_end_matches(['.', ':']),
        "prod" | "прод" | "feat" | "ft" | "featuring" | "produced"
    ) && (tag != "produced" || names.starts_with("by "))
        && !names.is_empty()
        && !names.contains(['(', ')', '[', ']'])
        && !names
            .split(|c: char| !c.is_alphanumeric())
            .any(version_marker)
}

fn symbol_only(note: &str) -> bool {
    !note.is_empty() && !note.chars().any(|c| c.is_alphanumeric())
}

fn title_key(title: &str) -> String {
    let lower = normal(title);
    let mut name = lower.as_str();
    loop {
        let bracketed = [('(', ')'), ('[', ']')]
            .into_iter()
            .find_map(|(open, close)| {
                let (base, note) = name.strip_suffix(close)?.rsplit_once(open)?;
                let note = note.trim();
                (credit_suffix(note)
                    || symbol_only(note)
                    || matches!(
                        note,
                        "official audio"
                            | "official video"
                            | "official music video"
                            | "lyrics"
                            | "lyric video"
                    ))
                .then_some(base)
            });
        let Some(base) = bracketed.or_else(|| {
            name.match_indices(' ')
                .rev()
                .find_map(|(pos, _)| credit_suffix(&name[pos + 1..]).then_some(&name[..pos]))
        }) else {
            break;
        };
        let base = base
            .trim_end()
            .trim_end_matches(['-', '–', '—', '|'])
            .trim_end();
        if base.is_empty() {
            break;
        }
        name = base;
    }
    name.into()
}

fn album_key(s: &str) -> String {
    let value = normal(s);
    value
        .strip_suffix(" - ep")
        .or_else(|| value.strip_suffix(" - single"))
        .unwrap_or(&value)
        .into()
}

impl Query {
    fn valid(&self) -> bool {
        label(&self.artist)
            && label(&self.title)
            && self.album.as_deref().is_none_or(label)
            && self.aliases.len() <= 4
            && self.aliases.iter().all(|name| label(name))
            && self.isrc.as_ref().is_none_or(|code| {
                catalog::editions::isrc(&serde_json::Value::String(code.clone())).as_ref()
                    == Some(code)
            })
            && self
                .duration_ms
                .is_none_or(|d| (1..=86_400_000).contains(&d))
    }
    fn score(
        &self,
        artist: &str,
        title: &str,
        album: Option<&str>,
        ms: u64,
    ) -> Option<(bool, bool, u64)> {
        let wanted = normal(&self.artist);
        let by = normal(artist);
        if title_key(&self.title) != title_key(title)
            || (wanted != by && primary(&wanted) != primary(&by))
        {
            return None;
        }
        if wanted != by && primary(&wanted) != wanted && primary(&by) != by {
            return None;
        }
        let diff = self.duration_ms.map_or(0, |d| d.abs_diff(ms));
        let same_album = self
            .album
            .as_deref()
            .zip(album)
            .is_some_and(|(a, b)| album_key(a) == album_key(b));
        (ms > 0 && diff <= 2000).then(|| (same_album, wanted == by, 2000 - diff))
    }
}

async fn read(client: &Client, url: Url, max: usize) -> Result<Option<String>, &'static str> {
    let mut response = client.get(url).send().await.map_err(|_| TRANSFER)?;
    match response.status() {
        StatusCode::NOT_FOUND => return Ok(None),
        StatusCode::BAD_REQUEST if response.url().host_str() == Some("api.sv443.net") => {
            return Ok(None);
        }
        StatusCode::OK => {}
        _ => return Err(NETWORK),
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| TRANSFER)? {
        if bytes.len() + chunk.len() > max {
            return Err(INVALID);
        }
        bytes.extend_from_slice(&chunk);
    }
    String::from_utf8(bytes).map(Some).map_err(|_| INVALID)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LrcRow {
    artist_name: Option<String>,
    track_name: Option<String>,
    album_name: Option<String>,
    duration: Option<f64>,
    synced_lyrics: Option<String>,
    plain_lyrics: Option<String>,
    instrumental: Option<bool>,
    has_word_sync: Option<bool>,
    lyricsfile: Option<String>,
}

fn choose_lrc(query: &Query, body: &str) -> Result<Option<Sheet>, &'static str> {
    let rows: Vec<LrcRow> = serde_json::from_str(body).map_err(|_| INVALID)?;
    let hit = rows
        .into_iter()
        .take(30)
        .filter_map(|row| {
            let ms = (row.duration? * 1000.0).round() as u64;
            let score = query.score(
                row.artist_name.as_deref()?,
                row.track_name.as_deref()?,
                row.album_name.as_deref(),
                ms,
            )?;
            let synced = row.synced_lyrics.filter(|s| !s.trim().is_empty());
            let plain = row.plain_lyrics.filter(|s| !s.trim().is_empty());
            let (rank, sheet) = if let Some(doc) = row.lyricsfile.filter(|s| {
                row.has_word_sync == Some(true) && !s.trim().is_empty() && s.len() <= LIMIT
            }) {
                let mut sheet = Sheet::new(Source::Lrclib, Format::Lyricsfile, doc);
                sheet.fallback = synced.or(plain);
                (3, sheet)
            } else if let Some(s) = synced {
                let mut sheet = Sheet::new(Source::Lrclib, Format::Lrc, s);
                sheet.fallback = plain;
                (2, sheet)
            } else if let Some(s) = plain {
                (1, Sheet::new(Source::Lrclib, Format::Plain, s))
            } else if row.instrumental == Some(true) {
                (
                    0,
                    Sheet::new(Source::Lrclib, Format::Instrumental, String::new()),
                )
            } else {
                return None;
            };
            sheet.valid().then_some(((rank, score), sheet))
        })
        .max_by_key(|r| r.0);
    Ok(hit.map(|r| r.1))
}

async fn lrclib(client: &Client, q: &Query) -> Result<Option<Sheet>, &'static str> {
    let url = Url::parse_with_params(
        "https://lrclib.net/api/search",
        &[
            ("artist_name", primary(&q.artist)),
            ("track_name", title_key(&q.title).as_str()),
        ],
    )
    .map_err(|_| INVALID)?;
    let Some(body) = read(client, url, 3 * 1024 * 1024).await? else {
        return Ok(None);
    };
    choose_lrc(q, &body)
}

async fn amll(client: &Client, q: &Query) -> Result<Option<Sheet>, &'static str> {
    if q.duration_ms.is_none() {
        return Ok(None);
    }
    let term = format!("{} {}", primary(&q.artist), title_key(&q.title));
    let url = Url::parse_with_params(
        "https://itunes.apple.com/search",
        &[
            ("term", term.as_str()),
            ("country", "us"),
            ("entity", "song"),
            ("limit", "10"),
        ],
    )
    .map_err(|_| INVALID)?;
    let Some(body) = read(client, url, 1024 * 1024).await? else {
        return Ok(None);
    };
    let data: serde_json::Value = serde_json::from_str(&body).map_err(|_| INVALID)?;
    let mut ids: Vec<_> = data["results"]
        .as_array()
        .ok_or(INVALID)?
        .iter()
        .filter_map(|row| {
            if row["kind"] != "song" {
                return None;
            }
            let score = q.score(
                row["artistName"].as_str()?,
                row["trackName"].as_str()?,
                row["collectionName"].as_str(),
                row["trackTimeMillis"].as_u64()?,
            )?;
            Some((score, row["trackId"].as_u64()?))
        })
        .collect();
    ids.sort_by_key(|r| std::cmp::Reverse(r.0));
    for (_, id) in ids.into_iter().take(2) {
        let url = Url::parse(&format!(
            "https://raw.githubusercontent.com/amll-dev/amll-ttml-db/main/am-lyrics/{id}.ttml"
        ))
        .map_err(|_| INVALID)?;
        if let Some(xml) = read(client, url, LIMIT).await?
            && xml.contains(&format!("key=\"appleMusicId\" value=\"{id}\""))
            && xml.contains("<p ")
        {
            return Ok(Some(Sheet::new(Source::Amll, Format::Ttml, xml)));
        }
    }
    Ok(None)
}

async fn plain(client: &Client, q: &Query) -> Result<Option<Sheet>, &'static str> {
    let mut url = Url::parse("https://api.lyrics.ovh/v1").map_err(|_| INVALID)?;
    let title = title_key(&q.title);
    if !label(&title) || !label(primary(&q.artist)) {
        return Ok(None);
    }
    url.path_segments_mut()
        .map_err(|_| INVALID)?
        .push(primary(&q.artist))
        .push(&title);
    let response = match tokio::time::timeout(
        Duration::from_secs(3),
        read(client, url.clone(), LIMIT),
    )
    .await
    {
        Ok(Err(TRANSFER)) | Err(_) => read(client, url, LIMIT).await,
        Ok(result) => result,
    };
    let Some(body) = response? else {
        return Ok(None);
    };
    let data: serde_json::Value = serde_json::from_str(&body).map_err(|_| INVALID)?;
    let text = data["lyrics"].as_str().unwrap_or_default().trim();
    if text.is_empty() || text.contains("<html") {
        return Ok(None);
    }
    Ok(Some(Sheet::new(Source::Ovh, Format::Plain, text.into())))
}

#[derive(Serialize, Debug)]
#[serde(untagged)]
pub enum Lookup {
    Text(Sheet),
    Link { genius: String },
}

async fn search(
    services: &SearchClient,
    q: &Query,
    timed_only: bool,
    app: Option<&tauri::AppHandle>,
) -> Result<Option<Lookup>, &'static str> {
    if !q.valid() {
        return Err(INVALID);
    }
    let client = services.http().map_err(|_| NETWORK)?;
    let first = tokio::time::timeout(Duration::from_secs(4), lrclib(client, q))
        .await
        .unwrap_or(Err(NETWORK));
    if let Ok(Some(hit)) = first.as_ref()
        && !matches!(hit.format, Format::Plain | Format::Instrumental)
    {
        return first.map(|hit| hit.map(Lookup::Text));
    }
    let has_plain = matches!(&first, Ok(Some(hit)) if hit.format == Format::Plain);
    let missing = matches!(first, Err(_) | Ok(None));
    let secondary = async {
        if has_plain {
            return Ok(None);
        }
        tokio::time::timeout(Duration::from_secs(7), plain(client, q))
            .await
            .unwrap_or(Err(NETWORK))
    };
    let alternate = async {
        if missing {
            tokio::time::timeout(Duration::from_secs(5), extra::lyrica(client, q))
                .await
                .ok()?
                .ok()?
        } else {
            None
        }
    };
    let timed = async {
        let (amll, other) = join(
            tokio::time::timeout(Duration::from_secs(5), amll(client, q)),
            alternate,
        )
        .await;
        amll.ok().and_then(Result::ok).flatten().or(other)
    };
    if timed_only {
        return Ok(timed.await.map(Lookup::Text));
    }
    let untimed = async {
        let genius = extra::genius(services, q, app);
        futures_util::pin_mut!(genius, secondary);
        let (page, reading) = match select(genius, secondary).await {
            Either::Left((Ok(Some(hit @ Lookup::Text(_))), _)) => return Ok(Some(hit)),
            Either::Left((page, pending)) => (page, pending.await),
            Either::Right((reading, pending)) => (pending.await, reading),
        };
        if first.is_err() && reading.is_err() && page.is_err() {
            return Err(NETWORK);
        }
        Ok(choose_reading(
            page.ok().flatten(),
            first.ok().flatten(),
            reading.ok().flatten(),
        ))
    };
    futures_util::pin_mut!(timed, untimed);
    match select(timed, untimed).await {
        Either::Left((Some(sheet), _)) => Ok(Some(Lookup::Text(sheet))),
        Either::Left((None, pending)) => pending.await,
        Either::Right((reading, pending)) => match pending.await {
            Some(sheet) => Ok(Some(Lookup::Text(sheet))),
            None => reading,
        },
    }
}

fn choose_reading(
    page: Option<Lookup>,
    first: Option<Sheet>,
    other: Option<Sheet>,
) -> Option<Lookup> {
    if matches!(page, Some(Lookup::Text(_))) {
        return page;
    }
    if first.as_ref().is_some_and(|s| s.format == Format::Plain) {
        return first.map(Lookup::Text);
    }
    other
        .map(Lookup::Text)
        .or(page)
        .or_else(|| first.map(Lookup::Text))
}

#[tauri::command]
pub async fn recommendation_lyrics(
    client: State<'_, SearchClient>,
    query: Query,
) -> Result<Option<Sheet>, String> {
    static JOBS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
    let _permit = JOBS.try_acquire().map_err(|_| NETWORK.to_owned())?;
    let http = client.http()?;
    if !query.valid() {
        return Ok(None);
    }
    let lookup = async {
        let first = lrclib(http, &query).await.ok().flatten();
        if first.is_some() {
            return first;
        }
        match extra::genius(&client, &query, None).await {
            Ok(Some(Lookup::Text(sheet))) => Some(sheet),
            _ => None,
        }
    };
    Ok(tokio::time::timeout(Duration::from_millis(2400), lookup)
        .await
        .ok()
        .flatten())
}

#[tauri::command]
pub async fn lyrics_lookup(
    app: tauri::AppHandle,
    client: State<'_, SearchClient>,
    lyrics: State<'_, Lyrics>,
    query: Option<Query>,
    timed_only: Option<bool>,
    home: Option<bool>,
) -> Result<Option<Lookup>, String> {
    let requests = if home.unwrap_or_default() {
        &lyrics.home_requests
    } else {
        &lyrics.requests
    };
    let mut pending = requests.lock().await;
    if let Some(previous) = pending.take() {
        previous.abort();
    }
    let Some(q) = query else { return Ok(None) };
    let (job, handle) = futures_util::future::abortable(search(
        &client,
        &q,
        timed_only.unwrap_or_default(),
        Some(&app),
    ));
    *pending = Some(handle);
    drop(pending);
    job.await.unwrap_or(Ok(None)).map_err(str::to_owned)
}

fn path(root: &Path, id: &str) -> Result<PathBuf, &'static str> {
    let local = id
        .strip_prefix("local:")
        .is_some_and(|key| key.len() == 64 && key.bytes().all(|b| b.is_ascii_hexdigit()));
    if !local && !catalog::valid_page(id) {
        return Err(INVALID);
    }
    use std::fmt::Write;
    let mut name = String::with_capacity(69);
    for byte in Sha256::digest(id.as_bytes()) {
        write!(name, "{byte:02x}").unwrap();
    }
    name.push_str(".json");
    Ok(root.join("Lyrics").join(name))
}

fn bounded_file(path: &Path, limit: usize) -> io::Result<Vec<u8>> {
    let meta = path.symlink_metadata()?;
    if !meta.is_file() || meta.file_attributes() & 0x400 != 0 || meta.len() > limit as u64 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(bytes)
}

fn cached(path: &Path, sheet: Option<Sheet>, remove: bool) -> Result<Option<Sheet>, &'static str> {
    if remove {
        storage::forget(path).map_err(|_| DISK)?;
        return Ok(None);
    }
    if let Some(sheet) = sheet {
        if !sheet.valid() {
            return Err(INVALID);
        }
        let bytes = serde_json::to_vec(&sheet).map_err(|_| INVALID)?;
        if bytes.len() > 3 * LIMIT {
            return Err(INVALID);
        }
        storage::write(path, &bytes).map_err(|_| DISK)?;
        return Ok(None);
    }
    let bytes = match bounded_file(path, 3 * LIMIT) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(INVALID),
    };
    let sheet: Sheet = serde_json::from_slice(&bytes).map_err(|_| INVALID)?;
    sheet.valid().then_some(Some(sheet)).ok_or(INVALID)
}

#[tauri::command]
pub async fn lyrics_cache(
    window: WebviewWindow,
    id: String,
    sheet: Option<Sheet>,
    remove: Option<bool>,
) -> Result<Option<Sheet>, &'static str> {
    if window.label() != "main" {
        return Err(INVALID);
    }
    let path = path(&window.path().app_local_data_dir().map_err(|_| DISK)?, &id)?;
    tauri::async_runtime::spawn_blocking(move || cached(&path, sheet, remove.unwrap_or_default()))
        .await
        .map_err(|_| DISK)?
}

fn from_file(path: &Path) -> Result<Sheet, &'static str> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let format = match ext.as_str() {
        "lrc" | "eslrc" => Format::Lrc,
        "ttml" => Format::Ttml,
        "txt" => Format::Plain,
        _ => return Err(INVALID),
    };
    let data =
        bounded_file(path, LIMIT).map_err(|_| "Выберите текстовый файл размером до 512 КиБ.")?;
    let text = if let Some((encoding, n)) = encoding_rs::Encoding::for_bom(&data) {
        encoding
            .decode_without_bom_handling(&data[n..])
            .0
            .into_owned()
    } else if let Ok(text) = std::str::from_utf8(&data) {
        text.into()
    } else {
        encoding_rs::WINDOWS_1251.decode(&data).0.into_owned()
    };
    let sheet = Sheet::new(Source::File, format, text);
    sheet.valid().then_some(sheet).ok_or(INVALID)
}

#[tauri::command]
pub async fn lyrics_pick(window: WebviewWindow) -> Result<Option<Sheet>, &'static str> {
    if window.label() != "main" {
        return Err(INVALID);
    }
    #[cfg(test)]
    let file = window.state::<Lyrics>().selection.lock().unwrap().take();
    #[cfg(not(test))]
    let file = rfd::AsyncFileDialog::new()
        .set_title("Выбрать текст песни")
        .add_filter("Тексты песен", &["lrc", "eslrc", "ttml", "txt"])
        .pick_file()
        .await
        .map(|f| f.path().to_owned());
    let Some(file) = file else { return Ok(None) };
    tauri::async_runtime::spawn_blocking(move || from_file(&file).map(Some))
        .await
        .map_err(|_| INVALID)?
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn query(artist: &str, title: &str, ms: u64) -> Query {
        Query {
            artist: artist.into(),
            title: title.into(),
            album: None,
            duration_ms: Some(ms),
            ..Query::default()
        }
    }

    #[test]
    fn genius_precedes_plain_readings_but_a_link_is_only_a_fallback() {
        let other = || Sheet::new(Source::Ovh, Format::Plain, "Other".into());
        let plain = || Sheet::new(Source::Lrclib, Format::Plain, "Plain".into());
        let genius = Lookup::Text(Sheet::new(Source::Genius, Format::Plain, "Genius".into()));
        let link = || Lookup::Link {
            genius: "https://genius.com/Artist-title-lyrics".into(),
        };
        assert!(
            matches!(choose_reading(Some(genius), Some(plain()), Some(other())), Some(Lookup::Text(s)) if s.source == Source::Genius)
        );
        assert!(
            matches!(choose_reading(Some(link()), Some(plain()), None), Some(Lookup::Text(s)) if s.source == Source::Lrclib)
        );
        assert!(
            matches!(choose_reading(None, None, Some(other())), Some(Lookup::Text(s)) if s.source == Source::Ovh)
        );
        assert!(matches!(
            choose_reading(Some(link()), None, None),
            Some(Lookup::Link { .. })
        ));
    }

    #[test]
    fn upload_credits_are_not_part_of_the_song_title() {
        for title in [
            "рапид prod sverdyyy",
            "рапид (Prod. by Sverdyyy)",
            "рапид [прод. Автор]",
            "рапид ft. Гость (prod. X)",
            "рапид (official audio)",
        ] {
            assert_eq!(title_key(title), "рапид", "{title}");
        }
        for title in [
            "рапид (slowed)",
            "рапид (live) prod X",
            "рапид prod. x remix",
            "рапид feat. X (demo)",
        ] {
            assert_ne!(title_key(title), "рапид", "{title}");
        }
        assert_eq!(primary("Artist Feat. Guest"), "Artist");
    }

    #[test]
    fn selects_timed_lyrics_only_for_the_same_recording() {
        let q = query("Demo", "Song", 120000);
        let sample = json!({"artistName":"Demo", "trackName":"Song", "duration":120.2, "syncedLyrics":"[00:01.00]Hello"});
        let mut other = sample.clone();
        other["trackName"] = json!("Song (live)");
        let mut longer = sample.clone();
        longer["duration"] = json!(127);
        let mut wrong = sample.clone();
        wrong["artistName"] = json!("Someone else");
        let mut rows = vec![wrong, other, longer];
        assert!(choose_lrc(&q, &json!(rows).to_string()).unwrap().is_none());
        rows.push(sample.clone());
        rows.push(
            json!({"artistName":"Demo", "trackName":"Song", "duration":120, "plainLyrics":"Plain"}),
        );
        let result = choose_lrc(&q, &json!(rows).to_string()).unwrap().unwrap();
        assert_eq!(result.format, Format::Lrc);
        let mut rich = sample;
        rich["hasWordSync"] = json!(true);
        rich["lyricsfile"] = json!("lines: []");
        rows.push(rich);
        let rich = choose_lrc(&q, &json!(rows).to_string()).unwrap().unwrap();
        assert_eq!(rich.format, Format::Lyricsfile);
        assert_eq!(rich.fallback.unwrap(), result.text);
        assert!(!query("C:\\Private", "Song", 120000).valid());
    }

    #[test]
    fn lyrics_timeline_round_trip_preserves_text_and_rejects_bad_indices() {
        let tmp = crate::imports::tests::samples();
        let dest = path(&tmp.0, "https://soundcloud.com/demo/chorus").unwrap();
        let mut sheet = Sheet::new(Source::SoundCloud, Format::Plain, "Раз\r\n\r\nДва".into());
        sheet.order = vec![Some(0), Some(1), Some(0), None];
        sheet.marks = vec![50, 700, 2000, 3500];
        cached(&dest, Some(sheet), false).unwrap();
        let mut saved = cached(&dest, None, false).unwrap().unwrap();
        assert_eq!(saved.order, [Some(0), Some(1), Some(0), None]);
        assert_eq!(saved.text, "Раз\r\n\r\nДва");
        saved.order[1] = Some(2);
        assert!(!saved.valid());
        saved.order.clear();
        assert!(json!(saved).get("order").is_none());
    }

    #[test]
    fn soundcloud_lyrics_keep_their_source_and_timing() {
        let tmp = crate::imports::tests::samples();
        let dest = path(&tmp.0, "https://soundcloud.com/demo/song").unwrap();
        let mut sheet = Sheet::new(Source::SoundCloud, Format::Plain, "Раз\n\nДва".into());
        sheet.marks = vec![150, 2700];
        sheet.manual = true;
        cached(&dest, Some(sheet), false).unwrap();
        let restored = cached(&dest, None, false).unwrap().unwrap();
        assert_eq!(json!(restored)["source"], "soundcloud");
        assert_eq!(restored.text, "Раз\n\nДва");
        assert!(restored.manual);
        assert_eq!(restored.marks, [150, 2700]);
    }

    #[test]
    fn lyrics_line_edits_preserve_original_and_validate_occurrences() {
        let tmp = crate::imports::tests::samples();
        let dest = path(&tmp.0, "https://soundcloud.com/demo/line").unwrap();
        let text = "[00:00.00]Свет\n[00:06.30]Тень\n[00:10.00]Свет";
        let mut sheet = Sheet::new(Source::File, Format::Lrc, text.into());
        sheet.line_edits = vec![(0, 0, 4100), (2, 10000, 10100)];
        sheet.shift_ms = 100;
        cached(&dest, Some(sheet), false).unwrap();
        let mut saved = cached(&dest, None, false).unwrap().unwrap();
        assert_eq!(saved.text, text);
        assert_eq!(saved.shift_ms, 100);
        assert_eq!(
            json!(saved)["lineEdits"],
            json!([[0, 0, 4100], [2, 10000, 10100]])
        );
        for invalid in [
            vec![(2000, 0, 100)],
            vec![(0, 0, 86_400_001)],
            vec![(0, 0, 100), (0, 0, 200)],
            vec![(0, 0, 100), (1, 50, 95)],
        ] {
            saved.line_edits = invalid;
            assert!(!saved.valid());
        }
        saved.line_edits.clear();
        assert!(json!(saved).get("lineEdits").is_none());
    }

    #[test]
    fn lyrics_skipped_rows_survive_cache_without_rewriting_source() {
        let tmp = crate::imports::tests::samples();
        let dest = path(&tmp.0, "https://soundcloud.com/demo/intro").unwrap();
        let text = "Авторское вступление\n\nПервая\nВторая\nТретья";
        let mut sheet = Sheet::new(Source::SoundCloud, Format::Plain, text.into());
        sheet.skipped = vec![0];
        sheet.order = vec![Some(1), Some(2), Some(3)];
        sheet.marks = vec![10, 2000, 4000];
        cached(&dest, Some(sheet), false).unwrap();
        let mut saved = cached(&dest, None, false).unwrap().unwrap();
        assert_eq!(saved.text, text);
        assert_eq!(saved.skipped, [0]);
        for invalid in [vec![1], vec![4], vec![0, 0]] {
            saved.skipped = invalid;
            assert!(!saved.valid());
        }
    }

    #[test]
    fn cache_keeps_offset_and_lyrics_out_of_the_audio_library() {
        let tmp = crate::imports::tests::samples();
        let id = format!("local:{}", "a".repeat(64));
        let dest = path(&tmp.0, &id).unwrap();
        assert!(dest.starts_with(tmp.0.join("Lyrics")));
        assert!(path(&tmp.0, "local:../bad").is_err());
        assert!(path(&tmp.0, "C:\\music.mp3").is_err());
        assert!(cached(&dest, None, false).unwrap().is_none());
        let file = tmp.0.join("demo.lrc");
        fs::write(&file, b"\xef\xbb\xbf[00:00.00]Test").unwrap();
        let mut sheet = from_file(&file).unwrap();
        assert_eq!(sheet.text, "[00:00.00]Test");
        sheet.shift_ms = -300;
        sheet.lines_only = true;
        cached(&dest, Some(sheet), false).unwrap();
        fs::remove_file(file).unwrap();
        let mut saved = cached(&dest, None, false).unwrap().unwrap();
        assert_eq!(saved.shift_ms, -300);
        assert!(saved.lines_only);
        saved.text = "x".repeat(LIMIT + 1);
        assert!(cached(&dest, Some(saved), false).is_err());
        assert!(cached(&dest, None, false).unwrap().is_some());
        cached(&dest, None, true).unwrap();
        assert!(!dest.exists());
        for dir in ["Offline", "Imports"] {
            assert!(!tmp.0.join(dir).exists());
        }
    }

    #[test]
    #[ignore = "public lyrics metadata and timecodes; no audio or user files"]
    fn live_lyrics() {
        tauri::async_runtime::block_on(async {
            let client = SearchClient::default();
            let http = client.http().unwrap();
            let song = query("The Weeknd", "Gasoline", 212166);
            let timed = amll(http, &song).await.unwrap().unwrap();
            assert_eq!(timed.format, Format::Ttml);
            println!(
                "AMLL: {} lines, {} timed spans",
                timed.text.matches("<p ").count(),
                timed.text.matches("<span begin=").count()
            );
            let q = query("bleood & Pz'", "LEAD NEVER FOLLOW", 124990);
            let Some(Lookup::Text(result)) = search(&client, &q, false, None).await.unwrap() else {
                panic!("Expected lyrics")
            };
            println!(
                "bleood: {:?} {:?}, {} lines",
                result.source,
                result.format,
                result.text.lines().count()
            );
            assert!(result.text.lines().count() > 5);
            let sample = lrclib(http, &query("Summrs", "just cant", 142759)).await;
            println!(
                "LRCLIB: {:?}",
                sample.as_ref().map(|r| r.as_ref().map(|s| &s.format))
            );
        });
    }
}
