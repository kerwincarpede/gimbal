//! The focus highlight: a click-through overlay per display that marks the
//! focused window, in the look `[highlight]` in settings.toml chooses.
//!
//! Each platform's tracker reports the focused window as it changes
//! ([`report`]); this module decides whether and how it is marked and tells
//! the overlay windows, which draw the mark with CSS. Off until turned on.

use std::sync::{LazyLock, Mutex, MutexGuard};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{
    AppHandle, Emitter, Listener, LogicalPosition, LogicalSize, Manager, Runtime, WebviewUrl,
    WebviewWindow, WebviewWindowBuilder,
};

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as platform;
#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
use windows as platform;
#[cfg(target_os = "linux")]
mod x11;
#[cfg(target_os = "linux")]
use x11 as platform;

/// Systems without a tracker: nothing is drawn and Focus says so.
#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
mod platform {
    pub(super) fn supported() -> bool {
        false
    }
    pub(super) fn start<R: tauri::Runtime>(_app: tauri::AppHandle<R>) {}
    pub(super) fn stop() {}
}

/// The setting holding the highlight, in settings.toml or this computer's
/// override.
pub const SETTING: &str = "highlight";
/// Tells each overlay window what to draw, with a [`HighlightState`].
pub const STATE_EVENT: &str = "highlight://state";
/// The overlay windows are `highlight-0`, `highlight-1`, … one per display.
pub const LABEL_PREFIX: &str = "highlight-";

/// The widest mark, the most see-through, the roundest and the most dimming
/// the highlight allows, mirrored by `src/focus/highlight.ts`.
pub const MAX_WIDTH: u8 = 12;
pub const MIN_OPACITY: u8 = 10;
pub const MAX_ROUNDNESS: u8 = 24;
pub const MAX_DIM: u8 = 60;

/// What marks the focused window.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum Mark {
    #[default]
    Frame,
    Aura,
    Corners,
    Tag,
    None,
}

/// Where the mark sits against the window's edge.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum Placement {
    #[default]
    Outside,
    Inside,
    Center,
}

/// How the mark moves to a newly focused window.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum Motion {
    Jump,
    #[default]
    Glide,
    Flash,
}

/// `auto` follows the window's own corners.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum Auto {
    #[default]
    Auto,
}

/// The mark's corner radius: `auto`, or logical pixels from 0 to 24.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(untagged)]
pub enum Roundness {
    Auto(Auto),
    Pixels(u8),
}

impl Default for Roundness {
    fn default() -> Self {
        Self::Auto(Auto::Auto)
    }
}

/// The `[highlight]` table. Mirrored by `HighlightSettings` in
/// `src/focus/highlight.ts`; a missing key is its default, the Frame preset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct HighlightSettings {
    /// Whether the focused window is marked. Off until turned on.
    pub enabled: bool,
    pub mark: Mark,
    /// `accent`, `system`, `desk` or `#rrggbb`.
    pub color: String,
    /// How much the colour fades into a soft gradient, as a percentage.
    pub blend: u8,
    /// The mark's thickness, in logical pixels from 1 to 12.
    pub width: u8,
    /// The mark's opacity, as a percentage from 10 to 100.
    pub opacity: u8,
    pub roundness: Roundness,
    pub placement: Placement,
    /// How much every other window dims, as a percentage from 0 to 60.
    pub dim_others: u8,
    pub motion: Motion,
    /// Amber while a leader menu is open, dashed while tiling is paused.
    pub signals: bool,
    /// No mark over a full-screen window.
    pub hide_in_full_screen: bool,
    /// Apps never marked: bundle IDs, executable names or window classes.
    pub ignore: Vec<String>,
}

impl Default for HighlightSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            mark: Mark::Frame,
            color: "accent".into(),
            blend: 0,
            width: 4,
            opacity: 100,
            roundness: Roundness::default(),
            placement: Placement::Outside,
            dim_others: 0,
            motion: Motion::Glide,
            signals: true,
            hide_in_full_screen: true,
            ignore: Vec::new(),
        }
    }
}

