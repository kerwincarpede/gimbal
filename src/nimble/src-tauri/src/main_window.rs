//! Nimble's main window: showing and hiding it from a key, and keeping it
//! inside the tiling area of its display. The tiler never lays it out, as it
//! skips Nimble's own process, so the window floats above every Workspace.

use crate::tiling::Rect;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, LogicalPosition, LogicalSize, Manager as _, Runtime, WebviewWindow};

/// A display's visible frame and the part of it windows are tiled in, after
/// the Workspace bar's reservation and the outer gaps, in global points with
/// the origin at the top left of the main display.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Area {
    /// The display's id, the same one the Workspace bar uses.
    pub id: String,
    pub work_area: Rect,
    pub tiling: Rect,
    pub primary: bool,
}

/// The tiling areas the window manager last worked out, for showing the
/// main window before the manager's thread hears about it.
static AREAS: Mutex<Vec<Area>> = Mutex::new(Vec::new());

/// Records each display's tiling area and says whether any changed.
pub fn publish(areas: Vec<Area>) -> bool {
    let mut current = AREAS.lock().unwrap_or_else(|poison| poison.into_inner());
    if *current == areas {
        return false;
    }
    *current = areas;
    true
}

/// Whether the window has had its first placement this session.
static PLACED: AtomicBool = AtomicBool::new(false);

/// The share of the tiling area a newly opened window takes, and the size it
/// never goes below while the area has room.
const OPEN_SHARE: (f64, f64) = (0.8, 0.85);
const OPEN_MIN: (i32, i32) = (960, 640);

/// Whether the window still waits for its first placement, which happens once
/// it is visible and the tiling areas are known.
pub fn awaits_placement() -> bool {
    !PLACED.load(Ordering::Relaxed)
}

fn areas() -> Vec<Area> {
    AREAS
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .clone()
}

/// Where a window with `frame` belongs: inside the tiling area of the display
/// holding its centre, else of the main display. On its first placement it
/// floats in the middle of that area at a comfortable size; after that it
/// keeps its size where it fits and moves only as far as it must. `None`
/// means the frame is fine as it is.
pub fn fit(frame: Rect, first: bool, areas: &[Area]) -> Option<Rect> {
    let (cx, cy) = (frame.x + frame.width / 2, frame.y + frame.height / 2);
    let area = areas
        .iter()
        .find(|area| area.work_area.contains(cx, cy))
        .or_else(|| areas.iter().find(|area| area.primary))
        .or_else(|| areas.first())?
        .tiling;
    if area.width <= 0 || area.height <= 0 {
        return None;
    }
    let target = if first {
        let size = |length: i32, share: f64, least: i32| {
            ((f64::from(length) * share).round() as i32).clamp(least.min(length), length)
        };
        let width = size(area.width, OPEN_SHARE.0, OPEN_MIN.0);
        let height = size(area.height, OPEN_SHARE.1, OPEN_MIN.1);
        Rect {
            x: area.x + (area.width - width) / 2,
            y: area.y + (area.height - height) / 2,
            width,
            height,
        }
    } else {
        let width = frame.width.min(area.width);
        let height = frame.height.min(area.height);
        Rect {
            x: frame.x.clamp(area.x, area.x + area.width - width),
            y: frame.y.clamp(area.y, area.y + area.height - height),
            width,
            height,
        }
    };
    (target != frame).then_some(target)
}

/// The window's outer frame in global points, and the size its title bar and
/// borders add to the content.
fn frame<R: Runtime>(window: &WebviewWindow<R>) -> tauri::Result<(Rect, (f64, f64))> {
    let scale = window.scale_factor()?;
    let position = window.outer_position()?.to_logical::<f64>(scale);
    let outer = window.outer_size()?.to_logical::<f64>(scale);
    let inner = window.inner_size()?.to_logical::<f64>(scale);
    let frame = Rect {
        x: position.x.round() as i32,
        y: position.y.round() as i32,
        width: outer.width.round() as i32,
        height: outer.height.round() as i32,
    };
    let chrome = (
        (outer.width - inner.width).max(0.0),
        (outer.height - inner.height).max(0.0),
    );
    Ok((frame, chrome))
}

/// Moves the main window inside its display's tiling area, if it is visible
/// and not already there. Does nothing until the manager has published areas.
pub fn place<R: Runtime>(app: &AppHandle<R>) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || place_now(&handle));
}

