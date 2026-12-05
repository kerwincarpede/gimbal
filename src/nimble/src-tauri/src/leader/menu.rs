use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::{
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, PhysicalPosition, Runtime,
    WebviewWindow,
};

use super::{LeaderState, lock};
use crate::runtime::config::write_atomic;

pub const SETTINGS_FILE: &str = "leader-menu.json";
pub const SETTINGS_EVENT: &str = "leader://menu-settings";

pub const MAX_SEE_THROUGH: u8 = 80;
pub const MAX_ROUNDNESS: u8 = 28;
const MARGIN: f64 = 24.0;

#[derive(
    Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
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
    Pointer,
}

#[derive(
    Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "camelCase")]
pub enum Style {
    #[default]
    GlassList,
    KeyGrid,
    Dock,
    Ring,
}

impl Style {
    pub const fn size(self) -> (f64, f64) {
        match self {
            Self::GlassList => (520.0, 360.0),
            Self::KeyGrid => (626.0, 346.0),
            Self::Dock => (760.0, 84.0),
            Self::Ring => (340.0, 340.0),
        }
    }

    pub const fn corner(self, roundness: u8) -> u8 {
        match self {
            Self::Ring => 170,
            _ => roundness,
        }
    }
}

#[derive(
    Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "camelCase")]
pub enum Screen {
    #[default]
    Pointer,
    Main,
}

#[derive(
    Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "camelCase")]
