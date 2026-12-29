use super::{Track, validate};
use crate::{catalog, imports, storage};
use sealify_core::{Action, Player};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::Mutex,
    time::Duration,
};
use tauri::{AppHandle, Manager, State};

const DEFAULT_RECENT: usize = 12;
const MAX_RECENT: usize = 500;
const MAX_BYTES: u64 = 32 * 1024 * 1024;
const INVALID: &str = "Некорректные данные прослушивания.";

#[derive(Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Entry {
    Local {
        local: String,
    },
    Online {
        track: Box<Track>,
        #[serde(default)]
        rss: bool,
    },
}

impl Entry {
    pub(super) fn id(&self) -> &str {
        match self {
            Self::Local { local } => local,
            Self::Online { track, .. } => &track.url,
        }
    }

    pub(super) fn valid(&self) -> bool {
        match self {
            Self::Local { local } => imports::valid_key(local),
            Self::Online { track, rss } => {
                catalog::valid_page(&track.url)
                    && validate(track).is_ok()
                    && (!*rss || track.catalog.is_none())
                    && track.duration_ms.is_none_or(|d| d <= 86_400_000)
            }
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Change {
    Volume(u8),
    RecentLimit(usize),
    Played(Entry),
    Forget(String),
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    volume: u8,
    resume_volume: u8,
    recent_limit: usize,
    recent: Vec<Entry>,
}

impl Snapshot {
    fn load(path: &Path) -> Self {
        let saved: serde_json::Value = path
            .symlink_metadata()
            .ok()
            .filter(|m| m.is_file() && m.file_attributes() & 0x400 == 0 && m.len() <= MAX_BYTES)
            .and_then(|_| fs::read(path).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let volume = saved["volume"].as_u64().filter(|&v| v <= 100).unwrap_or(10) as u8;
        let resume_volume = if volume == 0 {
            saved["resumeVolume"]
                .as_u64()
                .filter(|v| (1..=100).contains(v))
                .unwrap_or(10) as u8
        } else {
            volume
        };
        let recent_limit = saved["recentLimit"]
            .as_u64()
            .filter(|n| (1..=MAX_RECENT as u64).contains(n))
            .map_or(DEFAULT_RECENT, |n| n as usize);
        let mut recent = Vec::<Entry>::new();
        if let Some(rows) = saved["recent"].as_array() {
            for row in rows.iter().take(MAX_RECENT) {
                if let Ok(item) = Entry::deserialize(row)
                    && item.valid()
                    && !recent.iter().any(|r| r.id() == item.id())
                {
                    recent.push(item);
                    if recent.len() == recent_limit {
                        break;
                    }
                }
            }
        }
        Self {
            volume,
            resume_volume,
            recent_limit,
            recent,
        }
    }

    fn update(&mut self, change: Change) -> Result<(), &'static str> {
        match change {
            Change::Volume(value) if value <= 100 => {
                self.volume = value;
                if value > 0 {
                    self.resume_volume = value;
                }
            }
            Change::RecentLimit(limit) if (1..=MAX_RECENT).contains(&limit) => {
                self.recent_limit = limit;
                self.recent.truncate(limit);
            }
            Change::Played(entry) if entry.valid() => {
                self.recent.retain(|row| row.id() != entry.id());
                self.recent.insert(0, entry);
                self.recent.truncate(self.recent_limit);
            }
            Change::Forget(key) if imports::valid_key(&key) => {
                self.recent.retain(|row| row.id() != key);
            }
            _ => return Err(INVALID),
        }
        Ok(())
    }
}

struct Pending {
    value: Snapshot,
    dirty: bool,
    scheduled: bool,
}

pub struct Listening {
    path: PathBuf,
    pending: Mutex<Pending>,
    writer: Mutex<()>,
}

impl Listening {
    fn open(path: PathBuf) -> Self {
        let value = Snapshot::load(&path);
        Self {
            path,
            pending: Mutex::new(Pending {
                value,
                dirty: false,
                scheduled: false,
            }),
            writer: Mutex::new(()),
        }
    }

    pub fn flush(&self) {
        let Ok(_writer) = self.writer.lock() else {
            return;
        };
        let value = {
            let Ok(mut pending) = self.pending.lock() else {
                return;
            };
            pending.scheduled = false;
            if !std::mem::take(&mut pending.dirty) {
                return;
            }
            pending.value.clone()
        };
        let written = serde_json::to_vec(&value).is_ok_and(|bytes| {
            bytes.len() as u64 <= MAX_BYTES && storage::write(&self.path, &bytes).is_ok()
        });
        if !written && let Ok(mut pending) = self.pending.lock() {
            pending.dirty = true;
            eprintln!("Не удалось сохранить историю и громкость Sealify.");
        }
    }
}

pub fn setup(app: &tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let state = Listening::open(app.path().app_local_data_dir()?.join("listening.json"));
    let volume = state.pending.lock().map_err(|_| INVALID)?.value.volume;
    app.state::<Mutex<Player>>()
        .lock()
        .map_err(|_| INVALID)?
        .control(Action::Volume(volume))?;
    app.manage(state);
    Ok(())
}

#[tauri::command]
pub fn listening_state(
    app: AppHandle,
    state: State<'_, Listening>,
    change: Option<Change>,
) -> Result<Option<Snapshot>, &'static str> {
    let mut pending = state.pending.lock().map_err(|_| INVALID)?;
    let Some(change) = change else {
        return Ok(Some(pending.value.clone()));
    };
    pending.value.update(change)?;
    pending.dirty = true;
    if !pending.scheduled {
        pending.scheduled = true;
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_millis(300)).await;
            let _ = tauri::async_runtime::spawn_blocking(move || app.state::<Listening>().flush())
                .await;
        });
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn temp_file() -> PathBuf {
        std::env::temp_dir().join(format!(
            "sealify-listening-{}.json",
            getrandom::u64().unwrap()
        ))
    }

