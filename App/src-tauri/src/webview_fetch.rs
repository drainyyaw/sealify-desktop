use std::time::Duration;
use tauri::{AppHandle, Manager, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use windows_core::PCWSTR;

const POLL: Duration = Duration::from_millis(400);
pub(crate) const UNAVAILABLE: &str = "Сервис недоступен.";

struct CloseOnDrop(WebviewWindow);
impl Drop for CloseOnDrop {
    fn drop(&mut self) {
        let _ = self.0.close();
    }
}

async fn eval(window: &WebviewWindow, script: &str) -> Option<String> {
    let (tx, rx) = tokio::sync::oneshot::channel::<String>();
    let wide: Vec<u16> = script.encode_utf16().chain([0]).collect();
    let posted = window.with_webview(move |view| {
        use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2;
        let sender = std::sync::Mutex::new(Some(tx));
        let handler =
            webview2_com::ExecuteScriptCompletedHandler::create(Box::new(move |_result, json| {
                if let Some(tx) = sender.lock().ok().and_then(|mut slot| slot.take()) {
                    let _ = tx.send(json);
                }
                Ok(())
            }));
        // SAFETY: Tauri runs this closure on the webview's thread; ExecuteScript
        // copies the script text synchronously and AddRefs the handler.
        if let Ok(core) = unsafe { view.controller().CoreWebView2() } {
            let core: ICoreWebView2 = core;
            let _ = unsafe { core.ExecuteScript(PCWSTR(wide.as_ptr()), Some(&handler)) };
        }
    });
    if posted.is_err() {
        return None;
    }
    tokio::time::timeout(POLL * 2, rx).await.ok()?.ok()
}

pub async fn run(
    app: &AppHandle,
    label: &'static str,
    page: Url,
    allowed: fn(&Url) -> bool,
    script: &'static str,
    timeout: Duration,
) -> Result<String, &'static str> {
    static JOB: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
    let _permit = JOB.try_acquire().map_err(|_| UNAVAILABLE)?;
    let Some(main) = app.get_webview_window("main") else {
        return Err(UNAVAILABLE);
    };
    if let Some(open) = app.get_webview_window(label) {
        let _ = open.close();
    }
    let (tx, rx) = tokio::sync::oneshot::channel();
    let profile = app
        .path()
        .app_local_data_dir()
        .map_err(|_| UNAVAILABLE)?
        .join("WebFetch")
        .join(label);
    app.run_on_main_thread(move || {
        let created = WebviewWindowBuilder::new(&main, label, WebviewUrl::External(page))
            .title(label)
            .inner_size(480.0, 640.0)
            .visible(false)
            .focused(false)
            .skip_taskbar(true)
            .data_directory(profile)
            .devtools(false)
            .on_download(|_, _| false)
            .on_navigation(allowed)
            .build();
        let _ = tx.send(created);
    })
    .map_err(|_| UNAVAILABLE)?;
    let window = CloseOnDrop(
        rx.await
            .map_err(|_| UNAVAILABLE)?
            .map_err(|_| UNAVAILABLE)?,
    );
    let deadline = std::time::Instant::now() + timeout;
    loop {
        if std::time::Instant::now() >= deadline {
            return Err(UNAVAILABLE);
        }
        if let Some(json) = eval(&window.0, script).await
            && let Ok(raw) = serde_json::from_str::<String>(&json)
        {
            if raw.is_empty() {
                tokio::time::sleep(POLL).await;
                continue;
            }
            return Ok(raw);
        }
        tokio::time::sleep(POLL).await;
    }
}
