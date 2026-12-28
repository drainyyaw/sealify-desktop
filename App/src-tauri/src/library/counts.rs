use crate::{catalog, imports, storage};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs, io,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Manager, State};

const MAX_BYTES: usize = 32 * 1024 * 1024;
const RECENT: usize = 12;
const READ: &str = "Не удалось прочитать счётчики прослушиваний. Файл оставлен без изменений.";
const WRITE: &str = "Не удалось сохранить счётчики прослушиваний.";

#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Plays {
    count: u32,
    #[serde(default)]
    last: u64,
    recent: Vec<u64>,
}

type Rows = HashMap<String, Plays>;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Change {
    Played(String),
    ResetRotation,
}

fn valid_id(id: &str) -> bool {
    id.strip_prefix("local:").is_some_and(imports::valid_key) || catalog::valid_page(id)
}

fn load(path: &Path) -> Result<Rows, &'static str> {
    match path.symlink_metadata() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Rows::new()),
        Ok(m) if m.is_file() && m.file_attributes() & 0x400 == 0 && m.len() <= MAX_BYTES as u64 => {
            ()
        }
        _ => return Err(READ),
    }
    let mut rows: Rows =
        serde_json::from_slice(&fs::read(path).map_err(|_| READ)?).map_err(|_| READ)?;
    rows.retain(|id, row| {
        valid_id(id)
            && row.count > 0
            && row.last <= 253_402_300_799_999
            && row.recent.len() <= RECENT.min(row.count as usize)
            && row.recent.iter().all(|&ms| ms <= 253_402_300_799_999)
    });
    Ok(rows)
}

struct Pending {
    rows: Result<Rows, &'static str>,
    dirty: bool,
}

pub struct Store {
    path: PathBuf,
    pending: Mutex<Pending>,
    writer: Mutex<()>,
}

impl Store {
    fn open(path: PathBuf) -> Self {
        let rows = load(&path);
        Self {
            path,
            pending: Mutex::new(Pending { rows, dirty: false }),
            writer: Mutex::new(()),
        }
    }

    fn update(&self, change: Option<Change>, now: u64) -> Result<Rows, &'static str> {
        let mut pending = self.pending.lock().map_err(|_| WRITE)?;
        let rows = pending.rows.as_mut().map_err(|e| *e)?;
        let reply = match change {
            None => return Ok(rows.clone()),
            Some(Change::Played(id)) => {
                if !valid_id(&id) {
                    return Err("Неизвестная запись.");
                }
                let row = rows.entry(id.clone()).or_default();
                row.count = row.count.saturating_add(1);
                row.last = now;
                if row.recent.len() == RECENT {
                    row.recent.remove(0);
                }
                row.recent.push(now);
                Rows::from([(id, row.clone())])
            }
            Some(Change::ResetRotation) => {
                for row in rows.values_mut() {
                    row.recent.clear();
                }
                Rows::new()
            }
        };
        pending.dirty = true;
        Ok(reply)
    }

    pub fn flush(&self) -> Result<(), &'static str> {
        let _writer = self.writer.lock().map_err(|_| WRITE)?;
        let snapshot = {
            let mut pending = self.pending.lock().map_err(|_| WRITE)?;
            if !std::mem::take(&mut pending.dirty) {
                return Ok(());
            }
            pending.rows.clone()?
        };
        let saved = serde_json::to_vec(&snapshot)
            .is_ok_and(|data| data.len() <= MAX_BYTES && storage::write(&self.path, &data).is_ok());
        if !saved {
            self.pending.lock().map_err(|_| WRITE)?.dirty = true;
            return Err(WRITE);
        }
        Ok(())
    }
}

pub fn setup(app: &tauri::App) -> Result<(), tauri::Error> {
    app.manage(Store::open(
        app.path().app_local_data_dir()?.join("play-counts.json"),
    ));
    Ok(())
}

#[tauri::command]
pub async fn play_counts(
    app: AppHandle,
    store: State<'_, Store>,
    change: Option<Change>,
) -> Result<Rows, &'static str> {
    let write = change.is_some();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    let reply = store.update(change, now)?;
    if write {
        tauri::async_runtime::spawn_blocking(move || app.state::<Store>().flush())
            .await
            .map_err(|_| WRITE)??;
    }
    Ok(reply)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn totals_survive_restart_and_reset_only_clears_rotation() {
        let dir =
            std::env::temp_dir().join(format!("sealify-counts-{}", getrandom::u64().unwrap()));
        let path = dir.join("play-counts.json");
        let store = Store::open(path.clone());
        let id = format!("local:{}", "a".repeat(64));
        let stream = "https://soundcloud.com/shore/sunrise";
        for n in 1..=24 {
            store.update(Some(Change::Played(id.clone())), n).unwrap();
        }
        store
            .update(Some(Change::Played(stream.into())), 25)
            .unwrap();
        assert!(
            store
                .update(Some(Change::Played("local:42".into())), 26)
                .is_err()
        );
        store.flush().unwrap();
        let store = Store::open(path.clone());
        let rows = store.update(None, 0).unwrap();
        assert_eq!(rows[&id].count, 24);
        assert_eq!(rows[&id].recent, (13..=24).collect::<Vec<_>>());
        assert_eq!(rows[stream].count, 1);
        store.update(Some(Change::ResetRotation), 0).unwrap();
        store.flush().unwrap();
        let rows = load(&path).unwrap();
        assert_eq!(rows[&id].count, 24);
        assert_eq!(rows[&id].last, 24);
        assert!(rows.values().all(|row| row.recent.is_empty()));
        fs::write(&path, b"broken").unwrap();
        let store = Store::open(path.clone());
        assert!(store.update(Some(Change::Played(id)), 27).is_err());
        store.flush().unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"broken");
        fs::remove_dir_all(dir).unwrap();
    }
}
