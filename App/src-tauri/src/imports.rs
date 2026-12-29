use crate::storage::{self, PendingFile};
use sealify_core::{FORMATS, Player, Prepared};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs::{self, File},
    io::{self, BufReader, Read, Write},
    os::windows::fs::MetadataExt,
    path::{Component, Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, DragDropEvent, Emitter, Manager, State, Window, WindowEvent, ipc::Channel};
use zip::unstable::read::ZipIterable;

pub mod edits;
pub mod metadata;

const MAX_TRACK: u64 = 512 * 1024 * 1024;
const MAX_BATCH: u64 = 8 * 1024 * 1024 * 1024;
const MAX_ENTRIES: usize = 20_000;
const MAX_TRACKS: usize = 2_000;
const DISK: &str = "Не удалось сохранить музыку. Проверьте свободное место и права на запись.";
const UNAVAILABLE: &str = "Не удалось открыть импортированный трек.";

#[derive(Default)]
pub struct Imports {
    busy: tokio::sync::Mutex<()>,
    cancel: AtomicBool,
    dropped: Mutex<Option<Dropped>>,
    #[cfg(test)]
    pub selection: Mutex<Option<Vec<PathBuf>>>,
}

struct Dropped {
    ticket: String,
    at: Instant,
    paths: Vec<PathBuf>,
}

impl Imports {
    fn take_drop(&self, ticket: Option<String>) -> Result<Vec<PathBuf>, &'static str> {
        const EXPIRED: &str = "Перетащите файлы в окно ещё раз.";
        let mut pending = self.dropped.lock().map_err(|_| EXPIRED)?;
        let item = pending.as_ref().ok_or(EXPIRED)?;
        if ticket.as_ref() != Some(&item.ticket) || item.at.elapsed() > Duration::from_secs(30) {
            return Err(EXPIRED);
        }
        Ok(pending.take().ok_or(EXPIRED)?.paths)
    }
}

pub fn window_event(window: &Window, event: &WindowEvent) {
    if window.label() != "main" {
        return;
    }
    let WindowEvent::DragDrop(event) = event else {
        return;
    };
    let message = match event {
        DragDropEvent::Enter { .. } => "enter".to_owned(),
        DragDropEvent::Leave => "leave".to_owned(),
        DragDropEvent::Drop { paths, .. } => {
            let imports = window.state::<Imports>();
            let Ok(mut pending) = imports.dropped.lock() else {
                return;
            };
            let Ok(id) = getrandom::u64() else {
                return;
            };
            let ticket = format!("{id:016x}");
            *pending = Some(Dropped {
                ticket: ticket.clone(),
                at: Instant::now(),
                paths: paths.iter().take(MAX_ENTRIES + 1).cloned().collect(),
            });
            ticket
        }
        _ => return,
    };
    let _ = window.emit_to("main", "music-drop", message);
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    Files,
    Folder,
    Zip,
    Drop,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Info {
    title: String,
    format: String,
    duration_ms: Option<u64>,
    added: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    artist: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    album: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cover_ext: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    file_title: Option<String>,
}

#[derive(Serialize)]
pub struct LocalTrack {
    id: String,
    index: usize,
    liked: bool,
    #[serde(rename = "likedAt", skip_serializing_if = "Option::is_none")]
    liked_at: Option<u64>,
    bytes: Option<u64>,
    #[serde(flatten)]
    info: Info,
}

#[derive(Serialize, Default)]
struct ImportGroup {
    title: Option<String>,
    ids: Vec<String>,
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    names: HashMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cover: Option<String>,
}

#[derive(Serialize, Default)]
pub struct Report {
    pub(crate) tracks: Vec<LocalTrack>,
    groups: Vec<ImportGroup>,
    duplicates: usize,
    skipped: usize,
    limited: bool,
    cancelled: bool,
    error: Option<&'static str>,
}

#[derive(Serialize)]
pub struct Progress {
    added: usize,
    checked: usize,
}

fn root(app: &AppHandle) -> Result<PathBuf, &'static str> {
    Ok(app
        .path()
        .app_local_data_dir()
        .map_err(|_| DISK)?
        .join("Imports"))
}

pub(crate) fn valid_key(key: &str) -> bool {
    key.len() == 64 && key.bytes().all(|b| b.is_ascii_hexdigit())
}

