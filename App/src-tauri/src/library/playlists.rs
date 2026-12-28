use super::{MAX_LIKES, Track, validate};
use crate::{
    catalog::{self, Provider},
    storage,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
    sync::Mutex,
};
use tauri::{AppHandle, Manager};
use winreg::{
    RegKey,
    enums::{HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_WOW64_64KEY},
};

pub(crate) const MAX_TRACKS: usize = 2000;
const MAX_BYTES: usize = 16 * 1024 * 1024;
const INVALID: &str = "Некорректные данные плейлиста.";
const READ: &str = "Не удалось прочитать сохранённые плейлисты.";
const WRITE: &str = "Не удалось сохранить плейлисты. Проверьте доступ к диску.";
const FULL: &str = "Нет места для нового плейлиста. Удалите один из перенесённых списков.";
static WRITES: Mutex<()> = Mutex::new(());

#[derive(Serialize, Deserialize)]
pub struct Playlist {
    url: String,
    title: String,
    tracks: Vec<Track>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Playlist,
    SoundCloudLikes,
    YandexLikes,
    SpotifyLikes,
}

fn source(url: &str) -> Option<Source> {
    if url.ends_with('/') || url.len() > 2048 {
        return None;
    }
    match url {
        "https://music.yandex.ru/collection/tracks" => return Some(Source::YandexLikes),
        "https://open.spotify.com/collection/tracks" => return Some(Source::SpotifyLikes),
        _ => {}
    }
    if let Some(handle) = url
        .strip_prefix("https://soundcloud.com/")
        .and_then(|s| s.strip_suffix("/likes"))
        && crate::soundcloud::sets::likes::valid_likes_handle(handle)
    {
        return Some(Source::SoundCloudLikes);
    }
    match catalog::provider(url) {
        Some(Provider::Yandex) => url.contains("/playlists/"),
        Some(Provider::Spotify) => url.starts_with("https://open.spotify.com/playlist/"),
        None => crate::soundcloud::sets::set_path(url).is_some(),
        _ => false,
    }
    .then_some(Source::Playlist)
}

impl Source {
    fn accepts(self, track: &Track) -> bool {
        match track.duration_ms {
            Some(1..=86_400_000) => {}
            None if matches!(self, Self::SpotifyLikes | Self::YandexLikes) => {}
            _ => return false,
        }
        match (&track.catalog, &track.widget_id) {
            (None, Some(_)) => matches!(self, Self::Playlist | Self::SoundCloudLikes),
            (Some(c), None) => match self {
                Self::SoundCloudLikes => false,
                Self::SpotifyLikes => {
                    c.provider == Provider::Spotify
                        && !c.downloadable
                        && track.url.starts_with("https://open.spotify.com/track/")
                }
                Self::YandexLikes => {
                    c.provider == Provider::Yandex && track.url.contains("/track/")
                }
                Self::Playlist => match c.provider {
                    Provider::Yandex | Provider::Deezer => track.url.contains("/track/"),
                    Provider::Ytmusic | Provider::Youtube => track.url.contains("/watch?v="),
                    _ => false,
                },
            },
            _ => false,
        }
    }
}

impl Playlist {
    fn valid(&self) -> bool {
        let Some(kind) = source(&self.url) else {
            return false;
        };
        let limit = if kind == Source::Playlist {
            MAX_TRACKS
        } else {
            MAX_LIKES
        };
        let mut seen = HashSet::new();
        !self.title.trim().is_empty()
            && self.title.len() <= 1024
            && (1..=limit).contains(&self.tracks.len())
            && self.tracks.iter().all(|t| {
                let key = if kind == Source::YandexLikes {
                    t.url.rsplit('/').next().unwrap_or_default()
                } else {
                    t.url.as_str()
                };
                !t.artist.trim().is_empty()
                    && !t.title.trim().is_empty()
                    && catalog::valid_page(&t.url)
                    && validate(t).is_ok()
                    && kind.accepts(t)
                    && seen.insert(key)
            })
    }
}

fn path(app: &AppHandle) -> Result<PathBuf, &'static str> {
    Ok(app
        .path()
        .app_local_data_dir()
        .map_err(|_| READ)?
        .join("playlists.json"))
}

fn read(path: &Path) -> Result<Vec<Playlist>, &'static str> {
    match path.symlink_metadata() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
        Ok(info) if info.is_file() && info.len() <= MAX_BYTES as u64 => (),
        _ => return Err(READ),
    }
    let lists: Vec<Playlist> =
        serde_json::from_slice(&fs::read(path).map_err(|_| READ)?).map_err(|_| READ)?;
    if !lists.iter().all(Playlist::valid) {
        return Err(READ);
    }
    Ok(lists)
}

