//! Selects the saved display layout and restores identified windows.

use std::collections::{BTreeMap, HashSet};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::AppHandle;

use crate::runtime::action::{AppId, Platform, Target};

use super::{apps, profiles::Profile};

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub(crate) use macos::{display_uuid, screen_number};
#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "linux")]
mod x11;

#[cfg(target_os = "macos")]
pub(super) use macos::{Desktop, last_app, manager_apps};
#[cfg(target_os = "windows")]
pub(super) use windows::Desktop;
#[cfg(target_os = "linux")]
pub(super) use x11::Desktop;

#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
mod unsupported;
#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
pub(super) use unsupported::Desktop;

pub(super) const WINDOW_WAIT: Duration = Duration::from_secs(4);
const POLL: Duration = Duration::from_millis(125);

pub(super) const WAYLAND_GUIDANCE: &str = "Native window placement is unavailable on Wayland. Configure a compositor command to arrange windows.";

/// Why a capture of open windows is unavailable on Wayland.
pub(super) const WAYLAND_CAPTURE: &str =
    "Wayland doesn't let Nimble see other apps' windows. Start blank instead.";

/// Why a Bench or Capture skips an excluded app without positioning or recording it.
pub(super) const EXCLUDED_PLACEMENT: &str = "Excluded · not positioned";

/// Live or resolved identity details for an app or window, used to match
/// platform-qualified `[[exclude]]` rules.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct WindowIdentity {
    pub(super) app: Option<AppId>,
    pub(super) app_name: Option<String>,
    pub(super) wm_class: Option<String>,
}

pub(super) fn is_app_excluded(
    tiling: &crate::tiling::TilingConfig,
    platform: Platform,
    app: &AppId,
    identity: &WindowIdentity,
) -> bool {
    if tiling.excludes_app(
        platform,
        app,
        identity.app_name.as_deref(),
        identity.wm_class.as_deref(),
    ) {
        return true;
    }
    identity.app.as_ref().is_some_and(|resolved| {
        tiling.excludes_app(
            platform,
            resolved,
            identity.app_name.as_deref(),
            identity.wm_class.as_deref(),
        )
    })
}

/// Whether each Bench app is excluded on this computer, resolving its name or
/// window class as placement does, so the Benches page marks exactly the apps
/// a run will leave alone.
pub(super) fn excluded_apps(apps: &[AppId], tiling: &crate::tiling::TilingConfig) -> Vec<bool> {
    let platform = Platform::current();
    apps.iter()
        .map(|app| is_app_excluded(tiling, platform, app, &resolve_identity(app)))
        .collect()
}

#[cfg(target_os = "macos")]
fn resolve_identity(app: &AppId) -> WindowIdentity {
    macos::app_identity(app)
}

#[cfg(target_os = "linux")]
fn resolve_identity(app: &AppId) -> WindowIdentity {
    x11::app_identity(app)
}

/// Windows rules match the exe path or AUMID the Bench item names itself.
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn resolve_identity(_app: &AppId) -> WindowIdentity {
    WindowIdentity::default()
}

/// How long a capture of open windows may spend listing apps' windows.
const CAPTURE_TIME: Duration = Duration::from_secs(5);
/// The most running apps a capture lists windows for.
const MAX_CAPTURED_APPS: usize = 100;

/// Mirrors `SavedLayout` in `src/workspace/api.ts`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SavedLayout {
    pub(super) platform: Platform,
    pub(super) displays: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) display_names: BTreeMap<String, String>,
    pub(super) placements: Vec<Placement>,
}

/// Mirrors `Placement` in `src/workspace/api.ts`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(super) struct Placement {
    pub(super) id: String,
    pub(super) item_id: String,
    pub(super) title: String,
    pub(super) display_id: String,
    pub(super) rect: RelativeRect,
    /// Optional named workspace (`[workspaces]` in `tiling.toml`) for this window.
    #[serde(default, skip_serializing_if = "Option::is_none", alias = "workspace")]
    #[schemars(rename = "workspace")]
    pub(super) desk: Option<String>,
}

/// Mirrors `RelativeRect` in `src/workspace/api.ts`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, schemars::JsonSchema)]
pub(super) struct RelativeRect {
    pub(super) x: u8,
    pub(super) y: u8,
    pub(super) width: u8,
    pub(super) height: u8,
}

/// Mirrors `DisplayRect` in `src/workspace/api.ts`. Units are native desktop
/// coordinates (points on macOS, pixels on Windows and X11).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(super) struct Rect {
    pub(super) x: i32,
    pub(super) y: i32,
    pub(super) width: i32,
    pub(super) height: i32,
}

/// Mirrors `WorkspaceDisplay` in `src/workspace/api.ts`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Display {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) work_area: Rect,
    pub(super) primary: bool,
    #[cfg(target_os = "macos")]
    #[serde(skip)]
    pub(super) app_kit: Option<(usize, bool)>,
}

/// Mirrors `Displays` in `src/workspace/api.ts`.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Displays {
    pub(super) platform: Platform,
    pub(super) displays: Vec<Display>,
    pub(super) wayland: bool,
    pub(super) unavailable: Option<String>,
}

/// A running app a capture lists windows for, with the ID that launches it
/// and finds its windows again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct RunningApp {
    pub(super) app: AppId,
    pub(super) name: String,
}

/// A window open now, as a placement would restore it.
///
/// Mirrors `OpenWindow` in `src/workspace/api.ts`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct OpenWindow {
    pub(super) id: String,
    pub(super) app: AppId,
    pub(super) app_name: String,
    pub(super) title: String,
    pub(super) display_id: String,
    pub(super) rect: RelativeRect,
    pub(super) assignment: CapturedAssignment,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(super) excluded: bool,
}

/// Read-only live capture metadata, never persisted. Mirrors `CapturedAssignment`
/// in `src/workspace/api.ts`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub(super) enum CapturedAssignment {
    // Only the macOS manager reads live membership.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    Managed {
        desk: String,
        order: usize,
    },
    Skipped {
        reason: String,
    },
}

impl CapturedAssignment {
    fn unsupported() -> Self {
        Self::Skipped {
            reason: "Workspace and order capture is only available with the macOS window manager."
                .into(),
        }
    }
}

/// The windows open now, or why they cannot be read.
///
/// Mirrors `OpenWindows` in `src/workspace/api.ts`.
#[derive(Debug, Serialize)]
pub(super) struct OpenWindows {
    pub(super) available: bool,
    pub(super) reason: Option<String>,
    pub(super) displays: Vec<Display>,
    pub(super) windows: Vec<OpenWindow>,
}

impl OpenWindows {
    fn unavailable(reason: impl Into<String>) -> Self {
        Self {
            available: false,
            reason: Some(reason.into()),
            displays: Vec::new(),
            windows: Vec::new(),
        }
    }
}

/// Mirrors `LayoutOutcome` in `src/workspace/api.ts`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub(super) enum LayoutOutcome {
    Restored { message: String },
    Partial { message: String },
    Unavailable { message: String },
    Failed { message: String },
}

