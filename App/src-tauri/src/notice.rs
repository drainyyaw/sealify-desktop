use serde::{Deserialize, Serialize};
use tauri::{
    Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};

pub const LABEL: &str = "track-notice";
pub const DEFAULT_SCALE: i32 = 125;
pub fn valid_scale(percent: i32) -> bool {
    (100..=200).contains(&percent) && percent % 25 == 0
}

fn surface_size(width: u32, height: u32, scale: i32) -> Result<[u32; 2], &'static str> {
    if !(240..=330).contains(&width) || !(38..=64).contains(&height) || !valid_scale(scale) {
        return Err(ERROR);
    }
    Ok([width, height].map(|v| ((v + 20) * scale as u32).div_ceil(100)))
}
const ERROR: &str = "Не удалось показать уведомление на рабочем столе.";

#[derive(Debug, Deserialize, Serialize, Default, Clone, Copy, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Position {
    TopLeft,
    Top,
    Left,
    Center,
    Right,
    BottomLeft,
    Bottom,
    BottomRight,
    #[default]
    #[serde(other)]
    TopRight,
}

impl Position {
    fn origin(
        self,
        start: PhysicalPosition<i32>,
        area: PhysicalSize<u32>,
        size: PhysicalSize<u32>,
        inset: u32,
    ) -> PhysicalPosition<i32> {
        use Position::*;
        let dx = area.width.saturating_sub(size.width);
        let dy = area.height.saturating_sub(size.height);
        let x = match self {
            TopLeft | Left | BottomLeft => inset.min(dx),
            Top | Center | Bottom => dx / 2,
            TopRight | Right | BottomRight => dx.saturating_sub(inset),
        };
        let y = match self {
            TopLeft | Top | TopRight => inset.min(dy),
            Left | Center | Right => dy / 2,
            BottomLeft | Bottom | BottomRight => dy.saturating_sub(inset),
        };
        PhysicalPosition::new(start.x + x as i32, start.y + y as i32)
    }
}

#[tauri::command]
pub fn focus_notice_editor(window: WebviewWindow) -> Result<(), &'static str> {
    if window.label() != "main" {
        return Err(ERROR);
    }
    if window.is_minimized().map_err(|_| ERROR)? {
        window.unminimize().map_err(|_| ERROR)?;
    }
    window.set_focus().map_err(|_| ERROR)
}

#[tauri::command]
pub async fn track_notice(
    window: WebviewWindow,
    channel: String,
    size: Option<[u32; 2]>,
    scale: Option<i32>,
    position: Option<Position>,
) -> Result<(), &'static str> {
    if window.label() != "main"
        || channel.len() != 36
        || !channel.bytes().all(|c| c.is_ascii_hexdigit())
    {
        return Err(ERROR);
    }
    let existing = window.get_webview_window(LABEL);
    let Some([width, height]) = size else {
        if let Some(popup) = existing {
            popup.hide().map_err(|_| ERROR)?;
        }
        return Ok(());
    };
    let [width, height] = surface_size(width, height, scale.unwrap_or(DEFAULT_SCALE))?;
    let monitor = window
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| window.primary_monitor().ok().flatten())
        .ok_or(ERROR)?;
    let work = monitor.work_area();
    let px = |value: u32| (f64::from(value) * monitor.scale_factor()).round() as u32;
    let size = PhysicalSize::new(
        px(width).min(work.size.width),
        px(height).min(work.size.height),
    );
    let origin = position
        .unwrap_or_default()
        .origin(work.position, work.size, size, px(8));
    let popup = if let Some(popup) = existing {
        popup
    } else {
        let url = WebviewUrl::App(format!("index.html#{channel}").into());
        let mut builder = WebviewWindowBuilder::new(&window, LABEL, url);
        if let Some(args) = &window.config().app.windows[0].additional_browser_args {
            builder = builder.additional_browser_args(args);
        }
        let popup = builder
            .title("Sealify · Сейчас играет")
            .visible(false)
            .focused(false)
            .focusable(false)
            .always_on_top(true)
            .minimizable(false)
            .maximizable(false)
            .skip_taskbar(true)
            .decorations(false)
            .shadow(false)
            .transparent(true)
            .no_redirection_bitmap(true)
            .resizable(false)
            .inner_size(f64::from(width), f64::from(height))
            .build()
            .map_err(|error| {
                eprintln!("Cannot create track notice: {error}");
                ERROR
            })?;
        if cfg!(test) {
            popup.set_ignore_cursor_events(true).map_err(|_| ERROR)?;
        }
        popup
    };
    if window.get_webview_window("main").is_none() {
        let _ = popup.destroy();
        return Err(ERROR);
    }
    popup.set_position(origin).map_err(|_| ERROR)?;
    popup.set_size(size).map_err(|_| ERROR)?;
    if popup.is_minimized().map_err(|_| ERROR)? {
        popup.unminimize().map_err(|_| ERROR)?;
    }
    popup.show().map_err(|_| ERROR)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn surface_includes_scaled_shadow_and_close_button() {
        assert_eq!(surface_size(286, 58, 100), Ok([306, 78]));
        assert_eq!(surface_size(286, 58, DEFAULT_SCALE), Ok([383, 98]));
        assert_eq!(surface_size(286, 58, 200), Ok([612, 156]));
        assert!(surface_size(286, 58, 110).is_err());
        assert!(surface_size(286, 58, 225).is_err());
        assert!(surface_size(u32::MAX, 58, 125).is_err());
    }

    #[test]
    fn all_anchors_follow_work_area_on_a_scaled_secondary_display() {
        let start = PhysicalPosition::new(-1920, -360);
        let area = PhysicalSize::new(1920, 1020);
        let size = PhysicalSize::new(459, 117);
        for (i, name) in [
            "topLeft",
            "top",
            "topRight",
            "left",
            "center",
            "right",
            "bottomLeft",
            "bottom",
            "bottomRight",
        ]
        .iter()
        .enumerate()
        {
            let anchor: Position = serde_json::from_value(serde_json::json!(name)).unwrap();
            assert_eq!(serde_json::to_value(anchor).unwrap(), *name);
            assert_eq!(
                anchor.origin(start, area, size, 12),
                PhysicalPosition::new([-1908, -1190, -471][i % 3], [-348, 91, 531][i / 3])
            );
        }
    }
}
