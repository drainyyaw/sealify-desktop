use crate::{
    catalog::{self, Catalog},
    feeds::Feeds,
    network::Network,
    soundcloud::SearchClient,
    storage::{self, PendingFile},
};
use sealify_core::{FORMATS, Prepared};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::Duration,
};
use tauri::{AppHandle, Manager};
use tokio::sync::{OnceCell, Semaphore};

mod album;
pub mod counts;
pub mod listening;
pub mod locations;
pub mod playlists;
pub mod shelves;
pub mod sources;
pub mod transfers;

pub(crate) const MAX_LIKES: usize = 10_000;

pub const DISK_ERROR: &str =
    "Не удалось сохранить трек. Проверьте свободное место и права на запись.";
const BAD_TRACK: &str = "Неверная ссылка или данные трека.";
static TRANSFERS: Semaphore = Semaphore::const_new(2);

static SOUNDCLOUD: OnceCell<soundcloud_dl::SoundCloud> = OnceCell::const_new();

async fn soundcloud() -> Result<&'static soundcloud_dl::SoundCloud, String> {
    SOUNDCLOUD
        .get_or_try_init(|| async {
            soundcloud_dl::SoundCloud::new()
                .await
                .map_err(|e| format!("SoundCloud: {e}"))
        })
        .await
}

async fn download_soundcloud(
    dir: &Path,
    track: &Track,
    progress: &tauri::ipc::Channel<u8>,
    stop: &std::sync::Arc<transfers::Stop>,
) -> Result<(), String> {
    let progress_fn = {
        let channel = progress.clone();
        let last = std::sync::atomic::AtomicU8::new(0);
        move |pct: u8| {
            if last.fetch_max(pct, std::sync::atomic::Ordering::Relaxed) < pct {
                let _ = channel.send(pct);
            }
        }
    };
    let sc = stop.wait(soundcloud()).await??;
    let info = stop
        .wait(sc.resolve_track(&track.url))
        .await?
        .map_err(|_| "SoundCloud: не удалось получить данные трека.")?;
    let runtime = tokio::runtime::Handle::current();
    let (dir, track, stop) = (dir.to_owned(), track.clone(), stop.clone());
    tauri::async_runtime::spawn_blocking(move || {
        let mut temp = PendingFile::new(&dir).map_err(|_| DISK_ERROR)?;
        let container = runtime
            .block_on(stop.wait(sc.download_into(&info, temp.writer(), Some(&progress_fn))))?
            .map_err(|error| match error {
                soundcloud_dl::Error::Io(_) => DISK_ERROR.to_string(),
                soundcloud_dl::Error::NoStream(_) => {
                    "SoundCloud: нет полной доступной записи.".to_string()
                }
                soundcloud_dl::Error::Http(e)
                    if e.status() == Some(reqwest::StatusCode::TOO_MANY_REQUESTS) =>
                {
                    "SoundCloud: лимит запросов. Повторите позже.".to_string()
                }
                _ => "SoundCloud: не удалось загрузить запись.".to_string(),
            })?;
        progress_fn(97);
        let decoded = Prepared::open(temp.path(), Duration::ZERO)?;
        if let Some(expected) = track.duration_ms.filter(|d| *d > 0)
            && let Some(actual) = decoded.duration
            && expected.abs_diff(actual.as_millis() as u64) > 2500
        {
            return Err("SoundCloud: длительность файла не совпадает с треком.".into());
        }
        drop(decoded);
        stop.check()?;
        remember(&dir, &track)?;
        storage::forget(&dir.join("source.json")).map_err(|_| DISK_ERROR)?;
        temp.commit(&dir.join(format!("audio.{container}")))
            .map_err(|_| DISK_ERROR.to_string())
    })
    .await
    .map_err(|_| DISK_ERROR)??;
    let _ = progress.send(100);
    Ok(())
}

