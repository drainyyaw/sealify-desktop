use super::{open_settings, run_desktop, until};
use tauri::Manager;

#[test]
#[ignore = "isolated WebView2 profile and read-only GitHub Releases request"]
fn desktop_updates() {
    run_desktop(|window, id, _| async move {
        let root = window
            .path()
            .app_local_data_dir()
            .map_err(|e| e.to_string())?;
        assert!(root.ends_with(&id) && id.starts_with("app.sealify.test-"));
        open_settings(&window, "services").await?;
        until(
            &window,
            "click(one('.updates [role=switch][aria-checked=true]:enabled'))",
        )
        .await?;
        until(&window, "one('.updates [aria-checked=false]:enabled')").await?;
        assert_eq!(
            std::fs::read(root.join("Updates/automatic.json")).unwrap(),
            b"false"
        );
        window.reload().map_err(|e| e.to_string())?;
        until(&window, "one('.hero') && !one('.startup')").await?;
        open_settings(&window, "services").await?;
        until(&window, "one('.updates [aria-checked=false]:enabled') && click(one('.updates .actions button:enabled'))").await?;
        until(&window, "one('.updates .failure') || one('.updates [role=status]')?.textContent.includes('Установлена') || one('.updateBadge')").await?;
        until(&window, "!one('.updates .failure,.updates progress') && one('.updates [aria-checked=false]:enabled')").await?;
        assert_eq!(std::fs::read_dir(root.join("Updates")).unwrap().count(), 1);
        Ok(())
    });
}
