//! Opt-in tiling of visible windows, driven by the window manager loop.
//!
//! The engine is platform-independent: each tick it receives the displays and
//! the eligible windows and returns the moves that bring them into their
//! tiles. Only displays whose windows, area or settings changed are laid out
//! again, and only windows whose tile changed are moved. A window that does
//! not take its tile is left where it settled instead of being retried, so a
//! minimum size can never cause a move loop. Automatic ticks preserve focus.

pub mod actions;
pub mod rules;
pub mod tree;

#[cfg(target_os = "macos")]
mod macos;

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

pub use rules::TilingConfig;
use tree::{Container, Orientation};
pub use tree::{Rect, WindowId};

/// How close a frame must be to its tile to count as placed, in points.
const TOLERANCE: i32 = 2;

/// A display as the manager observation reports it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Screen {
    pub id: String,
    pub name: String,
    pub work_area: Rect,
    pub primary: bool,
    #[serde(default)]
    pub built_in: bool,
    #[serde(default)]
    pub app_kit_screen_index: Option<usize>,
}

/// An eligible window: visible, standard, not minimised or full screen, and
/// movable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Observed {
    pub id: WindowId,
    pub bundle_id: Option<String>,
    pub app_name: String,
    pub frame: Rect,
}

/// A frame to give a window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Move {
    pub id: WindowId,
    pub frame: Rect,
}

#[derive(Clone, Debug)]
struct Tracked {
    display: Option<String>,
    /// The frame at the previous tick, to tell a moving window from one
    /// that has come to rest.
    last: Rect,
    target: Option<Rect>,
    settled: bool,
}

/// The tiling state for one session: a tree per display and what Nimble
/// last asked of each window.
#[derive(Default)]
pub struct Engine {
    trees: BTreeMap<String, Container>,
    windows: BTreeMap<WindowId, Tracked>,
    areas: BTreeMap<String, (Rect, i32)>,
    config: Option<TilingConfig>,
    /// Each window's frame when Nimble first saw it, kept for the session so
    /// a window that is hidden or minimised for a while still restores.
    originals: BTreeMap<WindowId, Rect>,
    /// Windows Nimble has tiled, which a restore puts back.
    placed: BTreeSet<WindowId>,
    float_overrides: BTreeMap<WindowId, bool>,
    fullscreen: BTreeMap<String, WindowId>,
}

impl Engine {
    /// The moves this tick needs.
    pub fn step(
        &mut self,
        screens: &[Screen],
        observed: &[Observed],
        config: &TilingConfig,
    ) -> Vec<Move> {
        if screens.is_empty() {
            return Vec::new();
        }
        let mut dirty = BTreeSet::new();
        if self.config.as_ref() != Some(config) {
            let previous = self.config.replace(config.clone());
            if previous
                .as_ref()
                .is_none_or(|p| p.float != config.float || p.layout != config.layout)
            {
                // Float rules or the layout mode change which windows tile
                // and how, so start the trees again in the same order.
                self.trees.clear();
                self.areas.clear();
                for tracked in self.windows.values_mut() {
                    tracked.display = None;
                    tracked.target = None;
                }
            } else if previous.is_some_and(|p| p.accordion_padding != config.accordion_padding) {
                self.areas.clear();
            }
            // Gap changes reach only the displays whose area or inner gap
            // changed, through the area check below.
        }
        let orientation = |screens: &[Screen], id: &str| {
            screens
                .iter()
                .find(|s| s.id == id)
                .map_or(Orientation::Horizontal, |s| {
                    Orientation::automatic(s.work_area)
                })
        };

        // A removed display hands its windows to the display they now sit on.
        let gone: Vec<String> = self
            .trees
            .keys()
            .filter(|id| !screens.iter().any(|s| &s.id == *id))
            .cloned()
            .collect();
        for id in gone {
            if let Some(tree) = self.trees.remove(&id) {
                for window in tree.windows() {
                    if let Some(tracked) = self.windows.get_mut(&window) {
                        tracked.display = None;
                        tracked.target = None;
                    }
                }
            }
            self.areas.remove(&id);
        }

        // Closed windows leave their trees.
        let present: BTreeSet<WindowId> = observed.iter().map(|w| w.id).collect();
        let closed: Vec<WindowId> = self
            .windows
            .keys()
            .filter(|id| !present.contains(id))
            .copied()
            .collect();
        for id in closed {
            if let Some(Tracked {
                display: Some(display),
                ..
            }) = self.windows.remove(&id)
                && let Some(tree) = self.trees.get_mut(&display)
            {
                tree.remove(id, orientation(screens, &display));
                dirty.insert(display);
            }
        }

        let mut ordered: Vec<&Observed> = observed.iter().collect();
        ordered.sort_by_key(|w| w.id);
        for window in ordered {
            let here = screen_for(screens, window.frame).id.clone();
            self.originals.entry(window.id).or_insert(window.frame);
            let tracked = self.windows.entry(window.id).or_insert_with(|| Tracked {
                display: None,
                last: window.frame,
                target: None,
                settled: false,
            });
            let still = std::mem::replace(&mut tracked.last, window.frame) == window.frame;
            if self
                .float_overrides
                .get(&window.id)
                .copied()
                .unwrap_or_else(|| config.floats(window.bundle_id.as_deref(), &window.app_name))
            {
                if let Some(display) = tracked.display.take()
                    && let Some(tree) = self.trees.get_mut(&display)
                {
                    tree.remove(window.id, orientation(screens, &display));
                    dirty.insert(display);
                }
                tracked.target = None;
                continue;
            }
            match tracked.display.clone() {
                None => {
                    let tree = self.trees.entry(here.clone()).or_insert_with(|| Container {
                        mode: config.layout,
                        ..Container::default()
                    });
                    tree.insert(window.id);
                    tracked.display = Some(here.clone());
                    dirty.insert(here);
                }
                Some(display) => {
                    let Some(target) = tracked.target else {
                        dirty.insert(display);
                        continue;
                    };
                    if window.frame.near(target, TOLERANCE) {
                        tracked.settled = true;
                    } else if !still {
                        // Still moving, such as mid-drag: wait for it to stop.
                    } else if tracked.settled {
                        // Moved by hand after it was placed and now at rest:
                        // follow it to its new display, then put it back into
                        // a tile once.
                        tracked.settled = false;
                        tracked.target = None;
                        if display != here {
                            if let Some(tree) = self.trees.get_mut(&display) {
                                tree.remove(window.id, orientation(screens, &display));
                            }
                            self.trees
                                .entry(here.clone())
                                .or_insert_with(|| Container {
                                    mode: config.layout,
                                    ..Container::default()
                                })
                                .insert(window.id);
                            tracked.display = Some(here.clone());
                            dirty.insert(here);
                        }
                        dirty.insert(display);
                    }
                    // Otherwise the window came to rest short of its tile,
                    // so it refused it; leave it.
                }
            }
        }

        for screen in screens {
            let area = config.tiling_area(&screen.id, &screen.name, screen.work_area);
            let inner = config.inner_for(&screen.id, &screen.name);
            if self.areas.get(&screen.id) != Some(&(area, inner)) {
                self.areas.insert(screen.id.clone(), (area, inner));
                dirty.insert(screen.id.clone());
            }
        }

        let mut moves = Vec::new();
        for display in dirty {
            let Some(tree) = self.trees.get(&display) else {
                continue;
            };
            let Some(&(area, inner)) = self.areas.get(&display) else {
                continue;
            };
            for (id, frame) in tree.frames(area, inner, config.accordion_padding) {
                let Some(tracked) = self.windows.get_mut(&id) else {
                    continue;
                };
                let frame = if self.fullscreen.get(&display) == Some(&id) {
                    screens
                        .iter()
                        .find(|s| s.id == display)
                        .map_or(frame, |s| s.work_area)
                } else {
                    frame
                };
                if tracked.target != Some(frame) {
                    tracked.target = Some(frame);
                    tracked.settled = false;
                    self.placed.insert(id);
                    moves.push(Move { id, frame });
                }
            }
        }
        self.trees.retain(|_, tree| !tree.children.is_empty());
        moves.sort_by_key(|m| m.id);
        moves
    }