impl HighlightSettings {
    /// Brings values from the page or an edited file into range.
    pub fn clamped(self) -> Self {
        let color = self.color.trim().to_ascii_lowercase();
        let color = if matches!(color.as_str(), "accent" | "system" | "desk")
            || crate::manager::desk_config::is_hex_color(&color)
        {
            color
        } else {
            "accent".into()
        };
        Self {
            color,
            blend: self.blend.min(100),
            width: self.width.clamp(1, MAX_WIDTH),
            opacity: self.opacity.clamp(MIN_OPACITY, 100),
            roundness: match self.roundness {
                Roundness::Pixels(px) => Roundness::Pixels(px.min(MAX_ROUNDNESS)),
                auto => auto,
            },
            dim_others: self.dim_others.min(MAX_DIM),
            ..self
        }
    }

    /// Whether `app` is on the ignore list, ignoring case.
    pub fn ignores(&self, app: &str) -> bool {
        !app.is_empty()
            && self
                .ignore
                .iter()
                .any(|i| i.trim().eq_ignore_ascii_case(app))
    }

    /// The settings as this computer sees them, or the default.
    pub fn from_value(value: Option<Value>) -> Self {
        value
            .and_then(|value| serde_json::from_value::<Self>(value).ok())
            .unwrap_or_default()
            .clamped()
    }
}

/// A rectangle in logical points, in global desktop coordinates with the
/// origin at the top left.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// The focused window, as a tracker sees it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Focused {
    pub rect: Rect,
    /// Bundle ID on macOS, executable name on Windows, WM_CLASS on X11.
    pub app: String,
    pub title: String,
    pub full_screen: bool,
    pub pid: u32,
    /// The native window: a CGWindowID, an HWND or an X11 window.
    pub window: u64,
}

/// What the manager knows about the focused window.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Context {
    /// Tiling is paused.
    pub paused: bool,
    /// The colour of the desk holding the window, when it has one.
    pub desk_color: Option<String>,
}

/// What an overlay window draws. Mirrored by `HighlightState` in
/// `src/focus/highlight.ts`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HighlightState {
    pub visible: bool,
    /// The focused window, in this overlay window's CSS pixels.
    pub rect: Option<Rect>,
    pub settings: HighlightSettings,
    pub desk_color: Option<String>,
    /// `leader` while a leader menu is open, `paused` while tiling is.
    pub signal: Option<&'static str>,
    /// X11 without a compositor: no blur, opacity or glow.
    pub solid: bool,
    pub dim: bool,
    /// Counts focus changes, so Flash plays again on each.
    pub serial: u64,
}

#[derive(Default)]
struct Inner {
    settings: HighlightSettings,
    focused: Option<Focused>,
    context: Context,
    dragging: bool,
    leader: bool,
    serial: u64,
    running: bool,
    /// Each overlay window's label and the display it covers.
    overlays: Vec<(String, Rect)>,
}

static STATE: LazyLock<Mutex<Inner>> = LazyLock::new(Mutex::default);

fn lock() -> MutexGuard<'static, Inner> {
    STATE.lock().unwrap_or_else(|p| p.into_inner())
}

/// Whether `focused` gets a mark under `settings`.
fn shows(settings: &HighlightSettings, focused: Option<&Focused>, dragging: bool) -> bool {
    let Some(focused) = focused else {
        return false;
    };
    settings.enabled
        && !dragging
        && focused.pid != std::process::id()
        && !(settings.hide_in_full_screen && focused.full_screen)
        && !settings.ignores(&focused.app)
        && focused.rect.width > 0.0
        && focused.rect.height > 0.0
}

/// The signal the mark shows: an open leader menu wins over a pause.
fn signal(settings: &HighlightSettings, leader: bool, paused: bool) -> Option<&'static str> {
    if !settings.signals {
        None
    } else if leader {
        Some("leader")
    } else if paused {
        Some("paused")
    } else {
        None
    }
}