fn content_key(hash: Sha256) -> String {
    use std::fmt::Write as _;
    let mut key = String::with_capacity(64);
    for byte in hash.finalize() {
        write!(key, "{byte:02x}").unwrap();
    }
    key
}

fn ordinary(meta: &fs::Metadata) -> bool {
    meta.file_attributes() & 0x400 == 0 && (meta.is_dir() || meta.is_file())
}

fn regular_size(path: &Path) -> Option<u64> {
    let meta = path.symlink_metadata().ok()?;
    (ordinary(&meta) && meta.is_file()).then_some(meta.len())
}

fn directory(root: &Path, key: &str) -> Option<PathBuf> {
    if !valid_key(key) {
        return None;
    }
    let path = root.join(key);
    path.symlink_metadata()
        .is_ok_and(|m| ordinary(&m) && m.is_dir())
        .then_some(path)
}

fn extension(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?;
    FORMATS
        .iter()
        .copied()
        .find(|s| s.eq_ignore_ascii_case(ext))
}

fn saved(root: &Path, key: &str) -> Option<(Info, PathBuf, u64)> {
    let dir = directory(root, key)?;
    let meta = dir.join("info.json");
    if regular_size(&meta)? > 8192 {
        return None;
    }
    let info: Info = serde_json::from_slice(&fs::read(meta).ok()?).ok()?;
    if !FORMATS.contains(&info.format.as_str())
        || info.title.trim().is_empty()
        || info.title.contains('\0')
    {
        return None;
    }
    let audio = dir.join(format!("audio.{}", info.format));
    let bytes = regular_size(&audio)?;
    Some((info, audio, bytes))
}

pub(crate) fn audio_file(app: &AppHandle, key: &str) -> Option<PathBuf> {
    let (_, audio, _) = saved(&root(app).ok()?, key)?;
    Some(audio)
}

fn register(
    player: &Mutex<Player>,
    key: String,
    info: Info,
    path: PathBuf,
    bytes: u64,
) -> Result<LocalTrack, &'static str> {
    let liked_at = path
        .with_file_name("liked")
        .symlink_metadata()
        .ok()
        .filter(|m| ordinary(m) && m.is_file())
        .as_ref()
        .map(storage::modified_us);
    let index = player
        .lock()
        .map_err(|_| UNAVAILABLE)?
        .register_path(path)
        .ok_or(UNAVAILABLE)?;
    Ok(LocalTrack {
        id: key,
        index,
        liked: liked_at.is_some(),
        liked_at,
        bytes: Some(bytes),
        info,
    })
}

fn restore(root: &Path, player: &Mutex<Player>) -> Result<Vec<LocalTrack>, &'static str> {
    if !root.try_exists().map_err(|_| UNAVAILABLE)? {
        return Ok(vec![]);
    }
    let mut entries = Vec::new();
    for dir in fs::read_dir(root).map_err(|_| UNAVAILABLE)?.flatten() {
        let key = dir.file_name().to_string_lossy().into_owned();
        if let Some((info, path, bytes)) = saved(root, &key) {
            entries.push((key, info, path, bytes));
        }
    }
    entries.sort_by_key(|(_, info, _, _)| info.added);
    entries
        .into_iter()
        .map(|(key, info, path, bytes)| register(player, key, info, path, bytes))
        .collect()
}

struct Batch<'a> {
    root: &'a Path,
    player: &'a Mutex<Player>,
    cancel: &'a AtomicBool,
    progress: &'a Channel<Progress>,
    report: Report,
    members: Vec<String>,
    loose_names: HashMap<String, String>,
    art_budget: u64,
    remaining: u64,
    visited: usize,
    checked: usize,
    last_update: Instant,
}