    /// Forgets what was asked of each window, so the next step places every
    /// window again. Used when Nimble takes ownership back.
    pub fn invalidate(&mut self) {
        for tracked in self.windows.values_mut() {
            tracked.target = None;
            tracked.settled = false;
        }
        self.areas.clear();
    }

    fn original_moves(&self) -> Vec<Move> {
        self.placed
            .iter()
            .filter_map(|id| {
                Some(Move {
                    id: *id,
                    frame: *self.originals.get(id)?,
                })
            })
            .collect()
    }

    /// The moves that return each tiled window to its original frame.
    pub fn restore(&mut self) -> Vec<Move> {
        let moves = self.original_moves();
        *self = Self::default();
        moves
    }

    /// A desk command moved this window explicitly. Enrol it on the screen
    /// where it actually landed on the next tick, even between tiling ticks.
    #[cfg(unix)]
    fn moved_between_desks(&mut self, id: WindowId) {
        if let Some(display) = self.windows.remove(&id).and_then(|w| w.display)
            && let Some(tree) = self.trees.get_mut(&display)
        {
            let orientation = self
                .areas
                .remove(&display)
                .map_or(Orientation::Horizontal, |(area, _)| {
                    Orientation::automatic(area)
                });
            tree.remove(id, orientation);
        }
    }

    /// How many windows are tiled now.
    pub fn tiled(&self) -> usize {
        self.trees.values().map(|tree| tree.windows().len()).sum()
    }
}

/// The display holding a frame's centre, else the primary display.
pub(crate) fn screen_for(screens: &[Screen], frame: Rect) -> &Screen {
    let (x, y) = frame.centre();
    screens
        .iter()
        .find(|s| s.work_area.contains(x, y))
        .or_else(|| screens.iter().find(|s| s.primary))
        .unwrap_or(&screens[0])
}

/// Whether a window read back after an explicit placement reached the display
/// it was sent to. macOS can accept a frame and then clamp it, so a successful
/// write is not proof that the window moved. A target outside every display
/// must instead land within [`TOLERANCE`] of its origin.
fn landed(screens: &[Screen], target: Rect, actual: Rect) -> bool {
    let (x, y) = target.centre();
    match screens.iter().find(|s| s.work_area.contains(x, y)) {
        Some(screen) => {
            let (x, y) = actual.centre();
            screen.work_area.contains(x, y)
        }
        None => {
            (actual.x - target.x).abs() <= TOLERANCE && (actual.y - target.y).abs() <= TOLERANCE
        }
    }
}

/// The moves whose window is freshly observed somewhere other than where it
/// was sent. A window that closed or was minimised meanwhile, or whose busy
/// app was served from an earlier read, cannot be checked.
fn unplaced(
    screens: &[Screen],
    moves: &[Move],
    after: &[Observed],
    stale: &BTreeSet<WindowId>,
) -> BTreeSet<WindowId> {
    moves
        .iter()
        .filter(|m| {
            !stale.contains(&m.id)
                && after
                    .iter()
                    .find(|w| w.id == m.id)
                    .is_some_and(|w| !landed(screens, m.frame, w.frame))
        })
        .map(|m| m.id)
        .collect()
}

