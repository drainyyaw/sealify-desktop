use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};

use tauri::WebviewWindow;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationValuePattern, TreeScope_Subtree,
    UIA_ControlTypePropertyId, UIA_EditControlTypeId, UIA_ValuePatternId,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetClassNameW, IsWindowVisible};
use zeroize::Zeroizing;

use super::open;

const OPEN_ERROR: &str =
    "Не удалось открыть браузер. Проверьте браузер по умолчанию в параметрах Windows.";
const BROWSER_CLASSES: &[&str] = &[
    "Chrome_WidgetWin_1",
    "Chrome_WidgetWin_0",
    "MozillaWindowClass",
];

struct StopGuard(Arc<AtomicBool>);

impl Drop for StopGuard {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

pub(super) async fn capture(
    window: &WebviewWindow,
    authorize: &str,
    extract: fn(&str) -> Option<String>,
) -> Result<Zeroizing<String>, &'static str> {
    open(window, authorize).map_err(|_| OPEN_ERROR)?;
    let stop = Arc::new(AtomicBool::new(false));
    let _guard = StopGuard(stop.clone());
    let (tx, rx) = tokio::sync::oneshot::channel::<Option<String>>();
    std::thread::spawn(move || watch(stop, extract, tx));
    match rx.await {
        Ok(Some(token)) => Ok(Zeroizing::new(token)),
        Ok(None) => Err("Время ожидания входа истекло. Попробуйте ещё раз."),
        Err(_) => Err("Вход отменён."),
    }
}

fn watch(
    stop: Arc<AtomicBool>,
    extract: fn(&str) -> Option<String>,
    tx: tokio::sync::oneshot::Sender<Option<String>>,
) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED).ok();
    }
    let deadline = Instant::now() + Duration::from_secs(300);
    let mut found = None;
    while !stop.load(Ordering::Relaxed) && Instant::now() < deadline {
        if let Some(token) = scan_browsers(extract) {
            found = Some(token);
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    unsafe { CoUninitialize() };
    let _ = tx.send(found);
}

unsafe extern "system" fn collect_browser(
    hwnd: windows_sys::Win32::Foundation::HWND,
    param: windows_sys::Win32::Foundation::LPARAM,
) -> i32 {
    // SAFETY: EnumWindows calls us synchronously with a valid list pointer
    // for the duration of the enumeration.
    let list = unsafe { &mut *(param as *mut Vec<windows_sys::Win32::Foundation::HWND>) };
    // SAFETY: hwnd is a live top-level window handle for the duration of the callback.
    if unsafe { IsWindowVisible(hwnd) } != 0 {
        let mut buf = [0u16; 64];
        // SAFETY: buf is a writable 64-wide UTF-16 buffer.
        let len = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        if len > 0 {
            let class = String::from_utf16_lossy(&buf[..len as usize]);
            if BROWSER_CLASSES.contains(&class.as_str()) {
                list.push(hwnd);
            }
        }
    }
    1
}

fn scan_browsers(extract: fn(&str) -> Option<String>) -> Option<String> {
    unsafe {
        let automation: IUIAutomation =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
        let mut list: Vec<windows_sys::Win32::Foundation::HWND> = Vec::new();
        let _ = EnumWindows(
            Some(collect_browser),
            &mut list as *mut _ as windows_sys::Win32::Foundation::LPARAM,
        );
        let edit_type = VARIANT::from(UIA_EditControlTypeId.0);
        let condition = automation
            .CreatePropertyCondition(UIA_ControlTypePropertyId, &edit_type)
            .ok()?;
        for raw in list {
            let element = automation.ElementFromHandle(HWND(raw)).ok();
            let Some(element) = element else { continue };
            let Ok(edits) = element.FindAll(TreeScope_Subtree, &condition) else {
                continue;
            };
            let Ok(count) = edits.Length() else { continue };
            for i in 0..count {
                let Ok(edit) = edits.GetElement(i) else {
                    continue;
                };
                let Ok(pattern) =
                    edit.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                else {
                    continue;
                };
                let Ok(value) = pattern.CurrentValue() else {
                    continue;
                };
                let text = value.to_string();
                if let Some(token) = extract(&text) {
                    return Some(token);
                }
            }
        }
        None
    }
}