impl Batch<'_> {
    fn stopped(&self) -> bool {
        self.cancel.load(Ordering::Relaxed) || self.report.error.is_some() || self.report.limited
    }

    fn visit(&mut self) -> bool {
        if self.visited >= MAX_ENTRIES {
            self.report.limited = true;
        }
        self.visited += 1;
        !self.stopped()
    }

    fn copy(&mut self, name: &Path, size: u64, mut input: impl Read) -> Result<(), &'static str> {
        let Some(ext) = extension(name) else {
            return Ok(());
        };
        if self.checked >= MAX_TRACKS || size > self.remaining {
            self.report.limited = true;
            return Ok(());
        }
        if self.checked == 0 || self.last_update.elapsed() >= Duration::from_millis(100) {
            let _ = self.progress.send(Progress {
                added: self.report.tracks.len(),
                checked: self.checked,
            });
            self.last_update = Instant::now();
        }
        self.checked += 1;
        if size == 0 || size > MAX_TRACK {
            self.report.skipped += 1;
            return Ok(());
        }
        let mut temp = PendingFile::new(self.root).map_err(|_| DISK)?;
        let mut hash = Sha256::new();
        let mut written = 0;
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            if self.stopped() {
                return Ok(());
            }
            let n = match input.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => {
                    self.report.skipped += 1;
                    return Ok(());
                }
            };
            written += n as u64;
            self.remaining = self.remaining.saturating_sub(n as u64);
            if written > size {
                self.report.skipped += 1;
                return Ok(());
            }
            hash.update(&buf[..n]);
            temp.writer().write_all(&buf[..n]).map_err(|_| DISK)?;
        }
        if written != size {
            self.report.skipped += 1;
            return Ok(());
        }
        let key = content_key(hash);
        if saved(self.root, &key).is_some() {
            self.members.push(key);
            self.report.duplicates += 1;
            return Ok(());
        }
        let Ok(decoded) = Prepared::open(temp.path(), Duration::ZERO) else {
            self.report.skipped += 1;
            return Ok(());
        };
        let duration_ms = decoded.duration.map(|d| d.as_millis() as u64);
        drop(decoded);
        let fallback: String = name
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .chars()
            .filter(|c| !c.is_control())
            .take(300)
            .collect();
        if fallback.trim().is_empty() {
            self.report.skipped += 1;
            return Ok(());
        }
        let (tags, cover) = metadata::read_tags(temp.path(), ext == "wav")
            .unwrap_or_else(|| (sealify_core::Tags::default(), None));
        let title = tags
            .title
            .clone()
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| fallback.clone());
        let info = Info {
            title,
            format: ext.into(),
            duration_ms,
            added: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_micros() as u64,
            artist: tags.artist.clone(),
            album: tags.album.clone(),
            cover_ext: None,
            file_title: Some(fallback),
        };
        let dir = self.root.join(&key);
        if let Err(e) = fs::create_dir(&dir)
            && (e.kind() != io::ErrorKind::AlreadyExists || directory(self.root, &key).is_none())
        {
            return Err(DISK);
        }
        let mut info = info;
        if let Some(cover) = cover {
            let ext = match cover.media_type.as_str() {
                "image/png" => "png",
                "image/webp" => "webp",
                "image/gif" => "gif",
                _ => "jpg",
            };
            let cover_path = dir.join(format!("cover.{ext}"));
            if storage::write(&cover_path, &cover.data).is_ok() {
                info.cover_ext = Some(ext.into());
            }
        }
        let audio = dir.join(format!("audio.{ext}"));
        storage::write(
            &dir.join("info.json"),
            &serde_json::to_vec(&info).map_err(|_| DISK)?,
        )
        .map_err(|_| DISK)?;
        temp.commit(&audio).map_err(|_| DISK)?;
        metadata::remember(&audio, &tags, info.cover_ext.is_some());
        let row = register(self.player, key, info, audio, written)?;
        self.members.push(row.id.clone());
        self.report.tracks.push(row);
        Ok(())
    }

    fn folder(&mut self, path: &Path, depth: usize) -> Result<(), &'static str> {
        if depth > 32 {
            self.report.skipped += 1;
            return Ok(());
        }
        let Ok(children) = fs::read_dir(path) else {
            self.report.skipped += 1;
            return Ok(());
        };
        let mut list = Vec::new();
        let mut truncated = false;
        for entry in children {
            if self.stopped() {
                return Ok(());
            }
            if list.len() >= MAX_ENTRIES - self.visited {
                truncated = true;
                break;
            }
            match entry {
                Ok(file) => list.push(file.path()),
                Err(_) => self.report.skipped += 1,
            }
        }
        list.sort();
        for child in list {
            if self.stopped() {
                break;
            }
            self.path(&child, depth + 1)?;
        }
        self.report.limited |= truncated;
        Ok(())
    }

    fn archive(&mut self, file: File) -> Result<(), &'static str> {
        let Ok(mut zip) = ZipIterable::try_new(BufReader::new(file), Default::default()) else {
            self.report.skipped += 1;
            return Ok(());
        };
        let Ok(entries) = zip.files() else {
            self.report.skipped += 1;
            return Ok(());
        };
        while let Some(entry) = entries.next() {
            if !self.visit() {
                break;
            }
            let Ok(entry) = entry else {
                self.report.skipped += 1;
                break;
            };
            if entry.is_dir() {
                continue;
            }
            let Some(name) = entry.enclosed_name() else {
                self.report.skipped += 1;
                continue;
            };
            if extension(&name).is_none() {
                continue;
            }
            if !entry.is_file()
                || entry.is_symlink()
                || entry.encrypted()
                || entry.compressed_size() > MAX_TRACK
                || name
                    .components()
                    .any(|p| !matches!(p, Component::Normal(_)))
                || name.to_string_lossy().contains(':')
            {
                self.report.skipped += 1;
                continue;
            }
            let size = entry.size();
            let Ok(input) = entry.with_reader(entries.reader_mut(), Default::default()) else {
                self.report.skipped += 1;
                continue;
            };
            self.copy(&name, size, input)?;
        }
        Ok(())
    }

    fn path(&mut self, path: &Path, depth: usize) -> Result<(), &'static str> {
        if !self.visit() {
            return Ok(());
        }
        let Ok(meta) = path.symlink_metadata() else {
            self.report.skipped += 1;
            return Ok(());
        };
        if !ordinary(&meta) || path == self.root {
            return Ok(());
        }
        let zip = depth == 0
            && meta.is_file()
            && path
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("zip"));
        if meta.is_dir() || zip {
            let start = self.members.len();
            if meta.is_dir() {
                self.folder(path, depth)?;
            } else if let Ok(file) = File::open(path) {
                self.archive(file)?;
            } else {
                self.report.skipped += 1;
            }
            if depth == 0 && self.members.len() > start {
                let name = if zip {
                    path.file_stem()
                } else {
                    path.file_name()
                };
                let title = name.map(|s| {
                    s.to_string_lossy()
                        .chars()
                        .filter(|c| !c.is_control())
                        .take(100)
                        .collect()
                });
                let cover = if meta.is_dir() {
                    folder_art(path, &mut self.art_budget)
                } else {
                    None
                };
                self.report.groups.push(ImportGroup {
                    title,
                    ids: self.members.split_off(start),
                    cover,
                    ..Default::default()
                });
            }
            return Ok(());
        }
        if extension(path).is_none() {
            return Ok(());
        }
        let Ok(file) = File::open(path) else {
            self.report.skipped += 1;
            return Ok(());
        };
        let start = self.members.len();
        self.copy(path, meta.len(), file)?;
        if depth == 0
            && let Some(id) = self.members.get(start)
            && let Some(stem) = path.file_stem()
        {
            self.loose_names.entry(id.clone()).or_insert_with(|| {
                stem.to_string_lossy()
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(100)
                    .collect()
            });
        }
        Ok(())
    }
}