pub enum Motion {
    #[default]
    Lively,
    Calm,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct MenuSettings {
    pub style: Style,
    pub place: Place,
    pub screen: Screen,
    pub see_through: u8,
    pub roundness: u8,
    pub motion: Motion,
    pub toggle_apps: bool,
}

impl Default for MenuSettings {
    fn default() -> Self {
        Self {
            style: Style::GlassList,
            place: Place::Center,
            screen: Screen::Pointer,
            see_through: 30,
            roundness: 16,
            motion: Motion::Lively,
            toggle_apps: true,
        }
    }
}

impl MenuSettings {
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

#[derive(Default)]
pub struct MenuState {
    settings: MenuSettings,
    folder: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Area {
    fn scaled(self, by: f64) -> Self {
        Self {
            x: self.x * by,
            y: self.y * by,
            width: self.width * by,
            height: self.height * by,
        }
    }

    fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && x < self.x + self.width && y >= self.y && y < self.y + self.height
    }
}

pub fn pick_screen<T>(choice: Screen, pointer: Option<T>, main: Option<T>) -> Option<T> {
    match choice {
        Screen::Pointer => pointer.or(main),
        Screen::Main => main.or(pointer),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Space {
    Physical,
    Logical,
}

pub const fn space() -> Space {
    if cfg!(target_os = "windows") {
        Space::Physical
    } else {
        Space::Logical
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Display {
    pub area: Area,
    pub bounds: Area,
    pub scale: f64,
    pub main: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    pub pointer: Option<(f64, f64)>,
    pub screens: Vec<(Area, f64)>,
    pub bounds: Vec<Area>,
    pub main: Option<usize>,
    pub under_pointer: Option<usize>,
}

pub fn layout(space: Space, pointer: Option<(f64, f64)>, displays: &[Display]) -> Layout {
    let main = displays.iter().position(|display| display.main);
    let main_scale = main.map_or(1.0, |index| displays[index].scale);
    let (pointer, screens): (_, Vec<(Area, f64)>) = match space {
        Space::Physical => (
            pointer,
            displays
                .iter()
                .map(|display| (display.area, display.scale))
                .collect(),
        ),
        Space::Logical => (
            pointer.map(|(x, y)| (x / main_scale, y / main_scale)),
            displays
                .iter()
                .map(|display| (display.area.scaled(1.0 / display.scale), 1.0))
                .collect(),
        ),
    };
    let bounds: Vec<Area> = displays
        .iter()
        .map(|display| match space {
            Space::Physical => display.bounds,
            Space::Logical => display.bounds.scaled(1.0 / display.scale),
        })
        .collect();
    let under_pointer =
        pointer.and_then(|(x, y)| bounds.iter().position(|area| area.contains(x, y)));
    Layout {
        pointer,
        screens,
        bounds,
        main,
        under_pointer,
    }
}

pub fn window_size(space: Space, outer: (f64, f64), current: f64, target: f64) -> (f64, f64) {
    let (width, height) = (outer.0 / current, outer.1 / current);
    match space {
        Space::Logical => (width, height),
        Space::Physical => (width * target, height * target),
    }
}

pub fn overlay_size(style: Style, zoom: f64) -> (f64, f64) {
    let (width, height) = style.size();
    let zoom = if zoom.is_finite() && zoom > 0.0 {
        zoom
    } else {
        1.0
    };
    (width * zoom, height * zoom)
}

pub fn style_size(space: Space, style: Style, zoom: f64, target: f64, screen: Area) -> (f64, f64) {
    let (width, height) = window_size(space, overlay_size(style, zoom), 1.0, target);
    (
        width.min(screen.width).round(),
        height.min(screen.height).round(),
    )
}

impl Layout {
    pub fn pointer_on(&self, index: usize) -> Option<(f64, f64)> {
        self.pointer.filter(|_| self.under_pointer == Some(index))
    }
}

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
        Place::Pointer => match pointer {
            Some((px, py)) => (px - width / 2.0, py - height / 2.0),
            None => (centre_x, centre_y),
        },
    };
    (
        clamp(x, screen.x, screen.x + screen.width - width),
        clamp(y, screen.y, screen.y + screen.height - height),
    )
}

fn clamp(value: f64, low: f64, high: f64) -> f64 {
    value.min(high).max(low).round()
}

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

pub fn start<R: Runtime>(app: &AppHandle<R>) {
    let settings = saved(app);
    {
        let state = app.state::<LeaderState>();
        let mut menu = lock(&state.menu);
        menu.settings = settings;
        menu.folder = None;
    }
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || glaze(&handle));
}

pub const SETTING: &str = "menu";

fn saved<R: Runtime>(app: &AppHandle<R>) -> MenuSettings {
    app.try_state::<crate::runtime::RuntimeState>()
        .and_then(|runtime| runtime.setting(SETTING))
        .and_then(|value| serde_json::from_value::<MenuSettings>(value).ok())
        .unwrap_or_default()
        .clamped()
}

pub fn reapply<R: Runtime>(app: &AppHandle<R>) {
    let next = saved(app);
    if settings(app) != next {
        let _ = set(app, next);
    }
}

pub fn settings<R: Runtime>(app: &AppHandle<R>) -> MenuSettings {
    lock(&app.state::<LeaderState>().menu).settings
}

pub fn set<R: Runtime>(app: &AppHandle<R>, next: MenuSettings) -> Result<MenuSettings, String> {
    let next = next.clamped();
    let state = app.state::<LeaderState>();
    let mut menu = lock(&state.menu);
    if let Some(folder) = &menu.folder {
        next.save(folder)?;
    } else if let Some(runtime) = app.try_state::<crate::runtime::RuntimeState>()
        && saved(app) != next
    {
        let value = serde_json::to_value(next).map_err(|e| e.to_string())?;
        runtime.set_setting(SETTING, value)?;
    }
    let previous = std::mem::replace(&mut menu.settings, next);
    if previous.style.corner(previous.roundness) != next.style.corner(next.roundness) {
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || glaze(&handle));
    }
    let _ = app.emit(SETTINGS_EVENT, next);
    Ok(next)
}

pub fn reglaze<R: Runtime>(app: &AppHandle<R>) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || glaze(&handle));
}

fn glaze<R: Runtime>(app: &AppHandle<R>) {
    let Some(overlay) = app.get_webview_window(super::OVERLAY) else {
        return;
    };
    let stored = settings(app);
    let roundness = stored.style.corner(stored.roundness);
    let zoom = crate::appearance::zoom(app);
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
            Some(f64::from(roundness) * zoom),
        );
    }
    #[cfg(target_os = "windows")]
    {
        let _ = window_vibrancy::apply_acrylic(&overlay, Some((18, 18, 18, 0)));
        clip(&overlay, roundness, zoom);
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let _ = (overlay, roundness, zoom);
}

pub fn corner_diameter(roundness: u8, scale: f64) -> i32 {
    (f64::from(roundness) * 2.0 * scale).round() as i32
}

