mod blur;
use std::{
    mem::size_of,
    ptr::null_mut,
    sync::atomic::{AtomicBool, AtomicU8, Ordering},
};
use tauri::{Emitter, Manager, State, Window, WindowEvent};
use windows::{
    System::{DispatcherQueue, DispatcherQueueController},
    UI::Composition::{
        CompositionEffectBrush, CompositionRoundedRectangleGeometry, Compositor,
        Desktop::DesktopWindowTarget, SpriteVisual,
    },
    Win32::System::WinRT::{
        Composition::ICompositorDesktopInterop, CreateDispatcherQueueController, DQTAT_COM_STA,
        DQTYPE_THREAD_CURRENT, DispatcherQueueOptions,
    },
};
use windows_core::Interface;
use windows_numerics::Vector2;
use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::{
            Dwm::{
                DWMWA_TRANSITIONS_FORCEDISABLED, DWMWA_USE_HOSTBACKDROPBRUSH,
                DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DwmSetWindowAttribute,
            },
            Gdi::{
                ClientToScreen, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO,
                MonitorFromRect, MonitorFromWindow,
            },
        },
        System::LibraryLoader::{GetModuleHandleW, GetProcAddress},
        UI::{
            Controls::SetWindowTheme,
            Shell::{
                ABE_BOTTOM, ABE_LEFT, ABE_RIGHT, ABE_TOP, ABM_GETAUTOHIDEBAREX, APPBARDATA,
                DefSubclassProc, RemoveWindowSubclass, SHAppBarMessage, SetWindowSubclass,
            },
            WindowsAndMessaging::*,
        },
    },
    core::{s, w},
};

const ERROR: &str = "Не удалось изменить оформление окна.";

fn borderless(index: i32, style: u32) -> u32 {
    match index {
        GWL_STYLE => (style & !WS_POPUP) | WS_CAPTION,
        GWL_EXSTYLE => (style & !WS_EX_WINDOWEDGE) | WS_EX_NOREDIRECTIONBITMAP,
        _ => style,
    }
}

fn maximize_bounds(hwnd: HWND, proposed: Option<&RECT>) -> Option<(RECT, RECT)> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: the monitor belongs to the live frame, and info is a sized output buffer.
    unsafe {
        let monitor = match proposed {
            Some(rect) => MonitorFromRect(rect, MONITOR_DEFAULTTONEAREST),
            None => MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST),
        };
        if GetMonitorInfoW(monitor, &mut info) == 0 {
            return None;
        }
    }
    let screen = info.rcMonitor;
    let mut work = info.rcWork;
    if work.left == screen.left
        && work.top == screen.top
        && work.right == screen.right
        && work.bottom == screen.bottom
    {
        for edge in [ABE_BOTTOM, ABE_LEFT, ABE_TOP, ABE_RIGHT] {
            let mut bar = APPBARDATA {
                cbSize: size_of::<APPBARDATA>() as u32,
                rc: screen,
                uEdge: edge,
                ..Default::default()
            };
            // SAFETY: the shell reads the monitor rectangle and edge synchronously.
            if unsafe { SHAppBarMessage(ABM_GETAUTOHIDEBAREX, &mut bar) } != 0 {
                match edge {
                    ABE_BOTTOM => work.bottom -= 1,
                    ABE_LEFT => work.left += 1,
                    ABE_TOP => work.top += 1,
                    _ => work.right -= 1,
                }
            }
        }
    }
    Some((screen, work))
}

