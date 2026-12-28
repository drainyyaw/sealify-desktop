use super::{audio_file, ordinary, regular_size};
use crate::{library, storage};
use base64::{Engine, engine::general_purpose::STANDARD};
use sealify_core::Tags;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};
use tauri::{AppHandle, Manager};

pub(crate) const CACHE: &str = "file-tags-v1.json";
pub(super) const LINKS: &str = "file-links-v1.json";
const LIMIT: u64 = 64 * 1024;
static JOBS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Scan {
    revision: u8,
    modified: u64,
    bytes: u64,
    has_cover: bool,
    tags: Tags,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    links: Option<Links>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Reference {
    url: String,
    title: String,
    artist: String,
    duration_ms: u64,
    album_title: Option<String>,
    isrc: Option<String>,
    artwork: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Links {
    modified: u64,
    bytes: u64,
    checked: u64,
    disabled: bool,
    #[serde(default, rename = "artistOnly")]
    artist_only: bool,
    tracks: Vec<Reference>,
    cover: Option<String>,
}

impl Links {
    fn valid(&self) -> bool {
        let label =
            |s: &str| !s.trim().is_empty() && s.len() <= 1200 && !s.chars().any(char::is_control);
        self.tracks.len() <= 6
            && self.tracks.iter().all(|t| {
                crate::catalog::valid_page(&t.url)
                    && label(&t.title)
                    && label(&t.artist)
                    && (1..=86_400_000).contains(&t.duration_ms)
                    && t.album_title.as_deref().is_none_or(label)
                    && t.isrc
                        .as_ref()
                        .is_none_or(|s| s.len() <= 24 && s.is_ascii())
                    && t.artwork.as_deref().is_none_or(crate::catalog::artwork)
            })
            && self.cover.as_deref().is_none_or(|image| {
                image.len() <= 128 * 1024
                    && image
                        .strip_prefix("data:image/webp;base64,")
                        .and_then(|s| STANDARD.decode(s).ok())
                        .is_some_and(|b| {
                            b.starts_with(b"RIFF") && b.get(8..12) == Some(b"WEBP") && b.len() > 20
                        })
            })
    }
}

fn read_links(path: &Path, scan: &Scan) -> Option<Links> {
    let data = path.with_file_name(LINKS);
    if regular_size(&data)? > 160 * 1024 {
        return None;
    }
    let links: Links = serde_json::from_slice(&fs::read(data).ok()?).ok()?;
    ((links.modified, links.bytes) == (scan.modified, scan.bytes) && links.valid()).then_some(links)
}

#[tauri::command]
pub async fn save_file_links(app: AppHandle, id: String, links: Links) -> Result<(), &'static str> {
    const ERROR: &str = "Не удалось сохранить оформление трека.";
    let imports = app.state::<super::Imports>();
    let _guard = imports.busy.lock().await;
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let path = audio_file(&handle, id.strip_prefix("local:").ok_or(ERROR)?).ok_or(ERROR)?;
        if stamp(&path) != Some((links.modified, links.bytes)) || !links.valid() {
            return Err(ERROR);
        }
        let data = serde_json::to_vec(&links).map_err(|_| ERROR)?;
        if data.len() > 160 * 1024 {
            return Err(ERROR);
        }
        storage::write(&path.with_file_name(LINKS), &data).map_err(|_| ERROR)
    })
    .await
    .map_err(|_| ERROR)?
}

fn location(app: &AppHandle, id: &str) -> Option<PathBuf> {
    if let Some(key) = id.strip_prefix("local:") {
        return audio_file(app, key);
    }
    let dir = library::folder(app, id).ok()?;
    let meta = dir.symlink_metadata().ok()?;
    if !ordinary(&meta) || !meta.is_dir() {
        return None;
    }
    library::audio_file(&dir)
}

fn stamp(path: &Path) -> Option<(u64, u64)> {
    let meta = path.symlink_metadata().ok()?;
    (ordinary(&meta) && meta.is_file() && meta.len() > 0)
        .then(|| (storage::modified_us(&meta), meta.len()))
}

pub(super) fn remember(path: &Path, tags: &Tags, has_cover: bool) {
    if let Some((modified, bytes)) = stamp(path) {
        cache(
            path,
            &Scan {
                revision: 2,
                modified,
                bytes,
                has_cover,
                tags: tags.clone(),
                links: None,
            },
        );
    }
}

fn cache(path: &Path, scan: &Scan) {
    if let Ok(data) = serde_json::to_vec(scan)
        && data.len() <= LIMIT as usize
    {
        let _ = storage::write(&path.with_file_name(CACHE), &data);
    }
}