#[cfg(target_os = "windows")]
fn clip<R: Runtime>(overlay: &WebviewWindow<R>, roundness: u8, zoom: f64) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Gdi::{CreateRoundRectRgn, SetWindowRgn};
    let (Ok(handle), Ok(size), Ok(scale)) =
        (overlay.hwnd(), overlay.outer_size(), overlay.scale_factor())
    else {
        return;
    };
    let hwnd = HWND(handle.0);
    let diameter = corner_diameter(roundness, scale * zoom);
    let width = i32::try_from(size.width).unwrap_or(i32::MAX);
    let height = i32::try_from(size.height).unwrap_or(i32::MAX);
    unsafe {
        let region = CreateRoundRectRgn(0, 0, width + 1, height + 1, diameter, diameter);
        if !region.0.is_null() {
            let _ = SetWindowRgn(hwnd, Some(region), true);
        }
    }
}

pub fn place<R: Runtime>(app: &AppHandle<R>, overlay: &WebviewWindow<R>) {
    let settings = settings(app);
    let zoom = crate::appearance::zoom(app);
    let (width, height) = overlay_size(settings.style, zoom);
    if wayland() {
        let _ = overlay.set_size(LogicalSize::new(width, height));
        let _ = overlay.center();
        return;
    }
    let main = app.primary_monitor().ok().flatten();
    let displays: Vec<Display> = app
        .available_monitors()
        .unwrap_or_default()
        .iter()
        .map(|monitor| {
            let work = monitor.work_area();
            let (at, size) = (monitor.position(), monitor.size());
            Display {
                bounds: Area {
                    x: f64::from(at.x),
                    y: f64::from(at.y),
                    width: f64::from(size.width),
                    height: f64::from(size.height),
                },
                area: Area {
                    x: f64::from(work.position.x),
                    y: f64::from(work.position.y),
                    width: f64::from(work.size.width),
                    height: f64::from(work.size.height),
                },
                scale: monitor.scale_factor(),
                main: main.as_ref().is_some_and(|main| {
                    main.position() == monitor.position() && main.size() == monitor.size()
                }),
            }
        })
        .collect();
    let space = space();
    let pointer = app.cursor_position().ok().map(|p| (p.x, p.y));
    let layout = layout(space, pointer, &displays);
    let chosen = pick_screen(settings.screen, layout.under_pointer, layout.main)
        .or((!layout.screens.is_empty()).then_some(0));
    let Some(index) = chosen else {
        let _ = overlay.set_size(LogicalSize::new(width, height));
        let _ = overlay.center();
        return;
    };
    let (screen, margin_scale) = layout.screens[index];
    let size = style_size(space, settings.style, zoom, margin_scale, screen);
    let points = match space {
        Space::Physical => (size.0 / margin_scale, size.1 / margin_scale),
        Space::Logical => size,
    };
    let _ = overlay.set_size(LogicalSize::new(points.0, points.1));
    let (x, y) = position(
        settings.place,
        screen,
        size,
        layout.pointer_on(index),
        margin_scale,
    );
    let _ = match space {
        Space::Physical => overlay.set_position(PhysicalPosition::new(x as i32, y as i32)),
        Space::Logical => overlay.set_position(LogicalPosition::new(x, y)),
    };
    #[cfg(target_os = "windows")]
    clip(overlay, settings.style.corner(settings.roundness), zoom);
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
        assert_eq!(settings.style, Style::GlassList);
        assert_eq!(settings.place, Place::Center);
        assert_eq!(settings.screen, Screen::Pointer);
        assert_eq!(settings.motion, Motion::Lively);
    }

    #[test]
    fn settings_are_kept_on_this_computer_and_survive_a_bad_file() {
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(MenuSettings::load(folder.path()), MenuSettings::default());
        let chosen = MenuSettings {
            style: Style::Ring,
            place: Place::TopRight,
            screen: Screen::Main,
            see_through: 50,
            roundness: 8,
            motion: Motion::Off,
            toggle_apps: false,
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
        assert_eq!(loaded.style, Style::GlassList);
        assert_eq!(loaded.screen, Screen::Pointer);
        assert_eq!(loaded.see_through, MAX_SEE_THROUGH);
        assert_eq!(loaded.roundness, MAX_ROUNDNESS);
        assert!(loaded.toggle_apps);
    }

    #[test]
    fn settings_cross_the_bridge_in_camel_case() {
        let value = serde_json::to_value(MenuSettings {
            style: Style::KeyGrid,
            place: Place::BottomLeft,
            ..MenuSettings::default()
        })
        .unwrap();
        assert_eq!(
            value,
            serde_json::json!({ "style": "keyGrid", "place": "bottomLeft", "screen": "pointer", "seeThrough": 30, "roundness": 16, "motion": "lively", "toggleApps": true })
        );
        for (style, name) in [
            (Style::GlassList, "glassList"),
            (Style::Dock, "dock"),
            (Style::Ring, "ring"),
        ] {
            assert_eq!(
                serde_json::to_value(style).unwrap(),
                serde_json::json!(name)
            );
        }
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
        assert_eq!(
            position(Place::Pointer, SCREEN, MENU, Some((1910.0, 5.0)), 1.0),
            (1400.0, 0.0)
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
    fn each_style_has_its_own_window_size() {
        let at = |style| style_size(Space::Logical, style, 1.0, 2.0, SCREEN);
        assert_eq!(at(Style::GlassList), (520.0, 360.0));
        assert_eq!(at(Style::KeyGrid), (626.0, 346.0));
        assert_eq!(at(Style::Dock), (760.0, 84.0));
        assert_eq!(at(Style::Ring), (340.0, 340.0));
        assert_eq!(
            style_size(Space::Physical, Style::Ring, 1.0, 1.5, SCREEN),
            (510.0, 510.0)
        );
    }

    #[test]
    fn the_text_size_grows_the_window_before_it_is_fitted_to_the_screen() {
        assert_eq!(overlay_size(Style::Ring, 2.0), (680.0, 680.0));
        assert_eq!(overlay_size(Style::Dock, 0.0), Style::Dock.size());
        assert_eq!(
            style_size(Space::Logical, Style::GlassList, 1.1, 2.0, SCREEN),
            (572.0, 396.0)
        );
        assert_eq!(
            style_size(Space::Physical, Style::Ring, 1.3, 1.5, SCREEN),
            (663.0, 663.0)
        );
        let narrow = Area {
            x: 0.0,
            y: 0.0,
            width: 900.0,
            height: 300.0,
        };
        assert_eq!(
            style_size(Space::Logical, Style::Dock, 1.3, 1.0, narrow),
            (900.0, 109.0)
        );
    }

    #[test]
    fn a_style_wider_than_the_screen_shrinks_to_fit_it() {
        let narrow = Area {
            x: 0.0,
            y: 0.0,
            width: 600.0,
            height: 300.0,
        };
        let size = style_size(Space::Logical, Style::Dock, 1.0, 1.0, narrow);
        assert_eq!(size, (600.0, 84.0));
        assert_eq!(
            position(Place::BottomRight, narrow, size, None, 1.0),
            (0.0, 192.0)
        );
        assert_eq!(
            style_size(Space::Logical, Style::KeyGrid, 1.0, 1.0, narrow),
            (600.0, 300.0)
        );
    }

    #[test]
    fn a_style_s_window_keeps_to_its_spot() {
        let dock = style_size(Space::Logical, Style::Dock, 1.0, 1.0, SCREEN);
        assert_eq!(
            position(Place::Bottom, SCREEN, dock, None, 1.0),
            (580.0, 972.0)
        );
        let ring = style_size(Space::Logical, Style::Ring, 1.0, 1.0, SCREEN);
        assert_eq!(
            position(Place::Pointer, SCREEN, ring, Some((10.0, 10.0)), 1.0),
            (0.0, 0.0)
        );
    }

    #[test]
    fn the_ring_s_glass_is_a_circle() {
        assert_eq!(f64::from(Style::Ring.corner(8)), Style::Ring.size().0 / 2.0);
        assert_eq!(Style::GlassList.corner(8), 8);
        assert_eq!(Style::Dock.corner(0), 0);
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

    fn display(x: f64, y: f64, width: f64, height: f64, scale: f64, main: bool) -> Display {
        let area = Area {
            x,
            y,
            width,
            height,
        };
        Display {
            area,
            bounds: area,
            scale,
            main,
        }
    }

    #[test]
    fn a_pointer_over_the_menu_bar_or_dock_opens_the_menu_beside_it() {
        let mac = Display {
            area: Area {
                x: 0.0,
                y: 76.0,
                width: 4112.0,
                height: 2462.0,
            },
            bounds: Area {
                x: 0.0,
                y: 0.0,
                width: 4112.0,
                height: 2658.0,
            },
            scale: 2.0,
            main: true,
        };
        let menu_bar = layout(Space::Logical, Some((2000.0, 60.0)), &[mac]);
        assert_eq!(menu_bar.under_pointer, Some(0));
        let (area, scale) = menu_bar.screens[0];
        assert_eq!(
            position(Place::Pointer, area, MENU, menu_bar.pointer_on(0), scale),
            (740.0, 38.0)
        );
        let corner = layout(Space::Logical, Some((20.0, 20.0)), &[mac]);
        assert_eq!(
            position(Place::Pointer, area, MENU, corner.pointer_on(0), scale),
            (0.0, 38.0)
        );
        let dock = layout(Space::Logical, Some((2000.0, 2620.0)), &[mac]);
        assert_eq!(dock.under_pointer, Some(0));
        assert_eq!(
            position(Place::Pointer, area, MENU, dock.pointer_on(0), scale),
            (740.0, 38.0 + 1231.0 - 360.0)
        );
        let nowhere = layout(Space::Logical, Some((-500.0, 0.0)), &[mac]);
        assert_eq!(nowhere.pointer_on(0), None);
    }

    #[test]
    fn mixed_scale_screens_are_compared_in_logical_points() {
        let displays = [
            display(0.0, 0.0, 3024.0, 1964.0, 2.0, true),
            display(1512.0, 0.0, 1920.0, 1080.0, 1.0, false),
        ];
        let on_laptop = layout(Space::Logical, Some((2000.0, 1000.0)), &displays);
        assert_eq!(on_laptop.pointer, Some((1000.0, 500.0)));
        assert_eq!(on_laptop.under_pointer, Some(0));
        assert_eq!(on_laptop.main, Some(0));
        assert_eq!(
            on_laptop.screens[0].0,
            Area {
                x: 0.0,
                y: 0.0,
                width: 1512.0,
                height: 982.0
            }
        );
        let on_external = layout(Space::Logical, Some((4000.0, 400.0)), &displays);
        assert_eq!(on_external.under_pointer, Some(1));
        let (area, scale) = on_external.screens[1];
        assert_eq!(
            position(Place::Pointer, area, MENU, on_external.pointer_on(1), scale),
            (1740.0, 20.0)
        );
        let (area, scale) = on_laptop.screens[0];
        assert_eq!(
            position(Place::TopRight, area, MENU, None, scale),
            (968.0, 24.0)
        );
    }

    #[test]
    fn windows_screens_stay_in_physical_pixels() {
        let displays = [
            display(0.0, 0.0, 3840.0, 2100.0, 1.5, true),
            display(3840.0, 0.0, 1920.0, 1040.0, 1.0, false),
        ];
        let placed = layout(Space::Physical, Some((4000.0, 500.0)), &displays);
        assert_eq!(placed.pointer, Some((4000.0, 500.0)));
        assert_eq!(placed.under_pointer, Some(1));
        assert_eq!(placed.screens[0].1, 1.5);
        assert_eq!(
            position(Place::TopLeft, placed.screens[0].0, MENU, None, 1.5),
            (36.0, 36.0)
        );
        let lost = layout(Space::Physical, Some((-50.0, -50.0)), &displays);
        assert_eq!(lost.under_pointer, None);
        assert_eq!(layout(Space::Logical, None, &[]).main, None);
    }

    #[test]
    fn a_windows_menu_is_sized_for_the_screen_it_moves_to() {
        let displays = [
            display(0.0, 0.0, 1920.0, 1040.0, 1.0, true),
            display(1920.0, 0.0, 3840.0, 2080.0, 2.0, false),
        ];
        let placed = layout(Space::Physical, Some((3000.0, 500.0)), &displays);
        assert_eq!(placed.under_pointer, Some(1));
        let (area, scale) = placed.screens[1];
        let size = window_size(Space::Physical, MENU, 1.0, scale);
        assert_eq!(size, (1040.0, 720.0));
        assert_eq!(
            position(Place::BottomRight, area, size, None, scale),
            (1920.0 + 3840.0 - 1040.0 - 48.0, 2080.0 - 720.0 - 48.0)
        );
        assert_eq!(
            window_size(Space::Physical, (1040.0, 720.0), 2.0, 1.0),
            MENU
        );
        assert_eq!(window_size(Space::Logical, (1040.0, 720.0), 2.0, 1.0), MENU);
    }

    #[test]
    fn corners_scale_with_the_screen() {
        assert_eq!(corner_diameter(16, 1.0), 32);
        assert_eq!(corner_diameter(16, 1.5), 48);
        assert_eq!(corner_diameter(0, 2.0), 0);
    }
}