    #[test]
    fn round_trip_mute_history_limit_dedup_and_removal() {
        let file = temp_file();
        let state = Listening::open(file.clone());
        {
            let mut pending = state.pending.lock().unwrap();
            let value = &mut pending.value;
            assert_eq!((value.volume, value.resume_volume), (10, 10));
            for n in [100, 1, 44, 0] {
                value.update(Change::Volume(n)).unwrap();
            }
            assert!(value.update(Change::Volume(101)).is_err());
            for n in (0..15).chain([8]) {
                value
                    .update(Change::Played(Entry::Local {
                        local: format!("{n:064x}"),
                    }))
                    .unwrap();
            }
            assert_eq!(value.recent_limit, DEFAULT_RECENT);
            assert_eq!(value.recent.len(), DEFAULT_RECENT);
            assert_eq!(value.recent[0].id(), format!("{:064x}", 8));
            value.update(Change::Forget(format!("{:064x}", 8))).unwrap();
            assert_eq!(value.recent.len(), DEFAULT_RECENT - 1);
            let play = json!({"played":{"track":{"url":"https://soundcloud.com/sample/one",
                "title":"One","artist":"Sample","widgetId":"454","editionFile":"discard"}}});
            value.update(serde_json::from_value(play).unwrap()).unwrap();
            pending.dirty = true;
        }
        state.flush();
        assert!(!fs::read_to_string(&file).unwrap().contains("discard"));
        let saved = Snapshot::load(&file);
        fs::remove_file(file).unwrap();
        assert_eq!((saved.volume, saved.resume_volume), (0, 44));
        assert_eq!(saved.recent[0].id(), "https://soundcloud.com/sample/one");
        assert_eq!(saved.recent[1].id(), format!("{:064x}", 14));
        assert_eq!(saved.recent.len(), DEFAULT_RECENT);
    }

    #[test]
    fn custom_limit_round_trips_and_reductions_keep_only_the_newest() {
        let file = temp_file();
        let mut saved = Snapshot::load(&file);
        saved
            .update(serde_json::from_value(json!({"recentLimit": MAX_RECENT})).unwrap())
            .unwrap();
        for i in 0..=MAX_RECENT {
            let change = json!({"played":{"rss":true,"track":{
                "url":format!("https://soundcloud.com/sample/song-{i}"),
                "title":"A".repeat(1100),"artist":"Sample"
            }}});
            saved
                .update(serde_json::from_value(change).unwrap())
                .unwrap();
        }
        assert_eq!(saved.recent.len(), MAX_RECENT);
        fs::write(&file, serde_json::to_vec(&saved).unwrap()).unwrap();
        let mut saved = Snapshot::load(&file);
        assert_eq!(saved.recent_limit, MAX_RECENT);
        assert_eq!(saved.recent.len(), MAX_RECENT);
        for invalid in [0, MAX_RECENT + 1] {
            assert!(saved.update(Change::RecentLimit(invalid)).is_err());
            assert_eq!(saved.recent_limit, MAX_RECENT);
            assert_eq!(saved.recent.len(), MAX_RECENT);
        }
        saved.update(Change::RecentLimit(1)).unwrap();
        assert_eq!(saved.recent.len(), 1);
        assert_eq!(
            saved.recent[0].id(),
            format!("https://soundcloud.com/sample/song-{MAX_RECENT}")
        );
        fs::write(&file, serde_json::to_vec(&saved).unwrap()).unwrap();
        let mut saved = Snapshot::load(&file);
        fs::remove_file(file).unwrap();
        assert_eq!(saved.recent_limit, 1);
        saved.update(Change::RecentLimit(20)).unwrap();
        assert_eq!(saved.recent.len(), 1);
    }

    #[test]
    fn bad_rows_do_not_reset_valid_history_or_volume() {
        let file = temp_file();
        let entry = json!({"track":{"url":"https://music.yandex.ru/track/5","title":"Song",
            "artist":"Demo","catalog":{"provider":"yandex","downloadable":false}}});
        let input = json!({"volume":0,"resumeVolume":220,"recent":[{"local":"C:\\song.wav"},
            {"track":{"url":"https://invalid.example/a","title":"Song","artist":"Demo"}},
            entry, null, entry]});
        fs::write(&file, input.to_string()).unwrap();
        let saved = Snapshot::load(&file);
        assert_eq!((saved.volume, saved.resume_volume), (0, 10));
        assert_eq!(saved.recent_limit, DEFAULT_RECENT);
        assert_eq!(saved.recent.len(), 1);
        assert_eq!(saved.recent[0].id(), "https://music.yandex.ru/track/5");
        for invalid in [json!(0), json!(MAX_RECENT + 1), json!(1.5), json!("50")] {
            let mut broken = input.clone();
            broken["recentLimit"] = invalid;
            fs::write(&file, broken.to_string()).unwrap();
            let saved = Snapshot::load(&file);
            assert_eq!(saved.recent_limit, DEFAULT_RECENT);
            assert_eq!(saved.recent.len(), 1);
            assert_eq!(saved.volume, 0);
        }
        fs::write(&file, b"{broken").unwrap();
        let saved = Snapshot::load(&file);
        fs::remove_file(file).unwrap();
        assert_eq!(saved.volume, 10);
        assert!(saved.recent.is_empty());
    }
}
