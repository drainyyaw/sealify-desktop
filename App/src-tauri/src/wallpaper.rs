use std::{mem::size_of, ptr::null_mut, sync::Mutex};
use tauri::{WebviewWindow, ipc::Response};
use windows_sys::{
    Win32::{
        Foundation::{CloseHandle, HWND, RECT},
        Graphics::Gdi::*,
        Storage::Xps::PrintWindow,
        System::Threading::{
            OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
            QueryFullProcessImageNameW,
        },
        UI::WindowsAndMessaging::*,
    },
    core::w,
};

const WIDTH: i32 = 512;
const HEIGHT: i32 = 288;
static CAPTURING: Mutex<()> = Mutex::new(());

fn process(hwnd: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    pid
}

fn engine_window(hwnd: HWND) -> bool {
    let mut class = [0; 96];
    let len = unsafe { GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32) };
    if !String::from_utf16_lossy(&class[..len as usize]).starts_with("WPEDesktop") {
        return false;
    }
    let mut path = [0; 1024];
    let mut size = path.len() as u32;
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process(hwnd));
        if handle.is_null() {
            return false;
        }
        let ok =
            QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, path.as_mut_ptr(), &mut size);
        CloseHandle(handle);
        if ok == 0 {
            return false;
        }
    }
    let path = String::from_utf16_lossy(&path[..size as usize]);
    matches!(
        path.rsplit('\\')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str(),
        "wallpaper32.exe" | "wallpaper64.exe" | "webwallpaper32.exe" | "webwallpaper64.exe"
    )
}

fn engine(monitor: RECT) -> Option<(HWND, RECT)> {
    unsafe {
        let shell = GetShellWindow();
        if shell.is_null() || process(shell) == 0 {
            return None;
        }
        let owner = process(shell);
        let mut hosts = vec![shell];
        for parent in [null_mut(), shell] {
            let mut host = null_mut();
            for _ in 0..128 {
                host = FindWindowExW(parent, host, w!("WorkerW"), null_mut());
                if host.is_null() {
                    break;
                }
                if IsWindowVisible(host) != 0 && process(host) == owner {
                    hosts.push(host);
                }
            }
        }
        for host in hosts {
            let mut child = null_mut();
            for _ in 0..64 {
                child = FindWindowExW(host, child, null_mut(), null_mut());
                if child.is_null() {
                    break;
                }
                let mut rect = RECT::default();
                if IsWindowVisible(child) != 0
                    && GetWindowRect(child, &mut rect) != 0
                    && rect.left <= monitor.left
                    && rect.top <= monitor.top
                    && rect.right >= monitor.right
                    && rect.bottom >= monitor.bottom
                    && engine_window(child)
                    && IsHungAppWindow(child) == 0
                {
                    return Some((child, rect));
                }
            }
        }
    }
    None
}

struct Surface {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
}

