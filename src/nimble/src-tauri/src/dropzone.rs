use serde::Serialize;

use crate::tiling::Rect;
use crate::tiling::dropzone::Zone;

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub const LABEL_PREFIX: &str = "dropzone-";

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub const STATE_EVENT: &str = "dropzone://state";

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ZoneState {
    pub label: String,
    pub rect: Option<Rect>,
    pub swap: bool,
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn states_for(displays: &[(String, Rect)], zone: Option<(Rect, Zone)>) -> Vec<ZoneState> {
    let home = zone.and_then(|(rect, _)| {
        let (x, y) = rect.centre();
        displays.iter().position(|(_, area)| area.contains(x, y))
    });
    displays
        .iter()
        .enumerate()
        .map(|(index, (label, area))| {
            let shown = zone.filter(|_| home == Some(index));
            ZoneState {
                label: label.clone(),
                rect: shown.map(|(rect, _)| Rect {
                    x: rect.x - area.x,
                    y: rect.y - area.y,
                    ..rect
                }),
                swap: shown.is_some_and(|(_, zone)| zone == Zone::Swap),
            }
        })
        .collect()
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
static CURRENT: std::sync::Mutex<Vec<ZoneState>> = std::sync::Mutex::new(Vec::new());

#[tauri::command]
pub fn dropzone_state(label: String) -> ZoneState {
    CURRENT
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .find(|state| state.label == label)
        .cloned()
        .unwrap_or(ZoneState {
            label,
            rect: None,
            swap: false,
        })
}

#[cfg(target_os = "macos")]
mod macos {
    use std::sync::{Mutex, OnceLock};

    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSWindow, NSWindowOrderingMode};
    use tauri::{AppHandle, Emitter, Manager, Runtime, WebviewWindow};

    use super::{LABEL_PREFIX, STATE_EVENT, states_for};
    use crate::tiling::Rect;
    use crate::tiling::dropzone::Zone;

    static SHOWN: Mutex<Option<(Rect, Zone, Option<u64>)>> = Mutex::new(None);

    static APP: OnceLock<AppHandle<tauri::Wry>> = OnceLock::new();

    pub fn install(app: AppHandle<tauri::Wry>) {
        let _ = APP.set(app);
    }

    pub fn follow(dragging: bool) {
        let Some(app) = APP.get() else {
            return;
        };
        let zone = if dragging {
            match crate::manager::drop_zone_now() {
                Ok(zone) => zone,
                Err(crate::manager::Busy) => return,
            }
        } else {
            None
        };
        let next = zone.map(|(rect, zone, below)| (rect, zone, below.map(u64::from)));
        {
            let mut shown = SHOWN.lock().unwrap_or_else(|e| e.into_inner());
            if *shown == next {
                return;
            }
            *shown = next;
        }
        let handle = app.clone();
        let zone = zone.map(|(rect, zone, _)| (rect, zone));
        let below = next.and_then(|(_, _, below)| below);
        let _ = app.run_on_main_thread(move || show(&handle, zone, below));
    }

    fn show<R: Runtime>(app: &AppHandle<R>, zone: Option<(Rect, Zone)>, below: Option<u64>) {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let monitors = if zone.is_some() {
            app.available_monitors().unwrap_or_default()
        } else {
            Vec::new()
        };
        let mut displays = Vec::new();
        for (index, monitor) in monitors.iter().enumerate() {
            let scale = monitor.scale_factor().max(f64::MIN_POSITIVE);
            let (position, size) = (monitor.position(), monitor.size());
            let area = Rect {
                x: (f64::from(position.x) / scale).round() as i32,
                y: (f64::from(position.y) / scale).round() as i32,
                width: (f64::from(size.width) / scale).round() as i32,
                height: (f64::from(size.height) / scale).round() as i32,
            };
            let label = format!("{LABEL_PREFIX}{index}");
            let window = app
                .get_webview_window(&label)
                .or_else(|| crate::highlight::create_panel(app, &label, "dropzone"));
            if let Some(window) = window {
                let _ = window.set_position(tauri::LogicalPosition::new(area.x, area.y));
                let _ = window.set_size(tauri::LogicalSize::new(area.width, area.height));
                displays.push((label, area));
            }
        }
        let states = if zone.is_some() {
            states_for(&displays, zone)
        } else {
            Vec::new()
        };
        *super::CURRENT.lock().unwrap_or_else(|e| e.into_inner()) = states.clone();
        for (label, window) in app.webview_windows() {
            if !label.starts_with(LABEL_PREFIX) {
                continue;
            }
            let state = states.iter().find(|s| s.label == label).cloned();
            let visible = state.as_ref().is_some_and(|s| s.rect.is_some());
            let payload = state.unwrap_or(super::ZoneState {
                label: label.clone(),
                rect: None,
                swap: false,
            });
            let _ = window.emit_to(label.as_str(), STATE_EVENT, &payload);
            order(mtm, &window, visible, below);
        }
    }

    fn order<R: Runtime>(
        _: MainThreadMarker,
        window: &WebviewWindow<R>,
        visible: bool,
        below: Option<u64>,
    ) {
        let Ok(pointer) = window.ns_window() else {
            return;
        };
        if pointer.is_null() {
            return;
        }
        let ns: &NSWindow = unsafe { &*pointer.cast::<NSWindow>() };
        if !visible {
            ns.orderOut(None);
            return;
        }
        ns.setLevel(0);
        match below.and_then(|n| isize::try_from(n).ok()) {
            Some(number) => ns.orderWindow_relativeTo(NSWindowOrderingMode::Below, number),
            None => ns.orderFrontRegardless(),
        }
    }
}

#[cfg(target_os = "macos")]
pub fn install(app: tauri::AppHandle<tauri::Wry>) {
    macos::install(app);
}

#[cfg(target_os = "macos")]
pub fn follow(dragging: bool) {
    macos::follow(dragging);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tiling::dropzone::Edge;

    fn area(x: i32) -> Rect {
        Rect {
            x,
            y: 0,
            width: 1000,
            height: 800,
        }
    }

    fn displays() -> Vec<(String, Rect)> {
        vec![("a".into(), area(0)), ("b".into(), area(1000))]
    }

    #[test]
    fn the_zone_shows_only_on_its_display_and_relative_to_it() {
        let tile = Rect {
            x: 1100,
            y: 50,
            width: 400,
            height: 300,
        };
        let states = states_for(&displays(), Some((tile, Zone::Insert(Edge::Left))));
        assert_eq!(states[0].rect, None);
        assert_eq!(
            states[1].rect,
            Some(Rect {
                x: 100,
                y: 50,
                width: 400,
                height: 300
            })
        );
        assert!(!states[1].swap);
    }

    #[test]
    fn a_swap_is_marked_and_no_zone_clears_every_display() {
        let tile = area(0);
        let states = states_for(&displays(), Some((tile, Zone::Swap)));
        assert!(states[0].swap && states[0].rect.is_some());
        let none = states_for(&displays(), None);
        assert!(none.iter().all(|s| s.rect.is_none() && !s.swap));
    }
}