/// `rect` moved into the space of a display whose top left is `origin`.
fn relative(rect: Rect, origin: Rect) -> Rect {
    Rect {
        x: rect.x - origin.x,
        y: rect.y - origin.y,
        ..rect
    }
}

fn state_for(inner: &Inner, display: Rect) -> HighlightState {
    let visible = shows(&inner.settings, inner.focused.as_ref(), inner.dragging);
    HighlightState {
        visible,
        rect: inner
            .focused
            .as_ref()
            .filter(|_| visible)
            .map(|f| relative(f.rect, display)),
        settings: inner.settings.clone(),
        desk_color: inner.context.desk_color.clone(),
        signal: signal(&inner.settings, inner.leader, inner.context.paused),
        solid: solid(),
        dim: inner.settings.dim_others > 0,
        serial: inner.serial,
    }
}

#[cfg(target_os = "linux")]
fn solid() -> bool {
    !x11::composited()
}

#[cfg(not(target_os = "linux"))]
fn solid() -> bool {
    false
}

/// Tells every overlay window what to draw.
fn publish<R: Runtime>(app: &AppHandle<R>) {
    let states: Vec<(String, HighlightState)> = {
        let inner = lock();
        inner
            .overlays
            .iter()
            .map(|(label, display)| (label.clone(), state_for(&inner, *display)))
            .collect()
    };
    for (label, state) in states {
        if let Some(window) = app.get_webview_window(&label) {
            #[cfg(target_os = "linux")]
            if state.solid {
                let ring = state
                    .rect
                    .map(|rect| (rect, f64::from(state.settings.width)));
                x11::shape_overlay(&window, ring);
            }
            let _ = window.emit_to(label.as_str(), STATE_EVENT, &state);
        }
    }
}

/// A tracker's report of the focused window, from any thread: on each
/// focus change, move, resize, minimise or close.
pub fn report<R: Runtime>(app: &AppHandle<R>, focused: Option<Focused>) {
    {
        let mut inner = lock();
        let changed =
            inner.focused.as_ref().map(|f| f.window) != focused.as_ref().map(|f| f.window);
        if changed {
            inner.serial += 1;
        }
        match focused.as_ref() {
            // A busy manager keeps the last answer for the same window.
            Some(f) => match crate::manager::highlight_context(f.window) {
                Some(context) => inner.context = context,
                None if changed => inner.context.desk_color = None,
                None => {}
            },
            None => inner.context.desk_color = None,
        }
        inner.focused = focused;
    }
    publish(app);
}

/// A window drag started or ended; the mark hides while it lasts.
pub fn report_drag<R: Runtime>(app: &AppHandle<R>, dragging: bool) {
    {
        let mut inner = lock();
        if inner.dragging == dragging {
            return;
        }
        inner.dragging = dragging;
    }
    publish(app);
}

/// A leader menu opened or closed; with signals on the mark turns amber.
pub fn report_leader<R: Runtime>(app: &AppHandle<R>, open: bool) {
    {
        let mut inner = lock();
        if inner.leader == open || !inner.running {
            inner.leader = open;
            return;
        }
        inner.leader = open;
    }
    publish(app);
}

/// The highlight settings in use.
pub fn current_settings<R: Runtime>(_app: &AppHandle<R>) -> HighlightSettings {
    lock().settings.clone()
}

/// Windows 11 draws a thin Frame itself: the colour as a COLORREF
/// (`0x00BBGGRR`) when the settings ask for exactly what DWM can draw.
pub fn native_border<R: Runtime>(_app: &AppHandle<R>) -> Option<u32> {
    let inner = lock();
    native_color(&inner.settings)
}

fn native_color(settings: &HighlightSettings) -> Option<u32> {
    if !(settings.enabled
        && settings.mark == Mark::Frame
        && settings.width == 1
        && settings.opacity == 100
        && settings.blend == 0
        && settings.dim_others == 0)
    {
        return None;
    }
    let hex = settings.color.strip_prefix('#')?;
    let rgb = u32::from_str_radix(hex, 16).ok()?;
    let (r, g, b) = ((rgb >> 16) & 0xff, (rgb >> 8) & 0xff, rgb & 0xff);
    Some((b << 16) | (g << 8) | r)
}