/// Reads and moves windows. The macOS implementation uses Accessibility.
pub trait Desktop: Send {
    /// The eligible windows now, or why they cannot be read.
    fn windows(&mut self) -> Result<Vec<Observed>, String>;
    fn focused(&self) -> Result<WindowId, String> {
        Err("No eligible focused window.".into())
    }
    /// Read the live eligible frame without using a previous observation.
    fn live_frame(&self, _: WindowId) -> Result<Rect, String> {
        Err("Window frame is unavailable.".into())
    }
    fn focus(&self, _: WindowId) -> Result<(), String> {
        Err("Focus is unavailable.".into())
    }
    fn close(&self, _: WindowId) -> Result<(), String> {
        Err("Close is unavailable.".into())
    }
    /// Live OS identities, including hidden and minimised windows.
    #[cfg(unix)]
    fn known_ids(&self) -> Option<BTreeSet<WindowId>> {
        None
    }

    /// Includes a configured floating overlay in the desk observation.
    #[cfg(unix)]
    fn set_overlay(&mut self, _: &str) {}
    /// Windows the latest read repeated from an earlier one, such as those of
    /// an app too busy to answer. Their frames are not proof of a placement.
    fn stale(&self) -> BTreeSet<WindowId> {
        BTreeSet::new()
    }
    /// Returns placement failures to explicit desk and recovery requests.
    fn place(&mut self, moves: &[Move]) -> Result<(), String> {
        self.apply(moves);
        Ok(())
    }
    /// Applies moves without raising or focusing any window.
    fn apply(&mut self, moves: &[Move]);
}

#[cfg(not(target_os = "macos"))]
struct Unsupported;

#[cfg(not(target_os = "macos"))]
impl Desktop for Unsupported {
    fn windows(&mut self) -> Result<Vec<Observed>, String> {
        Err("Tiling is unsupported in this session.".into())
    }
    fn apply(&mut self, _: &[Move]) {}
}

/// The desktop for this platform.
pub fn system_desktop() -> Box<dyn Desktop> {
    #[cfg(target_os = "macos")]
    {
        Box::new(macos::AxDesktop::default())
    }
    #[cfg(not(target_os = "macos"))]
    {
        Box::new(Unsupported)
    }
}

/// What the manager asks of the tiler on one tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// Tile when `active`, otherwise leave windows alone.
    Tick { active: bool },
    /// Put windows back where they were and stop.
    Restore,
}

/// Drives an [`Engine`] against a [`Desktop`].
pub struct Tiler {
    engine: Engine,
    desktop: Box<dyn Desktop>,
    active: bool,
    pub(crate) observed: Vec<Observed>,
}

impl Tiler {
    pub fn new(desktop: Box<dyn Desktop>) -> Self {
        Self {
            engine: Engine::default(),
            desktop,
            active: false,
            observed: Vec::new(),
        }
    }

    #[cfg(unix)]
    pub(crate) fn known_ids(&self) -> Option<BTreeSet<WindowId>> {
        self.desktop.known_ids()
    }

    #[cfg(unix)]
    pub(crate) fn set_overlay(&mut self, overlay: &str) {
        self.desktop.set_overlay(overlay);
    }

    #[cfg(unix)]
    pub(crate) fn has_placements(&self) -> bool {
        !self.engine.placed.is_empty()
    }

    /// After a host restart there are no AX identities to replay. An explicit
    /// recovery request also gathers live, stranded windows from this sample.
    #[cfg(unix)]
    pub(crate) fn collect_stranded(&mut self, screens: &[Screen]) -> Result<(), String> {
        if screens.is_empty() {
            return Err("No display is available for recovery.".into());
        }
        for w in self.desktop.windows()? {
            let (x, y) = w.frame.centre();
            if !screens.iter().any(|s| s.work_area.contains(x, y)) {
                self.engine.originals.entry(w.id).or_insert(w.frame);
                self.engine.placed.insert(w.id);
            }
        }
        Ok(())
    }

    #[cfg(unix)]
    pub(crate) fn sample(&mut self) -> Result<Option<WindowId>, String> {
        self.observed = self.desktop.windows()?;
        Ok(self.desktop.focused().ok())
    }

    #[cfg(unix)]
    pub(crate) fn focused(&self) -> Option<WindowId> {
        self.desktop.focused().ok()
    }

    #[cfg(unix)]
    pub(crate) fn focus(&self, id: WindowId) -> Result<(), String> {
        self.desktop.focus(id)
    }

    /// Places windows for an explicit desk request and reads them back, so a
    /// frame the system clamped onto another display is reported as a failure.
    /// Ordinary tiling stays best effort and does not come through here.
    #[cfg(unix)]
    pub(crate) fn place(&mut self, moves: &[Move], screens: &[Screen]) -> Result<(), String> {
        if moves.is_empty() {
            return Ok(());
        }
        for m in moves {
            if let Some(w) = self.observed.iter().find(|w| w.id == m.id) {
                self.engine.originals.entry(w.id).or_insert(w.frame);
                self.engine.placed.insert(w.id);
                self.engine.moved_between_desks(w.id);
            }
        }
        self.desktop.place(moves)?;
        let after = self.desktop.windows()?;
        match unplaced(screens, moves, &after, &self.desktop.stale()).len() {
            0 => Ok(()),
            1 => Err("A window did not reach its display.".into()),
            n => Err(format!("{n} windows did not reach their display.")),
        }
    }

    /// Undo a partial explicit transfer from the same observation. Session
    /// recovery frames stay intact even if the application refuses the undo.
    #[cfg(unix)]
    pub(crate) fn undo(&mut self, moves: &[Move]) -> Result<(), String> {
        let old = moves
            .iter()
            .filter_map(|m| {
                self.observed.iter().find(|w| w.id == m.id).map(|w| Move {
                    id: w.id,
                    frame: w.frame,
                })
            })
            .collect::<Vec<_>>();
        self.desktop.place(&old)
    }

