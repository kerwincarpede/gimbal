//! The Workspace bar and its desktop integration.

#[cfg(target_os = "macos")]
mod macos;
pub(crate) mod settings;
#[cfg(target_os = "macos")]
mod spaces;

use serde::Serialize;
#[cfg(target_os = "macos")]
use tauri::Manager;
use tauri::{AppHandle, WebviewWindow, Window, WindowEvent};

/// Mirrors `BarDisplay` in `src/bar/api.ts`.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Display {
    id: String,
    notch_width: f64,
    notch_height: f64,
    notch_offset: f64,
}

/// Mirrors `BarWorkspace` in `src/bar/api.ts`.
#[cfg(any(target_os = "macos", all(unix, test)))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Workspace {
    pub name: String,
    pub display_id: Option<String>,
    pub focused: bool,
    pub showing: bool,
    pub windows: usize,
}

/// Mirrors `BarWorkspaces` in `src/bar/api.ts`.
#[cfg(target_os = "macos")]
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Workspaces {
    pub managing: bool,
    pub rows: Vec<Workspace>,
}

/// Mirrors `BarState` in `src/bar/api.ts`.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Snapshot {
    revision: u64,
    display: Display,
    #[cfg(target_os = "macos")]
    workspaces: Workspaces,
}

#[cfg(target_os = "macos")]
pub(crate) use macos::{has_visible_panels, publish};

/// Starts the bar lifecycle on platforms that provide a native panel.
pub(crate) fn start(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    macos::start(app);
    #[cfg(not(target_os = "macos"))]
    let _ = app;
}

/// Releases the display's bar when its window closes.
pub(crate) fn on_window_event(window: &Window, event: &WindowEvent) {
    #[cfg(target_os = "macos")]
    if matches!(event, WindowEvent::Destroyed) {
        macos::on_close(window.app_handle(), window.label());
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (window, event);
}

/// Clips the visible tiling area to the bar's edge on this display.
pub(crate) fn available_area(id: &str, visible: crate::tiling::Rect) -> crate::tiling::Rect {
    #[cfg(target_os = "macos")]
    if let Some(bottom) = macos::reserved_top(id) {
        return reserve_top(visible, bottom);
    }
    #[cfg(not(target_os = "macos"))]
    let _ = id;
    visible
}

#[cfg(any(target_os = "macos", test))]
fn reserve_top(mut visible: crate::tiling::Rect, bottom: i32) -> crate::tiling::Rect {
    // AppKit may already exclude part or all of the row, including the
    // camera's cutout. Reserve only the portion inside its visible frame.
    let inset = bottom
        .saturating_sub(visible.y)
        .clamp(0, visible.height.max(0));
    visible.y += inset;
    visible.height -= inset;
    visible
}

/// Gives a bar its own display when the page first mounts.
#[tauri::command]
pub(crate) fn bar_state(window: WebviewWindow) -> Result<Snapshot, String> {
    #[cfg(target_os = "macos")]
    if let Some(snapshot) = macos::snapshot(window.app_handle(), window.label()) {
        return Ok(snapshot);
    }
    #[cfg(not(target_os = "macos"))]
    let _ = window;
    Err("This window has no Workspace bar.".into())
}

/// Closes this display's bar and releases the space it uses.
#[tauri::command]
pub(crate) async fn bar_close(window: WebviewWindow) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    if macos::snapshot(window.app_handle(), window.label()).is_some() {
        let app = window.app_handle().clone();
        let label = window.label().to_owned();
        // Hide rather than destroy: see `Desktop::parked`.
        return window
            .app_handle()
            .run_on_main_thread(move || macos::close(&app, &label))
            .map_err(|error| error.to_string());
    }
    #[cfg(not(target_os = "macos"))]
    let _ = window;
    Err("This window has no Workspace bar.".into())
}

/// Opens Nimble on the Workspaces page from a bar.
#[tauri::command]
pub(crate) fn bar_open_workspaces(window: WebviewWindow) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    if macos::snapshot(window.app_handle(), window.label()).is_some() {
        use tauri::Emitter;
        let app = window.app_handle();
        crate::background::reopen(app);
        return app
            .emit_to(crate::background::MAIN, "bar://open-workspaces", ())
            .map_err(|error| error.to_string());
    }
    #[cfg(not(target_os = "macos"))]
    let _ = window;
    Err("This window has no Workspace bar.".into())
}

#[cfg(test)]
mod tests {
    use super::reserve_top;
    use crate::tiling::Rect;

    #[test]
    fn reserve_only_the_part_of_the_bar_inside_the_work_area() {
        let work_area = Rect {
            x: -1440,
            y: 50,
            width: 1440,
            height: 850,
        };
        assert_eq!(reserve_top(work_area, 44), work_area);
        assert_eq!(
            reserve_top(work_area, 60),
            Rect {
                y: 60,
                height: 840,
                ..work_area
            },
        );
        assert_eq!(
            reserve_top(work_area, 1000),
            Rect {
                y: 900,
                height: 0,
                ..work_area
            },
        );
    }
}
