use super::listening::Entry;
use crate::storage;
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs, io,
    os::windows::fs::MetadataExt,
    path::Path,
    sync::Mutex,
};
use tauri::{AppHandle, Manager};

const LIMIT: usize = 16 * 1024 * 1024;
const MAX_PINS: usize = 2;
const READ: &str = "Не удалось прочитать локальные плейлисты.";
const WRITE: &str = "Не удалось сохранить локальные плейлисты.";
const INVALID: &str = "Проверьте данные плейлистов. Максимум 10 000 треков в списке и 16 МБ данных вместе с обложками.";
static WRITES: Mutex<()> = Mutex::new(());

#[derive(Serialize, Deserialize)]
struct Personal {
    key: String,
    title: String,
    tracks: Vec<Entry>,
    #[serde(default, rename = "albumPage", skip_serializing_if = "Option::is_none")]
    album_page: Option<String>,
    #[serde(
        default,
        rename = "albumCover",
        skip_serializing_if = "Option::is_none"
    )]
    album_cover: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct Details {
    description: String,
    tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cover: Option<String>,
}

impl Details {
    fn valid(&self) -> bool {
        self.description.chars().count() <= 500
            && self.tags.len() <= 10
            && self
                .tags
                .iter()
                .all(|s| !s.trim().is_empty() && s.chars().count() <= 32)
            && self.cover.as_ref().is_none_or(|cover| {
                cover.len() <= 256 * 1024
                    && cover
                        .strip_prefix("data:image/webp;base64,")
                        .and_then(|data| STANDARD.decode(data).ok())
                        .is_some_and(|bytes| {
                            bytes.starts_with(b"RIFF")
                                && bytes.get(8..12) == Some(b"WEBP")
                                && bytes.len() > 20
                        })
            })
    }
}

#[derive(Serialize, Deserialize, Default)]
pub struct Shelves {
    personal: Vec<Personal>,
    pins: Vec<String>,
    #[serde(
        default,
        rename = "queueUnpinned",
        skip_serializing_if = "std::ops::Not::not"
    )]
    queue_unpinned: bool,
    mine: Vec<String>,
    #[serde(default)]
    details: HashMap<String, Details>,
}

impl Shelves {
    fn valid(&self) -> bool {
        let mut ids = HashSet::new();
        self.personal.len() <= 2000
            && self.personal.iter().all(|p| {
                let mut seen = HashSet::new();
                p.key.starts_with("personal:")
                    && p.key.len() <= 100
                    && ids.insert(&p.key)
                    && !p.title.trim().is_empty()
                    && p.title.len() <= 512
                    && p.album_page.as_deref().is_none_or(super::album::album_page)
                    && p.album_cover.as_deref().is_none_or(super::album::album_art)
                    && p.tracks.len() <= super::MAX_LIKES
                    && p.tracks.iter().all(|t| t.valid() && seen.insert(t.id()))
            })
            && self.details.len() <= 10000
            && self
                .details
                .iter()
                .all(|(key, info)| !key.is_empty() && key.len() <= 2048 && info.valid())
            && [&self.pins, &self.mine].iter().all(|keys| {
                let mut seen = HashSet::new();
                keys.len() <= 10000
                    && keys
                        .iter()
                        .all(|k| !k.is_empty() && k.len() <= 2048 && seen.insert(k))
            })
    }
}

fn access(path: &Path, value: Option<Shelves>) -> Result<Shelves, &'static str> {
    let _guard = WRITES.lock().map_err(|_| WRITE)?;
    if let Some(shelves) = value {
        // Older files can have more pins. The UI resolves their keys before saving.
        if shelves.pins.len() > MAX_PINS {
            return Err("Можно закрепить только два плейлиста.");
        }
        if !shelves.valid() {
            return Err(INVALID);
        }
        let bytes = serde_json::to_vec(&shelves).map_err(|_| INVALID)?;
        if bytes.len() > LIMIT {
            return Err(INVALID);
        }
        storage::write(path, &bytes).map_err(|_| WRITE)?;
        return Ok(shelves);
    }
    match path.symlink_metadata() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Shelves::default()),
        Ok(m) if m.is_file() && m.file_attributes() & 0x400 == 0 && m.len() <= LIMIT as u64 => (),
        _ => return Err(READ),
    }
    let shelves: Shelves =
        serde_json::from_slice(&fs::read(path).map_err(|_| READ)?).map_err(|_| READ)?;
    shelves.valid().then_some(shelves).ok_or(READ)
}