    /// Apply an explicit command to the frontmost eligible window on its display.
    pub fn action(
        &mut self,
        action: actions::Action,
        screens: &[Screen],
        config: &TilingConfig,
    ) -> Result<(), String> {
        use actions::Action::{CloseOthers, Float, Fullscreen};
        if screens.is_empty() {
            return Err("No displays available.".into());
        }
        let observed = self.desktop.windows()?;
        let id = self.desktop.focused()?;
        if !observed.iter().any(|window| window.id == id) {
            return Err("Focus an eligible visible window first.".into());
        }
        if action == CloseOthers {
            // A drag changes the physical display before the next settled tiling tick.
            // Closing must never reflow a window first or rely on its saved display.
            if self
                .engine
                .windows
                .get(&id)
                .is_none_or(|w| w.display.is_none())
            {
                return Err("Focus a tiled window first.".into());
            }
            let focused = self.desktop.live_frame(id)?.centre();
            let area = screens
                .iter()
                .map(|s| s.work_area)
                .find(|r| r.contains(focused.0, focused.1))
                .ok_or("Focused window is outside the connected displays.")?;
            for candidate in &observed {
                if candidate.id == id
                    || self
                        .engine
                        .windows
                        .get(&candidate.id)
                        .is_none_or(|w| w.display.is_none())
                {
                    continue;
                }
                if self.desktop.focused()? != id {
                    return Err("Focus changed while closing windows.".into());
                }
                let (x, y) = self.desktop.live_frame(id)?.centre();
                if !area.contains(x, y) {
                    return Err("Focused window changed display.".into());
                }
                let (x, y) = self.desktop.live_frame(candidate.id)?.centre();
                if area.contains(x, y) {
                    self.desktop.close(candidate.id)?;
                }
            }
            return Ok(());
        }
        let moves = self.engine.step(screens, &observed, config);
        self.desktop.apply(&moves);
        let display = self.engine.windows[&id].display.clone();
        if action == Float {
            self.engine.float_overrides.insert(id, display.is_some());
            if let Some(display) = display {
                if self.engine.fullscreen.get(&display) == Some(&id) {
                    self.engine.fullscreen.remove(&display);
                }
                if let Some(frame) = self.engine.originals.get(&id) {
                    let (x, y) = frame.centre();
                    let screen = screens
                        .iter()
                        .find(|s| s.work_area.contains(x, y))
                        .or_else(|| screens.iter().find(|s| s.id == display))
                        .unwrap_or(&screens[0]);
                    let area = screen.work_area;
                    if area.width > 0 && area.height > 0 {
                        let width = frame.width.min(area.width);
                        let height = frame.height.min(area.height);
                        let reachable = Rect {
                            x: frame.x.clamp(area.x, area.x + (area.width - width)),
                            y: frame.y.clamp(area.y, area.y + (area.height - height)),
                            width,
                            height,
                        };
                        self.desktop.apply(&[Move {
                            id,
                            frame: reachable,
                        }]);
                    }
                }
            }
        } else {
            let display = display.ok_or("Focus a tiled window first.")?;
            let tree = self
                .engine
                .trees
                .get_mut(&display)
                .ok_or("No layout on this display.")?;
            match action {
                Fullscreen => {
                    if self.engine.fullscreen.remove(&display) != Some(id) {
                        self.engine.fullscreen.insert(display.clone(), id);
                    }
                }
                _ => {
                    let (area, gap) = self.engine.areas[&display];
                    if let Some(target) =
                        tree.edit(action, id, area, gap, config.accordion_padding)?
                    {
                        return self.desktop.focus(target);
                    }
                }
            }
            self.engine.areas.remove(&display);
        }
        let moves = self.engine.step(screens, &observed, config);
        self.desktop.apply(&moves);
        Ok(())
    }
    /// Runs one tick. Returns the number of tiled windows, or why tiling
    /// could not read the desktop.
    pub fn run(
        &mut self,
        command: Command,
        screens: &[Screen],
        config: &TilingConfig,
    ) -> Result<usize, String> {
        match command {
            Command::Restore => {
                if !self.engine.placed.is_empty() {
                    // Confirm permission before consuming recovery state. If a write
                    // fails midway the next request can safely replay the frames.
                    self.desktop.windows()?;
                    if screens.is_empty() {
                        return Err("No display is available for recovery.".into());
                    }
                    let mut moves = self.engine.original_moves();
                    for m in &mut moves {
                        let (x, y) = m.frame.centre();
                        if !screens.iter().any(|s| s.work_area.contains(x, y)) {
                            let area = screen_for(screens, m.frame).work_area;
                            m.frame.width = m.frame.width.min(area.width);
                            m.frame.height = m.frame.height.min(area.height);
                            m.frame.x = area.x;
                            m.frame.y = area.y;
                        }
                    }
                    self.desktop.place(&moves)?;
                    let after = self.desktop.windows()?;
                    let stranded = unplaced(screens, &moves, &after, &self.desktop.stale());
                    if !stranded.is_empty() {
                        // Keep only the windows that did not return, so the
                        // next recovery request, or quitting, retries them.
                        let mut kept = Engine::default();
                        for id in &stranded {
                            if let Some(frame) = self.engine.originals.get(id) {
                                kept.originals.insert(*id, *frame);
                                kept.placed.insert(*id);
                            }
                        }
                        self.engine = kept;
                        self.active = false;
                        return Err(match stranded.len() {
                            1 => "A window did not return to its frame. Choose Bring all windows back to retry.".into(),
                            n => format!("{n} windows did not return to their frames. Choose Bring all windows back to retry."),
                        });
                    }
                }
                self.engine = Engine::default();
                self.active = false;
                Ok(0)
            }
            Command::Tick { active: false } => {
                self.active = false;
                Ok(self.engine.tiled())
            }
            Command::Tick { active: true } => {
                if !self.active {
                    self.engine.invalidate();
                    self.active = true;
                }
                // A failed read, such as lost permission, moves nothing, and
                // the next successful read places every window again.
                let windows = self
                    .desktop
                    .windows()
                    .inspect_err(|_| self.active = false)?;
                let moves = self.engine.step(screens, &windows, config);
                self.desktop.apply(&moves);
                self.observed = windows;
                Ok(self.engine.tiled())
            }
        }
    }
}