fn folder_art(folder: &Path, budget: &mut u64) -> Option<String> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    if *budget == 0 {
        return None;
    }
    for stem in ["cover", "folder", "front"] {
        for ext in ["jpg", "jpeg", "png", "webp"] {
            let path = folder.join(format!("{stem}.{ext}"));
            let Some(size) =
                regular_size(&path).filter(|n| (1..=(*budget).min(4 * 1024 * 1024)).contains(n))
            else {
                continue;
            };
            let Ok(file) = File::open(path) else {
                continue;
            };
            let mut data = Vec::new();
            if file.take(size + 1).read_to_end(&mut data).is_err() || data.len() as u64 != size {
                continue;
            }
            let mime = if data.starts_with(b"\x89PNG\r\n\x1a\n") {
                "png"
            } else if data.starts_with(b"\xff\xd8\xff") {
                "jpeg"
            } else if data.starts_with(b"RIFF") && data.get(8..12) == Some(b"WEBP") {
                "webp"
            } else {
                continue;
            };
            *budget -= size;
            return Some(format!(
                "data:image/{mime};base64,{}",
                STANDARD.encode(data)
            ));
        }
    }
    None
}

fn run(
    root: &Path,
    paths: Vec<PathBuf>,
    player: &Mutex<Player>,
    cancel: &AtomicBool,
    progress: &Channel<Progress>,
) -> Report {
    let mut batch = Batch {
        root,
        player,
        cancel,
        progress,
        report: Report::default(),
        members: Vec::new(),
        loose_names: HashMap::new(),
        art_budget: 8 * 1024 * 1024,
        remaining: MAX_BATCH,
        visited: 0,
        checked: 0,
        last_update: Instant::now(),
    };
    let _ = progress.send(Progress {
        added: 0,
        checked: 0,
    });
    for path in paths {
        if batch.stopped() {
            break;
        }
        if let Err(e) = batch.path(&path, 0) {
            batch.report.error = Some(e);
        }
    }
    if !batch.members.is_empty() {
        batch.report.groups.push(ImportGroup {
            ids: batch.members,
            names: batch.loose_names,
            ..Default::default()
        });
    }
    for group in &mut batch.report.groups {
        let mut seen = std::collections::HashSet::new();
        group.ids.retain(|id| seen.insert(id.clone()));
    }
    batch.report.cancelled = cancel.load(Ordering::Relaxed);
    batch.report
}