#[tauri::command]
pub async fn playlist_shelves(
    app: AppHandle,
    value: Option<Shelves>,
) -> Result<Shelves, &'static str> {
    let path = app
        .path()
        .app_local_data_dir()
        .map_err(|_| READ)?
        .join("shelves.json");
    tauri::async_runtime::spawn_blocking(move || access(&path, value))
        .await
        .map_err(|_| WRITE)?
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn shelf_upgrades_and_validates_playlist_details() {
        let mut old = json!({"personal":[],"pins":[],"mine":[],"builtin":[]});
        let before: Shelves = serde_json::from_value(old.clone()).unwrap();
        assert!(before.valid() && before.details.is_empty());
        assert!(!before.queue_unpinned);
        old["queueUnpinned"] = json!(true);
        old["removed"] = json!(["mix:Pixel"]);
        old["pins"] = json!(["system:favorites", "system:tracks"]);
        old["details"] = json!({"mix:Pixel":{"description":"В дорогу","tags":["ambient"],
            "cover":format!("data:image/webp;base64,{}", STANDARD.encode(include_bytes!("../../../src/Assets/Seals/Seal02-small.webp")))}});
        let updated: Shelves = serde_json::from_value(old.clone()).unwrap();
        assert!(updated.valid());
        old.as_object_mut().unwrap().remove("builtin");
        old.as_object_mut().unwrap().remove("removed");
        assert_eq!(serde_json::to_value(updated).unwrap(), old);
        old["details"]["mix:Pixel"]["cover"] = json!("file:///cover.png");
        assert!(!serde_json::from_value::<Shelves>(old).unwrap().valid());
    }

    #[test]
    fn round_trip_and_reject_bad_references_without_replacing_lists() {
        let dir = std::env::temp_dir().join(format!("sealify-shelf-{}", getrandom::u64().unwrap()));
        let path = dir.join("shelves.json");
        assert!(access(&path, None).unwrap().personal.is_empty());
        let mut value = json!({"personal":[{"key":"personal:1","title":"One","tracks":[
            {"local":"a".repeat(64)}, {"track":{"url":"https://soundcloud.com/band/song","title":"Song","artist":"Band","widgetId":"32"}}
        ]}],"pins":["personal:1"],"mine":["personal:1"],"builtin":["mix:Pixel"]});
        access(&path, Some(serde_json::from_value(value.clone()).unwrap())).unwrap();
        value["personal"][0]["tracks"][0]["local"] = json!("invalid");
        assert!(access(&path, Some(serde_json::from_value(value).unwrap())).is_err());
        let saved = access(&path, None).unwrap();
        assert_eq!(saved.personal[0].tracks[0].id(), "a".repeat(64));
        assert!(
            serde_json::to_value(&saved)
                .unwrap()
                .get("builtin")
                .is_none()
        );
        assert_eq!(saved.pins, ["personal:1"]);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn legacy_pins_remain_readable_but_new_writes_are_limited() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("shelves.json");
        let old = json!({"personal":[], "mine":[],
            "pins":["system:tracks", "system:queue", "system:favorites"]});
        fs::write(&path, old.to_string()).unwrap();
        let mut data = access(&path, None).unwrap();
        assert_eq!(data.pins.len(), 3);
        data.pins.truncate(2);
        access(&path, Some(data)).unwrap();
        assert!(access(&path, Some(serde_json::from_value(old).unwrap())).is_err());
        assert_eq!(
            access(&path, None).unwrap().pins,
            ["system:tracks", "system:queue"]
        );
    }

    #[test]
    fn album_playlist_retains_source_and_track_order() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("shelves.json");
        let page = "https://music.yandex.ru/album/42";
        let cover = "https://avatars.yandex.net/get-music-content/123/abc/400x400";
        let tracks = [9, 2].map(|id| {
            json!({"track":{"url":format!("{page}/track/{id}"),
            "title":id.to_string(), "artist":"Берег", "durationMs":120000,
            "catalog":{"provider":"yandex","downloadable":false}}})
        });
        let mut value = json!({"personal":[{"key":"personal:a","title":"Море","albumPage":page,
            "albumCover":cover,"tracks":tracks}],"pins":["personal:a"],"mine":[]});
        access(&path, Some(serde_json::from_value(value.clone()).unwrap())).unwrap();
        value["personal"][0]["albumPage"] = json!("https://music.yandex.ru/track/1");
        assert!(access(&path, Some(serde_json::from_value(value).unwrap())).is_err());
        let saved = access(&path, None).unwrap();
        let album = &saved.personal[0];
        assert_eq!(album.album_page.as_deref(), Some(page));
        assert_eq!(album.album_cover.as_deref(), Some(cover));
        assert!(album.tracks[0].id().ends_with("/9") && album.tracks[1].id().ends_with("/2"));
    }
}