/// The displays inside a manager observation.
pub fn screens(displays: &serde_json::Value) -> Vec<Screen> {
    serde_json::from_value(displays.clone()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    fn rect(x: i32, y: i32, width: i32, height: i32) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    fn screen(id: &str, name: &str, area: Rect, primary: bool) -> Screen {
        Screen {
            id: id.into(),
            name: name.into(),
            work_area: area,
            primary,
            built_in: false,
            app_kit_screen_index: None,
        }
    }

    fn window(id: WindowId, app: &str, frame: Rect) -> Observed {
        Observed {
            id,
            bundle_id: Some(format!("com.example.{app}")),
            app_name: app.into(),
            frame,
        }
    }

    fn no_gaps() -> TilingConfig {
        serde_json::from_value(serde_json::json!({"inner": 0, "outer": 0})).unwrap()
    }

    /// Applies moves to the observed frames, as a compliant app would.
    fn settle(windows: &mut [Observed], moves: &[Move]) {
        for m in moves {
            if let Some(w) = windows.iter_mut().find(|w| w.id == m.id) {
                w.frame = m.frame;
            }
        }
    }

    #[test]
    fn reflow_is_deterministic_and_moves_only_affected_windows() {
        let screens = [
            screen("A", "Built-in", rect(0, 0, 1000, 500), true),
            screen("B", "HISENSE", rect(1000, 0, 1000, 500), false),
        ];
        let mut windows = vec![
            window(2, "Editor", rect(10, 10, 300, 300)),
            window(1, "Editor", rect(20, 20, 300, 300)),
            window(3, "Browser", rect(1100, 10, 300, 300)),
        ];
        let config = no_gaps();
        let mut engine = Engine::default();
        let moves = engine.step(&screens, &windows, &config);
        assert_eq!(
            moves,
            vec![
                Move {
                    id: 1,
                    frame: rect(0, 0, 500, 500)
                },
                Move {
                    id: 2,
                    frame: rect(500, 0, 500, 500)
                },
                Move {
                    id: 3,
                    frame: rect(1000, 0, 1000, 500)
                },
            ]
        );
        let mut again = Engine::default();
        let mut reversed = windows.clone();
        reversed.reverse();
        assert_eq!(again.step(&screens, &reversed, &config), moves);
        settle(&mut windows, &moves);
        assert!(engine.step(&screens, &windows, &config).is_empty());
        // Opening a window on display B leaves display A alone.
        windows.push(window(4, "Notes", rect(1500, 100, 200, 200)));
        assert_eq!(
            engine.step(&screens, &windows, &config),
            vec![
                Move {
                    id: 3,
                    frame: rect(1000, 0, 500, 500)
                },
                Move {
                    id: 4,
                    frame: rect(1500, 0, 500, 500)
                },
            ]
        );
    }

    #[test]
    fn windows_sharing_a_title_and_frame_keep_separate_tiles() {
        let screens = [screen("A", "Built-in", rect(0, 0, 900, 600), true)];
        let mut windows = vec![
            window(7, "Terminal", rect(0, 0, 400, 400)),
            window(8, "Terminal", rect(0, 0, 400, 400)),
        ];
        let config = no_gaps();
        let mut engine = Engine::default();
        let moves = engine.step(&screens, &windows, &config);
        assert_eq!(moves.len(), 2);
        settle(&mut windows, &moves);
        windows.remove(0);
        assert_eq!(
            engine.step(&screens, &windows, &config),
            vec![Move {
                id: 8,
                frame: rect(0, 0, 900, 600)
            }]
        );
        assert_eq!(engine.tiled(), 1);
    }

    #[test]
    fn mixed_size_displays_lay_out_in_their_own_points_and_orientation() {
        // A portrait display left of the primary, with negative coordinates.
        let screens = [
            screen("R", "Built-in Retina Display", rect(0, 25, 1512, 957), true),
            screen("P", "DELL", rect(-1080, -600, 1080, 1920), false),
        ];
        let mut windows = vec![
            window(1, "Mail", rect(-900, -400, 400, 400)),
            window(2, "Mail", rect(-900, 400, 400, 400)),
        ];
        let config = TilingConfig::default();
        let mut engine = Engine::default();
        let moves = engine.step(&screens, &windows, &config);
        assert_eq!(
            moves,
            vec![
                Move {
                    id: 1,
                    frame: rect(-1070, -590, 1060, 946)
                },
                Move {
                    id: 2,
                    frame: rect(-1070, 364, 1060, 946)
                },
            ]
        );
        settle(&mut windows, &moves);
        assert!(engine.step(&screens, &windows, &config).is_empty());
    }

    #[test]
    fn a_disconnected_display_hands_its_windows_to_the_primary() {
        let both = [
            screen("A", "Built-in", rect(0, 0, 1000, 500), true),
            screen("B", "SAMSUNG", rect(1000, 0, 1000, 500), false),
        ];
        let mut windows = vec![
            window(1, "Editor", rect(0, 0, 100, 100)),
            window(2, "Browser", rect(1200, 0, 100, 100)),
        ];
        let config = no_gaps();
        let mut engine = Engine::default();
        let moves = engine.step(&both, &windows, &config);
        settle(&mut windows, &moves);
        let only = [both[0].clone()];
        assert_eq!(
            engine.step(&only, &windows, &config),
            vec![
                Move {
                    id: 1,
                    frame: rect(0, 0, 500, 500)
                },
                Move {
                    id: 2,
                    frame: rect(500, 0, 500, 500)
                },
            ]
        );
        assert!(engine.step(&[], &windows, &config).is_empty());
    }

    #[test]
    fn manual_drags_retile_once_and_refused_tiles_are_not_retried() {
        let screens = [
            screen("A", "Built-in", rect(0, 0, 1000, 500), true),
            screen("B", "HISENSE", rect(1000, 0, 1000, 500), false),
        ];
        let mut windows = vec![
            window(1, "Editor", rect(0, 0, 100, 100)),
            window(2, "Editor", rect(0, 0, 100, 100)),
        ];
        let config = no_gaps();
        let mut engine = Engine::default();
        let moves = engine.step(&screens, &windows, &config);
        settle(&mut windows, &moves);
        assert!(engine.step(&screens, &windows, &config).is_empty());
        // Dragged over several ticks: nothing moves until it comes to rest.
        windows[1].frame = rect(400, 50, 400, 300);
        assert!(engine.step(&screens, &windows, &config).is_empty());
        windows[1].frame = rect(1300, 50, 400, 300);
        assert!(engine.step(&screens, &windows, &config).is_empty());
        // At rest on display B: it follows, and A closes the gap.
        assert_eq!(
            engine.step(&screens, &windows, &config),
            vec![
                Move {
                    id: 1,
                    frame: rect(0, 0, 1000, 500)
                },
                Move {
                    id: 2,
                    frame: rect(1000, 0, 1000, 500)
                },
            ]
        );
        // Window 2 keeps a minimum size and never reaches its tile.
        windows[0].frame = rect(0, 0, 1000, 500);
        windows[1].frame = rect(1000, 0, 1000, 700);
        for _ in 0..3 {
            assert!(engine.step(&screens, &windows, &config).is_empty());
        }
    }

    #[test]
    fn a_window_dragged_within_its_display_returns_to_its_tile_once() {
        let screens = [screen("A", "Built-in", rect(0, 0, 1000, 500), true)];
        let mut windows = vec![
            window(1, "Editor", rect(0, 0, 100, 100)),
            window(2, "Editor", rect(0, 0, 100, 100)),
        ];
        let config = no_gaps();
        let mut engine = Engine::default();
        let moves = engine.step(&screens, &windows, &config);
        settle(&mut windows, &moves);
        assert!(engine.step(&screens, &windows, &config).is_empty());
        windows[0].frame = rect(200, 100, 300, 200);
        assert!(engine.step(&screens, &windows, &config).is_empty());
        assert_eq!(
            engine.step(&screens, &windows, &config),
            vec![Move {
                id: 1,
                frame: rect(0, 0, 500, 500)
            }]
        );
        // It keeps a size it prefers: left there, not retried.
        windows[0].frame = rect(0, 0, 600, 500);
        for _ in 0..3 {
            assert!(engine.step(&screens, &windows, &config).is_empty());
        }
    }

    #[test]
    fn windows_that_leave_for_a_while_still_restore_to_their_first_frame() {
        let screens = [screen("A", "Built-in", rect(0, 0, 1000, 500), true)];
        let mut windows = vec![
            window(1, "Safari", rect(40, 40, 300, 200)),
            window(2, "Notes", rect(60, 60, 200, 300)),
        ];
        let config = no_gaps();
        let mut engine = Engine::default();
        let moves = engine.step(&screens, &windows, &config);
        settle(&mut windows, &moves);
        // Safari is hidden, then shown again at its tiled frame.
        let hidden = windows.remove(0);
        engine.step(&screens, &windows, &config);
        windows.insert(0, hidden);
        let moves = engine.step(&screens, &windows, &config);
        settle(&mut windows, &moves);
        assert_eq!(
            engine.restore(),
            vec![
                Move {
                    id: 1,
                    frame: rect(40, 40, 300, 200)
                },
                Move {
                    id: 2,
                    frame: rect(60, 60, 200, 300)
                },
            ]
        );
    }

    #[test]
    fn a_gap_change_on_one_display_moves_only_its_windows() {
        let screens = [
            screen("A", "Built-in", rect(0, 0, 1000, 500), true),
            screen("B", "HISENSE", rect(1000, 0, 1000, 500), false),
        ];
        let mut windows = vec![
            window(1, "Editor", rect(0, 0, 100, 100)),
            window(5, "Browser", rect(1100, 0, 100, 100)),
            window(6, "Mail", rect(1200, 0, 100, 100)),
        ];
        let mut config = no_gaps();
        let mut engine = Engine::default();
        let moves = engine.step(&screens, &windows, &config);
        settle(&mut windows, &moves);
        assert!(engine.step(&screens, &windows, &config).is_empty());
        // Window 1 is dragged to B and joins the end of its layout.
        windows[0].frame = rect(1500, 100, 200, 200);
        engine.step(&screens, &windows, &config);
        let moves = engine.step(&screens, &windows, &config);
        settle(&mut windows, &moves);
        let before: Vec<Rect> = windows.iter().map(|w| w.frame).collect();
        assert_eq!(before[0], rect(1667, 0, 333, 500));
        config.displays = vec![rules::DisplayRule {
            name: Some("HISENSE".into()),
            outer: rules::EdgeOverrides {
                top: Some(50),
                ..Default::default()
            },
            ..Default::default()
        }];
        let moves = engine.step(&screens, &windows, &config);
        // The order on B is kept, and only B's windows move.
        assert_eq!(
            moves,
            vec![
                Move {
                    id: 1,
                    frame: rect(1667, 50, 333, 450)
                },
                Move {
                    id: 5,
                    frame: rect(1000, 50, 333, 450)
                },
                Move {
                    id: 6,
                    frame: rect(1333, 50, 334, 450)
                },
            ]
        );
        // Changing the float rules starts the trees again.
        config.float = vec![rules::FloatRule {
            app_name: Some("Mail".into()),
            ..Default::default()
        }];
        settle(&mut windows, &moves);
        assert_eq!(engine.step(&screens, &windows, &config).len(), 2);
    }

    #[test]
    fn floating_apps_and_restore_leave_or_return_windows() {
        let screens = [screen("A", "Built-in", rect(0, 0, 1000, 500), true)];
        let mut windows = vec![
            window(1, "Editor", rect(40, 40, 300, 200)),
            window(2, "Calculator", rect(60, 60, 200, 300)),
        ];
        let config: TilingConfig = serde_json::from_value(
            serde_json::json!({"inner": 0, "outer": 0, "float": [{"appName": "calculator"}]}),
        )
        .unwrap();
        let mut engine = Engine::default();
        let moves = engine.step(&screens, &windows, &config);
        assert_eq!(
            moves,
            vec![Move {
                id: 1,
                frame: rect(0, 0, 1000, 500)
            }]
        );
        settle(&mut windows, &moves);
        assert_eq!(
            engine.restore(),
            vec![Move {
                id: 1,
                frame: rect(40, 40, 300, 200)
            }]
        );
        assert_eq!(engine.tiled(), 0);
    }

    struct Fake {
        windows: Arc<Mutex<Result<Vec<Observed>, String>>>,
        applied: Arc<Mutex<Vec<Move>>>,
    }

    impl Desktop for Fake {
        fn windows(&mut self) -> Result<Vec<Observed>, String> {
            self.windows.lock().unwrap().clone()
        }
        fn apply(&mut self, moves: &[Move]) {
            self.applied.lock().unwrap().extend_from_slice(moves);
            if let Ok(windows) = &mut *self.windows.lock().unwrap() {
                settle(windows, moves);
            }
        }
    }

    #[test]
    fn the_tiler_pauses_survives_permission_loss_and_retiles_on_return() {
        let screens = [screen("A", "Built-in", rect(0, 0, 1000, 500), true)];
        let windows = Arc::new(Mutex::new(Ok(vec![window(
            1,
            "Editor",
            rect(5, 5, 50, 50),
        )])));
        let applied = Arc::new(Mutex::new(Vec::new()));
        let mut tiler = Tiler::new(Box::new(Fake {
            windows: windows.clone(),
            applied: applied.clone(),
        }));
        let config = no_gaps();
        let active = Command::Tick { active: true };
        assert_eq!(tiler.run(active, &screens, &config), Ok(1));
        assert_eq!(applied.lock().unwrap().len(), 1);
        // Paused: a manual move is left alone.
        assert_eq!(
            tiler.run(Command::Tick { active: false }, &screens, &config),
            Ok(1)
        );
        if let Ok(list) = &mut *windows.lock().unwrap() {
            list[0].frame = rect(100, 100, 200, 200);
        }
        assert_eq!(
            tiler.run(Command::Tick { active: false }, &screens, &config),
            Ok(1)
        );
        assert_eq!(applied.lock().unwrap().len(), 1);
        // Permission lost: reading fails and nothing moves.
        let saved = std::mem::replace(&mut *windows.lock().unwrap(), Err("denied".into()));
        assert!(tiler.run(active, &screens, &config).is_err());
        assert_eq!(applied.lock().unwrap().len(), 1);
        *windows.lock().unwrap() = saved;
        // Back in charge: the moved window returns to its tile.
        assert_eq!(tiler.run(active, &screens, &config), Ok(1));
        assert_eq!(
            applied.lock().unwrap().last(),
            Some(&Move {
                id: 1,
                frame: rect(0, 0, 1000, 500)
            })
        );
        assert_eq!(tiler.run(Command::Restore, &screens, &config), Ok(0));
        assert_eq!(
            applied.lock().unwrap().last(),
            Some(&Move {
                id: 1,
                frame: rect(5, 5, 50, 50)
            })
        );
    }

    /// Accepts every write but keeps windows where they are while `clamp` is
    /// set, as macOS does when it clamps a frame to the source display.
    struct Clamping {
        windows: Vec<Observed>,
        clamp: Arc<Mutex<bool>>,
    }

    impl Desktop for Clamping {
        fn windows(&mut self) -> Result<Vec<Observed>, String> {
            Ok(self.windows.clone())
        }
        fn apply(&mut self, moves: &[Move]) {
            if !*self.clamp.lock().unwrap() {
                settle(&mut self.windows, moves);
            }
        }
    }

    #[test]
    fn recovery_keeps_windows_whose_frame_was_clamped_for_a_retry() {
        let screens = [screen("A", "Built-in", rect(0, 0, 1000, 500), true)];
        let clamp = Arc::new(Mutex::new(false));
        let mut tiler = Tiler::new(Box::new(Clamping {
            windows: vec![window(1, "Editor", rect(5, 5, 50, 50))],
            clamp: clamp.clone(),
        }));
        let config = no_gaps();
        assert_eq!(
            tiler.run(Command::Tick { active: true }, &screens, &config),
            Ok(1)
        );
        // The original frame now lies on a display that is gone. Recovery
        // brings it onto `A`; a clamp that leaves it elsewhere is reported.
        tiler.engine.originals.insert(1, rect(2000, 5, 50, 50));
        tiler.desktop.apply(&[Move {
            id: 1,
            frame: rect(2000, 5, 50, 50),
        }]);
        *clamp.lock().unwrap() = true;
        assert!(tiler.run(Command::Restore, &screens, &config).is_err());
        assert!(tiler.engine.placed.contains(&1));
        *clamp.lock().unwrap() = false;
        assert_eq!(tiler.run(Command::Restore, &screens, &config), Ok(0));
        assert!(tiler.engine.placed.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn an_explicit_send_fails_when_the_window_stays_on_its_source_display() {
        let screens = [
            screen("A", "Built-in", rect(0, 0, 1000, 500), true),
            screen("B", "HISENSE", rect(1000, 0, 800, 500), false),
        ];
        let clamp = Arc::new(Mutex::new(true));
        let mut tiler = Tiler::new(Box::new(Clamping {
            windows: vec![window(1, "Editor", rect(5, 5, 50, 50))],
            clamp: clamp.clone(),
        }));
        tiler.sample().unwrap();
        let send = [Move {
            id: 1,
            frame: rect(1005, 5, 50, 50),
        }];
        assert!(tiler.place(&send, &screens).is_err());
        *clamp.lock().unwrap() = false;
        assert_eq!(tiler.place(&send, &screens), Ok(()));
        assert_eq!(tiler.place(&[], &screens), Ok(()));
    }

    #[test]
    fn window_actions_share_the_engine_and_limit_closing_to_the_display() {
        use actions::Action;
        struct FocusedDesktop {
            windows: Arc<Mutex<Vec<Observed>>>,
            focused: WindowId,
            closed: Arc<Mutex<Vec<WindowId>>>,
        }
        impl Desktop for FocusedDesktop {
            fn windows(&mut self) -> Result<Vec<Observed>, String> {
                Ok(self.windows.lock().unwrap().clone())
            }
            fn apply(&mut self, moves: &[Move]) {
                settle(&mut self.windows.lock().unwrap(), moves);
            }
            fn focused(&self) -> Result<WindowId, String> {
                Ok(self.focused)
            }
            fn live_frame(&self, id: WindowId) -> Result<Rect, String> {
                self.windows
                    .lock()
                    .unwrap()
                    .iter()
                    .find(|w| w.id == id)
                    .map(|w| w.frame)
                    .ok_or("Frame unavailable.".into())
            }
            fn close(&self, id: WindowId) -> Result<(), String> {
                self.closed.lock().unwrap().push(id);
                Ok(())
            }
        }
        let initial = rect(20, 30, 200, 150);
        let screens = [
            screen("A", "Built-in", rect(0, 20, 1000, 600), true),
            screen("B", "External", rect(1000, 0, 1000, 600), false),
        ];
        let windows = Arc::new(Mutex::new(vec![
            window(1, "Editor", initial),
            window(2, "Notes", rect(40, 40, 60, 60)),
            window(3, "Mail", rect(1100, 25, 100, 100)),
        ]));
        let closed = Arc::new(Mutex::new(Vec::new()));
        let mut tiler = Tiler::new(Box::new(FocusedDesktop {
            windows: windows.clone(),
            focused: 1,
            closed: closed.clone(),
        }));
        let config = TilingConfig::default();
        let frame = || windows.lock().unwrap()[0].frame;
        tiler
            .run(Command::Tick { active: true }, &screens, &config)
            .unwrap();
        let tiled = frame();
        tiler.action(Action::Fullscreen, &screens, &config).unwrap();
        assert_eq!(frame(), screens[0].work_area);
        tiler.action(Action::Fullscreen, &screens, &config).unwrap();
        assert_eq!(frame(), tiled);
        tiler.action(Action::Float, &screens, &config).unwrap();
        assert_eq!(frame(), initial);
        tiler.action(Action::Float, &screens, &config).unwrap();
        assert_eq!(tiler.engine.tiled(), 3);
        tiler
            .action(Action::CloseOthers, &screens, &config)
            .unwrap();
        assert_eq!(*closed.lock().unwrap(), vec![2]);
        closed.lock().unwrap().clear();
        // The candidate moves before the manager has observed its new display.
        windows.lock().unwrap()[1].frame = rect(1200, 30, 200, 150);
        tiler
            .action(Action::CloseOthers, &screens, &config)
            .unwrap();
        assert!(closed.lock().unwrap().is_empty());
        // The focused window moves too; the old tree still lists it on A.
        windows.lock().unwrap()[0].frame = rect(1300, 30, 200, 150);
        tiler
            .action(Action::CloseOthers, &screens, &config)
            .unwrap();
        assert_eq!(*closed.lock().unwrap(), vec![2, 3]);

        // Disconnect the display containing the focused window's original frame.
        tiler
            .run(Command::Tick { active: true }, &screens[1..], &config)
            .unwrap();
        tiler.action(Action::Float, &screens[1..], &config).unwrap();
        assert!(
            screens[1]
                .work_area
                .contains(frame().centre().0, frame().centre().1)
        );
        assert_eq!(
            (frame().width, frame().height),
            (initial.width, initial.height)
        );
    }
    #[test]
    fn screens_parse_from_the_manager_observation() {
        let parsed = screens(&serde_json::json!([{
            "id": "UUID", "name": "HISENSE", "primary": true,
            "workArea": {"x": 0, "y": 25, "width": 3840, "height": 2135}
        }]));
        assert_eq!(
            parsed,
            vec![screen("UUID", "HISENSE", rect(0, 25, 3840, 2135), true)]
        );
        assert!(screens(&serde_json::json!(null)).is_empty());
    }
}