#[tauri::command]
pub async fn imported_tracks(app: AppHandle) -> Result<Vec<LocalTrack>, &'static str> {
    let imports = app.state::<Imports>();
    let _guard = imports.busy.lock().await;
    let path = root(&app)?;
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || restore(&path, &handle.state::<Mutex<Player>>()))
        .await
        .map_err(|_| UNAVAILABLE)?
}

#[tauri::command]
pub async fn pick_tracks(
    app: AppHandle,
    source: Source,
    ticket: Option<String>,
    progress: Channel<Progress>,
) -> Result<Option<Report>, &'static str> {
    let imports = app.state::<Imports>();
    let _guard = imports
        .busy
        .try_lock()
        .map_err(|_| "Дождитесь окончания загрузки медиатеки.")?;
    imports.cancel.store(false, Ordering::Relaxed);
    let paths = if matches!(source, Source::Drop) {
        Some(imports.take_drop(ticket)?)
    } else {
        #[cfg(test)]
        {
            imports.selection.lock().unwrap().take()
        }
        #[cfg(not(test))]
        {
            let dialog = rfd::AsyncFileDialog::new();
            let files = match source {
                Source::Files => {
                    dialog
                        .set_title("Добавить аудиофайлы")
                        .add_filter("Аудио", FORMATS)
                        .pick_files()
                        .await
                }
                Source::Folder => {
                    dialog
                        .set_title("Добавить папки с музыкой")
                        .pick_folders()
                        .await
                }
                Source::Zip => {
                    dialog
                        .set_title("Добавить музыку из ZIP")
                        .add_filter("ZIP", &["zip"])
                        .pick_files()
                        .await
                }
                Source::Drop => unreachable!(),
            };
            files.map(|items| items.iter().map(|f| f.path().to_owned()).collect())
        }
    };
    let Some(paths) = paths else {
        return Ok(None);
    };
    let path = root(&app)?;
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        run(
            &path,
            paths,
            &handle.state::<Mutex<Player>>(),
            &handle.state::<Imports>().cancel,
            &progress,
        )
    })
    .await
    .map(Some)
    .map_err(|_| DISK)
}

#[tauri::command]
pub fn cancel_import(imports: State<'_, Imports>) {
    imports.cancel.store(true, Ordering::Relaxed);
}

#[tauri::command]
pub async fn import_favorite(app: AppHandle, id: String, liked: bool) -> Result<(), &'static str> {
    let dir = directory(&root(&app)?, &id).ok_or(UNAVAILABLE)?;
    let flag = dir.join("liked");
    if liked {
        storage::write(&flag, b"")
    } else {
        storage::forget(&flag)
    }
    .map_err(|_| DISK)
}

#[tauri::command]
pub async fn remove_import(app: AppHandle, id: String) -> Result<(), &'static str> {
    let imports = app.state::<Imports>();
    let _guard = imports
        .busy
        .try_lock()
        .map_err(|_| "Дождитесь завершения импорта.")?;
    let root = root(&app)?;
    let (_, path, _) = saved(&root, &id).ok_or(UNAVAILABLE)?;
    storage::forget(&path).map_err(|_| DISK)?;
    let _ = storage::forget(&path.with_file_name("info.json"));
    let _ = storage::forget(&path.with_file_name("liked"));
    let _ = storage::forget(&path.with_file_name(metadata::CACHE));
    let _ = storage::forget(&path.with_file_name(metadata::LINKS));
    let _ = storage::forget(&path.with_file_name(edits::SIDECAR));
    for ext in ["png", "webp", "gif", "jpg"] {
        let _ = storage::forget(&path.with_file_name(format!("cover.{ext}")));
    }
    let _ = fs::remove_dir(root.join(id));
    Ok(())
}