async fn download_youtube(
    dir: &Path,
    track: &Track,
    progress: &tauri::ipc::Channel<u8>,
) -> Result<(), String> {
    let yt = youtube_dl::Youtube::new();
    let info = yt
        .resolve(&track.url)
        .await
        .map_err(|e| format!("YouTube: {e}"))?;
    let progress_fn = {
        let channel = progress.clone();
        move |pct: u8| {
            let _ = channel.send(pct);
        }
    };
    let audio = yt
        .download_audio(&info, Some(&progress_fn))
        .await
        .map_err(|e| format!("YouTube: {e}"))?;
    let mut temp = PendingFile::new(dir).map_err(|_| DISK_ERROR)?;
    io::Write::write_all(temp.writer(), &audio.bytes).map_err(|_| DISK_ERROR)?;
    Prepared::open(temp.path(), Duration::ZERO)?;
    temp.commit(&dir.join("audio.m4a"))
        .map_err(|_| DISK_ERROR)?;
    let _ = progress.send(100);
    Ok(())
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    widget_id: Option<String>,
    title: String,
    artist: String,
    artwork: Option<String>,
    duration_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    plays: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    popularity: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    credits: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    album_title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    isrc: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    upc: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    catalog: Option<catalog::Info>,
}

#[derive(Serialize)]
pub struct Saved {
    track: Track,
    liked: bool,
    offline: bool,
    #[serde(rename = "likedAt", skip_serializing_if = "Option::is_none")]
    liked_at: Option<u64>,
    #[serde(rename = "offlineAt", skip_serializing_if = "Option::is_none")]
    offline_at: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    format: Option<String>,
    #[serde(rename = "copySource", skip_serializing_if = "Option::is_none")]
    copy_source: Option<Track>,
}

fn root(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .app_local_data_dir()
        .map_err(|_| DISK_ERROR)?
        .join("Offline"))
}

fn key(url: &str) -> Result<String, String> {
    if !catalog::valid_page(url) {
        return Err(BAD_TRACK.into());
    }
    use std::fmt::Write;
    let mut key = String::with_capacity(64);
    for byte in Sha256::digest(url.as_bytes()) {
        write!(key, "{byte:02x}").unwrap();
    }
    Ok(key)
}

pub fn folder(app: &AppHandle, url: &str) -> Result<PathBuf, String> {
    Ok(root(app)?.join(key(url)?))
}

fn validate(track: &Track) -> Result<(), String> {
    if track.title.is_empty()
        || track.widget_id.is_some()
            && (track.catalog.is_some() || !track.url.starts_with("https://soundcloud.com/"))
        || track.widget_id.as_ref().is_some_and(|id| {
            id.len() > 20
                || !id
                    .parse::<u64>()
                    .is_ok_and(|n| n > 0 && n.to_string() == *id)
        })
        || track.title.len() > 4096
        || track.artist.len() > 1024
        || track.credits.as_ref().is_some_and(|s| s.len() > 1024)
        || track.album_title.as_ref().is_some_and(|s| s.len() > 1024)
        || track
            .isrc
            .as_ref()
            .is_some_and(|s| s.len() != 12 || !s.bytes().all(|c| c.is_ascii_alphanumeric()))
        || track.upc.as_ref().is_some_and(|s| {
            !(12..=14).contains(&s.len()) || !s.bytes().all(|c| c.is_ascii_digit())
        })
        || track.artwork.as_ref().is_some_and(|s| !catalog::artwork(s))
        || track.catalog.as_ref().map(|c| c.provider) != catalog::provider(&track.url)
        || track.catalog.as_ref().is_some_and(|info| {
            info.playlist.as_deref().is_some_and(|page| {
                info.provider != catalog::Provider::Vk
                    || !track.url.starts_with("https://vk.ru/audio")
                    || !page.starts_with("https://vk.ru/music/playlist/")
                    || page.ends_with('/')
                    || catalog::provider(page) != Some(catalog::Provider::Vk)
            })
        })
        || track
            .catalog
            .as_ref()
            .and_then(|c| c.license.as_deref())
            .is_some_and(|s| {
                !catalog::license(s)
                    && !(s == catalog::PUBLIC_MARK
                        && catalog::provider(&track.url) == Some(catalog::Provider::Archive))
            })
    {
        return Err(BAD_TRACK.into());
    }
    Ok(())
}

fn remember(dir: &Path, track: &Track) -> Result<(), String> {
    validate(track)?;
    let bytes = serde_json::to_vec(track).map_err(|_| BAD_TRACK)?;
    storage::write(&dir.join("track.json"), &bytes).map_err(|_| DISK_ERROR.into())
}

pub(crate) fn matches_copy(dir: &Path, page: &str) -> bool {
    copy_source(dir).is_some_and(|track| track.url == page)
}