unsafe extern "system" fn frame_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    // SAFETY: comctl32 invokes this on the owner thread. Windows supplies the
    // corresponding MINMAXINFO, RECT or STYLESTRUCT for this call.
    unsafe {
        match msg {
            WM_GETMINMAXINFO if lp != 0 => {
                let result = DefSubclassProc(hwnd, msg, wp, lp);
                if let Some((screen, work)) = maximize_bounds(hwnd, None) {
                    let limits = &mut *(lp as *mut MINMAXINFO);
                    limits.ptMaxPosition.x = work.left - screen.left;
                    limits.ptMaxPosition.y = work.top - screen.top;
                    limits.ptMaxSize.x = work.right - work.left;
                    limits.ptMaxSize.y = work.bottom - work.top;
                }
                return result;
            }
            WM_NCCALCSIZE => {
                if lp != 0
                    && IsZoomed(hwnd) != 0
                    && IsIconic(hwnd) == 0
                    && let Some((_, work)) = maximize_bounds(hwnd, Some(&*(lp as *const RECT)))
                {
                    *(lp as *mut RECT) = work;
                }
                return 0;
            }
            WM_NCHITTEST if IsZoomed(hwnd) != 0 => {
                let x = lp as i16 as i32;
                let y = (lp >> 16) as i16 as i32;
                let mut client = RECT::default();
                let mut origin = POINT::default();
                if GetClientRect(hwnd, &mut client) != 0
                    && ClientToScreen(hwnd, &mut origin) != 0
                    && (x < origin.x
                        || x >= origin.x + client.right
                        || y < origin.y
                        || y >= origin.y + client.bottom)
                {
                    return HTTRANSPARENT as LRESULT;
                }
                return HTCLIENT as LRESULT;
            }
            WM_NCPAINT => return 0,
            WM_NCACTIVATE => return DefSubclassProc(hwnd, msg, wp, -1),
            WM_MOVE if IsIconic(hwnd) != 0 => return 0,
            WM_STYLECHANGING if lp != 0 => {
                let style = &mut *(lp as *mut STYLESTRUCT);
                style.styleNew = borderless(wp as i32, style.styleNew);
            }
            WM_NCDESTROY => {
                RemoveWindowSubclass(hwnd, Some(frame_proc), id);
            }
            _ => {}
        }
        DefSubclassProc(hwnd, msg, wp, lp)
    }
}

fn install_frame(hwnd: HWND) {
    // SAFETY: setup runs on the thread owning this live main HWND. The subclass
    // has no borrowed data and is removed before the handle is destroyed.
    unsafe {
        SetWindowSubclass(hwnd, Some(frame_proc), 1, 0);
        SetWindowTheme(hwnd, w!(""), w!(""));
        for index in [GWL_STYLE, GWL_EXSTYLE] {
            let style = GetWindowLongW(hwnd, index) as u32;
            SetWindowLongW(hwnd, index, borderless(index, style) as i32);
        }
        let disable = 0_i32;
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_TRANSITIONS_FORCEDISABLED as u32,
            (&raw const disable).cast(),
            size_of::<i32>() as u32,
        );
        if windows_version::OsVersion::current().build >= 22000 {
            let preference = DWMWCP_DONOTROUND;
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                (&raw const preference).cast(),
                4,
            );
        }
        SetWindowPos(
            hwnd,
            null_mut(),
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

fn enable_host_brush(hwnd: HWND, build: u32) -> bool {
    #[repr(C)]
    struct Attribute {
        kind: u32,
        policy: *mut [u32; 4],
        size: usize,
    }
    type SetAttribute = unsafe extern "system" fn(HWND, *mut Attribute) -> i32;
    // SAFETY: user32 is already loaded by the window system. Both setters
    // copy the input synchronously; the BOOL and policy live through the call.
    unsafe {
        if build >= 22000 {
            let enabled = 1_i32;
            return DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_HOSTBACKDROPBRUSH as u32,
                (&raw const enabled).cast(),
                4,
            ) >= 0;
        }
        let module = GetModuleHandleW(w!("user32.dll"));
        let Some(proc) = GetProcAddress(module, s!("SetWindowCompositionAttribute")) else {
            return false;
        };
        let set: SetAttribute = std::mem::transmute(proc);
        let mut policy = [5u32, 0, 0, 0];
        set(
            hwnd,
            &mut Attribute {
                kind: 19,
                policy: &mut policy,
                size: size_of::<[u32; 4]>(),
            },
        ) != 0
    }
}

struct Backdrop {
    shape: CompositionRoundedRectangleGeometry,
    visual: SpriteVisual,
    effect: Option<CompositionEffectBrush>,
    target: DesktopWindowTarget,
    _compositor: Compositor,
    _queue: Option<DispatcherQueueController>,
}