#[cfg_attr(not(target_os = "linux"), allow(clippy::missing_const_for_fn))]
pub(super) fn wayland() -> bool {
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

pub(super) fn inspect(app: &AppHandle) -> Displays {
    let wayland = wayland();
    if wayland {
        return Displays {
            platform: Platform::current(),
            displays: Vec::new(),
            wayland,
            unavailable: Some(WAYLAND_GUIDANCE.into()),
        };
    }
    let result = Desktop::open(app).and_then(|desktop| {
        let displays = desktop.displays()?;
        Ok((displays, desktop.check_access().err()))
    });
    let (displays, unavailable) = match result {
        Ok(result) => result,
        Err(reason) => (Vec::new(), Some(reason)),
    };
    Displays {
        platform: Platform::current(),
        displays,
        wayland,
        unavailable,
    }
}

/// Reads the windows of running apps, so a profile can start from what is
/// open. Blocks for up to a few seconds; call it from a worker.
pub(super) fn open_windows(app: &AppHandle, tiling: &crate::tiling::TilingConfig) -> OpenWindows {
    if wayland() {
        return OpenWindows::unavailable(WAYLAND_CAPTURE);
    }
    let read = || {
        let desktop = Desktop::open(app)?;
        desktop.check_access()?;
        let displays = desktop.displays()?;
        let running = desktop.running_apps();
        let windows = capture(
            &desktop,
            &displays,
            running,
            |handle| desktop.window_key(handle),
            Instant::now() + CAPTURE_TIME,
            Platform::current(),
            tiling,
        );
        Ok::<_, String>(OpenWindows {
            available: true,
            reason: None,
            displays,
            windows,
        })
    };
    read().unwrap_or_else(OpenWindows::unavailable)
}

/// Lists each running app's windows through [`WindowAccess::windows`], the
/// same lookup a restore uses, so every captured window is found again.
/// `key` names a window uniquely and leaves out any that is not a normal,
/// visible top-level window. Stops listing apps at `deadline`.
pub(super) fn capture<D: WindowAccess>(
    desktop: &D,
    displays: &[Display],
    mut running: Vec<RunningApp>,
    key: impl Fn(&D::Handle) -> Option<String>,
    deadline: Instant,
    platform: Platform,
    tiling: &crate::tiling::TilingConfig,
) -> Vec<OpenWindow> {
    running.sort_by(|left, right| {
        left.name
            .to_lowercase()
            .cmp(&right.name.to_lowercase())
            .then_with(|| left.name.cmp(&right.name))
    });
    let mut apps_seen = HashSet::new();
    running.retain(|running| apps_seen.insert(apps::identity_key(&running.app)));
    let mut windows_seen = HashSet::new();
    // Keys can be built from handle addresses (macOS), so every counted
    // handle stays alive until the capture ends and no address is reused.
    let mut kept = Vec::new();
    let mut found = Vec::new();
    for running in running.iter().take(MAX_CAPTURED_APPS) {
        if Instant::now() >= deadline {
            break;
        }
        // An app that is busy or closing is left out rather than failing
        // the whole capture.
        let Ok(windows) = desktop.windows(&running.app) else {
            continue;
        };
        for window in windows {
            if window.frame.width <= 0 || window.frame.height <= 0 {
                continue;
            }
            let Some(key) = key(&window.handle) else {
                continue;
            };
            if !windows_seen.insert(key) {
                continue;
            }
            let mut identity = desktop.window_identity(&window.handle, &running.app);
            if identity.app_name.is_none() && platform == Platform::Macos {
                identity.app_name = Some(running.name.clone());
            }
            let excluded = is_app_excluded(tiling, platform, &running.app, &identity);
            // A window parked off-screen on an inactive workspace is placed
            // by its logical frame, never by where it is parked.
            let (assignment, logical) = if excluded {
                (
                    CapturedAssignment::Skipped {
                        reason: EXCLUDED_PLACEMENT.into(),
                    },
                    None,
                )
            } else {
                desktop.capture_assignment(&window.handle)
            };
            let frame = logical.unwrap_or(window.frame);
            kept.push(window.handle);
            let Some((display, _)) = target_display(displays, "", frame) else {
                continue;
            };
            found.push(OpenWindow {
                id: format!("window-{}", found.len() + 1),
                app: running.app.clone(),
                app_name: running.name.clone(),
                title: window.title,
                display_id: display.id.clone(),
                rect: relative_rect(display.work_area, frame),
                assignment,
                excluded,
            });
        }
    }
    found
}

/// `frame` in whole percent of `area`: sizes 1–100 and offsets 0–100, with
/// the offset clamped so the window stays inside the area, as a restore
/// would place it.
pub(super) fn relative_rect(area: Rect, frame: Rect) -> RelativeRect {
    let percent = |part: i64, whole: i32| -> i64 {
        let whole = i64::from(whole.max(1));
        // Round half away from zero, for negative offsets too.
        let scaled = part * 100;
        if scaled >= 0 {
            (scaled + whole / 2) / whole
        } else {
            (scaled - whole / 2) / whole
        }
    };
    let width = percent(i64::from(frame.width), area.width).clamp(1, 100);
    let height = percent(i64::from(frame.height), area.height).clamp(1, 100);
    let x = percent(i64::from(frame.x) - i64::from(area.x), area.width).clamp(0, 100 - width);
    let y = percent(i64::from(frame.y) - i64::from(area.y), area.height).clamp(0, 100 - height);
    // Each value is clamped to 0..=100 above.
    RelativeRect {
        x: x as u8,
        y: y as u8,
        width: width as u8,
        height: height as u8,
    }
}

/// Finds saved selectors that could match the same window. Keep them editable,
/// but skip them when opening, inspecting or restoring a bench.
pub(super) fn ambiguous_placements(profile: &Profile, layout: &SavedLayout) -> HashSet<String> {
    let mut seen: Vec<(&Placement, &AppId)> = Vec::new();
    let mut ambiguous = HashSet::new();
    for placement in &layout.placements {
        let Some(Target::App { app }) = profile
            .items
            .iter()
            .find(|item| item.id == placement.item_id)
            .map(|item| item.targets.for_platform(layout.platform))
        else {
            continue;
        };
        let title = placement.title.trim();
        for (other, other_app) in &seen {
            if apps::same_identity(other_app, app)
                && (title.is_empty()
                    || other.title.trim().is_empty()
                    || title == other.title.trim())
            {
                ambiguous.insert(other.id.clone());
                ambiguous.insert(placement.id.clone());
            }
        }
        seen.push((placement, app));
    }
    ambiguous
}

pub(super) fn validate(profile: &Profile) -> Result<(), String> {
    if let Some(command) = &profile.wayland_command {
        Target::Command {
            command: command.clone(),
        }
        .validate(Platform::Linux)
        .map_err(|error| format!("Wayland command. {error}"))?;
    }
    let mut topologies = Vec::new();
    for layout in &profile.layouts {
        if layout
            .displays
            .iter()
            .any(|id| id.is_empty() || id.trim() != id)
        {
            return Err("Each display setup needs a distinct set of displays.".into());
        }
        let topology = display_set(layout.displays.iter().map(String::as_str));
        if topology.is_empty()
            || topology.len() != layout.displays.len()
            || topologies.contains(&(layout.platform, topology.clone()))
        {
            return Err("Each display setup needs a distinct set of displays.".into());
        }
        topologies.push((layout.platform, topology));
        let mut ids = HashSet::new();
        for placement in &layout.placements {
            if placement.id.trim().is_empty() || !ids.insert(&placement.id) {
                return Err("Each window placement needs a unique ID.".into());
            }
            if !profile.items.iter().any(|item| {
                item.id == placement.item_id
                    && matches!(
                        item.targets.for_platform(layout.platform),
                        Target::App { .. }
                    )
            }) {
                return Err("Each placement needs a bench application on its platform.".into());
            }
            if !layout.displays.contains(&placement.display_id) {
                return Err("Choose a display from this setup for each placement.".into());
            }
            if placement
                .desk
                .as_deref()
                .is_some_and(|desk| desk.trim().is_empty())
            {
                return Err("Enter a workspace name for the placement, or omit it.".into());
            }
            let rect = placement.rect;
            if rect.width == 0
                || rect.height == 0
                || [rect.x, rect.y, rect.width, rect.height]
                    .iter()
                    .any(|value| *value > 100)
            {
                return Err("Placement offsets must be 0–100% and sizes must be 1–100%.".into());
            }
        }
    }
    Ok(())
}

fn display_set<'a>(ids: impl Iterator<Item = &'a str>) -> HashSet<&'a str> {
    ids.collect()
}

/// Gives exact setups priority, then uses the uniquely closest saved setup by
/// symmetric difference. Ties are reported so arbitrary windows aren't moved.
pub(super) fn select<'a>(
    layouts: &'a [SavedLayout],
    platform: Platform,
    displays: &[Display],
) -> Result<Option<(&'a SavedLayout, bool)>, String> {
    let current = display_set(displays.iter().map(|display| display.id.as_str()));
    let mut ranked = layouts
        .iter()
        .filter(|layout| layout.platform == platform)
        .map(|layout| {
            let saved = display_set(layout.displays.iter().map(String::as_str));
            (current.symmetric_difference(&saved).count(), layout)
        })
        .collect::<Vec<_>>();
    ranked.sort_by_key(|(distance, _)| *distance);
    match ranked.as_slice() {
        [(first, _), (second, _), ..] if first == second => Err(
            "Multiple saved layouts match this display setup equally. Add a layout for the connected displays."
                .into(),
        ),
        [(distance, layout), ..] => Ok(Some((*layout, *distance == 0))),
        [] => Ok(None),
    }
}