fn copy_source(dir: &Path) -> Option<Track> {
    let path = dir.join("source.json");
    let info = path.symlink_metadata().ok()?;
    if !info.is_file() || info.len() > 64 * 1024 {
        return None;
    }
    let row: Track = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
    validate(&row).ok()?;
    row.catalog.as_ref()?;
    key(&row.url).ok()?;
    Some(row)
}

pub fn audio_file(dir: &Path) -> Option<PathBuf> {
    audio_entry(dir).map(|(path, _)| path)
}

fn audio_entry(dir: &Path) -> Option<(PathBuf, fs::Metadata)> {
    FORMATS
        .iter()
        .map(|ext| dir.join(format!("audio.{ext}")))
        .find_map(|path| {
            let meta = path.symlink_metadata().ok()?;
            (meta.is_file() && meta.len() > 0).then_some((path, meta))
        })
}

fn list(root: &Path) -> io::Result<Vec<Saved>> {
    let entries = match fs::read_dir(root) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut rows = Vec::new();
    for entry in entries.flatten() {
        let dir = entry.path();
        let path = dir.join("track.json");
        if !entry.file_type().is_ok_and(|t| t.is_dir())
            || !path
                .symlink_metadata()
                .is_ok_and(|m| m.is_file() && m.len() <= 64 * 1024)
        {
            continue;
        }
        let Ok(bytes) = fs::read(path) else {
            continue;
        };
        let Ok(track) = serde_json::from_slice::<Track>(&bytes) else {
            continue;
        };
        if validate(&track).is_err()
            || !key(&track.url).is_ok_and(|k| entry.file_name() == k.as_str())
        {
            continue;
        }
        let liked_at = dir
            .join("liked")
            .symlink_metadata()
            .ok()
            .filter(|m| m.is_file())
            .as_ref()
            .map(storage::modified_us);
        let audio = audio_entry(&dir);
        let format = audio.as_ref().and_then(|(file, _)| audio_format(file));
        let offline_at = audio.map(|(_, meta)| storage::modified_us(&meta));
        let liked = liked_at.is_some();
        let offline = offline_at.is_some();
        if liked || offline {
            rows.push(Saved {
                track,
                liked,
                offline,
                liked_at,
                offline_at,
                format,
                copy_source: if offline { copy_source(&dir) } else { None },
            });
        }
    }
    rows.sort_by(|a, b| a.track.title.cmp(&b.track.title));
    Ok(rows)
}

fn archive_preference(flag: &Path, enabled: Option<bool>) -> io::Result<bool> {
    match enabled {
        Some(true) => storage::write(flag, b"enabled")?,
        Some(false) => storage::forget(flag)?,
        None => {}
    }
    Ok(flag
        .symlink_metadata()
        .is_ok_and(|m| m.is_file() && m.len() == 7)
        && fs::read(flag)? == b"enabled")
}

#[tauri::command]
pub fn archive_downloads(
    window: tauri::WebviewWindow,
    enabled: Option<bool>,
) -> Result<bool, &'static str> {
    const ERROR: &str = "Не удалось сохранить настройку загрузок Internet Archive.";
    if window.label() != "main" {
        return Err(ERROR);
    }
    let root = window.path().app_local_data_dir().map_err(|_| ERROR)?;
    let active =
        archive_preference(&root.join("archive-auto-download"), enabled).map_err(|_| ERROR)?;
    if !active {
        window.state::<Network>().clear_archive();
    }
    Ok(active)
}

pub(crate) fn archive_enabled(app: &AppHandle) -> bool {
    app.path().app_local_data_dir().is_ok_and(|root| {
        archive_preference(&root.join("archive-auto-download"), None).unwrap_or(false)
    })
}

#[tauri::command]
pub async fn saved_tracks(app: AppHandle) -> Result<Vec<Saved>, String> {
    let dir = root(&app)?;
    tauri::async_runtime::spawn_blocking(move || list(&dir))
        .await
        .map_err(|_| DISK_ERROR)?
        .map_err(|_| "Не удалось прочитать сохранённую медиатеку.".into())
}

fn audio_format(file: &Path) -> Option<String> {
    Some(file.extension()?.to_str()?.to_ascii_uppercase())
}