impl Backdrop {
    fn new(hwnd: windows::Win32::Foundation::HWND) -> windows_core::Result<Self> {
        let queue = if DispatcherQueue::GetForCurrentThread().is_ok() {
            None
        } else {
            // SAFETY: Tauri owns the current STA and pumps its messages.
            Some(unsafe {
                CreateDispatcherQueueController(DispatcherQueueOptions {
                    dwSize: size_of::<DispatcherQueueOptions>() as u32,
                    threadType: DQTYPE_THREAD_CURRENT,
                    apartmentType: DQTAT_COM_STA,
                })?
            })
        };
        let compositor = Compositor::new()?;
        let interop: ICompositorDesktopInterop = compositor.cast()?;
        // SAFETY: this thread owns hwnd. A non-topmost target renders behind
        // the WebView child, leaving its controls and text unfiltered.
        let target = unsafe { interop.CreateDesktopWindowTarget(hwnd, false)? };
        let shape = compositor.CreateRoundedRectangleGeometry()?;
        let visual = compositor.CreateSpriteVisual()?;
        visual.SetIsVisible(false)?;
        visual.SetClip(&compositor.CreateGeometricClipWithGeometry(&shape)?)?;
        let effect = blur::brush(&compositor)
            .inspect_err(|_e| {
                #[cfg(test)]
                eprintln!("Gaussian blur unavailable: {_e}");
            })
            .ok();
        if let Some(brush) = &effect {
            visual.SetBrush(brush)?;
        } else {
            visual.SetBrush(&compositor.CreateHostBackdropBrush()?)?;
        }
        target.SetRoot(&visual)?;
        Ok(Self {
            shape,
            visual,
            effect,
            target,
            _compositor: compositor,
            _queue: queue,
        })
    }

    fn resize(&self, hwnd: HWND, maximized: bool, radius: f32) -> Result<(), &'static str> {
        let mut rect = RECT::default();
        // SAFETY: both callers use the live main HWND on the window thread.
        if unsafe { GetClientRect(hwnd, &mut rect) } == 0 {
            return Err(ERROR);
        }
        let size = Vector2::new(rect.right as f32, rect.bottom as f32);
        let r = if maximized { 0.0 } else { radius };
        self.shape.SetSize(size).map_err(|_| ERROR)?;
        self.shape
            .SetCornerRadius(Vector2::new(r, r))
            .map_err(|_| ERROR)?;
        self.visual.SetSize(size).map_err(|_| ERROR)
    }

    fn set_blur(&self, pixels: f32) -> Result<(), &'static str> {
        if let Some(effect) = &self.effect {
            blur::set(effect, pixels).map_err(|_| ERROR)?;
        }
        Ok(())
    }
}

pub struct Frame {
    backdrop: Option<Backdrop>,
    minimized: AtomicBool,
    maximized: AtomicBool,
    radius: AtomicU8,
    strength: AtomicU8,
}

#[cfg(test)]
impl Frame {
    pub fn check_clip(
        &self,
        size: tauri::PhysicalSize<u32>,
        expected: Option<f32>,
    ) -> Result<(), String> {
        let Some(layer) = &self.backdrop else {
            return if expected.is_some() {
                Err("Missing Windows Composition layer".into())
            } else {
                Ok(())
            };
        };
        if layer.visual.IsVisible().map_err(|e| e.to_string())? != expected.is_some() {
            return Err("Unexpected backdrop visibility".into());
        }
        if let Some(r) = expected {
            let radius = layer.shape.CornerRadius().map_err(|e| e.to_string())?;
            let bounds = layer.shape.Size().map_err(|e| e.to_string())?;
            println!("Composition clip: {bounds:?}, {radius:?}");
            if radius != Vector2::new(r, r)
                || bounds != Vector2::new(size.width as f32, size.height as f32)
            {
                return Err(format!("Expected {size:?}, radius {r}"));
            }
        }
        Ok(())
    }
}

