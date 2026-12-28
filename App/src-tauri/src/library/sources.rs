use super::{MAX_LIKES, Track, validate};
use crate::{catalog, storage};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, io, os::windows::fs::MetadataExt, path::Path, sync::Mutex};
use tauri::{AppHandle, Manager};

const LIMIT: usize = 16 * 1024 * 1024;
const READ: &str = "Не удалось прочитать источники звука.";
const WRITE: &str = "Не удалось сохранить источник звука.";
const INVALID: &str = "Нужна ссылка на поддерживаемую запись.";
static ACCESS: Mutex<()> = Mutex::new(());

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    track: Track,
    rss: bool,
}

impl Source {
    fn valid(&self, id: &str) -> bool {
        use catalog::Provider::*;
        let track = &self.track;
        let page = &track.url;
        if page == id
            || !catalog::valid_page(id)
            || !catalog::valid_page(page)
            || validate(track).is_err()
            || !matches!(track.duration_ms, Some(1..=86_400_000))
            || track.artwork.is_some()
        {
            return false;
        }
        let Some(info) = &track.catalog else {
            return self.rss || track.widget_id.is_some();
        };
        !self.rss
            && !info.downloadable
            && info.license.as_deref() != Some(catalog::PUBLIC_MARK)
            && match info.provider {
                Youtube | Ytmusic => page.contains("/watch?v="),
                Yandex | Deezer => page.contains("/track/"),
                Apple => page.contains("/song/") || page.contains("?i="),
                Vk => page.starts_with("https://vk.ru/audio") && info.playlist.is_some(),
                Spotify | Audiomack => false,
                Hearthis | Archive | Ccmixter | Openverse | Jamendo | Audius => true,
            }
    }
}

type Sources = BTreeMap<String, Source>;

fn access(
    path: &Path,
    id: Option<String>,
    source: Option<Source>,
) -> Result<Sources, &'static str> {
    let _guard = ACCESS.lock().map_err(|_| WRITE)?;
    let mut map: Sources = match path.symlink_metadata() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => BTreeMap::new(),
        Ok(m) if m.is_file() && m.file_attributes() & 0x400 == 0 && m.len() <= LIMIT as u64 => {
            serde_json::from_slice(&fs::read(path).map_err(|_| READ)?).map_err(|_| READ)?
        }
        _ => return Err(READ),
    };
    if map.len() > MAX_LIKES || map.iter().any(|(key, value)| !value.valid(key)) {
        return Err(READ);
    }
    let Some(id) = id else {
        return source.is_none().then_some(map).ok_or(INVALID);
    };
    if let Some(source) = source {
        if !source.valid(&id) {
            return Err(INVALID);
        }
        map.insert(id, source);
    } else if catalog::valid_page(&id) {
        map.remove(&id);
    } else {
        return Err(INVALID);
    }
    let bytes = serde_json::to_vec(&map).map_err(|_| WRITE)?;
    if map.len() > MAX_LIKES || bytes.len() > LIMIT {
        return Err("Достигнут лимит сохранённых источников звука.");
    }
    storage::write(path, &bytes).map_err(|_| WRITE)?;
    Ok(BTreeMap::new())
}

#[tauri::command]
pub async fn audio_sources(
    app: AppHandle,
    id: Option<String>,
    source: Option<Source>,
) -> Result<Sources, &'static str> {
    let path = app
        .path()
        .app_local_data_dir()
        .map_err(|_| READ)?
        .join("audio-sources.json");
    tauri::async_runtime::spawn_blocking(move || access(&path, id, source))
        .await
        .map_err(|_| WRITE)?
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn independent_audio_choices_round_trip_and_reject_non_tracks() {
        let dir = std::env::temp_dir().join(format!("sealify-audio-{}", getrandom::u64().unwrap()));
        let path = dir.join("audio-sources.json");
        let a = "https://music.yandex.ru/album/123/track/456";
        let b = "https://soundcloud.com/band/song";
        let video = "https://www.youtube.com/watch?v=Z1234567890";
        let set = |id: &str, url: &str, provider: &str| {
            let source = serde_json::from_value(json!({"rss":false,"track":{
                "title":"Release", "artist":"Artist", "url":url, "durationMs":137000,
                "catalog":{"provider":provider,"downloadable":false}
            }}))
            .unwrap();
            access(&path, Some(id.into()), Some(source))
        };
        assert!(access(&path, None, None).unwrap().is_empty());
        assert!(set(a, video, "youtube").is_ok());
        assert!(set(b, a, "yandex").is_ok());
        let before = fs::read(&path).unwrap();
        for (url, provider) in [
            (a, "yandex"),
            (video, "yandex"),
            ("https://music.yandex.ru/album/123", "yandex"),
            ("file:///song.mp3", "youtube"),
        ] {
            assert!(set(a, url, provider).is_err());
        }
        assert_eq!(before, fs::read(&path).unwrap());
        assert_eq!(access(&path, None, None).unwrap()[a].track.url, video);
        assert!(access(&path, Some(a.into()), None).is_ok());
        let restored = access(&path, None, None).unwrap();
        assert_eq!(restored.len(), 1);
        assert_eq!(restored[b].track.url, a);
        fs::write(&path, b"invalid").unwrap();
        assert!(set(a, video, "youtube").is_err());
        assert_eq!(fs::read(&path).unwrap(), b"invalid");
        fs::remove_dir_all(dir).unwrap();
    }
}