/// Reads the settings again, then starts or stops tracking and the overlay
/// windows to match.
fn apply<R: Runtime>(app: &AppHandle<R>) {
    let settings =
        HighlightSettings::from_value(app.state::<crate::runtime::RuntimeState>().setting(SETTING));
    let enabled = settings.enabled && platform::supported();
    let was = {
        let mut inner = lock();
        let was = inner.running;
        inner.settings = settings;
        inner.running = enabled;
        was
    };
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        sync_windows(&handle, enabled);
        if enabled {
            // Also re-reads the focused window, so a change of look (such as
            // to or from the native border) shows at once.
            platform::start(handle.clone());
        } else if was {
            platform::stop();
            lock().focused = None;
        }
        publish(&handle);
    });
}

/// One overlay window per display while the highlight is on, none while
/// it is off.
fn sync_windows<R: Runtime>(app: &AppHandle<R>, enabled: bool) {
    let displays: Vec<Rect> = if enabled {
        app.available_monitors()
            .unwrap_or_default()
            .iter()
            .map(|monitor| {
                let scale = monitor.scale_factor();
                let position = monitor.position().to_logical::<f64>(scale);
                let size = monitor.size().to_logical::<f64>(scale);
                Rect {
                    x: position.x,
                    y: position.y,
                    width: size.width,
                    height: size.height,
                }
            })
            .collect()
    } else {
        Vec::new()
    };
    let mut overlays = Vec::new();
    for (index, display) in displays.iter().enumerate() {
        let label = format!("{LABEL_PREFIX}{index}");
        let window = match app.get_webview_window(&label) {
            Some(window) => Some(window),
            None => create_overlay(app, &label, *display),
        };
        if let Some(window) = window {
            let _ = window.set_position(LogicalPosition::new(display.x, display.y));
            let _ = window.set_size(LogicalSize::new(display.width, display.height));
            overlays.push((label, *display));
        }
    }
    for (label, window) in app.webview_windows() {
        if label.starts_with(LABEL_PREFIX) && !overlays.iter().any(|(l, _)| *l == label) {
            let _ = window.destroy();
        }
    }
    lock().overlays = overlays;
}

fn create_overlay<R: Runtime>(
    app: &AppHandle<R>,
    label: &str,
    display: Rect,
) -> Option<WebviewWindow<R>> {
    let window = WebviewWindowBuilder::new(
        app,
        label,
        WebviewUrl::App("index.html?window=highlight".into()),
    )
    .title("Nimble focus")
    .transparent(true)
    .decorations(false)
    .shadow(false)
    .resizable(false)
    .always_on_top(true)
    .visible_on_all_workspaces(true)
    .skip_taskbar(true)
    .focused(false)
    .focusable(false)
    .position(display.x, display.y)
    .inner_size(display.width, display.height)
    .build()
    .ok()?;
    let _ = window.set_ignore_cursor_events(true);
    Some(window)
}

/// Starts the highlight when it is on, and follows the settings as they
/// change.
pub fn start<R: Runtime>(app: &AppHandle<R>) {
    apply(app);
    let handle = app.clone();
    app.listen_any(crate::runtime::CONFIG_CHANGED_EVENT, move |_| {
        apply(&handle)
    });
}

/// Stops tracking before Nimble quits, so Windows gets its borders back.
pub fn stop() {
    platform::stop();
}

/// The Wayland compositor running, from its environment.
fn compositor() -> Option<&'static str> {
    compositor_from(
        |name| std::env::var_os(name).is_some(),
        std::env::var("XDG_CURRENT_DESKTOP").ok(),
    )
}

fn compositor_from(set: impl Fn(&str) -> bool, desktop: Option<String>) -> Option<&'static str> {
    let desktop = desktop.unwrap_or_default().to_ascii_lowercase();
    if set("HYPRLAND_INSTANCE_SIGNATURE") || desktop.contains("hyprland") {
        Some("hyprland")
    } else if set("SWAYSOCK") || desktop.contains("sway") {
        Some("sway")
    } else if set("NIRI_SOCKET") || desktop.contains("niri") {
        Some("niri")
    } else {
        Some("other")
    }
}