impl Surface {
    fn new(width: i32, height: i32) -> Option<Self> {
        if width <= 0 || height <= 0 || width.checked_mul(height)? > 35_000_000 {
            return None;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = null_mut();
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return None;
            }
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bitmap.is_null() {
                DeleteDC(dc);
                return None;
            }
            let old = SelectObject(dc, bitmap);
            if old.is_null() {
                DeleteObject(bitmap);
                DeleteDC(dc);
                return None;
            }
            Some(Self {
                dc,
                bitmap,
                old,
                bits: bits.cast(),
            })
        }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

fn crop(w: i32, h: i32) -> (i32, i32, i32, i32) {
    let width = w.min(h * WIDTH / HEIGHT);
    let height = h.min(w * HEIGHT / WIDTH);
    ((w - width) / 2, (h - height) / 2, width, height)
}

fn thumbnail(monitor: RECT, live: Option<(HWND, RECT)>) -> Option<Vec<u8>> {
    let bounds = live.map_or(monitor, |(_, rect)| rect);
    let width = bounds.right.checked_sub(bounds.left)?;
    let height = bounds.bottom.checked_sub(bounds.top)?;
    let source = Surface::new(width, height)?;
    let preview = Surface::new(WIDTH, HEIGHT)?;
    let (x, y, w, h) = crop(monitor.right - monitor.left, monitor.bottom - monitor.top);
    unsafe {
        if let Some((hwnd, _)) = live {
            if PrintWindow(hwnd, source.dc, PW_RENDERFULLCONTENT) == 0 {
                return None;
            }
        } else {
            SetViewportOrgEx(source.dc, -monitor.left, -monitor.top, null_mut());
            if PaintDesktop(source.dc) == 0 {
                return None;
            }
            SetViewportOrgEx(source.dc, 0, 0, null_mut());
        }
        SetStretchBltMode(preview.dc, HALFTONE);
        SetBrushOrgEx(preview.dc, 0, 0, null_mut());
        if StretchBlt(
            preview.dc,
            0,
            0,
            WIDTH,
            HEIGHT,
            source.dc,
            monitor.left - bounds.left + x,
            monitor.top - bounds.top + y,
            w,
            h,
            SRCCOPY,
        ) == 0
            || GdiFlush() == 0
        {
            return None;
        }
        let pixels = std::slice::from_raw_parts(preview.bits, (WIDTH * HEIGHT * 4) as usize);
        let mut data = Vec::with_capacity(pixels.len() + 1);
        data.push(u8::from(live.is_some()));
        let mut blank = true;
        for pixel in pixels.as_chunks::<4>().0 {
            blank &= pixel[0] | pixel[1] | pixel[2] == 0;
            data.extend_from_slice(&[pixel[2], pixel[1], pixel[0], 255]);
        }
        (!blank || live.is_none()).then_some(data)
    }
}

#[tauri::command]
pub async fn wallpaper_preview(window: WebviewWindow) -> Result<Response, ()> {
    if window.label() != "main" || window.is_minimized().unwrap_or(true) {
        return Err(());
    }
    let display = window.current_monitor().map_err(|_| ())?.ok_or(())?;
    let origin = display.position();
    let monitor = RECT {
        left: origin.x,
        top: origin.y,
        right: origin.x + display.size().width as i32,
        bottom: origin.y + display.size().height as i32,
    };
    tauri::async_runtime::spawn_blocking(move || {
        let _lock = CAPTURING.try_lock().ok()?;
        engine(monitor)
            .and_then(|host| thumbnail(monitor, Some(host)))
            .or_else(|| thumbnail(monitor, None))
    })
    .await
    .map_err(|_| ())?
    .map(Response::new)
    .ok_or(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crop_is_centered_for_wide_and_portrait_screens() {
        assert_eq!(crop(2560, 1440), (0, 0, 2560, 1440));
        assert_eq!(crop(3440, 1440), (440, 0, 2560, 1440));
        assert_eq!(crop(1080, 1920), (0, 656, 1080, 607));
        assert!(Surface::new(0, 1080).is_none());
        assert!(Surface::new(i32::MAX, 1440).is_none());
    }

    #[test]
    #[ignore = "requires a visible Wallpaper Engine desktop on the primary monitor"]
    fn installed_wallpaper_engine_and_windows_background() {
        let monitor = RECT {
            right: unsafe { GetSystemMetrics(SM_CXSCREEN) },
            bottom: unsafe { GetSystemMetrics(SM_CYSCREEN) },
            ..Default::default()
        };
        let host = engine(monitor).expect("Wallpaper Engine surface");
        let live = thumbnail(monitor, Some(host)).unwrap();
        let windows = thumbnail(monitor, None).unwrap();
        assert_eq!((live[0], windows[0]), (1, 0));
        assert_eq!(live.len(), 1 + (WIDTH * HEIGHT * 4) as usize);
        assert_eq!(windows.len(), live.len());
        assert_ne!(&live[1..], &windows[1..]);
        assert!(live[1..].as_chunks::<4>().0.iter().all(|p| p[3] == 255));
    }
}