#[tauri::command]
pub async fn saved_format(app: AppHandle, url: String) -> Result<Option<String>, String> {
    let dir = folder(&app, &url)?;
    tauri::async_runtime::spawn_blocking(move || audio_format(&audio_file(&dir)?))
        .await
        .map_err(|_| DISK_ERROR.into())
}

fn update_favorite(dir: &Path, track: &Track, liked: bool) -> Result<(), String> {
    let flag = dir.join("liked");
    if liked {
        remember(dir, track)?;
        storage::write(&flag, &[]).map_err(|_| DISK_ERROR.into())
    } else {
        storage::forget(&flag).map_err(|_| DISK_ERROR.into())
    }
}

#[tauri::command]
pub async fn set_favorite(app: AppHandle, track: Track, liked: bool) -> Result<(), String> {
    let dir = folder(&app, &track.url)?;
    tauri::async_runtime::spawn_blocking(move || update_favorite(&dir, &track, liked))
        .await
        .map_err(|_| DISK_ERROR)?
}

#[tauri::command]
pub async fn download_track(
    app: AppHandle,
    track: Track,
    alternate: Option<String>,
    confirmed_item: Option<String>,
    progress: tauri::ipc::Channel<u8>,
    background: Option<bool>,
    request_id: Option<u32>,
) -> Result<Option<Track>, String> {
    let dir = folder(&app, &track.url)?;
    validate(&track)?;
    let client = app.state::<SearchClient>();
    let feeds = app.state::<Feeds>();
    let catalog = app.state::<Catalog>();
    let audio = app.state::<Network>();
    let operation = transfers::Operation::start(request_id)?;
    let stop = &operation.stop;
    let _writer = stop.wait(transfers::writer(&track.url)).await?;
    if audio_file(&dir).is_some() {
        return Ok(copy_source(&dir));
    }
    let _permit = stop
        .wait(TRANSFERS.acquire())
        .await?
        .map_err(|_| DISK_ERROR)?;
    let (source, attribution) = if let Some(page) = alternate {
        let apple_credit = confirmed_item.is_some()
            && catalog::provider(&track.url) == Some(catalog::Provider::Apple)
            && track.url.contains("?i=");
        if !(apple_credit
            || track.catalog.is_none() && track.url.starts_with("https://soundcloud.com/"))
        {
            return Err(BAD_TRACK.into());
        }
        let (source, row) = if let Some(item) = confirmed_item {
            stop.wait(catalog.confirmed_copy(&client, &item, &page, track.duration_ms))
                .await??
        } else {
            stop.wait(catalog.permitted_copy(&client, &page, track.duration_ms))
                .await??
        };
        let origin = Track {
            url: row.url,
            widget_id: None,
            title: row.title,
            artist: row.artist,
            artwork: row.artwork,
            duration_ms: row.duration_ms,
            plays: row.plays,
            popularity: row.popularity,
            credits: None,
            album_title: row.album_title,
            isrc: row.isrc,
            upc: row.upc,
            catalog: Some(row.catalog),
        };
        validate(&origin)?;
        (source, Some(origin))
    } else {
        if track.url.starts_with("https://soundcloud.com/") {
            if audio.has_publisher_media(&track.url)
                && let Ok(source) = stop.wait(feeds.source(&client, &track.url)).await?
                && let Some(media) = audio.publisher_media(&track.url, &source)
            {
                remember(&dir, &track)?;
                storage::forget(&dir.join("source.json")).map_err(|_| DISK_ERROR)?;
                match audio
                    .save_media(
                        client.http()?,
                        media,
                        dir.clone(),
                        Some(progress.clone()),
                        stop.clone(),
                    )
                    .await
                {
                    Ok(()) => {
                        let _ = progress.send(100);
                        return Ok(None);
                    }
                    Err(e) if e == DISK_ERROR || e == transfers::CANCELLED => return Err(e),
                    Err(_) => {}
                }
            }
            match download_soundcloud(&dir, &track, &progress, stop).await {
                Ok(()) => return Ok(None),
                Err(e)
                    if e == DISK_ERROR || e == transfers::CANCELLED || background == Some(true) =>
                {
                    return Err(e);
                }
                Err(_) => {}
            }
        }
        if matches!(
            catalog::provider(&track.url),
            Some(catalog::Provider::Youtube | catalog::Provider::Ytmusic)
        ) && let Ok(()) = stop.wait(download_youtube(&dir, &track, &progress)).await?
        {
            remember(&dir, &track)?;
            return Ok(None);
        }
        if background == Some(true) {
            return Err("SoundCloud: поток недоступен".into());
        }
        (
            stop.wait(catalog.source(&client, &feeds, &track.url, true))
                .await??,
            None,
        )
    };
    stop.check()?;
    remember(&dir, &track)?;
    let sidecar = dir.join("source.json");
    if let Some(origin) = &attribution {
        storage::write(
            &sidecar,
            &serde_json::to_vec(origin).map_err(|_| BAD_TRACK)?,
        )
        .map_err(|_| DISK_ERROR)?;
    } else {
        storage::forget(&sidecar).map_err(|_| DISK_ERROR)?;
    }
    audio
        .download_with_stop(client.http()?, source, dir, Some(progress), stop.clone())
        .await?;
    Ok(attribution)
}