#[tauri::command]
pub async fn import_cover(app: AppHandle, id: String) -> Result<Option<String>, &'static str> {
    let root = root(&app)?;
    let dir = directory(&root, &id).ok_or(UNAVAILABLE)?;
    let (info, _, _) = saved(&root, &id).ok_or(UNAVAILABLE)?;
    let Some(ext) = info.cover_ext else {
        return Ok(None);
    };
    if !matches!(ext.as_str(), "png" | "jpg" | "webp" | "gif") {
        return Ok(None);
    }
    let path = dir.join(format!("cover.{ext}"));
    if !regular_size(&path).is_some_and(|n| n <= 8 * 1024 * 1024) {
        return Ok(None);
    }
    let data = fs::read(&path).map_err(|_| UNAVAILABLE)?;
    if data.len() > 8 * 1024 * 1024 {
        return Ok(None);
    }
    let mime = match ext.as_str() {
        "png" => "image/png",
        "webp" => "image/webp",
        "gif" => "image/gif",
        _ => "image/jpeg",
    };
    use base64::Engine;
    let encoded = base64::engine::general_purpose::STANDARD.encode(&data);
    Ok(Some(format!("data:{mime};base64,{encoded}")))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use zip::{ZipWriter, write::SimpleFileOptions};

    pub struct Samples(pub PathBuf);
    impl Drop for Samples {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    pub(crate) fn silence(seconds: u32) -> Vec<u8> {
        let len = 96_000 * seconds;
        let mut data = b"RIFF".to_vec();
        data.extend((len + 36).to_le_bytes());
        data.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0\x80\xbb\0\0\0\x77\x01\0\x02\0\x10\0data");
        data.extend(len.to_le_bytes());
        data.resize(len as usize + 44, 0);
        data
    }

    pub fn samples() -> Samples {
        let dir =
            std::env::temp_dir().join(format!("sealify-import-{:x}", getrandom::u64().unwrap()));
        fs::create_dir(&dir).unwrap();
        let result = Samples(dir);
        let root = &result.0;
        fs::create_dir_all(root.join("Album/Disc 1")).unwrap();
        fs::write(root.join("Файл.WAV"), silence(12)).unwrap();
        fs::write(root.join("Album/Disc 1/В папке.wav"), silence(11)).unwrap();
        fs::write(root.join("Album/image.jpg"), b"artwork").unwrap();
        fs::write(root.join("Album/broken.mp3"), b"not music").unwrap();
        let mut archive = ZipWriter::new(File::create_new(root.join("music.ZIP")).unwrap());
        let options =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        archive.start_file("Disc 2/Из архива.wav", options).unwrap();
        archive.write_all(&silence(10)).unwrap();
        archive.start_file("duplicate.wav", options).unwrap();
        archive.write_all(&silence(12)).unwrap();
        archive.start_file("cover.jpg", options).unwrap();
        archive.write_all(b"artwork").unwrap();
        archive.finish().unwrap();
        result
    }

    #[test]
    fn import_and_restore_files_folders_and_zip() {
        let sample = samples();
        let root = sample.0.join("Imports");
        let paths = ["Файл.WAV", "Album", "music.ZIP"].map(|p| sample.0.join(p));
        let player = Mutex::new(Player::default());
        let progress = Channel::new(|_| Ok(()));
        let cancel = AtomicBool::new(false);
        let report = run(&root, paths.to_vec(), &player, &cancel, &progress);
        assert!(report.error.is_none());
        assert_eq!(
            (report.tracks.len(), report.skipped, report.duplicates),
            (3, 1, 1)
        );
        assert_eq!(report.tracks[2].info.title, "Из архива");
        assert_eq!(report.tracks[2].index, 2);
        assert_eq!(report.tracks[2].info.duration_ms, Some(10_000));
        assert_eq!(report.tracks[2].bytes, Some(silence(10).len() as u64));
        assert_eq!(report.groups.len(), 3);
        assert_eq!(report.groups[0].title.as_deref(), Some("Album"));
        assert_eq!(report.groups[0].ids, [report.tracks[1].id.clone()]);
        assert_eq!(report.groups[1].title.as_deref(), Some("music"));
        assert_eq!(
            report.groups[1].ids,
            [report.tracks[2].id.clone(), report.tracks[0].id.clone()]
        );
        assert!(report.groups[2].title.is_none());
        assert_eq!(report.groups[2].ids, [report.tracks[0].id.clone()]);
        assert!(!serde_json::to_string(&report).unwrap().contains("Disc 2"));
        let again = run(&root, paths.to_vec(), &player, &cancel, &progress);
        assert_eq!((again.tracks.len(), again.duplicates), (0, 4));
        assert_eq!(
            serde_json::to_value(again.groups).unwrap(),
            serde_json::to_value(report.groups).unwrap()
        );
        assert_eq!(fs::read(&paths[0]).unwrap(), silence(12));
        fs::remove_file(&paths[2]).unwrap();
        fs::write(root.join(&report.tracks[2].id).join("liked"), b"").unwrap();
        let restored = restore(&root, &Mutex::new(Player::default())).unwrap();
        assert_eq!(restored.len(), 3);
        let zipped = restored
            .iter()
            .find(|r| r.info.title == "Из архива")
            .unwrap();
        assert!(zipped.liked);
        assert!(zipped.liked_at.unwrap() > 0);
        assert_eq!(zipped.bytes, report.tracks[2].bytes);
        let (_, audio, _) = saved(&root, &zipped.id).unwrap();
        Prepared::open(&audio, Duration::from_secs(3)).unwrap();
    }

    #[test]
    fn separate_folders_and_loose_files_share_ids_but_not_membership() {
        let sample = samples();
        let other = sample.0.join("Second");
        fs::create_dir(&other).unwrap();
        fs::write(other.join("one.wav"), silence(11)).unwrap();
        fs::write(other.join("two.wav"), silence(11)).unwrap();
        fs::write(
            other.join("cover.webp"),
            include_bytes!("../../src/Assets/Seals/Seal03-small.webp"),
        )
        .unwrap();
        let first = sample.0.join("Файл.WAV");
        let report = run(
            &sample.0.join("Imports"),
            vec![
                first.clone(),
                sample.0.join("Album"),
                other.clone(),
                first.clone(),
                other.join("one.wav"),
            ],
            &Mutex::new(Player::default()),
            &AtomicBool::new(false),
            &Channel::new(|_| Ok(())),
        );
        assert_eq!(report.tracks.len(), 2);
        assert_eq!(report.groups.len(), 3);
        assert_eq!(report.groups[0].ids, report.groups[1].ids);
        assert_eq!(report.groups[1].ids.len(), 1);
        assert!(
            report.groups[1]
                .cover
                .as_ref()
                .unwrap()
                .starts_with("data:image/webp;base64,")
        );
        assert_eq!(report.groups[2].ids.len(), 2);
        assert_eq!(report.groups[2].names[&report.groups[2].ids[1]], "one");
        assert!(
            !serde_json::to_string(&report.groups)
                .unwrap()
                .contains("sealify-import-")
        );
        let imports = Imports::default();
        *imports.dropped.lock().unwrap() = Some(Dropped {
            ticket: "test".into(),
            at: Instant::now(),
            paths: vec![first.clone()],
        });
        assert!(imports.take_drop(Some("wrong".into())).is_err());
        assert_eq!(imports.take_drop(Some("test".into())).unwrap(), [first]);
        assert!(imports.take_drop(Some("test".into())).is_err());
    }

    #[test]
    fn cancellation_and_unreadable_archive_leave_no_tracks() {
        let sample = samples();
        let root = sample.0.join("Imports");
        let player = Mutex::new(Player::default());
        let progress = Channel::new(|_| Ok(()));
        assert!(
            run(
                &root,
                vec![sample.0.join("music.ZIP")],
                &player,
                &AtomicBool::new(true),
                &progress
            )
            .cancelled
        );
        assert!(!root.exists());
        fs::write(sample.0.join("bad.zip"), b"not a zip").unwrap();
        let report = run(
            &root,
            vec![sample.0.join("bad.zip"), sample.0.join("Album/broken.mp3")],
            &player,
            &AtomicBool::new(false),
            &progress,
        );
        assert_eq!(report.skipped, 2);
        assert!(restore(&root, &player).unwrap().is_empty());
        assert_eq!(fs::read_dir(root).unwrap().count(), 0);
    }
}