fn update(path: &Path, url: &str, replacement: Option<&Playlist>) -> Result<(), &'static str> {
    if source(url).is_none() || replacement.is_some_and(|list| list.url != url || !list.valid()) {
        return Err(INVALID);
    }
    let _write = WRITES.lock().map_err(|_| WRITE)?;
    let existing = read(path)?;
    let lists: Vec<_> = replacement
        .into_iter()
        .chain(existing.iter().filter(|list| list.url != url))
        .collect();
    let bytes = serde_json::to_vec(&lists).map_err(|_| INVALID)?;
    if bytes.len() > MAX_BYTES {
        return Err(FULL);
    }
    storage::write(path, &bytes).map_err(|_| WRITE)
}

fn installed_choice(key: &RegKey, exe: &Path) -> bool {
    if key.get_value::<u32, _>("LoadBuiltinPlaylists").ok() != Some(0) {
        return true;
    }
    let Ok(directory) = key.get_value::<std::ffi::OsString, _>("InstallLocation") else {
        return true;
    };
    let installed = PathBuf::from(directory).join("Sealify.exe");
    dunce::simplified(exe).to_string_lossy().to_lowercase()
        != dunce::simplified(&installed)
            .to_string_lossy()
            .to_lowercase()
}

#[tauri::command]
pub fn builtin_playlists_enabled() -> bool {
    let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(
        r"Software\Microsoft\Windows\CurrentVersion\Uninstall\app.sealify.desktop",
        KEY_QUERY_VALUE | KEY_WOW64_64KEY,
    );
    match (key, std::env::current_exe()) {
        (Ok(key), Ok(exe)) => installed_choice(&key, &exe),
        _ => true,
    }
}

#[tauri::command]
pub async fn saved_playlists(app: AppHandle) -> Result<Vec<Playlist>, &'static str> {
    tauri::async_runtime::spawn_blocking(move || read(&path(&app)?))
        .await
        .map_err(|_| READ)?
}

#[tauri::command]
pub async fn save_playlist(app: AppHandle, playlist: Playlist) -> Result<(), &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        update(&path(&app)?, &playlist.url, Some(&playlist))
    })
    .await
    .map_err(|_| WRITE)?
}