pub fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let window = app.get_webview_window("main").ok_or(ERROR)?;
    let hwnd = window.hwnd()?;
    install_frame(hwnd.0);
    let build = windows_version::OsVersion::current().build;
    let backdrop = if build >= 18362 {
        Backdrop::new(hwnd)
            .ok()
            .filter(|_| enable_host_brush(hwnd.0, build))
    } else {
        None
    };
    app.manage(Frame {
        backdrop,
        minimized: AtomicBool::new(false),
        maximized: AtomicBool::new(window.is_maximized()?),
        radius: AtomicU8::new(0),
        strength: AtomicU8::new(0),
    });
    Ok(())
}

pub fn window_event(window: &Window, event: &WindowEvent) {
    if window.label() == "main"
        && matches!(event, WindowEvent::CloseRequested { .. })
        && let Some(popup) = window.get_webview_window(crate::notice::LABEL)
    {
        let _ = popup.destroy();
    }
    if window.label() != "main"
        || !matches!(
            event,
            WindowEvent::Resized(_)
                | WindowEvent::ScaleFactorChanged { .. }
                | WindowEvent::Destroyed
        )
    {
        return;
    }
    let Some(frame) = window.try_state::<Frame>() else {
        return;
    };
    if matches!(event, WindowEvent::Destroyed) {
        if let Some(layer) = &frame.backdrop {
            let _ = layer.target.Close();
        }
        return;
    }

    let Ok(hwnd) = window.hwnd() else {
        return;
    };
    // SAFETY: these are read-only queries on the main window during resize.
    let (minimized, maximized) = unsafe { (IsIconic(hwnd.0) != 0, IsZoomed(hwnd.0) != 0) };
    if !minimized && frame.maximized.swap(maximized, Ordering::Relaxed) != maximized {
        let _ = window.emit_to(window.label(), "frame-maximized", maximized);
    }
    let changed = frame.minimized.swap(minimized, Ordering::Relaxed) != minimized;
    if changed && let Some(view) = window.get_webview_window("main") {
        let _ = view.with_webview(move |webview| {
            // SAFETY: Tauri runs this callback on the controller's STA.
            let _ = unsafe { webview.controller().SetIsVisible(!minimized) };
        });
    }
    if let Some(layer) = &frame.backdrop {
        let blur = frame.strength.load(Ordering::Relaxed);
        if blur > 0
            && !minimized
            && let Ok(scale) = window.scale_factor()
        {
            let scale = scale as f32;
            if matches!(event, WindowEvent::ScaleFactorChanged { .. }) || changed {
                let _ = layer.set_blur(f32::from(blur) * scale);
            }
            let radius = f32::from(frame.radius.load(Ordering::Relaxed)) * scale;
            let _ = layer.resize(hwnd.0, maximized, radius);
        }
        if changed && blur > 0 {
            let _ = layer.visual.SetIsVisible(!minimized);
        }
    }
}

#[tauri::command]
pub fn window_glass(
    window: Window,
    frame: State<'_, Frame>,
    blur: u8,
    radius: u8,
) -> Result<(), &'static str> {
    if window.label() != "main" || radius > 28 || blur > 36 {
        return Err(ERROR);
    }
    if let Some(layer) = &frame.backdrop {
        frame.radius.store(radius, Ordering::Relaxed);
        frame.strength.store(blur, Ordering::Relaxed);
        if blur > 0 {
            let scale = window.scale_factor().map_err(|_| ERROR)? as f32;
            layer.set_blur(f32::from(blur) * scale)?;
            if !frame.minimized.load(Ordering::Relaxed) {
                layer.resize(
                    window.hwnd().map_err(|_| ERROR)?.0,
                    frame.maximized.load(Ordering::Relaxed),
                    f32::from(radius) * scale,
                )?;
            }
            let amount = f32::from(blur) / 36.0;
            layer
                .visual
                .SetOpacity(if layer.effect.is_some() {
                    amount * (2.0 - amount)
                } else {
                    amount
                })
                .map_err(|_| ERROR)?;
        }
        layer
            .visual
            .SetIsVisible(blur > 0 && !frame.minimized.load(Ordering::Relaxed))
            .map_err(|_| ERROR)?;
    }
    Ok(())
}