fn wayland() -> bool {
    cfg!(target_os = "linux")
        && (std::env::var_os("WAYLAND_DISPLAY").is_some()
            || std::env::var("XDG_SESSION_TYPE").is_ok_and(|t| t == "wayland"))
}

/// What the page can ask of the highlight.
#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum HighlightRequest {
    /// Which backend draws the mark here, for Focus.
    Support,
    /// What the calling overlay window draws now.
    State,
}

#[tauri::command]
pub fn highlight_request<R: Runtime>(
    window: WebviewWindow<R>,
    request: HighlightRequest,
) -> Result<Value, String> {
    match request {
        HighlightRequest::Support => {
            let backend = if wayland() {
                "wayland"
            } else if !platform::supported() {
                "none"
            } else if cfg!(target_os = "macos") {
                "macos"
            } else if cfg!(target_os = "windows") {
                "windows"
            } else {
                "x11"
            };
            Ok(json!({
                "backend": backend,
                "compositor": if backend == "wayland" { compositor() } else { None },
                "composited": !solid(),
            }))
        }
        HighlightRequest::State => {
            let inner = lock();
            let display = inner
                .overlays
                .iter()
                .find(|(label, _)| label == window.label())
                .map(|(_, display)| *display)
                .unwrap_or_default();
            serde_json::to_value(state_for(&inner, display)).map_err(|e| e.to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(x: f64) -> Focused {
        Focused {
            rect: Rect {
                x,
                y: 40.0,
                width: 800.0,
                height: 600.0,
            },
            app: "com.apple.Safari".into(),
            title: "Safari".into(),
            full_screen: false,
            pid: 1,
            window: 7,
        }
    }

    fn on() -> HighlightSettings {
        HighlightSettings {
            enabled: true,
            ..HighlightSettings::default()
        }
    }

    #[test]
    fn missing_keys_take_the_frame_preset_and_off() {
        let settings = HighlightSettings::from_value(Some(json!({})));
        assert_eq!(settings, HighlightSettings::default());
        assert!(!settings.enabled);
        assert_eq!(settings.mark, Mark::Frame);
        assert_eq!(settings.width, 4);
        assert_eq!(settings.roundness, Roundness::Auto(Auto::Auto));
        assert!(settings.signals && settings.hide_in_full_screen);
        let value = serde_json::to_value(&settings).unwrap();
        assert_eq!(value["roundness"], json!("auto"));
        assert_eq!(value["dimOthers"], json!(0));
        assert_eq!(value["hideInFullScreen"], json!(true));
    }

    #[test]
    fn every_key_reads_and_comes_into_range() {
        let settings = HighlightSettings::from_value(Some(json!({
            "enabled": true, "mark": "corners", "color": "#AABBCC", "blend": 250,
            "width": 30, "opacity": 2, "roundness": 90, "placement": "inside",
            "dimOthers": 99, "motion": "flash", "signals": false,
            "hideInFullScreen": false, "ignore": ["com.apple.Finder"]
        })));
        assert_eq!(settings.mark, Mark::Corners);
        assert_eq!(settings.color, "#aabbcc");
        assert_eq!(settings.blend, 100);
        assert_eq!(settings.width, MAX_WIDTH);
        assert_eq!(settings.opacity, MIN_OPACITY);
        assert_eq!(settings.roundness, Roundness::Pixels(MAX_ROUNDNESS));
        assert_eq!(settings.placement, Placement::Inside);
        assert_eq!(settings.dim_others, MAX_DIM);
        assert_eq!(settings.motion, Motion::Flash);
        assert!(!settings.signals && !settings.hide_in_full_screen);
        assert!(settings.ignores("com.apple.finder"));
        let bad = HighlightSettings::from_value(Some(json!({"color": "red", "enabled": true})));
        assert_eq!(bad.color, "accent");
        // An unreadable table is the default rather than half of it.
        assert_eq!(
            HighlightSettings::from_value(Some(json!({"mark": "neon"}))),
            HighlightSettings::default()
        );
    }

    #[test]
    fn the_mark_hides_while_dragging_in_full_screen_for_ignored_apps_and_nimble() {
        let settings = on();
        assert!(shows(&settings, Some(&window(0.0)), false));
        assert!(!shows(&settings, None, false));
        assert!(!shows(&settings, Some(&window(0.0)), true));
        assert!(!shows(
            &HighlightSettings::default(),
            Some(&window(0.0)),
            false
        ));
        let full = Focused {
            full_screen: true,
            ..window(0.0)
        };
        assert!(!shows(&settings, Some(&full), false));
        let kept = HighlightSettings {
            hide_in_full_screen: false,
            ..on()
        };
        assert!(shows(&kept, Some(&full), false));
        let ignoring = HighlightSettings {
            ignore: vec!["COM.APPLE.SAFARI".into()],
            ..on()
        };
        assert!(!shows(&ignoring, Some(&window(0.0)), false));
        let own = Focused {
            pid: std::process::id(),
            ..window(0.0)
        };
        assert!(!shows(&settings, Some(&own), false));
    }

    #[test]
    fn a_leader_menu_wins_over_a_pause_and_signals_can_be_off() {
        let settings = on();
        assert_eq!(signal(&settings, true, true), Some("leader"));
        assert_eq!(signal(&settings, false, true), Some("paused"));
        assert_eq!(signal(&settings, false, false), None);
        let quiet = HighlightSettings {
            signals: false,
            ..on()
        };
        assert_eq!(signal(&quiet, true, true), None);
    }

    #[test]
    fn each_overlay_gets_the_window_in_its_own_space() {
        let inner = Inner {
            settings: on(),
            focused: Some(window(1940.0)),
            serial: 3,
            ..Inner::default()
        };
        let display = Rect {
            x: 1920.0,
            y: 0.0,
            width: 1920.0,
            height: 1080.0,
        };
        let state = state_for(&inner, display);
        assert!(state.visible);
        assert_eq!(state.rect.unwrap().x, 20.0);
        assert_eq!(state.rect.unwrap().y, 40.0);
        assert_eq!(state.serial, 3);
        let json = serde_json::to_value(&state).unwrap();
        assert_eq!(json["deskColor"], Value::Null);
        assert_eq!(json["signal"], Value::Null);
        let hidden = state_for(
            &Inner {
                dragging: true,
                ..inner
            },
            display,
        );
        assert!(!hidden.visible && hidden.rect.is_none());
    }

    #[test]
    fn only_a_thin_solid_custom_frame_uses_the_native_border() {
        let thin = HighlightSettings {
            width: 1,
            color: "#112233".into(),
            ..on()
        };
        assert_eq!(native_color(&thin), Some(0x0033_2211));
        for other in [
            HighlightSettings {
                width: 2,
                ..thin.clone()
            },
            HighlightSettings {
                opacity: 90,
                ..thin.clone()
            },
            HighlightSettings {
                blend: 10,
                ..thin.clone()
            },
            HighlightSettings {
                mark: Mark::Aura,
                ..thin.clone()
            },
            HighlightSettings {
                color: "accent".into(),
                ..thin.clone()
            },
            HighlightSettings {
                enabled: false,
                ..thin.clone()
            },
        ] {
            assert_eq!(native_color(&other), None);
        }
    }

    #[test]
    fn the_wayland_compositor_is_named_from_its_environment() {
        let none = |_: &str| false;
        assert_eq!(compositor_from(|n| n == "SWAYSOCK", None), Some("sway"));
        assert_eq!(
            compositor_from(|n| n == "HYPRLAND_INSTANCE_SIGNATURE", None),
            Some("hyprland")
        );
        assert_eq!(compositor_from(none, Some("niri".into())), Some("niri"));
        assert_eq!(compositor_from(none, Some("GNOME".into())), Some("other"));
    }
}