#[tauri::command]
pub async fn remove_playlist(app: AppHandle, url: String) -> Result<(), &'static str> {
    tauri::async_runtime::spawn_blocking(move || update(&path(&app)?, &url, None))
        .await
        .map_err(|_| WRITE)?
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn builtin_choice_is_scoped_to_the_installed_player() {
        let user = RegKey::predef(HKEY_CURRENT_USER);
        let path = format!(r"Software\SealifySetupTest\{:x}", getrandom::u64().unwrap());
        let (key, _) = user.create_subkey(&path).unwrap();
        let exe = Path::new(r"D:\Музыка и плееры\Sealify\Sealify.exe");
        key.set_value("InstallLocation", &r"D:\Музыка и плееры\Sealify")
            .unwrap();
        assert!(installed_choice(&key, exe));
        key.set_value("LoadBuiltinPlaylists", &0u32).unwrap();
        assert!(!installed_choice(&key, exe));
        assert!(!installed_choice(
            &key,
            Path::new(r"d:\музыка и плееры\Sealify\SEALIFY.EXE")
        ));
        assert!(installed_choice(
            &key,
            Path::new(r"D:\Portable\Sealify.exe")
        ));
        key.set_value("LoadBuiltinPlaylists", &1u32).unwrap();
        assert!(installed_choice(&key, exe));
        drop(key);
        user.delete_subkey(path).unwrap();
    }

    #[test]
    fn snapshots_validate_restore_replace_and_remove() {
        let path =
            std::env::temp_dir().join(format!("sealify-lists-{}.json", getrandom::u64().unwrap()));
        let mut list:Playlist=serde_json::from_value(json!({"url":"https://soundcloud.com/a/sets/mix","title":"Day",
            "tracks":[{"url":"https://soundcloud.com/artist/song","artist":"Artist","title":"Song","durationMs":123000,
                "widgetId":"123","stream":"ignored"},
                {"url":"https://music.yandex.ru/track/5","artist":"Artist","title":"Next","durationMs":120000,
                "catalog":{"provider":"yandex","downloadable":false}}]})).unwrap();
        assert!(read(&path).unwrap().is_empty());
        update(&path, &list.url, Some(&list)).unwrap();
        assert!(!fs::read_to_string(&path).unwrap().contains("ignored"));
        list.tracks[0].widget_id = Some("x".into());
        assert_eq!(update(&path, &list.url, Some(&list)), Err(INVALID));
        assert_eq!(
            read(&path).unwrap()[0].tracks[0].widget_id.as_deref(),
            Some("123")
        );
        list.tracks.remove(0);
        update(&path, &list.url, Some(&list)).unwrap();
        let saved = read(&path).unwrap();
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].tracks.len(), 1);
        update(&path, &list.url, None).unwrap();
        assert!(read(&path).unwrap().is_empty());
        fs::remove_file(path).unwrap();
        assert!(source("https://soundcloud.com/a/sets/mix?secret=a").is_none());
        assert!(source("https://open.spotify.com/track/11dFghVXANMlKmJXsNCbNl").is_none());
        assert!(source("https://open.spotify.com/playlist/3cEYpjA9oz9GiPac4AsH4n").is_some());
        assert!(source("https://music.yandex.ru/users/user/playlists/3").is_some());
    }

    #[test]
    fn likes_keep_source_and_order_separate_from_normal_playlists() {
        let path =
            std::env::temp_dir().join(format!("sealify-likes-{}.json", getrandom::u64().unwrap()));
        let mut list: Playlist = serde_json::from_value(json!({
            "url":"https://soundcloud.com/creator/likes", "title":"Лайки · @creator",
            "tracks":[{"url":"https://soundcloud.com/artist/song","title":"Song","artist":"Artist","durationMs":123000,"widgetId":"42"}]
        })).unwrap();
        update(&path, &list.url, Some(&list)).unwrap();
        list.url = "https://soundcloud.com/creator/sets/likes".into();
        update(&path, &list.url, Some(&list)).unwrap();
        list.url = "https://soundcloud.com/other/likes".into();
        update(&path, &list.url, Some(&list)).unwrap();
        list.url = "https://music.yandex.ru/collection/tracks".into();
        assert!(!list.valid());
        let yandex = |url| {
            serde_json::from_value(json!({"url":url,"title":"Track","artist":"Artist",
            "catalog":{"provider":"yandex","downloadable":false}}))
            .unwrap()
        };
        list.tracks = vec![
            yandex("https://music.yandex.ru/album/99/track/42"),
            yandex("https://music.yandex.ru/track/42"),
        ];
        assert!(!list.valid());
        list.tracks.pop();
        update(&path, &list.url, Some(&list)).unwrap();
        let rows = read(&path).unwrap();
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[3].tracks[0].widget_id.as_deref(), Some("42"));
        update(&path, &rows[3].url, None).unwrap();
        assert_eq!(read(&path).unwrap().len(), 3);
        fs::remove_file(path).unwrap();
        for invalid in [
            "https://soundcloud.com/you/likes",
            "https://soundcloud.com/a/likes?ref=x",
            "https://soundcloud.com/search/likes",
            "https://soundcloud.com/user/favorites",
            "https://open.spotify.com/collection/tracks?si=x",
            "https://music.yandex.ru/collection/tracks/",
        ] {
            assert!(source(invalid).is_none());
        }
    }

    #[test]
    fn large_exports_allow_spotify_track_references_only_in_a_likes_playlist() {
        let mut list = Playlist {
            url: "https://open.spotify.com/collection/tracks".into(),
            title: "Мои лайки · Spotify".into(),
            tracks: (1..=MAX_LIKES).map(|i| serde_json::from_value(json!({
                "url":format!("https://open.spotify.com/track/{i:022}"),"title":"Track","artist":"Band",
                "catalog":{"provider":"spotify","downloadable":false}
            })).unwrap()).collect(),
        };
        assert!(list.valid());
        list.tracks.push(serde_json::from_value(json!({"url":"https://open.spotify.com/track/11dFghVXANMlKmJXsNCbNl",
            "title":"Song","artist":"Artist","catalog":{"provider":"spotify","downloadable":false}})).unwrap());
        assert!(!list.valid());
        list.tracks.truncate(1);
        list.tracks[0].duration_ms = Some(0);
        assert!(!list.valid());
        list.tracks[0].duration_ms = Some(155000);
        list.url = "https://open.spotify.com/playlist/3cEYpjA9oz9GiPac4AsH4n".into();
        assert!(!list.valid());
    }
}