impl Rect {
    #[cfg_attr(not(any(target_os = "windows", target_os = "macos")), allow(dead_code))]
    pub(super) fn from_edges(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            x: left,
            y: top,
            width: right.saturating_sub(left),
            height: bottom.saturating_sub(top),
        }
    }

    pub(super) fn intersection(self, other: Self) -> Option<Self> {
        let right = i64::from(self.x) + i64::from(self.width);
        let bottom = i64::from(self.y) + i64::from(self.height);
        let other_right = i64::from(other.x) + i64::from(other.width);
        let other_bottom = i64::from(other.y) + i64::from(other.height);
        let left = i64::from(self.x).max(i64::from(other.x));
        let top = i64::from(self.y).max(i64::from(other.y));
        let width = right.min(other_right) - left;
        let height = bottom.min(other_bottom) - top;
        if width > 0 && height > 0 {
            Some(Self {
                x: left as i32,
                y: top as i32,
                width: width.min(i64::from(i32::MAX)) as i32,
                height: height.min(i64::from(i32::MAX)) as i32,
            })
        } else {
            None
        }
    }

    fn area(self) -> i64 {
        i64::from(self.width.max(0)) * i64::from(self.height.max(0))
    }

    pub(super) fn scaled(self, fraction: RelativeRect) -> Self {
        let available_w = self.width.max(1);
        let available_h = self.height.max(1);
        let percent = |available: i32, portion: u8| {
            ((i64::from(available) * i64::from(portion) + 50) / 100) as i32
        };
        let width = percent(available_w, fraction.width).clamp(1, available_w);
        let height = percent(available_h, fraction.height).clamp(1, available_h);
        Self {
            x: self
                .x
                .saturating_add(percent(available_w, fraction.x).clamp(0, available_w - width)),
            y: self
                .y
                .saturating_add(percent(available_h, fraction.y).clamp(0, available_h - height)),
            width,
            height,
        }
    }

    pub(super) fn near(self, other: Self, tolerance: u32) -> bool {
        self.x.abs_diff(other.x) <= tolerance
            && self.y.abs_diff(other.y) <= tolerance
            && self.width.abs_diff(other.width) <= tolerance
            && self.height.abs_diff(other.height) <= tolerance
    }
}

pub(super) struct Window<T> {
    pub(super) handle: T,
    pub(super) title: String,
    pub(super) frame: Rect,
}

pub(super) trait WindowAccess {
    /// Reads membership without registering or moving this window, with the
    /// logical frame of a window the manager parked off-screen.
    fn capture_assignment(&self, _: &Self::Handle) -> (CapturedAssignment, Option<Rect>) {
        (CapturedAssignment::unsupported(), None)
    }
    type Handle;
    fn windows(&self, app: &AppId) -> Result<Vec<Window<Self::Handle>>, String>;
    fn place(&self, window: &Self::Handle, app: &AppId, rect: Rect) -> Result<(), String>;
    fn focus(&self, _window: &Self::Handle, _app: &AppId) -> Result<(), String> {
        Ok(())
    }
    fn send_to_desk(&self, _window: &Self::Handle, desk: &str) -> Result<(), String> {
        Err(unsupported_desk_note(Some(desk)).unwrap())
    }
    fn place_bench_frame(
        &self,
        window: &Self::Handle,
        app: &AppId,
        rect: Rect,
    ) -> Result<(), String> {
        self.place(window, app, rect)
    }
    fn select_desk(&self, desk: &str) -> Result<(), String> {
        Err(format!(
            "Landing workspace '{desk}' is not supported on this platform."
        ))
    }
    /// Places a slot and returns any reason its Workspace target was not used.
    fn place_slot(
        &self,
        window: &Self::Handle,
        app: &AppId,
        rect: Rect,
        desk: Option<&str>,
    ) -> Result<Option<String>, String> {
        self.place(window, app, rect)?;
        Ok(self.desk_note(desk))
    }
    fn desk_note(&self, desk: Option<&str>) -> Option<String> {
        unsupported_desk_note(desk)
    }
    fn routes_desks(&self) -> bool {
        false
    }
    fn app_identity(&self, _app: &AppId) -> WindowIdentity {
        WindowIdentity::default()
    }
    fn window_identity(&self, _window: &Self::Handle, _app: &AppId) -> WindowIdentity {
        WindowIdentity::default()
    }
}

/// Only Switch and session Reapply route slots. Launch and explicit Restore
/// retain their per-monitor recipe behaviour on every platform.
pub(super) struct BenchDesktop<D> {
    pub desktop: D,
    pub routing: bool,
}

impl<D: WindowAccess> WindowAccess for BenchDesktop<D> {
    type Handle = D::Handle;
    fn windows(&self, app: &AppId) -> Result<Vec<Window<Self::Handle>>, String> {
        self.desktop.windows(app)
    }
    fn place(&self, window: &Self::Handle, app: &AppId, rect: Rect) -> Result<(), String> {
        self.desktop.place(window, app, rect)
    }
    fn focus(&self, window: &Self::Handle, app: &AppId) -> Result<(), String> {
        self.desktop.focus(window, app)
    }
    fn select_desk(&self, desk: &str) -> Result<(), String> {
        self.desktop.select_desk(desk)
    }
    fn app_identity(&self, app: &AppId) -> WindowIdentity {
        self.desktop.app_identity(app)
    }
    fn window_identity(&self, window: &Self::Handle, app: &AppId) -> WindowIdentity {
        self.desktop.window_identity(window, app)
    }
    fn desk_note(&self, desk: Option<&str>) -> Option<String> {
        if self.routing && self.desktop.routes_desks() {
            None
        } else {
            self.desktop.desk_note(desk)
        }
    }
    fn place_slot(
        &self,
        window: &Self::Handle,
        app: &AppId,
        rect: Rect,
        desk: Option<&str>,
    ) -> Result<Option<String>, String> {
        if self.routing
            && let Some(desk) = desk.map(str::trim).filter(|d| !d.is_empty())
        {
            match self.desktop.send_to_desk(window, desk) {
                Ok(()) => return Ok(None),
                Err(reason) => {
                    self.desktop.place_bench_frame(window, app, rect)?;
                    return Ok(Some(format!("Workspace '{desk}' unchanged: {reason}")));
                }
            }
        }
        if self.routing && self.desktop.routes_desks() {
            self.desktop.place_bench_frame(window, app, rect)?;
            return Ok(None);
        }
        self.desktop.place_slot(window, app, rect, desk)
    }
}

fn target_display<'a>(
    displays: &'a [Display],
    id: &str,
    window: Rect,
) -> Option<(&'a Display, bool)> {
    let usable = || {
        displays
            .iter()
            .filter(|display| display.work_area.width > 0 && display.work_area.height > 0)
    };
    if let Some(display) = usable().find(|display| display.id == id) {
        return Some((display, false));
    }
    let centre_x = i64::from(window.x) + i64::from(window.width) / 2;
    let centre_y = i64::from(window.y) + i64::from(window.height) / 2;
    let fallback = usable()
        .find(|display| {
            let area = display.work_area;
            let x = i64::from(area.x);
            let y = i64::from(area.y);
            (x..x + i64::from(area.width)).contains(&centre_x)
                && (y..y + i64::from(area.height)).contains(&centre_y)
        })
        .or_else(|| {
            usable()
                .filter_map(|display| {
                    display
                        .work_area
                        .intersection(window)
                        .map(|overlap| (overlap.area(), display))
                })
                .max_by_key(|(area, _)| *area)
                .map(|(_, display)| display)
        })
        .or_else(|| usable().find(|display| display.primary))
        .or_else(|| usable().next());
    fallback.map(|display| (display, true))
}

fn match_window_index<T>(windows: &[Window<T>], title: &str) -> Result<Option<usize>, String> {
    let mut matches = windows
        .iter()
        .enumerate()
        .filter(|(_, window)| title.is_empty() || window.title == title)
        .map(|(index, _)| index);
    let first = matches.next();
    if matches.next().is_some() {
        return Err("Several windows match. Set a unique, exact window title in the bench.".into());
    }
    Ok(first)
}

pub(super) fn unsupported_desk_note(desk: Option<&str>) -> Option<String> {
    let desk = desk.map(str::trim).filter(|name| !name.is_empty())?;
    Some(format!(
        "Workspace target '{desk}' is not supported on this platform."
    ))
}

/// Mirrors `PlacementResult` in `src/workspace/api.ts`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub(super) enum PlacementResult {
    Restored { message: String },
    Preserved { message: String },
    Fallback { message: String },
    Skipped { message: String },
}

