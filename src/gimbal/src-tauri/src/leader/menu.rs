//! How the leader menu looks and where it opens, chosen on each computer.
//!
//! Like Caps Lock as Hyper, these live in the app data folder rather than
//! the configuration: screens and taste differ between computers, so an
//! imported or synced configuration never moves the menu.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, Runtime, WebviewWindow};

use super::{LeaderState, lock};
use crate::runtime::config::write_atomic;

/// The settings' file in the app data folder.
pub const SETTINGS_FILE: &str = "leader-menu.json";
/// Tells the overlay the settings changed, with the new settings.
pub const SETTINGS_EVENT: &str = "leader://menu-settings";

/// The most see-through and the roundest the menu can be.
pub const MAX_SEE_THROUGH: u8 = 80;
pub const MAX_ROUNDNESS: u8 = 28;
/// The gap between the menu and the screen edge at the outer spots, in
/// logical pixels.
const MARGIN: f64 = 24.0;

/// Where on the screen the menu opens. Mirrored by `MenuPlace` in
/// `src/leader/menuSettings.ts`.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Place {
    TopLeft,
    Top,
    TopRight,
    Left,
    #[default]
    Center,
    Right,
    BottomLeft,
    Bottom,
    BottomRight,
    /// Centred on the pointer, kept inside its screen.
    Pointer,
}

/// Which screen the menu opens on. Mirrored by `MenuScreen` in
/// `src/leader/menuSettings.ts`.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Screen {
    /// The screen the pointer is on.
    #[default]
    Pointer,
    /// The main screen.
    Main,
}

/// How much the menu moves. Mirrored by `MenuMotion` in
/// `src/leader/menuSettings.ts`; the page uses Calm when the system asks
/// for less motion.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Motion {
    #[default]
    Lively,
    Calm,
    Off,
}

/// The leader menu's settings on this computer. Mirrored by `MenuSettings`
/// in `src/leader/menuSettings.ts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MenuSettings {
    pub place: Place,
    pub screen: Screen,
    /// How much shows through the glass, as a percentage.
    pub see_through: u8,
    /// The corner radius, in logical pixels.
    pub roundness: u8,
    pub motion: Motion,
}

impl Default for MenuSettings {
    fn default() -> Self {
        Self {
            place: Place::Center,
            screen: Screen::Pointer,
            see_through: 30,
            roundness: 16,
            motion: Motion::Lively,
        }
    }
}

impl MenuSettings {
    /// Brings values from the page or an edited file into range.
    pub fn clamped(self) -> Self {
        Self {
            see_through: self.see_through.min(MAX_SEE_THROUGH),
            roundness: self.roundness.min(MAX_ROUNDNESS),
            ..self
        }
    }

    pub fn load(folder: &Path) -> Self {
        fs::read(folder.join(SETTINGS_FILE))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Self>(&bytes).ok())
            .unwrap_or_default()
            .clamped()
    }

    pub fn save(&self, folder: &Path) -> Result<(), String> {
        let bytes = serde_json::to_vec(self).map_err(|e| e.to_string())?;
        fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        write_atomic(&folder.join(SETTINGS_FILE), &bytes).map_err(|e| e.to_string())
    }
}

/// The settings Gimbal keeps between requests.
#[derive(Default)]
pub struct MenuState {
    settings: MenuSettings,
    folder: Option<PathBuf>,
}

/// A screen's usable area, or a window, in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Area {
    fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && x < self.x + self.width && y >= self.y && y < self.y + self.height
    }
}

/// The screen the menu opens on: the pointer's or the main one, falling
/// back to whichever is known.
pub fn pick_screen<T>(choice: Screen, pointer: Option<T>, main: Option<T>) -> Option<T> {
    match choice {
        Screen::Pointer => pointer.or(main),
        Screen::Main => main.or(pointer),
    }
}

/// The window's top-left corner for `place` on `screen`, kept inside it.
/// `scale` turns the logical margin into physical pixels.
pub fn position(
    place: Place,
    screen: Area,
    size: (f64, f64),
    pointer: Option<(f64, f64)>,
    scale: f64,
) -> (f64, f64) {
    let (width, height) = size;
    let margin = MARGIN * scale;
    let left = screen.x + margin;
    let centre_x = screen.x + (screen.width - width) / 2.0;
    let right = screen.x + screen.width - width - margin;
    let top = screen.y + margin;
    let centre_y = screen.y + (screen.height - height) / 2.0;
    let bottom = screen.y + screen.height - height - margin;
    let (x, y) = match place {
        Place::TopLeft => (left, top),
        Place::Top => (centre_x, top),
        Place::TopRight => (right, top),
        Place::Left => (left, centre_y),
        Place::Center => (centre_x, centre_y),
        Place::Right => (right, centre_y),
        Place::BottomLeft => (left, bottom),
        Place::Bottom => (centre_x, bottom),
        Place::BottomRight => (right, bottom),
        Place::Pointer => match pointer.filter(|&(px, py)| screen.contains(px, py)) {
            Some((px, py)) => (px - width / 2.0, py - height / 2.0),
            // The pointer is on another screen: its centre is the nearest
            // honest place.
            None => (centre_x, centre_y),
        },
    };
    (
        clamp(x, screen.x, screen.x + screen.width - width),
        clamp(y, screen.y, screen.y + screen.height - height),
    )
}