fn place_now<R: Runtime>(app: &AppHandle<R>) {
    let Some(window) = app.get_webview_window(crate::background::MAIN) else {
        return;
    };
    let areas = areas();
    if areas.is_empty() || !window.is_visible().unwrap_or(false) {
        return;
    }
    if window.is_minimized().unwrap_or(false) || full_screen(&window) {
        return;
    }
    let Ok((current, (chrome_w, chrome_h))) = frame(&window) else {
        return;
    };
    let first = !PLACED.swap(true, Ordering::Relaxed);
    // A zoomed window is clamped like any other. Un-zooming first would
    // animate back to an older frame after this one is set.
    let Some(target) = fit(current, first, &areas) else {
        return;
    };
    let _ = window.set_position(LogicalPosition::new(
        f64::from(target.x),
        f64::from(target.y),
    ));
    let _ = window.set_size(LogicalSize::new(
        (f64::from(target.width) - chrome_w).max(1.0),
        (f64::from(target.height) - chrome_h).max(1.0),
    ));
}

/// Whether the window is in its own full-screen space. Tauri also reports a
/// zoomed window as full screen on macOS, so AppKit is asked directly.
#[cfg(target_os = "macos")]
fn full_screen<R: Runtime>(window: &WebviewWindow<R>) -> bool {
    use objc2_app_kit::{NSWindow, NSWindowStyleMask};
    let Ok(pointer) = window.ns_window() else {
        return false;
    };
    // SAFETY: Tauri returns this window's live NSWindow, and `place` reads it
    // on the main thread.
    unsafe { pointer.cast::<NSWindow>().as_ref() }
        .is_some_and(|window| window.styleMask().contains(NSWindowStyleMask::FullScreen))
}

#[cfg(not(target_os = "macos"))]
fn full_screen<R: Runtime>(window: &WebviewWindow<R>) -> bool {
    window.is_fullscreen().unwrap_or(false)
}

/// How long the window must rest after a move or resize before it is fitted.
const SETTLE: std::time::Duration = std::time::Duration::from_millis(350);

/// Counts moves and resizes, so only the last one in a burst fits the window.
static MOVES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Fits the window into the tiling area once it has stopped moving and the
/// mouse is up, so a zoom, a drag under the bar or a resize past the outer
/// gaps ends inside them. Nimble's own fitting settles at once, as the frame
/// it sets already fits.
pub fn settle<R: Runtime>(app: &AppHandle<R>) {
    let generation = MOVES.fetch_add(1, Ordering::Relaxed) + 1;
    let app = app.clone();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(SETTLE);
            if MOVES.load(Ordering::Relaxed) != generation {
                return;
            }
            if !mouse_down() {
                break;
            }
        }
        place(&app);
    });
}

/// Whether a mouse button is held, as while dragging the window's edge.
#[cfg(target_os = "macos")]
fn mouse_down() -> bool {
    objc2_app_kit::NSEvent::pressedMouseButtons() != 0
}

#[cfg(not(target_os = "macos"))]
fn mouse_down() -> bool {
    false
}

/// Shows, unminimises and focuses the main window inside the tiling area.
pub fn show<R: Runtime>(app: &AppHandle<R>) {
    if let Some(window) = app.get_webview_window(crate::background::MAIN) {
        let _ = window.unminimize();
        let _ = window.show();
        place(app);
        let _ = window.set_focus();
    }
}

/// Hides the main window when it is in front with focus, handing focus to
/// the app used before it; otherwise shows it.
pub fn toggle<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    let window = app
        .get_webview_window(crate::background::MAIN)
        .ok_or("Nimble's window is not available.")?;
    let shown = window.is_visible().unwrap_or(false)
        && !window.is_minimized().unwrap_or(false)
        && window.is_focused().unwrap_or(false);
    if shown {
        window.hide().map_err(|error| error.to_string())?;
        activate_previous_app();
    } else {
        show(app);
    }
    Ok(())
}

