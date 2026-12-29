use super::{run_with_profile, until};
use std::fs;
use tauri::Manager;

#[test]
#[ignore = "isolated WebView2; normal sound selection ignores the old preview queue"]
fn desktop_startup_sounds() {
    run_with_profile(
        false,
        |dir| fs::write(dir.join("startup-sounds.json"), b"0").unwrap(),
        |window, id, _| async move {
            let dir = window
                .path()
                .app_local_data_dir()
                .map_err(|e| e.to_string())?;
            assert!(dir.ends_with(id));
            until(&window, "one('.hero') && !one('.startup')").await?;
            assert_eq!(fs::read(dir.join("startup-sounds.json")).unwrap(), b"0");
            Ok(())
        },
    );
}