/// Like `f64::clamp`, but a window larger than the screen keeps its top-left
/// corner on the screen instead of panicking.
fn clamp(value: f64, low: f64, high: f64) -> f64 {
    value.min(high).max(low).round()
}

/// Whether this is a Wayland session, where an app cannot place its windows.
#[cfg_attr(not(target_os = "linux"), allow(clippy::missing_const_for_fn))]
pub fn wayland() -> bool {
    #[cfg(target_os = "linux")]
    {
        std::env::var("XDG_SESSION_TYPE").is_ok_and(|kind| kind == "wayland")
            || std::env::var_os("WAYLAND_DISPLAY").is_some_and(|value| !value.is_empty())
            || std::env::var_os("WAYLAND_SOCKET").is_some()
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

/// Loads this computer's settings and gives the overlay its glass.
pub fn start<R: Runtime>(app: &AppHandle<R>) {
    let folder = app.path().app_data_dir().ok();
    let settings = folder
        .as_deref()
        .map(MenuSettings::load)
        .unwrap_or_default();
    {
        let state = app.state::<LeaderState>();
        let mut menu = lock(&state.menu);
        menu.settings = settings;
        menu.folder = folder;
    }
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || glaze(&handle, settings.roundness));
}

/// This computer's settings.
pub fn settings<R: Runtime>(app: &AppHandle<R>) -> MenuSettings {
    lock(&app.state::<LeaderState>().menu).settings
}

/// Saves new settings and tells the overlay.
pub fn set<R: Runtime>(app: &AppHandle<R>, next: MenuSettings) -> Result<MenuSettings, String> {
    let next = next.clamped();
    let previous = {
        let state = app.state::<LeaderState>();
        let mut menu = lock(&state.menu);
        if let Some(folder) = &menu.folder {
            next.save(folder)?;
        }
        std::mem::replace(&mut menu.settings, next)
    };
    if previous.roundness != next.roundness {
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || glaze(&handle, next.roundness));
    }
    let _ = app.emit(SETTINGS_EVENT, next);
    Ok(next)
}

/// Puts native frosted glass behind the overlay's transparent page: macOS
/// vibrancy and Windows acrylic. Other desktops show the page's own
/// translucent background.
#[cfg_attr(not(target_os = "macos"), allow(unused_variables))]
fn glaze<R: Runtime>(app: &AppHandle<R>, roundness: u8) {
    let Some(overlay) = app.get_webview_window(super::OVERLAY) else {
        return;
    };
    #[cfg(target_os = "macos")]
    {
        use window_vibrancy::{
            NSVisualEffectMaterial, NSVisualEffectState, apply_vibrancy, clear_vibrancy,
        };
        let _ = clear_vibrancy(&overlay);
        let _ = apply_vibrancy(
            &overlay,
            NSVisualEffectMaterial::HudWindow,
            Some(NSVisualEffectState::Active),
            Some(f64::from(roundness)),
        );
    }
    #[cfg(target_os = "windows")]
    {
        let _ = window_vibrancy::apply_acrylic(&overlay, Some((18, 18, 18, 0)));
    }
    let _ = overlay;
}