/// Gives focus to the app with the frontmost ordinary window on screen other
/// than Nimble, so hiding Nimble's window does not leave Nimble active with
/// no window. Hiding the whole app would also hide the Workspace bar.
#[cfg(target_os = "macos")]
fn activate_previous_app() {
    use core_foundation::{
        base::{CFType, TCFType},
        dictionary::CFDictionary,
        number::CFNumber,
        string::CFString,
    };
    use core_graphics::window::{
        copy_window_info, kCGNullWindowID, kCGWindowLayer, kCGWindowListExcludeDesktopElements,
        kCGWindowListOptionOnScreenOnly, kCGWindowOwnerPID,
    };
    use objc2::rc::autoreleasepool;
    use objc2_app_kit::{NSApplicationActivationOptions, NSRunningApplication};

    let own = i64::from(std::process::id());
    let Some(list) = copy_window_info(
        kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements,
        kCGNullWindowID,
    ) else {
        return;
    };
    // SAFETY: The window-list keys are constant CF strings.
    let (owner, layer) = unsafe {
        (
            CFString::wrap_under_get_rule(kCGWindowOwnerPID),
            CFString::wrap_under_get_rule(kCGWindowLayer),
        )
    };
    for item in list.get_all_values() {
        if item.is_null() {
            continue;
        }
        // SAFETY: Each item of the window list is a live CFDictionary.
        let info: CFDictionary<CFString, CFType> =
            unsafe { CFDictionary::wrap_under_get_rule(item.cast()) };
        let int = |key: &CFString| {
            info.find(key)
                .and_then(|value| value.downcast::<CFNumber>())
                .and_then(|value| value.to_i64())
        };
        let Some(pid) = int(&owner) else { continue };
        if int(&layer) != Some(0) || pid == own {
            continue;
        }
        let Ok(pid) = i32::try_from(pid) else {
            continue;
        };
        let activated = autoreleasepool(|_| {
            NSRunningApplication::runningApplicationWithProcessIdentifier(pid)
                .is_some_and(|app| app.activateWithOptions(NSApplicationActivationOptions::empty()))
        });
        if activated {
            return;
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn activate_previous_app() {}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: i32, y: i32, width: i32, height: i32) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    /// A 1440 by 900 display under a 25-point menu bar, with a 40-point
    /// Workspace bar and 10-point outer gaps.
    fn laptop() -> Area {
        Area {
            id: "laptop".into(),
            work_area: rect(0, 25, 1440, 875),
            tiling: rect(10, 75, 1420, 815),
            primary: true,
        }
    }

    fn external() -> Area {
        Area {
            id: "external".into(),
            work_area: rect(1440, 0, 2560, 1440),
            tiling: rect(1450, 10, 2540, 1420),
            primary: false,
        }
    }

    #[test]
    fn a_window_inside_the_tiling_area_stays_put() {
        assert_eq!(fit(rect(100, 100, 960, 640), false, &[laptop()]), None);
    }

    #[test]
    fn a_window_under_the_bar_moves_down_without_resizing() {
        assert_eq!(
            fit(rect(240, 25, 960, 640), false, &[laptop()]),
            Some(rect(240, 75, 960, 640))
        );
        assert_eq!(
            fit(rect(1000, 500, 960, 640), false, &[laptop()]),
            Some(rect(470, 250, 960, 640))
        );
    }

    #[test]
    fn a_zoomed_or_oversized_window_fills_the_tiling_area() {
        assert_eq!(
            fit(rect(0, 25, 1440, 875), false, &[laptop()]),
            Some(laptop().tiling)
        );
        assert_eq!(
            fit(rect(0, 0, 2000, 1200), false, &[laptop(), external()]),
            Some(laptop().tiling)
        );
        assert_eq!(fit(laptop().tiling, false, &[laptop()]), None);
    }

    #[test]
    fn a_window_opens_floating_in_the_middle_of_the_tiling_area() {
        // 80% of 2540 by 85% of 1420, centred.
        assert_eq!(
            fit(rect(2000, 300, 960, 640), true, &[laptop(), external()]),
            Some(rect(1704, 116, 2032, 1207))
        );
        // A small area keeps the minimum size where it fits.
        assert_eq!(
            fit(rect(100, 100, 960, 640), true, &[laptop()]),
            Some(rect(152, 136, 1136, 693))
        );
    }

    #[test]
    fn the_window_keeps_to_the_display_holding_its_centre() {
        assert_eq!(
            fit(rect(1400, 0, 800, 600), false, &[laptop(), external()]),
            Some(rect(1450, 10, 800, 600))
        );
    }

    #[test]
    fn an_offscreen_window_comes_back_to_the_main_display() {
        assert_eq!(
            fit(rect(-3000, 40, 960, 640), false, &[external(), laptop()]),
            Some(rect(10, 75, 960, 640))
        );
    }

    #[test]
    fn nothing_moves_without_a_usable_area() {
        assert_eq!(fit(rect(0, 0, 960, 640), false, &[]), None);
        let empty = Area {
            tiling: rect(0, 0, 0, 0),
            ..laptop()
        };
        assert_eq!(fit(rect(0, 0, 960, 640), false, &[empty]), None);
    }

    #[test]
    fn publishing_reports_only_changes() {
        // One test owns the shared areas, so parallel tests cannot race it.
        publish(Vec::new());
        assert!(publish(vec![laptop()]));
        assert!(!publish(vec![laptop()]));
        assert_eq!(areas(), vec![laptop()]);
        assert!(publish(Vec::new()));
    }
}