fn scan(path: &Path, refresh: bool) -> Option<Scan> {
    let (modified, bytes) = stamp(path)?;
    let index = path.with_file_name(CACHE);
    if !refresh
        && regular_size(&index).is_some_and(|n| n <= LIMIT)
        && let Ok(data) = fs::read(&index)
        && let Ok(row) = serde_json::from_slice::<Scan>(&data)
        && row.revision == 2
        && (row.modified, row.bytes) == (modified, bytes)
    {
        return Some(row);
    }
    let (tags, cover) = sealify_core::read_tags(path)?;
    if stamp(path)? != (modified, bytes) {
        return None;
    }
    let result = Scan {
        revision: 2,
        modified,
        bytes,
        has_cover: cover.is_some(),
        tags,
        links: None,
    };
    cache(path, &result);
    Some(result)
}

#[tauri::command]
pub async fn file_tags(
    app: AppHandle,
    ids: Vec<String>,
    refresh: Option<bool>,
) -> Result<Vec<(String, Scan)>, &'static str> {
    const ERROR: &str = "Не удалось прочитать теги аудиофайла.";
    if ids.len() > 32 {
        return Err(ERROR);
    }
    let permit = JOBS.acquire().await.map_err(|_| ERROR)?;
    tauri::async_runtime::spawn_blocking(move || {
        let _permit = permit;
        ids.into_iter()
            .filter_map(|id| {
                let audio = location(&app, &id)?;
                let mut data = scan(&audio, refresh.unwrap_or(false))?;
                data.links = if id.starts_with("local:") {
                    read_links(&audio, &data)
                } else {
                    None
                };
                Some((id, data))
            })
            .collect()
    })
    .await
    .map_err(|_| ERROR)
}

#[tauri::command]
pub async fn embedded_cover(app: AppHandle, id: String) -> Option<String> {
    let permit = JOBS.acquire().await.ok()?;
    tauri::async_runtime::spawn_blocking(move || {
        let _permit = permit;
        let path = location(&app, &id)?;
        stamp(&path)?;
        let cover = sealify_core::read_tags(&path)?.1?;
        let mime = match cover.media_type.as_str() {
            "image/png" => "png",
            "image/webp" => "webp",
            "image/gif" => "gif",
            _ => "jpeg",
        };
        Some(format!(
            "data:image/{mime};base64,{}",
            STANDARD.encode(cover.data)
        ))
    })
    .await
    .ok()?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_links_belong_to_one_audio_revision_and_never_carry_playback_fields() {
        let samples = super::super::tests::samples();
        let audio = samples.0.join("Файл.WAV");
        let first = scan(&audio, false).unwrap();
        let path = audio.with_file_name(LINKS);
        let mut value = serde_json::json!({
            "modified": first.modified, "bytes": first.bytes, "checked": 1, "disabled": false,
            "tracks": [{"artist":"Band", "title":"Sky", "durationMs":12000,
                "url":"https://soundcloud.com/band/sky"}]
        });
        let read = |v: &serde_json::Value| {
            fs::write(&path, serde_json::to_vec(v).unwrap()).unwrap();
            read_links(&audio, &first)
        };
        assert_eq!(read(&value).unwrap().tracks[0].artist, "Band");
        value["tracks"][0]["access"] = "rss".into();
        assert!(read(&value).is_none());
        value["tracks"][0].as_object_mut().unwrap().remove("access");
        value["tracks"][0]["url"] = "https://example.com/sky".into();
        assert!(read(&value).is_none());
        value["tracks"][0]["url"] = "https://www.deezer.com/track/123".into();
        value["cover"] = "data:text/html,invalid".into();
        assert!(read(&value).is_none());
        value["cover"] = serde_json::Value::Null;
        assert!(read(&value).is_some());
        fs::write(&audio, super::super::tests::silence(5)).unwrap();
        assert!(read_links(&audio, &scan(&audio, false).unwrap()).is_none());
    }

    #[test]
    fn tag_cache_rechecks_changed_files_and_ignores_broken_cache() {
        let samples = super::super::tests::samples();
        let path = samples.0.join("Файл.WAV");
        let first = scan(&path, false).unwrap();
        assert_eq!(first.tags.sample_rate, Some(48000));
        assert_eq!(first.tags.channels, Some(1));
        fs::write(path.with_file_name(CACHE), b"broken").unwrap();
        assert_eq!(scan(&path, false).unwrap().bytes, first.bytes);
        fs::write(&path, super::super::tests::silence(6)).unwrap();
        assert_ne!(scan(&path, false).unwrap().bytes, first.bytes);
        fs::remove_file(&path).unwrap();
        assert!(scan(&path, false).is_none());
    }
}