impl PlacementResult {
    pub(super) fn preserved(message: impl Into<String>) -> Self {
        Self::Preserved {
            message: message.into(),
        }
    }

    pub(super) fn skipped(message: impl Into<String>) -> Self {
        Self::Skipped {
            message: message.into(),
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn restore_on_with_focus<D: WindowAccess>(
    desktop: &D,
    displays: &[Display],
    app: &AppId,
    placements: &[&Placement],
    waiting: bool,
    platform: Platform,
    tiling: &crate::tiling::TilingConfig,
    check: impl Fn() -> Result<(), String>,
) -> (Vec<PlacementResult>, Option<D::Handle>) {
    restore_with_focus(
        desktop,
        app,
        placements,
        Ok(displays.to_vec()),
        if waiting { WINDOW_WAIT } else { Duration::ZERO },
        POLL,
        platform,
        tiling,
        check,
    )
}

#[cfg(test)]
pub(super) fn restore_with(
    desktop: &impl WindowAccess,
    app: &AppId,
    placements: &[&Placement],
    displays: Result<Vec<Display>, String>,
    wait: Duration,
    poll: Duration,
    check: impl Fn() -> Result<(), String>,
) -> Vec<PlacementResult> {
    restore_with_focus(
        desktop,
        app,
        placements,
        displays,
        wait,
        poll,
        Platform::Linux,
        &crate::tiling::TilingConfig::default(),
        check,
    )
    .0
}

#[allow(clippy::too_many_arguments)]
pub(super) fn restore_with_focus<D: WindowAccess>(
    desktop: &D,
    app: &AppId,
    placements: &[&Placement],
    displays: Result<Vec<Display>, String>,
    wait: Duration,
    poll: Duration,
    platform: Platform,
    tiling: &crate::tiling::TilingConfig,
    check: impl Fn() -> Result<(), String>,
) -> (Vec<PlacementResult>, Option<D::Handle>) {
    if let Err(reason) = check() {
        return (
            placements
                .iter()
                .map(|_| PlacementResult::skipped(reason.clone()))
                .collect(),
            None,
        );
    }
    if is_app_excluded(tiling, platform, app, &desktop.app_identity(app)) {
        return (
            placements
                .iter()
                .map(|_| PlacementResult::skipped(EXCLUDED_PLACEMENT))
                .collect(),
            None,
        );
    }
    let mut focus_index = None;
    let mut windows_out: Option<Vec<Window<D::Handle>>> = None;
    let restore_all = || {
        let displays = displays?;
        let deadline = Instant::now() + wait;
        let windows = loop {
            check()?;
            // A starting app can fail to list its windows; that counts as
            // "not ready yet" until the deadline, when the error is reported.
            let listing = desktop.windows(app);
            let ready = listing.as_ref().is_ok_and(|windows| {
                !placements.iter().any(|placement| {
                    match_window_index(windows, placement.title.trim())
                        .is_ok_and(|window| window.is_none())
                })
            });
            if ready || Instant::now() >= deadline {
                break listing?;
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if !remaining.is_zero() {
                thread::sleep(poll.min(remaining));
            }
        };
        let results: Vec<PlacementResult> = placements
            .iter()
            .map(|placement| {
                let mut place = || {
                    let idx = match_window_index(&windows, placement.title.trim())?.ok_or(
                        "No matching window was found. Check the application ID and exact window title.",
                    )?;
                    let window = &windows[idx];
                    if is_app_excluded(
                        tiling,
                        platform,
                        app,
                        &desktop.window_identity(&window.handle, app),
                    ) {
                        return Ok(PlacementResult::skipped(EXCLUDED_PLACEMENT));
                    }
                    let (display, fallback) =
                        target_display(&displays, &placement.display_id, window.frame)
                            .ok_or("No display work area is available.")?;
                    check()?;
                    let desk_note = desktop.place_slot(
                        &window.handle,
                        app,
                        display.work_area.scaled(placement.rect),
                        placement.desk.as_deref(),
                    )?;
                    if focus_index.is_none() {
                        focus_index = Some(idx);
                    }
                    let routed = placement.desk.is_some() && desk_note.is_none();
                    let mut message = if routed {
                        format!("Window joined workspace '{}'.", placement.desk.as_deref().unwrap().trim())
                    } else if fallback {
                        format!(
                            "Saved display disconnected. Window restored on {}.",
                            display.name
                        )
                    } else {
                        format!("Window restored on {}.", display.name)
                    };
                    let desk_fallback = desk_note.is_some();
                    if let Some(note) = desk_note {
                        message.push(' ');
                        message.push_str(&note);
                    }
                    Ok::<_, String>(if (!routed && fallback) || desk_fallback {
                        PlacementResult::Fallback { message }
                    } else {
                        PlacementResult::Restored { message }
                    })
                };
                place().unwrap_or_else(PlacementResult::skipped)
            })
            .collect();
        windows_out = Some(windows);
        Ok::<_, String>(results)
    };
    match restore_all() {
        Ok(results) => {
            let focus = focus_index
                .and_then(|idx| windows_out.map(|mut list| list.swap_remove(idx).handle));
            (results, focus)
        }
        Err(reason) => (
            placements
                .iter()
                .map(|_| PlacementResult::skipped(reason.clone()))
                .collect(),
            None,
        ),
    }
}

/// Inspects an already-running app's open windows during a warm bench switch
/// without moving, resizing or opening windows, reporting missing or ambiguous
/// slots.
pub(super) fn inspect_existing_on<D: WindowAccess>(
    desktop: &D,
    app: &AppId,
    placements: &[&Placement],
    platform: Platform,
    tiling: &crate::tiling::TilingConfig,
    check: impl Fn() -> Result<(), String>,
) -> (Vec<PlacementResult>, Option<D::Handle>) {
    if let Err(reason) = check() {
        return (
            placements
                .iter()
                .map(|_| PlacementResult::skipped(reason.clone()))
                .collect(),
            None,
        );
    }
    if is_app_excluded(tiling, platform, app, &desktop.app_identity(app)) {
        return (
            placements
                .iter()
                .map(|_| PlacementResult::skipped(EXCLUDED_PLACEMENT))
                .collect(),
            None,
        );
    }
    let mut windows = match desktop.windows(app) {
        Ok(windows) => windows,
        Err(reason) => {
            return (
                placements
                    .iter()
                    .map(|_| PlacementResult::skipped(reason.clone()))
                    .collect(),
                None,
            );
        }
    };
    let mut focus_index = None;
    let results = placements
        .iter()
        .map(|placement| match match_window_index(&windows, placement.title.trim()) {
            Ok(Some(idx)) => {
                if is_app_excluded(
                    tiling,
                    platform,
                    app,
                    &desktop.window_identity(&windows[idx].handle, app),
                ) {
                    return PlacementResult::skipped(EXCLUDED_PLACEMENT);
                }
                if focus_index.is_none() {
                    focus_index = Some(idx);
                }
                let mut message = "Kept existing window.".to_owned();
                if let Some(note) = desktop.desk_note(placement.desk.as_deref()) {
                    message.push(' ');
                    message.push_str(&note);
                }
                PlacementResult::preserved(message)
            }
            Ok(None) => PlacementResult::skipped(
                "Application is running, but no matching window is open. Open the window or check the exact window title.",
            ),
            Err(reason) => PlacementResult::skipped(reason),
        })
        .collect();
    let focus = focus_index.map(|idx| windows.swap_remove(idx).handle);
    (results, focus)
}

pub(super) fn summarize_placements(
    results: &[PlacementResult],
    exact_topology: bool,
) -> Option<LayoutOutcome> {
    if results.is_empty() {
        return None;
    }
    let mut restored = 0usize;
    let mut preserved = 0usize;
    let mut fallback = 0usize;
    let mut skipped = 0usize;
    for result in results {
        match result {
            PlacementResult::Restored { .. } => restored += 1,
            PlacementResult::Preserved { .. } => preserved += 1,
            PlacementResult::Fallback { .. } => fallback += 1,
            PlacementResult::Skipped { .. } => skipped += 1,
        }
    }
    if fallback == 0 && skipped == 0 && preserved == 0 && exact_topology {
        let noun = if restored == 1 { "window" } else { "windows" };
        return Some(LayoutOutcome::Restored {
            message: format!("Restored {restored} {noun}."),
        });
    }
    if restored == 0 && fallback == 0 && skipped == 0 && exact_topology {
        let noun = if preserved == 1 { "window" } else { "windows" };
        return Some(LayoutOutcome::Restored {
            message: format!("Kept {preserved} existing {noun}."),
        });
    }
    if fallback == 0 && skipped == 0 && exact_topology {
        let new_noun = if restored == 1 { "window" } else { "windows" };
        let kept_noun = if preserved == 1 { "window" } else { "windows" };
        return Some(LayoutOutcome::Restored {
            message: format!(
                "Placed {restored} new {new_noun} and kept {preserved} existing {kept_noun}."
            ),
        });
    }
    if restored == 0 && preserved == 0 && fallback == 0 {
        let noun = if skipped == 1 {
            "placement"
        } else {
            "placements"
        };
        return Some(LayoutOutcome::Unavailable {
            message: format!("No windows were moved ({skipped} {noun} skipped)."),
        });
    }
    let mut parts = Vec::new();
    if restored > 0 {
        parts.push(format!("{restored} restored"));
    }
    if preserved > 0 {
        parts.push(format!("{preserved} preserved"));
    }
    if fallback > 0 {
        parts.push(format!("{fallback} on a fallback display"));
    }
    if skipped > 0 {
        parts.push(format!("{skipped} skipped"));
    }
    let prefix = if exact_topology {
        "Layout restored partially"
    } else {
        "Closest saved layout restored partially"
    };
    Some(LayoutOutcome::Partial {
        message: format!("{prefix}: {}.", parts.join(", ")),
    })
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use super::*;

    #[test]
    fn excluded_apps_mark_only_apps_this_computer_excludes() {
        let (excluded, other, rule) = match Platform::current() {
            Platform::Macos => (
                AppId::BundleId {
                    id: "org.nimble.FakeExcluded".into(),
                },
                AppId::BundleId {
                    id: "org.nimble.FakeManaged".into(),
                },
                serde_json::json!({"bundleId": "org.nimble.FakeExcluded"}),
            ),
            Platform::Windows => (
                AppId::Exe {
                    path: "C:\\Tools\\FakeExcluded.exe".into(),
                },
                AppId::Exe {
                    path: "C:\\Tools\\FakeManaged.exe".into(),
                },
                serde_json::json!({"exe": "FakeExcluded.exe"}),
            ),
            Platform::Linux => (
                AppId::DesktopId {
                    id: "org.nimble.FakeExcluded".into(),
                },
                AppId::DesktopId {
                    id: "org.nimble.FakeManaged".into(),
                },
                serde_json::json!({"desktopId": "org.nimble.FakeExcluded"}),
            ),
        };
        let tiling = crate::tiling::TilingConfig::from_namespace(Some(&serde_json::json!({
            "exclude": [rule]
        })))
        .unwrap();
        assert_eq!(
            excluded_apps(&[excluded.clone(), other.clone()], &tiling),
            [true, false]
        );
        assert_eq!(
            excluded_apps(&[excluded, other], &crate::tiling::TilingConfig::default()),
            [false, false]
        );
    }

    use crate::runtime::action::{Action, CommandMode, CommandSpec, PlatformTargets};

    fn display(
        id: &str,
        name: &str,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        primary: bool,
    ) -> Display {
        Display {
            id: id.into(),
            name: name.into(),
            work_area: Rect {
                x,
                y,
                width,
                height,
            },
            primary,
            #[cfg(target_os = "macos")]
            app_kit: None,
        }
    }

    fn rect(x: u8, y: u8, width: u8, height: u8) -> RelativeRect {
        RelativeRect {
            x,
            y,
            width,
            height,
        }
    }

    fn placement(
        id: &str,
        item_id: &str,
        title: &str,
        display_id: &str,
        area: RelativeRect,
    ) -> Placement {
        Placement {
            id: id.into(),
            item_id: item_id.into(),
            title: title.into(),
            display_id: display_id.into(),
            rect: area,
            desk: None,
        }
    }

    fn sample_profile() -> Profile {
        Profile {
            id: "work".into(),
            name: "Work".into(),
            items: vec![
                Action {
                    id: "editor".into(),
                    label: "Editor".into(),
                    targets: PlatformTargets {
                        linux: Target::App {
                            app: AppId::DesktopId {
                                id: "org.example.Editor".into(),
                            },
                        },
                        macos: Target::App {
                            app: AppId::BundleId {
                                id: "com.example.Editor".into(),
                            },
                        },
                        windows: Target::Unavailable,
                    },
                },
                Action {
                    id: "docs".into(),
                    label: "Docs".into(),
                    targets: PlatformTargets {
                        linux: Target::Url {
                            url: "https://example.com".into(),
                        },
                        ..PlatformTargets::default()
                    },
                },
            ],
            layouts: vec![SavedLayout {
                platform: Platform::Linux,
                displays: vec!["DP-1".into(), "HDMI-1".into()],
                display_names: BTreeMap::from([
                    ("DP-1".into(), "Desk Monitor".into()),
                    ("HDMI-1".into(), "Side Monitor".into()),
                ]),
                placements: vec![placement("p1", "editor", "", "DP-1", rect(0, 0, 50, 100))],
            }],
            wayland_command: None,
            color: None,
            glyph: None,
            landing_desk: None,
            rerun_on_switch: Vec::new(),
        }
    }

    struct FakeDesktop {
        snapshots: RefCell<Vec<Result<Vec<Window<u32>>, String>>>,
        placed: RefCell<Vec<(u32, Rect)>>,
        place_error: RefCell<Option<String>>,
    }

    impl FakeDesktop {
        fn new(snapshots: Vec<Result<Vec<Window<u32>>, String>>) -> Self {
            Self {
                snapshots: RefCell::new(snapshots),
                placed: RefCell::new(Vec::new()),
                place_error: RefCell::new(None),
            }
        }
    }

    impl WindowAccess for FakeDesktop {
        type Handle = u32;

        fn windows(&self, _: &AppId) -> Result<Vec<Window<Self::Handle>>, String> {
            let mut queue = self.snapshots.borrow_mut();
            if queue.len() > 1 {
                queue.remove(0)
            } else {
                queue.first().cloned().unwrap_or_else(|| Ok(Vec::new()))
            }
        }

        fn place(&self, window: &Self::Handle, _: &AppId, rect: Rect) -> Result<(), String> {
            if let Some(error) = self.place_error.borrow().clone() {
                return Err(error);
            }
            self.placed.borrow_mut().push((*window, rect));
            Ok(())
        }
    }

    impl<T: Clone> Clone for Window<T> {
        fn clone(&self) -> Self {
            Self {
                handle: self.handle.clone(),
                title: self.title.clone(),
                frame: self.frame,
            }
        }
    }

    #[test]
    fn validates_topologies_selectors_rects_and_wayland_command() {
        let valid = sample_profile();
        assert!(validate(&valid).is_ok());

        let mut dup_topology = valid.clone();
        dup_topology.layouts.push(SavedLayout {
            platform: Platform::Linux,
            displays: vec!["HDMI-1".into(), "DP-1".into()],
            display_names: BTreeMap::new(),
            placements: Vec::new(),
        });
        assert!(
            validate(&dup_topology)
                .unwrap_err()
                .contains("distinct set")
        );

        let mut other_platform = valid.clone();
        other_platform.layouts.push(SavedLayout {
            platform: Platform::Macos,
            displays: vec!["DP-1".into(), "HDMI-1".into()],
            display_names: BTreeMap::new(),
            placements: vec![placement("p1", "editor", "", "DP-1", rect(0, 0, 100, 100))],
        });
        assert!(validate(&other_platform).is_ok());

        let mut non_app = valid.clone();
        non_app.layouts[0].placements[0].item_id = "docs".into();
        assert!(
            validate(&non_app)
                .unwrap_err()
                .contains("bench application")
        );

        let mut ambiguous_selectors = valid.clone();
        ambiguous_selectors.layouts[0].placements.push(placement(
            "p2",
            "editor",
            "Notes",
            "HDMI-1",
            rect(50, 0, 50, 100),
        ));
        assert!(validate(&ambiguous_selectors).is_ok());
        assert_eq!(
            ambiguous_placements(&ambiguous_selectors, &ambiguous_selectors.layouts[0]).len(),
            2
        );

        ambiguous_selectors.layouts[0].placements[0].title = "Code".into();
        assert!(validate(&ambiguous_selectors).is_ok());
        assert!(
            ambiguous_placements(&ambiguous_selectors, &ambiguous_selectors.layouts[0]).is_empty()
        );
        ambiguous_selectors.layouts[0].placements[0].title = " Notes ".into();
        assert_eq!(
            ambiguous_placements(&ambiguous_selectors, &ambiguous_selectors.layouts[0]).len(),
            2
        );

        let mut missing_display = valid.clone();
        missing_display.layouts[0].placements[0].display_id = "eDP-1".into();
        assert!(
            validate(&missing_display)
                .unwrap_err()
                .contains("from this setup")
        );

        let mut bad_rect = valid.clone();
        bad_rect.layouts[0].placements[0].rect = rect(0, 0, 0, 100);
        assert!(validate(&bad_rect).unwrap_err().contains("1–100%"));

        let mut padded_display = valid.clone();
        padded_display.layouts[0].displays[0] = " DP-1 ".into();
        assert!(
            validate(&padded_display)
                .unwrap_err()
                .contains("distinct set")
        );

        let mut bad_wayland = valid;
        bad_wayland.wayland_command = Some(CommandSpec {
            mode: CommandMode::Shell {
                script: "   ".into(),
            },
            cwd: None,
            env: Vec::new(),
            timeout_ms: 1000,
            max_output_bytes: 1024,
        });
        assert!(
            validate(&bad_wayland)
                .unwrap_err()
                .contains("Wayland command")
        );
    }

    #[test]
    fn selects_exact_then_closest_topology_and_rejects_ties() {
        let single = SavedLayout {
            platform: Platform::Linux,
            displays: vec!["eDP-1".into()],
            display_names: BTreeMap::new(),
            placements: Vec::new(),
        };
        let dual = SavedLayout {
            platform: Platform::Linux,
            displays: vec!["eDP-1".into(), "DP-1".into()],
            display_names: BTreeMap::new(),
            placements: Vec::new(),
        };
        let triple = SavedLayout {
            platform: Platform::Linux,
            displays: vec!["eDP-1".into(), "DP-1".into(), "HDMI-1".into()],
            display_names: BTreeMap::new(),
            placements: Vec::new(),
        };
        let layouts = vec![single, dual, triple];

        let exact = select(
            &layouts,
            Platform::Linux,
            &[
                display("eDP-1", "Laptop", 0, 0, 1440, 900, true),
                display("DP-1", "Desk", 1440, 0, 2560, 1440, false),
            ],
        )
        .unwrap()
        .unwrap();
        assert_eq!(exact.0.displays.len(), 2);
        assert!(exact.1);

        let closest = select(
            &layouts[1..],
            Platform::Linux,
            &[display("eDP-1", "Laptop", 0, 0, 1440, 900, true)],
        )
        .unwrap()
        .unwrap();
        assert_eq!(closest.0.displays.len(), 2);
        assert!(!closest.1);

        let pair = [layouts[0].clone(), layouts[2].clone()];
        let tied = select(
            &pair,
            Platform::Linux,
            &[
                display("eDP-1", "Laptop", 0, 0, 1440, 900, true),
                display("DP-1", "Desk", 1440, 0, 2560, 1440, false),
            ],
        );
        assert!(tied.unwrap_err().contains("equally"));

        assert!(
            select(
                &layouts,
                Platform::Macos,
                &[display("eDP-1", "Laptop", 0, 0, 1440, 900, true)]
            )
            .unwrap()
            .is_none()
        );
    }

    #[test]
    fn scales_work_areas_across_negative_origins_and_clamps_overflow() {
        let left_monitor = Rect {
            x: -1920,
            y: 32,
            width: 1920,
            height: 1048,
        };
        assert_eq!(
            left_monitor.scaled(rect(0, 0, 50, 100)),
            Rect {
                x: -1920,
                y: 32,
                width: 960,
                height: 1048,
            }
        );
        // Oversized offset+size stays strictly inside the work area.
        let clamped = left_monitor.scaled(rect(80, 90, 50, 40));
        assert_eq!(clamped.x + clamped.width, 0);
        assert_eq!(clamped.y + clamped.height, 32 + 1048);
        assert!(clamped.x >= left_monitor.x);
        assert!(clamped.y >= left_monitor.y);

        // HiDPI/scaled fractional work areas round cleanly without leaving bounds.
        let hidpi = Rect {
            x: 0,
            y: 25,
            width: 1512,
            height: 957,
        };
        let right_half = hidpi.scaled(rect(50, 0, 50, 100));
        assert_eq!(
            right_half,
            Rect {
                x: 756,
                y: 25,
                width: 756,
                height: 957
            }
        );
        assert!(right_half.near(
            Rect {
                x: 757,
                y: 24,
                width: 755,
                height: 958
            },
            2
        ));
        assert!(!right_half.near(
            Rect {
                x: 760,
                y: 25,
                width: 756,
                height: 957
            },
            2
        ));
    }

    #[test]
    fn waits_bounded_time_for_launched_windows_and_handles_timeouts() {
        let app = AppId::DesktopId {
            id: "org.example.Editor".into(),
        };
        let p = placement("p1", "editor", "Main", "DP-1", rect(0, 0, 50, 100));
        let displays = vec![display("DP-1", "Desk", 0, 0, 2000, 1000, true)];

        // Appears on the second poll.
        let appearing = FakeDesktop::new(vec![
            Ok(Vec::new()),
            Ok(vec![Window {
                handle: 42,
                title: "Main".into(),
                frame: Rect {
                    x: 10,
                    y: 10,
                    width: 800,
                    height: 600,
                },
            }]),
        ]);
        let results = restore_with(
            &appearing,
            &app,
            &[&p],
            Ok(displays.clone()),
            Duration::from_millis(80),
            Duration::from_millis(5),
            || Ok(()),
        );
        assert_eq!(
            results,
            vec![PlacementResult::Restored {
                message: "Window restored on Desk.".into()
            }]
        );
        assert_eq!(
            *appearing.placed.borrow(),
            vec![(
                42,
                Rect {
                    x: 0,
                    y: 0,
                    width: 1000,
                    height: 1000,
                }
            )]
        );

        // A listing error while the app starts is retried until the deadline.
        let starting = FakeDesktop::new(vec![
            Err("Accessibility could not read the application's windows (-25204).".into()),
            Ok(vec![Window {
                handle: 43,
                title: "Main".into(),
                frame: Rect {
                    x: 10,
                    y: 10,
                    width: 800,
                    height: 600,
                },
            }]),
        ]);
        let results = restore_with(
            &starting,
            &app,
            &[&p],
            Ok(displays.clone()),
            Duration::from_millis(80),
            Duration::from_millis(5),
            || Ok(()),
        );
        assert_eq!(
            results,
            vec![PlacementResult::Restored {
                message: "Window restored on Desk.".into()
            }]
        );
        assert_eq!(starting.placed.borrow().len(), 1);
        assert_eq!(starting.placed.borrow()[0].0, 43);

        // A listing error that persists past the deadline is reported.
        let broken = FakeDesktop::new(vec![Err("Window list failed.".into())]);
        let results = restore_with(
            &broken,
            &app,
            &[&p],
            Ok(displays.clone()),
            Duration::from_millis(20),
            Duration::from_millis(5),
            || Ok(()),
        );
        assert_eq!(
            results,
            vec![PlacementResult::Skipped {
                message: "Window list failed.".into()
            }]
        );

        // Times out cleanly when window never appears.
        let missing = FakeDesktop::new(vec![Ok(Vec::new())]);
        let start = Instant::now();
        let results = restore_with(
            &missing,
            &app,
            &[&p],
            Ok(displays),
            Duration::from_millis(25),
            Duration::from_millis(5),
            || Ok(()),
        );
        assert!(start.elapsed() < Duration::from_secs(1));
        assert!(matches!(
            results.as_slice(),
            [PlacementResult::Skipped { message }] if message.contains("No matching window")
        ));
        assert!(missing.placed.borrow().is_empty());
    }

    #[test]
    fn surfaces_ambiguous_matches_and_leaves_unrelated_windows_untouched() {
        let app = AppId::DesktopId {
            id: "org.example.Editor".into(),
        };
        let blank = placement("p1", "editor", "", "DP-1", rect(0, 0, 50, 100));
        let exact = placement("p2", "editor", "Docs", "DP-1", rect(50, 0, 50, 100));
        let displays = vec![display("DP-1", "Desk", 0, 0, 2000, 1000, true)];
        let desktop = FakeDesktop::new(vec![Ok(vec![
            Window {
                handle: 1,
                title: "Docs".into(),
                frame: Rect {
                    x: 0,
                    y: 0,
                    width: 500,
                    height: 500,
                },
            },
            Window {
                handle: 2,
                title: "Unrelated".into(),
                frame: Rect {
                    x: 500,
                    y: 0,
                    width: 500,
                    height: 500,
                },
            },
        ])]);

        let ambiguous = restore_with(
            &desktop,
            &app,
            &[&blank],
            Ok(displays.clone()),
            Duration::ZERO,
            Duration::from_millis(5),
            || Ok(()),
        );
        assert!(matches!(
            ambiguous.as_slice(),
            [PlacementResult::Skipped { message }] if message.contains("Several windows match")
        ));
        assert!(desktop.placed.borrow().is_empty());

        let exact_results = restore_with(
            &desktop,
            &app,
            &[&exact],
            Ok(displays),
            Duration::ZERO,
            Duration::from_millis(5),
            || Ok(()),
        );
        assert!(matches!(
            exact_results.as_slice(),
            [PlacementResult::Restored { .. }]
        ));
        assert_eq!(desktop.placed.borrow().len(), 1);
        assert_eq!(desktop.placed.borrow()[0].0, 1);
    }

    #[test]
    fn applies_current_display_and_primary_fallback_and_handles_adapter_failures() {
        let app = AppId::DesktopId {
            id: "org.example.Editor".into(),
        };
        let p = placement("p1", "editor", "", "MISSING", rect(0, 0, 50, 100));
        let displays = vec![
            display("eDP-1", "Laptop", 0, 0, 1440, 900, true),
            display("HDMI-1", "Side", 1440, 0, 1920, 1080, false),
        ];

        // Window sits on Side display -> falls back to Side display.
        let on_side = FakeDesktop::new(vec![Ok(vec![Window {
            handle: 7,
            title: "Main".into(),
            frame: Rect {
                x: 1600,
                y: 100,
                width: 800,
                height: 600,
            },
        }])]);
        let res = restore_with(
            &on_side,
            &app,
            &[&p],
            Ok(displays.clone()),
            Duration::ZERO,
            Duration::from_millis(5),
            || Ok(()),
        );
        assert_eq!(
            res,
            vec![PlacementResult::Fallback {
                message: "Saved display disconnected. Window restored on Side.".into()
            }]
        );
        assert_eq!(
            on_side.placed.borrow()[0].1,
            Rect {
                x: 1440,
                y: 0,
                width: 960,
                height: 1080
            }
        );

        // Window off-screen -> falls back to Primary display (Laptop).
        let offscreen = FakeDesktop::new(vec![Ok(vec![Window {
            handle: 8,
            title: "Main".into(),
            frame: Rect {
                x: -4000,
                y: -4000,
                width: 400,
                height: 400,
            },
        }])]);
        let res = restore_with(
            &offscreen,
            &app,
            &[&p],
            Ok(displays.clone()),
            Duration::ZERO,
            Duration::from_millis(5),
            || Ok(()),
        );
        assert_eq!(
            res,
            vec![PlacementResult::Fallback {
                message: "Saved display disconnected. Window restored on Laptop.".into()
            }]
        );

        // Adapter unavailable / permission denied.
        let denied = restore_with(
            &on_side,
            &app,
            &[&p],
            Err("Allow Nimble in Accessibility.".into()),
            Duration::ZERO,
            Duration::from_millis(5),
            || Ok(()),
        );
        assert_eq!(
            denied,
            vec![PlacementResult::Skipped {
                message: "Allow Nimble in Accessibility.".into()
            }]
        );

        // Place rejection (e.g. elevated/minimised window).
        *on_side.place_error.borrow_mut() = Some("Windows denied the window move.".into());
        let rejected = restore_with(
            &on_side,
            &app,
            &[&p],
            Ok(displays.clone()),
            Duration::ZERO,
            Duration::from_millis(5),
            || Ok(()),
        );
        assert_eq!(
            rejected,
            vec![PlacementResult::Skipped {
                message: "Windows denied the window move.".into()
            }]
        );

        // Check callback aborts bounded wait immediately (e.g. cancel/folder switch).
        let checks = Cell::new(0);
        let aborted = restore_with(
            &FakeDesktop::new(vec![Ok(Vec::new())]),
            &app,
            &[&p],
            Ok(displays),
            Duration::from_secs(4),
            Duration::from_millis(10),
            || {
                checks.set(checks.get() + 1);
                Err("Activation was cancelled.".into())
            },
        );
        assert_eq!(checks.get(), 1);
        assert_eq!(
            aborted,
            vec![PlacementResult::Skipped {
                message: "Activation was cancelled.".into()
            }]
        );
    }

    #[test]
    fn relative_rects_round_trip_through_scaling_and_clamp_offscreen_windows() {
        let area = Rect {
            x: -1920,
            y: 32,
            width: 1920,
            height: 1048,
        };
        let half = area.scaled(rect(50, 0, 50, 100));
        assert_eq!(relative_rect(area, half), rect(50, 0, 50, 100));
        let inset = area.scaled(rect(10, 20, 30, 40));
        assert_eq!(relative_rect(area, inset), rect(10, 20, 30, 40));
        // Partly off the work area: the size is kept and the offset clamped.
        let overhang = Rect {
            x: -200,
            y: -100,
            width: 960,
            height: 2000,
        };
        assert_eq!(relative_rect(area, overhang), rect(50, 0, 50, 100));
        let left = Rect {
            x: -2500,
            y: 32,
            width: 10,
            height: 10,
        };
        assert_eq!(relative_rect(area, left), rect(0, 0, 1, 1));
        let degenerate = Rect {
            width: 0,
            height: 0,
            ..area
        };
        assert_eq!(relative_rect(degenerate, half), rect(0, 0, 100, 100));
    }

    struct CaptureDesktop {
        windows: BTreeMap<String, Result<Vec<Window<u32>>, String>>,
        asked: RefCell<Vec<String>>,
    }

    impl WindowAccess for CaptureDesktop {
        type Handle = u32;

        fn windows(&self, app: &AppId) -> Result<Vec<Window<Self::Handle>>, String> {
            let AppId::DesktopId { id } = app else {
                return Err("wrong kind".into());
            };
            self.asked.borrow_mut().push(id.clone());
            self.windows
                .get(id)
                .cloned()
                .unwrap_or_else(|| Ok(Vec::new()))
        }

        fn place(&self, _: &Self::Handle, _: &AppId, _: Rect) -> Result<(), String> {
            unreachable!("a capture never moves windows")
        }
    }

    fn window(handle: u32, title: &str, x: i32, y: i32, width: i32, height: i32) -> Window<u32> {
        Window {
            handle,
            title: title.into(),
            frame: Rect {
                x,
                y,
                width,
                height,
            },
        }
    }

    fn running(id: &str, name: &str) -> RunningApp {
        RunningApp {
            app: AppId::DesktopId { id: id.into() },
            name: name.into(),
        }
    }

    #[test]
    fn captures_each_window_once_on_the_display_that_holds_it() {
        let displays = vec![
            display("DP-1", "Desk", 0, 0, 1000, 1000, true),
            display("HDMI-1", "Side", 1000, 0, 1000, 1000, false),
        ];
        let desktop = CaptureDesktop {
            windows: BTreeMap::from([
                (
                    "editor".to_string(),
                    Ok(vec![
                        window(1, "main.rs", 0, 0, 500, 1000),
                        window(2, "Find", 100, 100, 200, 100),
                        window(3, "Empty", 0, 0, 0, 0),
                    ]),
                ),
                ("busy".to_string(), Err("busy".into())),
                (
                    "browser".to_string(),
                    Ok(vec![
                        window(4, "Docs", 1250, 0, 750, 500),
                        // Also matched through another identity: listed once.
                        window(1, "main.rs", 0, 0, 500, 1000),
                    ]),
                ),
            ]),
            asked: RefCell::new(Vec::new()),
        };
        let windows = capture(
            &desktop,
            &displays,
            vec![
                running("editor", "Editor"),
                running("busy", "Busy"),
                running("browser", "browser"),
                running("editor.desktop", "Editor again"),
            ],
            // Window 2 is a dialog, not a normal window.
            |handle| (*handle != 2).then(|| handle.to_string()),
            Instant::now() + Duration::from_secs(5),
            Platform::Linux,
            &crate::tiling::TilingConfig::default(),
        );
        assert_eq!(*desktop.asked.borrow(), ["browser", "busy", "editor"]);
        assert_eq!(
            windows,
            [
                OpenWindow {
                    id: "window-1".into(),
                    app: AppId::DesktopId {
                        id: "browser".into()
                    },
                    app_name: "browser".into(),
                    title: "Docs".into(),
                    display_id: "HDMI-1".into(),
                    rect: rect(25, 0, 75, 50),
                    assignment: CapturedAssignment::unsupported(),
                    excluded: false,
                },
                OpenWindow {
                    id: "window-2".into(),
                    app: AppId::DesktopId {
                        id: "browser".into()
                    },
                    app_name: "browser".into(),
                    title: "main.rs".into(),
                    display_id: "DP-1".into(),
                    rect: rect(0, 0, 50, 100),
                    assignment: CapturedAssignment::unsupported(),
                    excluded: false,
                },
            ]
        );
        let late = capture(
            &desktop,
            &displays,
            vec![running("editor", "Editor")],
            |handle| Some(handle.to_string()),
            Instant::now(),
            Platform::Linux,
            &crate::tiling::TilingConfig::default(),
        );
        assert!(late.is_empty());
        let json = serde_json::to_value(&windows[0]).unwrap();
        assert_eq!(json["appName"], "browser");
        assert_eq!(json["displayId"], "HDMI-1");
        assert_eq!(json["app"]["kind"], "desktopId");
    }

    struct ParkedDesktop;

    impl WindowAccess for ParkedDesktop {
        type Handle = u32;

        fn capture_assignment(&self, handle: &Self::Handle) -> (CapturedAssignment, Option<Rect>) {
            let assignment = CapturedAssignment::Managed {
                desk: "Mail".into(),
                order: 0,
            };
            // Window 1 is parked; its logical frame is on the side display.
            let logical = (*handle == 1).then_some(Rect {
                x: 1500,
                y: 0,
                width: 500,
                height: 500,
            });
            (assignment, logical)
        }

        fn windows(&self, _: &AppId) -> Result<Vec<Window<Self::Handle>>, String> {
            Ok(vec![
                // Parked entirely left of the leftmost display.
                window(1, "Inbox", -2500, 0, 500, 500),
                window(2, "Draft", 250, 250, 500, 500),
            ])
        }

        fn place(&self, _: &Self::Handle, _: &AppId, _: Rect) -> Result<(), String> {
            unreachable!("a capture never moves windows")
        }
    }

    #[test]
    fn captures_a_parked_window_by_its_logical_frame() {
        let displays = vec![
            display("DP-1", "Desk", 0, 0, 1000, 1000, true),
            display("HDMI-1", "Side", 1000, 0, 1000, 1000, false),
        ];
        let windows = capture(
            &ParkedDesktop,
            &displays,
            vec![running("mail", "Mail")],
            |handle| Some(handle.to_string()),
            Instant::now() + Duration::from_secs(5),
            Platform::Linux,
            &crate::tiling::TilingConfig::default(),
        );
        assert_eq!(windows[0].title, "Inbox");
        assert_eq!(windows[0].display_id, "HDMI-1");
        assert_eq!(windows[0].rect, rect(50, 0, 50, 50));
        assert_eq!(windows[1].display_id, "DP-1");
        assert_eq!(windows[1].rect, rect(25, 25, 50, 50));
    }

    #[test]
    fn summarizes_restored_partial_and_unavailable_outcomes() {
        assert_eq!(summarize_placements(&[], true), None);
        assert_eq!(
            summarize_placements(
                &[PlacementResult::Restored {
                    message: "ok".into()
                }],
                true
            ),
            Some(LayoutOutcome::Restored {
                message: "Restored 1 window.".into()
            })
        );
        assert_eq!(
            summarize_placements(
                &[
                    PlacementResult::Restored {
                        message: "ok".into()
                    },
                    PlacementResult::Fallback {
                        message: "fb".into()
                    },
                    PlacementResult::Skipped {
                        message: "sk".into()
                    },
                ],
                false
            ),
            Some(LayoutOutcome::Partial {
                message:
                    "Closest saved layout restored partially: 1 restored, 1 on a fallback display, 1 skipped."
                        .into()
            })
        );
        assert_eq!(
            summarize_placements(
                &[PlacementResult::Skipped {
                    message: "sk".into()
                }],
                true
            ),
            Some(LayoutOutcome::Unavailable {
                message: "No windows were moved (1 placement skipped).".into()
            })
        );
    }

    #[test]
    fn placement_desk_validates_and_inspect_preserves_windows_without_guessing() {
        let mut bad = sample_profile();
        bad.layouts[0].placements[0].desk = Some("   ".into());
        assert!(validate(&bad).unwrap_err().contains("workspace name"));

        let mut with_desk = sample_profile();
        with_desk.layouts[0].placements[0].desk = Some("dev".into());
        assert!(validate(&with_desk).is_ok());

        let app = AppId::DesktopId {
            id: "org.example.Editor".into(),
        };
        let p_matched = placement("p1", "editor", "Docs", "DP-1", rect(0, 0, 50, 100));
        let p_missing = placement("p2", "editor", "Notes", "DP-1", rect(50, 0, 50, 100));
        let p_ambiguous = placement("p3", "editor", "", "DP-1", rect(0, 50, 50, 50));

        let desktop = FakeDesktop {
            snapshots: RefCell::new(vec![Ok(vec![
                Window {
                    handle: 11,
                    title: "Docs".into(),
                    frame: Rect {
                        x: 0,
                        y: 0,
                        width: 400,
                        height: 600,
                    },
                },
                Window {
                    handle: 22,
                    title: "Scratch".into(),
                    frame: Rect {
                        x: 400,
                        y: 0,
                        width: 400,
                        height: 600,
                    },
                },
            ])]),
            placed: RefCell::new(Vec::new()),
            place_error: RefCell::new(None),
        };
        let (inspected, focus_handle) = inspect_existing_on(
            &desktop,
            &app,
            &[&p_matched, &p_missing, &p_ambiguous],
            Platform::Linux,
            &crate::tiling::TilingConfig::default(),
            || Ok(()),
        );
        assert!(desktop.placed.borrow().is_empty());
        assert_eq!(focus_handle, Some(11));
        assert!(matches!(inspected[0], PlacementResult::Preserved { .. }));
        assert!(matches!(inspected[1], PlacementResult::Skipped { .. }));
        assert!(matches!(inspected[2], PlacementResult::Skipped { .. }));

        let displays = vec![display("DP-1", "Main", 0, 0, 1000, 800, true)];
        let (placed_res, placed_focus) = restore_with_focus(
            &desktop,
            &app,
            &[&p_matched],
            Ok(displays),
            Duration::ZERO,
            Duration::ZERO,
            Platform::Linux,
            &crate::tiling::TilingConfig::default(),
            || Ok(()),
        );
        assert!(matches!(placed_res[0], PlacementResult::Restored { .. }));
        assert_eq!(placed_focus, Some(11));
        assert_eq!(
            summarize_placements(
                &[
                    PlacementResult::Restored {
                        message: "ok".into()
                    },
                    PlacementResult::Preserved {
                        message: "kept".into()
                    },
                ],
                true
            ),
            Some(LayoutOutcome::Restored {
                message: "Placed 1 new window and kept 1 existing window.".into()
            })
        );
        assert_eq!(
            summarize_placements(
                &[
                    PlacementResult::Restored {
                        message: "ok".into()
                    },
                    PlacementResult::Restored {
                        message: "ok2".into()
                    },
                    PlacementResult::Preserved {
                        message: "k1".into()
                    },
                    PlacementResult::Preserved {
                        message: "k2".into()
                    },
                    PlacementResult::Preserved {
                        message: "k3".into()
                    },
                ],
                true
            ),
            Some(LayoutOutcome::Restored {
                message: "Placed 2 new windows and kept 3 existing windows.".into()
            })
        );
        assert!(matches!(
            summarize_placements(&inspected, true),
            Some(LayoutOutcome::Partial { message })
                if message == "Layout restored partially: 1 preserved, 2 skipped."
        ));
        assert!(
            unsupported_desk_note(Some("dev"))
                .unwrap()
                .contains("not supported")
        );
    }
}