/// Moves the overlay to where the settings say, before it is shown. Wayland
/// sessions leave placement to the compositor.
pub fn place<R: Runtime>(app: &AppHandle<R>, overlay: &WebviewWindow<R>) {
    if wayland() {
        let _ = overlay.center();
        return;
    }
    let settings = settings(app);
    let pointer = app.cursor_position().ok().map(|p| (p.x, p.y));
    let pointer_monitor = pointer.and_then(|(x, y)| app.monitor_from_point(x, y).ok().flatten());
    let main_monitor = app.primary_monitor().ok().flatten();
    let area = |monitor: &tauri::Monitor| {
        let work = monitor.work_area();
        (
            Area {
                x: f64::from(work.position.x),
                y: f64::from(work.position.y),
                width: f64::from(work.size.width),
                height: f64::from(work.size.height),
            },
            monitor.scale_factor(),
        )
    };
    let pointer_area = pointer_monitor.as_ref().map(area);
    let main_area = main_monitor.as_ref().map(area);
    let Some((screen, scale)) = pick_screen(settings.screen, pointer_area, main_area) else {
        let _ = overlay.center();
        return;
    };
    let Ok(size) = overlay.outer_size() else {
        let _ = overlay.center();
        return;
    };
    let (x, y) = position(
        settings.place,
        screen,
        (f64::from(size.width), f64::from(size.height)),
        pointer,
        scale,
    );
    let _ = overlay.set_position(PhysicalPosition::new(x as i32, y as i32));
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Area = Area {
        x: 0.0,
        y: 0.0,
        width: 1920.0,
        height: 1080.0,
    };
    const MENU: (f64, f64) = (520.0, 360.0);

    #[test]
    fn the_menu_opens_centred_on_the_pointer_s_screen_by_default() {
        let settings = MenuSettings::default();
        assert_eq!(settings.place, Place::Center);
        assert_eq!(settings.screen, Screen::Pointer);
        assert_eq!(settings.motion, Motion::Lively);
    }

    #[test]
    fn settings_are_kept_on_this_computer_and_survive_a_bad_file() {
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(MenuSettings::load(folder.path()), MenuSettings::default());
        let chosen = MenuSettings {
            place: Place::TopRight,
            screen: Screen::Main,
            see_through: 50,
            roundness: 8,
            motion: Motion::Off,
        };
        chosen.save(folder.path()).unwrap();
        assert_eq!(MenuSettings::load(folder.path()), chosen);
        fs::write(folder.path().join(SETTINGS_FILE), b"not json").unwrap();
        assert_eq!(MenuSettings::load(folder.path()), MenuSettings::default());
    }

    #[test]
    fn a_partial_or_out_of_range_file_keeps_defaults_and_limits() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(
            folder.path().join(SETTINGS_FILE),
            br#"{"place":"bottom","seeThrough":200,"roundness":99}"#,
        )
        .unwrap();
        let loaded = MenuSettings::load(folder.path());
        assert_eq!(loaded.place, Place::Bottom);
        assert_eq!(loaded.screen, Screen::Pointer);
        assert_eq!(loaded.see_through, MAX_SEE_THROUGH);
        assert_eq!(loaded.roundness, MAX_ROUNDNESS);
    }

    #[test]
    fn settings_cross_the_bridge_in_camel_case() {
        let value = serde_json::to_value(MenuSettings {
            place: Place::BottomLeft,
            ..MenuSettings::default()
        })
        .unwrap();
        assert_eq!(
            value,
            serde_json::json!({ "place": "bottomLeft", "screen": "pointer", "seeThrough": 30, "roundness": 16, "motion": "lively" })
        );
        assert!(
            serde_json::from_value::<MenuSettings>(serde_json::json!({ "place": "nowhere" }))
                .is_err()
        );
    }

    #[test]
    fn the_nine_spots_sit_a_margin_from_the_edges() {
        let at = |place| position(place, SCREEN, MENU, None, 1.0);
        assert_eq!(at(Place::TopLeft), (24.0, 24.0));
        assert_eq!(at(Place::Top), (700.0, 24.0));
        assert_eq!(at(Place::TopRight), (1376.0, 24.0));
        assert_eq!(at(Place::Left), (24.0, 360.0));
        assert_eq!(at(Place::Center), (700.0, 360.0));
        assert_eq!(at(Place::Right), (1376.0, 360.0));
        assert_eq!(at(Place::BottomLeft), (24.0, 696.0));
        assert_eq!(at(Place::Bottom), (700.0, 696.0));
        assert_eq!(at(Place::BottomRight), (1376.0, 696.0));
    }

    #[test]
    fn the_margin_follows_the_screen_scale_and_offset() {
        let second = Area {
            x: 1920.0,
            y: -200.0,
            width: 2880.0,
            height: 1800.0,
        };
        assert_eq!(
            position(Place::TopRight, second, MENU, None, 2.0),
            (1920.0 + 2880.0 - 520.0 - 48.0, -200.0 + 48.0)
        );
    }

    #[test]
    fn the_pointer_spot_centres_on_the_pointer_and_stays_on_screen() {
        assert_eq!(
            position(Place::Pointer, SCREEN, MENU, Some((1000.0, 500.0)), 1.0),
            (740.0, 320.0)
        );
        // Near a corner the menu is pushed back inside.
        assert_eq!(
            position(Place::Pointer, SCREEN, MENU, Some((1910.0, 5.0)), 1.0),
            (1400.0, 0.0)
        );
        // A pointer on another screen centres the menu on this one.
        assert_eq!(
            position(Place::Pointer, SCREEN, MENU, Some((3000.0, 500.0)), 1.0),
            (700.0, 360.0)
        );
        assert_eq!(
            position(Place::Pointer, SCREEN, MENU, None, 1.0),
            (700.0, 360.0)
        );
    }

    #[test]
    fn a_menu_larger_than_the_screen_keeps_its_corner_on_it() {
        let tiny = Area {
            x: 10.0,
            y: 10.0,
            width: 300.0,
            height: 200.0,
        };
        assert_eq!(
            position(Place::BottomRight, tiny, MENU, None, 1.0),
            (10.0, 10.0)
        );
    }

    #[test]
    fn the_chosen_screen_falls_back_to_the_other() {
        let main = Some(SCREEN);
        let side = Some(Area {
            x: 1920.0,
            ..SCREEN
        });
        assert_eq!(pick_screen(Screen::Pointer, side, main), side);
        assert_eq!(pick_screen(Screen::Main, side, main), main);
        assert_eq!(pick_screen(Screen::Pointer, None, main), main);
        assert_eq!(pick_screen(Screen::Main, side, None), side);
        assert_eq!(pick_screen::<Area>(Screen::Main, None, None), None);
    }
}