fn import(dir: &Path, track: &Track, source: &Path) -> Result<(), String> {
    let extension = source
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !FORMATS.contains(&extension.as_str()) {
        return Err("Выберите MP3, FLAC, WAV или Ogg Vorbis.".into());
    }
    let mut input = fs::File::open(source).map_err(|_| "Не удалось открыть файл.")?;
    let mut temp = PendingFile::new(dir).map_err(|_| DISK_ERROR)?;
    io::copy(&mut input, temp.writer()).map_err(|_| DISK_ERROR)?;
    Prepared::open(temp.path(), Duration::ZERO)?;
    remember(dir, track)?;
    storage::forget(&dir.join("source.json")).map_err(|_| DISK_ERROR)?;
    temp.commit(&dir.join(format!("audio.{extension}")))
        .map_err(|_| DISK_ERROR.into())
}

#[tauri::command]
pub async fn attach_track(app: AppHandle, track: Track) -> Result<bool, String> {
    let dir = folder(&app, &track.url)?;
    let Some(file) = rfd::AsyncFileDialog::new()
        .set_title("Выберите свой аудиофайл для этого трека")
        .add_filter("Аудио", FORMATS)
        .pick_file()
        .await
    else {
        return Ok(false);
    };
    let _writer = transfers::writer(&track.url).await;
    if audio_file(&dir).is_some() {
        return Ok(false);
    }
    tauri::async_runtime::spawn_blocking(move || import(&dir, &track, file.path()))
        .await
        .map_err(|_| DISK_ERROR)??;
    Ok(true)
}

