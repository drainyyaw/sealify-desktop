use std::sync::atomic::{AtomicU8, Ordering};
use tauri::{Emitter, Manager, PhysicalSize, WebviewWindow, Window, WindowEvent};

const ERROR: &str = "Не удалось изменить масштаб интерфейса.";

pub fn valid(percent: i32) -> bool {
    (75..=150).contains(&percent) && percent % 5 == 0
}

pub struct Scale {
    requested: AtomicU8,
    applied: AtomicU8,
}

impl Default for Scale {
    fn default() -> Self {
        Self {
            requested: AtomicU8::new(100),
            applied: AtomicU8::new(100),
        }
    }
}

fn fit(percent: u8, size: PhysicalSize<u32>, dpi: f64) -> u8 {
    let available = (f64::from(size.width) / 700.0).min(f64::from(size.height) / 540.0);
    let limit = ((available / dpi * 20.0).floor() as u8).saturating_mul(5);
    percent.min(limit.max(100))
}

fn apply(view: &WebviewWindow, percent: u8) -> Result<(), &'static str> {
    view.set_zoom(f64::from(percent) / 100.0).map_err(|_| ERROR)
}

#[tauri::command]
pub fn window_scale(window: WebviewWindow, percent: u8) -> Result<u8, &'static str> {
    if window.label() != "main" || !valid(percent.into()) {
        return Err(ERROR);
    }
    let state = window.state::<Scale>();
    let value = fit(
        percent,
        window.inner_size().map_err(|_| ERROR)?,
        window.scale_factor().map_err(|_| ERROR)?,
    );
    apply(&window, value)?;
    state.requested.store(percent, Ordering::Relaxed);
    state.applied.store(value, Ordering::Relaxed);
    Ok(value)
}

pub fn window_event(window: &Window, event: &WindowEvent) {
    if window.label() != "main" {
        return;
    }
    let state = window.state::<Scale>();
    let requested = state.requested.load(Ordering::Relaxed);
    if requested <= 100 {
        return;
    }
    let (size, dpi) = match event {
        WindowEvent::Resized(size) if size.width > 0 && size.height > 0 => {
            let Ok(dpi) = window.scale_factor() else {
                return;
            };
            (*size, dpi)
        }
        WindowEvent::ScaleFactorChanged {
            scale_factor,
            new_inner_size,
            ..
        } => (*new_inner_size, *scale_factor),
        _ => return,
    };
    let value = fit(requested, size, dpi);
    if value != state.applied.load(Ordering::Relaxed)
        && let Some(view) = window.get_webview_window("main")
        && apply(&view, value).is_ok()
    {
        state.applied.store(value, Ordering::Relaxed);
        let _ = window.emit_to("main", "ui-scale", value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_follows_window_and_monitor_without_double_scaling() {
        let normal = PhysicalSize::new(1160, 780);
        assert_eq!(fit(125, normal, 1.0), 125);
        assert_eq!(fit(125, PhysicalSize::new(1740, 1170), 1.5), 125);
        assert_eq!(fit(150, normal, 1.0), 140);
        assert_eq!(fit(150, PhysicalSize::new(1400, 1080), 2.0), 100);
        assert_eq!(fit(150, PhysicalSize::new(1050, 810), 1.0), 150);
        assert_eq!(fit(75, PhysicalSize::new(700, 540), 1.0), 75);
    }
}
