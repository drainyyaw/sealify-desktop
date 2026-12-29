use crate::storage;
use serde::Deserialize;
use serde_json::Value;
use std::{fs, os::windows::fs::MetadataExt, path::PathBuf, sync::Mutex};
use tauri::{AppHandle, Manager, State};

const LIMIT: usize = 8 * 1024 * 1024;
const ERROR: &str = "Не удалось сохранить настройки рекомендаций.";

fn valid(data: &str) -> bool {
    if data.len() > LIMIT {
        return false;
    }
    let Ok(v) = serde_json::from_str::<Value>(data) else {
        return false;
    };
    let tuning = |t: &Value| {
        t.as_object().is_some_and(|obj| {
            obj.len() <= 24
                && obj.iter().all(|(k, n)| {
                    k.len() <= 32 && (n.is_boolean() || n.as_u64().is_some_and(|x| x <= 100))
                })
        })
    };
    v["version"] == 1
        && v["enabled"].is_boolean()
        && v.get("quality").is_none_or(|quality| {
            quality.is_string()
                && crate::recommendation_audio::AnalysisQuality::deserialize(quality).is_ok()
        })
        && tuning(&v["base"])
        && v["lists"].as_object().is_some_and(|lists| {
            lists.len() <= 4096 && lists.iter().all(|(k, t)| k.len() <= 2048 && tuning(t))
        })
        && v["feedback"].as_array().is_some_and(|rows| {
            rows.len() <= 2048
                && rows.iter().all(|row| {
                    row.as_array().is_some_and(|pair| pair.len() == 2)
                        && row[0].as_str().is_some_and(|k| k.len() <= 4200)
                        && row[1].as_f64().is_some_and(|x| x.abs() <= 100.)
                })
        })
}

#[derive(Default)]
struct Pending {
    data: Option<String>,
    dirty: bool,
    scheduled: bool,
    failed: bool,
}

pub struct Store {
    file: PathBuf,
    state: Mutex<Pending>,
    writer: Mutex<()>,
}

pub fn setup(app: &tauri::App) -> Result<(), tauri::Error> {
    let file = app
        .path()
        .app_local_data_dir()?
        .join("recommendations.json");
    let data = file
        .symlink_metadata()
        .ok()
        .filter(|m| m.is_file() && m.len() <= LIMIT as u64 && m.file_attributes() & 0x400 == 0)
        .and_then(|_| fs::read_to_string(&file).ok())
        .filter(|s| valid(s));
    app.manage(Store {
        file,
        state: Mutex::new(Pending {
            data,
            ..Default::default()
        }),
        writer: Mutex::new(()),
    });
    Ok(())
}

impl Store {
    pub fn flush(&self) -> Result<(), &'static str> {
        let _writer = self.writer.lock().map_err(|_| ERROR)?;
        let data = {
            let mut pending = self.state.lock().map_err(|_| ERROR)?;
            pending.scheduled = false;
            if !std::mem::take(&mut pending.dirty) {
                return Ok(());
            }
            pending.data.clone().ok_or(ERROR)?
        };
        let failed = storage::write(&self.file, data.as_bytes()).is_err();
        let mut pending = self.state.lock().map_err(|_| ERROR)?;
        pending.failed = failed;
        pending.dirty |= failed;
        if failed { Err(ERROR) } else { Ok(()) }
    }
}

#[tauri::command]
pub fn recommendation_state(
    app: AppHandle,
    store: State<'_, Store>,
    data: Option<String>,
) -> Result<Option<String>, &'static str> {
    let mut pending = store.state.lock().map_err(|_| ERROR)?;
    let Some(data) = data else {
        return Ok(pending.data.clone());
    };
    if !valid(&data) {
        return Err(ERROR);
    }
    pending.data = Some(data);
    pending.dirty = true;
    if !pending.scheduled {
        pending.scheduled = true;
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(220)).await;
            let _ =
                tauri::async_runtime::spawn_blocking(move || app.state::<Store>().flush()).await;
        });
    }
    if pending.failed { Err(ERROR) } else { Ok(None) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quality_is_optional_and_limited_to_supported_modes() {
        let mut v = serde_json::json!({"version":1,"enabled":false,"base":{"sound":70},"lists":{},"feedback":[]});
        assert!(valid(&v.to_string()));
        for mode in ["fast", "balanced", "maximum"] {
            v["quality"] = mode.into();
            assert!(valid(&v.to_string()));
        }
        for bad in ["unknown".into(), false.into(), 1.into(), Value::Null] {
            v["quality"] = bad;
            assert!(!valid(&v.to_string()));
        }
    }

    #[test]
    fn bounded_profile() {
        let mut v = serde_json::json!({"version":1,"enabled":false,"base":{"sound":70},"lists":{"mix:Test":{"mood":0}},"feedback":[["artist",-4]]});
        assert!(valid(&v.to_string()));
        v["lists"]["mix:Test"]["mood"] = 101.into();
        assert!(!valid(&v.to_string()));
        v["lists"] = serde_json::json!({});
        v["feedback"][0][1] = "bad".into();
        assert!(!valid(&v.to_string()));
        assert!(!valid("{bad"));
    }
}