#[tauri::command]
pub async fn remove_download(app: AppHandle, url: String) -> Result<(), String> {
    let dir = folder(&app, &url)?;
    let _writer = transfers::writer(&url).await;
    for ext in FORMATS {
        storage::forget(&dir.join(format!("audio.{ext}")))
            .map_err(|_| "Не удалось удалить копию трека.")?;
    }
    storage::forget(&dir.join("source.json")).map_err(|_| DISK_ERROR)?;
    let _ = storage::forget(&dir.join(crate::imports::metadata::CACHE));
    if !dir.join("liked").exists() {
        let _ = storage::forget(&dir.join("track.json"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Sandbox(PathBuf);
    impl Sandbox {
        fn new() -> Self {
            let root = std::env::temp_dir()
                .join(format!("sealify-library-{:x}", getrandom::u64().unwrap()));
            fs::create_dir(&root).unwrap();
            Self(root)
        }
    }
    impl Drop for Sandbox {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn demo() -> Track {
        Track {
            url: "https://soundcloud.com/demo/track".into(),
            widget_id: None,
            title: "Тест: /?*".into(),
            artist: "Demo".into(),
            duration_ms: None,
            plays: None,
            popularity: None,
            credits: None,
            album_title: None,
            isrc: None,
            upc: None,
            artwork: None,
            catalog: None,
        }
    }

    #[test]
    fn previous_soundcloud_favorites_keep_their_widget_id() {
        let root = Sandbox::new();
        let mut row = demo();
        row.widget_id = Some("456".into());
        update_favorite(&root.0.join(key(&row.url).unwrap()), &row, true).unwrap();
        let saved = list(&root.0).unwrap();
        assert_eq!(saved.len(), 1);
        assert!(saved[0].liked && !saved[0].offline);
        assert_eq!(saved[0].track.widget_id.as_deref(), Some("456"));
    }

    #[test]
    fn exported_spotify_favorite_needs_no_duration_or_audio_file() {
        let root = Sandbox::new();
        let row: Track = serde_json::from_value(serde_json::json!({
            "url":"https://open.spotify.com/track/11dFghVXANMlKmJXsNCbNl",
            "title":"Sea", "artist":"Band", "albumTitle":"Light",
            "catalog":{"provider":"spotify","downloadable":false}
        }))
        .unwrap();
        update_favorite(&root.0.join(key(&row.url).unwrap()), &row, true).unwrap();
        let saved = list(&root.0).unwrap();
        assert_eq!(saved.len(), 1);
        assert!(saved[0].liked && !saved[0].offline);
        assert_eq!(saved[0].track.album_title.as_deref(), Some("Light"));
        assert!(saved[0].track.duration_ms.is_none());
    }

    #[test]
    fn archive_downloads_require_an_explicit_persistent_opt_in() {
        let root = Sandbox::new();
        let flag = root.0.join("auto");
        assert!(!archive_preference(&flag, None).unwrap());
        storage::write(&flag, b"invalid").unwrap();
        assert!(!archive_preference(&flag, None).unwrap());
        assert!(archive_preference(&flag, Some(true)).unwrap());
        assert!(archive_preference(&flag, None).unwrap());
        assert!(!archive_preference(&flag, Some(false)).unwrap());
        assert!(!archive_preference(&flag, None).unwrap());
    }

    #[test]
    fn only_clean_track_urls_can_address_a_download() {
        assert_eq!(key(&demo().url).unwrap().len(), 64);
        for url in [
            "../example",
            "https://soundcloud.com/demo/track?x=y",
            "https://example.org/a/b",
            "file:///c:/demo",
            "https://soundcloud.com/you/library",
        ] {
            assert!(key(url).is_err());
        }
    }

    #[test]
    fn catalog_bookmarks_restore_with_attribution_alongside_soundcloud() {
        let root = Sandbox::new();
        let old = demo();
        update_favorite(&root.0.join(key(&old.url).unwrap()), &old, true).unwrap();
        let mut track = demo();
        track.url = "https://archive.org/details/demo/song.mp3".into();
        assert!(validate(&track).is_err());
        track.catalog = Some(catalog::Info {
            provider: catalog::Provider::Archive,
            playlist: None,
            downloadable: true,
            license: Some("https://creativecommons.org/licenses/by/4.0/".into()),
        });
        let dir = root.0.join(key(&track.url).unwrap());
        update_favorite(&dir, &track, true).unwrap();
        let rows = list(&root.0).unwrap();
        assert_eq!(rows.len(), 2);
        let restored = rows.iter().find(|s| s.track.url == track.url).unwrap();
        assert!(restored.liked && !restored.offline);
        assert_eq!(
            restored.track.catalog.as_ref().unwrap().license,
            track.catalog.as_ref().unwrap().license
        );
        track.catalog.as_mut().unwrap().provider = catalog::Provider::Hearthis;
        assert!(validate(&track).is_err());
    }

    #[test]
    fn yandex_download_restores_only_complete_audio_and_keeps_the_public_track() {
        use std::io::Write;
        let root = Sandbox::new();
        let track: Track = serde_json::from_value(serde_json::json!({
            "url":"https://music.yandex.ru/album/42/track/1",
            "artist":"Город", "title":"Свет", "albumTitle":"Ночь", "durationMs":2612,
            "artwork":"https://avatars.yandex.net/get-music-content/123/abc/400x400",
            "catalog":{"provider":"yandex", "downloadable":false}
        }))
        .unwrap();
        let dir = root.0.join(key(&track.url).unwrap());
        remember(&dir, &track).unwrap();
        let mut temp = PendingFile::new(&dir).unwrap();
        let mut frame = [0; 417];
        frame[..4].copy_from_slice(&[0xff, 0xfb, 0x90, 0]);
        temp.writer().write_all(&frame.repeat(100)).unwrap();
        assert!(list(&root.0).unwrap().is_empty());
        update_favorite(&dir, &track, true).unwrap();
        assert!(!list(&root.0).unwrap()[0].offline);
        Prepared::open(temp.path(), Duration::ZERO).unwrap();
        temp.commit(&dir.join("audio.mp3")).unwrap();
        let rows = list(&root.0).unwrap();
        assert_eq!(rows.len(), 1);
        let row = &rows[0];
        assert!(row.offline && row.liked && row.copy_source.is_none());
        assert!(row.liked_at.unwrap() > 0 && row.offline_at.unwrap() > 0);
        assert_eq!(row.format.as_deref(), Some("MP3"));
        assert_eq!(row.track.url, track.url);
        assert_eq!(row.track.artwork, track.artwork);
        assert_eq!(row.track.album_title, track.album_title);
        update_favorite(&dir, &track, false).unwrap();
        let restored = list(&root.0).unwrap();
        assert!(restored[0].offline && !restored[0].liked);
        assert_eq!(restored[0].offline_at, row.offline_at);
        assert_eq!(restored[0].liked_at, None);
        Prepared::open(&audio_file(&dir).unwrap(), Duration::from_secs(1)).unwrap();
    }

    #[test]
    fn copy_attribution_survives_likes_but_never_marks_a_partial_file_offline() {
        let root = Sandbox::new();
        let track = demo();
        let dir = root.0.join(key(&track.url).unwrap());
        let mut origin = demo();
        origin.url = "https://archive.org/details/demo/1.mp3".into();
        origin.catalog = Some(catalog::Info {
            provider: catalog::Provider::Archive,
            playlist: None,
            downloadable: true,
            license: Some("https://creativecommons.org/licenses/by/4.0/".into()),
        });
        update_favorite(&dir, &track, true).unwrap();
        storage::write(
            &dir.join("source.json"),
            &serde_json::to_vec(&origin).unwrap(),
        )
        .unwrap();
        let rows = list(&root.0).unwrap();
        assert!(!rows[0].offline && rows[0].copy_source.is_none());
        fs::write(dir.join("audio.mp3"), b"test").unwrap();
        update_favorite(&dir, &track, false).unwrap();
        update_favorite(&dir, &track, true).unwrap();
        let rows = list(&root.0).unwrap();
        assert!(rows[0].liked && rows[0].offline);
        assert_eq!(rows[0].track.url, track.url);
        assert_eq!(rows[0].copy_source.as_ref().unwrap().url, origin.url);
        storage::write(&dir.join("source.json"), b"bad data").unwrap();
        assert!(list(&root.0).unwrap()[0].copy_source.is_none());
    }

    #[test]
    fn bookmark_survives_missing_source_and_incomplete_download() {
        let root = Sandbox::new();
        let track = demo();
        let dir = root.0.join(key(&track.url).unwrap());
        update_favorite(&dir, &track, true).unwrap();
        let partial = PendingFile::new(&dir).unwrap();
        fs::write(dir.join("audio.mp3"), []).unwrap();
        let restored = list(&root.0).unwrap();
        assert_eq!(restored.len(), 1);
        assert!(restored[0].liked && !restored[0].offline);
        assert_eq!(restored[0].track.title, track.title);
        let path = partial.path().to_owned();
        drop(partial);
        assert!(!path.exists());
        update_favorite(&dir, &track, false).unwrap();
        assert!(list(&root.0).unwrap().is_empty());
    }

    #[test]
    fn import_keeps_source_and_plays_offline_after_restart() {
        let root = Sandbox::new();
        let track = demo();
        let dir = root.0.join(key(&track.url).unwrap());
        let local = root.0.join("sample.wav");
        fs::write(&local, b"bad audio").unwrap();
        assert!(import(&dir, &track, &local).is_err());
        assert!(list(&root.0).unwrap().is_empty());
        let mut wav = b"RIFF\x24\x77\x01\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x80\xbb\0\0\0\x77\x01\0\x02\0\x10\0data\0\x77\x01\0".to_vec();
        wav.resize(96_044, 0);
        fs::write(&local, &wav).unwrap();
        import(&dir, &track, &local).unwrap();
        update_favorite(&dir, &track, true).unwrap();
        update_favorite(&dir, &track, false).unwrap();
        let rows = list(&root.0).unwrap();
        assert_eq!(rows.len(), 1);
        assert!(rows[0].offline && !rows[0].liked);
        let copy = audio_file(&dir).unwrap();
        Prepared::open(&copy, Duration::from_millis(200)).unwrap();
        fs::remove_file(copy).unwrap();
        assert_eq!(fs::read(local).unwrap(), wav);
    }

    #[test]
    #[ignore = "live SoundCloudDl transfer into an isolated library, decoder and seek"]
    fn public_soundcloud_dl_and_offline_replay() {
        const REPLAY: &str = "SEALIFY_TEST_SOUNDCLOUD_REPLAY";
        if let Some(root) = std::env::var_os(REPLAY) {
            let root = PathBuf::from(root);
            let rows = list(&root).unwrap();
            assert_eq!(rows.len(), 1);
            assert!(rows[0].offline && rows[0].liked);
            let path = audio_file(&root.join(key(&rows[0].track.url).unwrap())).unwrap();
            let duration = Prepared::open(&path, Duration::ZERO)
                .unwrap()
                .duration
                .unwrap();
            assert!(duration > Duration::from_secs(30));
            Prepared::open(&path, duration.mul_f32(0.9)).unwrap();
            println!(
                "Fresh process: {:?} from disk, like and seek to 90% OK",
                rows[0].format
            );
            return;
        }
        let root = Sandbox::new();
        let mut track = demo();
        track.url = "https://soundcloud.com/sulvyr/toxic-dope17-p-nxtty".into();
        let dir = root.0.join(key(&track.url).unwrap());
        update_favorite(&dir, &track, true).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let progress = tauri::ipc::Channel::new(move |body| {
            tx.send(body.deserialize::<u8>().unwrap()).unwrap();
            Ok(())
        });
        let stop = std::sync::Arc::default();
        let start = std::time::Instant::now();
        tauri::async_runtime::block_on(download_soundcloud(&dir, &track, &progress, &stop))
            .unwrap();
        let updates: Vec<_> = rx.try_iter().collect();
        assert_eq!(updates.last(), Some(&100));
        assert!(updates.windows(2).all(|w| w[0] < w[1]));
        let path = audio_file(&dir).unwrap();
        let elapsed = start.elapsed();
        let saved = list(&root.0).unwrap();
        assert_eq!(saved.len(), 1);
        assert!(saved[0].offline);
        let duration = Prepared::open(&path, Duration::ZERO)
            .unwrap()
            .duration
            .unwrap();
        Prepared::open(&path, duration.mul_f32(0.9)).unwrap();
        println!(
            "SoundCloudDl: {:?}, {} bytes, {:?}, elapsed {:?}, seek to 90% OK",
            audio_format(&path),
            path.metadata().unwrap().len(),
            duration,
            elapsed
        );
        let result = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--ignored",
                "--exact",
                "library::tests::public_soundcloud_dl_and_offline_replay",
                "--nocapture",
            ])
            .env(REPLAY, &root.0)
            .status()
            .unwrap();
        assert!(result.success());
    }

    #[test]
    #[ignore = "downloads one publisher-provided MP3 to an isolated temporary directory"]
    fn public_download_and_offline_replay() {
        let root = Sandbox::new();
        let mut track = demo();
        track.url = "https://soundcloud.com/sulvyr/toxic-dope17-p-nxtty".into();
        let dir = root.0.join(key(&track.url).unwrap());
        update_favorite(&dir, &track, true).unwrap();
        tauri::async_runtime::block_on(async {
            let client = SearchClient::default();
            let feeds = Feeds::default();
            let source = feeds.source(&client, &track.url).await.unwrap();
            let started = std::time::Instant::now();
            let (tx, rx) = std::sync::mpsc::channel();
            let progress = tauri::ipc::Channel::new(move |body| {
                tx.send(body.deserialize::<u8>().unwrap()).unwrap();
                Ok(())
            });
            Network::default()
                .download(client.http().unwrap(), source, dir.clone(), Some(progress))
                .await
                .unwrap();
            let updates: Vec<_> = rx.try_iter().collect();
            assert_eq!(updates.last(), Some(&99));
            assert!(updates.windows(2).all(|pair| pair[0] < pair[1]));
            println!(
                "RSS MP3 transfer including validation: {:?}, progress: {updates:?}",
                started.elapsed()
            );
        });
        let saved = list(&root.0).unwrap();
        assert_eq!(saved.len(), 1);
        assert!(saved[0].liked && saved[0].offline);
        let file = audio_file(&dir).unwrap();
        Prepared::open(&file, Duration::from_secs(30)).unwrap();
        println!(
            "Offline MP3, {} bytes; seek to 30 s OK",
            fs::metadata(file).unwrap().len()
        );
    }
}
