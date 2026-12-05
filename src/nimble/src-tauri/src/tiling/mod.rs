pub mod actions;
pub mod animation;
pub mod dropzone;
#[cfg(unix)]
pub(crate) mod isolation;
#[cfg(unix)]
pub(crate) mod restart;
pub mod rule_edit;
pub mod rules;
pub mod tree;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub(crate) mod watch;

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

pub use rules::{AppRule, PendingExclusionRelease, TilingConfig};
use tree::{Container, InnerGaps, Orientation};
pub use tree::{Rect, WindowId};

const TOLERANCE: i32 = 2;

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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Observed {
    pub id: WindowId,
    pub bundle_id: Option<String>,
    pub app_name: String,
    pub frame: Rect,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Move {
    pub id: WindowId,
    pub frame: Rect,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeskView {
    pub members: BTreeMap<WindowId, String>,
    pub displays: BTreeMap<String, String>,
    pub selected: BTreeMap<String, String>,
    pub layouts: BTreeMap<String, tree::Mode>,
}

impl DeskView {
    fn is_desk(&self, key: &str) -> bool {
        self.displays.contains_key(key)
    }

    fn display<'a>(&'a self, key: &'a str) -> &'a str {
        self.displays.get(key).map_or(key, String::as_str)
    }

    fn shown(&self, key: &str) -> bool {
        self.displays
            .get(key)
            .is_none_or(|display| self.selected.get(display).is_some_and(|desk| desk == key))
    }

    fn tree_for(&self, member: Option<&String>, here: &str) -> String {
        if let Some(desk) = member
            && self
                .displays
                .get(desk)
                .is_some_and(|d| d == here || self.selected.contains_key(here))
        {
            return desk.clone();
        }
        self.selected
            .get(here)
            .cloned()
            .unwrap_or_else(|| here.to_owned())
    }
}

#[derive(Clone, Debug)]
struct Tracked {
    tree: Option<String>,
    member: Option<String>,
    last: Rect,
    target: Option<Rect>,
    settled: bool,
    retries: u8,
    float_moved: bool,
    learned: bool,
}

impl Tracked {
    fn new(frame: Rect) -> Self {
        Self {
            tree: None,
            member: None,
            last: frame,
            target: None,
            settled: false,
            retries: 0,
            float_moved: false,
            learned: false,
        }
    }
}

const RETRIES: u8 = 2;

fn resized(frame: Rect, target: Rect) -> bool {
    (frame.width - target.width).abs() > TOLERANCE
        || (frame.height - target.height).abs() > TOLERANCE
}

const DROP_LIFE: std::time::Duration = std::time::Duration::from_secs(3);

#[derive(Default)]
pub struct Engine {
    trees: BTreeMap<String, Container>,
    /// The layout each tree's display had when it was last checked, so a move to a display with another layout re-modes the tree.
    tree_layouts: BTreeMap<String, tree::Mode>,
    windows: BTreeMap<WindowId, Tracked>,
    areas: BTreeMap<String, (String, Rect, InnerGaps)>,
    config: Option<TilingConfig>,
    originals: BTreeMap<WindowId, Rect>,
    floating_frames: BTreeMap<WindowId, Rect>,
    placed: BTreeSet<WindowId>,
    apps: BTreeMap<WindowId, (Option<String>, String)>,
    float_overrides: BTreeMap<WindowId, bool>,
    overlay: String,
    fullscreen: BTreeMap<String, WindowId>,
    float_slots: BTreeMap<WindowId, FloatSlot>,
    focus: Option<WindowId>,
    focus_display: Option<String>,
    seen: BTreeSet<WindowId>,
    tree_focus: BTreeMap<String, WindowId>,
    desks: DeskView,
    reassigned: BTreeMap<WindowId, String>,
    parked: BTreeSet<WindowId>,
    minimums: BTreeMap<WindowId, (i32, i32)>,
    held_move: Option<WindowId>,
    dropped: Option<Drop>,
    button: bool,
    gliding: BTreeSet<WindowId>,
    finished: Vec<(WindowId, Rect)>,
    held: bool,
}

struct Drop {
    id: WindowId,
    point: (i32, i32),
    hit: Option<dropzone::Hit>,
    at: std::time::Instant,
}

#[derive(Clone, Debug, PartialEq)]
struct FloatSlot {
    tree: String,
    anchor: WindowId,
    after: bool,
}

fn join(trees: &mut BTreeMap<String, Container>, key: &str, id: WindowId, layout: tree::Mode) {
    trees
        .entry(key.to_owned())
        .or_insert_with(|| Container {
            mode: layout,
            ..Container::default()
        })
        .insert(id);
}

impl Engine {
    fn is_excluded(&self, window: &Observed, config: &TilingConfig) -> bool {
        config.excludes_macos(window.bundle_id.as_deref(), &window.app_name)
    }

    fn is_overlay(&self, window: &Observed, config: &TilingConfig) -> bool {
        !self.is_excluded(window, config)
            && !self.overlay.is_empty()
            && (window.app_name.eq_ignore_ascii_case(&self.overlay)
                || window.bundle_id.as_deref() == Some(self.overlay.as_str()))
    }

    fn is_floating(&self, window: &Observed, config: &TilingConfig) -> bool {
        !self.is_excluded(window, config)
            && (self.is_overlay(window, config)
                || self
                    .float_overrides
                    .get(&window.id)
                    .copied()
                    .unwrap_or_else(|| {
                        config.floats(window.bundle_id.as_deref(), &window.app_name)
                    }))
    }

    fn is_new(&self, window: &Observed, config: &TilingConfig) -> bool {
        !self.seen.contains(&window.id)
            && !self.desks.members.contains_key(&window.id)
            && !self.parked.contains(&window.id)
            && !self.is_overlay(window, config)
            && !self.is_excluded(window, config)
    }

    fn remember(&mut self, window: &Observed) {
        self.seen.insert(window.id);
        self.originals.entry(window.id).or_insert(window.frame);
        self.apps.insert(
            window.id,
            (window.bundle_id.clone(), window.app_name.clone()),
        );
    }

    fn release_window(&mut self, screens: &[Screen], id: WindowId) -> Option<String> {
        self.originals.remove(&id);
        self.apps.remove(&id);
        self.floating_frames.remove(&id);
        self.placed.remove(&id);
        self.float_overrides.remove(&id);
        self.reassigned.remove(&id);
        self.desks.members.remove(&id);
        self.fullscreen.retain(|_, window| *window != id);
        self.minimums.remove(&id);
        self.float_slots.remove(&id);
        if let Some(Tracked {
            tree: Some(key), ..
        }) = self.windows.remove(&id)
        {
            self.leave(screens, id, &key);
            return Some(key);
        }
        None
    }

    fn orientation(&self, screens: &[Screen], key: &str) -> Orientation {
        let display = self.desks.display(key);
        screens
            .iter()
            .find(|s| s.id == display)
            .map_or(Orientation::Horizontal, |s| {
                Orientation::automatic(s.work_area)
            })
    }

    fn layout_for(&self, screens: &[Screen], config: &TilingConfig, key: &str) -> tree::Mode {
        if let Some(layout) = self.desks.layouts.get(key) {
            return *layout;
        }
        let display = self.desks.display(key);
        screens
            .iter()
            .find(|s| s.id == display)
            .map_or(config.layout, |s| config.layout_for(&s.id, &s.name))
    }

    /// Gives each tree its display's layout when the display it resolves to now has another layout than before,
    /// such as after a Workspace moves to another display or its display is unplugged. Returns the trees it changed.
    fn relayout(&mut self, screens: &[Screen], config: &TilingConfig) -> Vec<String> {
        let wanted: Vec<(String, tree::Mode)> = self
            .trees
            .keys()
            .map(|key| (key.clone(), self.layout_for(screens, config, key)))
            .collect();
        let mut changed = Vec::new();
        for (key, mode) in wanted {
            let before = self.tree_layouts.insert(key.clone(), mode);
            if before.is_some_and(|before| before != mode)
                && let Some(tree) = self.trees.get_mut(&key)
            {
                tree.mode = mode;
                self.areas.remove(&key);
                changed.push(key);
            }
        }
        changed
    }

    fn leave(&mut self, screens: &[Screen], id: WindowId, key: &str) {
        let orientation = self.orientation(screens, key);
        if let Some(tree) = self.trees.get_mut(key) {
            tree.remove(id, orientation);
        }
    }

    fn enrol(
        &mut self,
        id: WindowId,
        key: &str,
        member: Option<&String>,
        dropped: bool,
    ) -> Option<String> {
        if self.desks.is_desk(key) {
            if member.is_none_or(|m| m != key && (dropped || !self.desks.is_desk(m))) {
                self.reassigned.insert(id, key.to_owned());
                self.desks.members.insert(id, key.to_owned());
            }
            Some(key.to_owned())
        } else {
            member.cloned()
        }
    }

    pub fn step(
        &mut self,
        screens: &[Screen],
        observed: &[Observed],
        config: &TilingConfig,
    ) -> Vec<Move> {
        let released = std::mem::replace(&mut self.held, self.button) && !self.button;
        if screens.is_empty() {
            self.focus_display = None;
            return Vec::new();
        }
        let focus = self
            .focus
            .filter(|id| !self.parked.contains(id))
            .and_then(|id| observed.iter().find(|window| window.id == id));
        let opening_display = self.focus_display.as_deref().and_then(|previous| {
            focus
                .filter(|window| !self.is_new(window, config))
                .map(|window| screen_for(screens, window.frame))
                .or_else(|| screens.iter().find(|screen| screen.id == previous))
        });
        let mut dirty = BTreeSet::new();
        if self.config.as_ref() != Some(config) {
            let previous = self.config.replace(config.clone());
            if let Some(prev) = &previous
                && (prev.float != config.float || prev.exclude != config.exclude)
            {
                for window in observed {
                    if prev.floats(window.bundle_id.as_deref(), &window.app_name)
                        != config.floats(window.bundle_id.as_deref(), &window.app_name)
                        || prev.excludes_macos(window.bundle_id.as_deref(), &window.app_name)
                            != config.excludes_macos(window.bundle_id.as_deref(), &window.app_name)
                    {
                        self.float_overrides.remove(&window.id);
                    }
                }
            }
            if previous.as_ref().is_none_or(|p| {
                p.float != config.float
                    || p.layout != config.layout
                    || p.display_layouts() != config.display_layouts()
            }) {
                self.trees.clear();
                self.tree_layouts.clear();
                self.areas.clear();
                for tracked in self.windows.values_mut() {
                    tracked.tree = None;
                    tracked.member = None;
                    tracked.target = None;
                    tracked.float_moved = false;
                }
            } else if previous.is_some_and(|p| p.accordion_padding != config.accordion_padding) {
                self.areas.clear();
            }
        }

        let excluded: BTreeSet<WindowId> = observed
            .iter()
            .filter(|window| self.is_excluded(window, config))
            .map(|window| window.id)
            .collect();
        for &id in &excluded {
            if !self.parked.contains(&id)
                && let Some(key) = self.release_window(screens, id)
            {
                dirty.insert(key);
            }
        }

        let gone: Vec<String> = self
            .trees
            .keys()
            .filter(|key| {
                !self.desks.is_desk(key)
                    && (!screens.iter().any(|s| &s.id == *key)
                        || self.desks.selected.contains_key(*key))
            })
            .cloned()
            .collect();
        for key in gone {
            self.tree_layouts.remove(&key);
            if let Some(tree) = self.trees.remove(&key) {
                for window in tree.windows() {
                    if let Some(tracked) = self.windows.get_mut(&window) {
                        tracked.tree = None;
                        tracked.target = None;
                    }
                }
            }
            self.areas.remove(&key);
        }

        dirty.extend(self.relayout(screens, config));

        let present: BTreeSet<WindowId> = observed
            .iter()
            .filter(|w| !excluded.contains(&w.id))
            .map(|w| w.id)
            .collect();
        let closed: Vec<WindowId> = self
            .windows
            .keys()
            .filter(|id| !present.contains(id) && !self.parked.contains(id))
            .copied()
            .collect();
        for id in closed {
            self.floating_frames.remove(&id);
            self.minimums.remove(&id);
            if let Some(Tracked {
                tree: Some(key), ..
            }) = self.windows.remove(&id)
            {
                self.leave(screens, id, &key);
                dirty.insert(key);
            }
        }

        let order: BTreeMap<WindowId, (String, usize)> = self
            .trees
            .iter()
            .flat_map(|(key, tree)| {
                tree.windows()
                    .into_iter()
                    .enumerate()
                    .map(move |(index, id)| (id, (key.clone(), index)))
            })
            .collect();
        let finished = std::mem::take(&mut self.finished);
        let mut merges = Vec::new();
        let mut again = Vec::new();
        let mut moves = Vec::new();
        let mut ordered: Vec<&Observed> = observed
            .iter()
            .filter(|w| !excluded.contains(&w.id))
            .collect();
        ordered.sort_by_key(|w| w.id);
        for window in ordered {
            let id = window.id;
            let here = screen_for(screens, window.frame).id.clone();
            let destination = opening_display.filter(|_| self.is_new(window, config));
            let landing = destination.map_or(here.as_str(), |screen| screen.id.as_str());
            self.remember(window);
            let overlay = self.is_overlay(window, config);
            let floating = self.is_floating(window, config);
            let member = self.desks.members.get(&id).cloned();
            let tracked = self
                .windows
                .entry(id)
                .or_insert_with(|| Tracked::new(window.frame));
            if let Some((_, frame)) = finished.iter().find(|(done, _)| *done == id)
                && tracked
                    .target
                    .is_some_and(|target| frame.near(target, TOLERANCE))
            {
                tracked.settled = true;
                tracked.last = *frame;
            }
            let still = std::mem::replace(&mut tracked.last, window.frame) == window.frame;
            let current = tracked.tree.clone();
            if floating {
                tracked.tree = None;
                tracked.target = None;
                tracked.settled = false;
                if let Some(key) = current {
                    self.leave(screens, id, &key);
                    dirty.insert(key);
                }
                if overlay {
                    let tracked = self.windows.get_mut(&id).expect("tracked above");
                    tracked.member = None;
                    tracked.float_moved = false;
                    continue;
                }
                let parked = self.parked.contains(&id);
                if !parked {
                    let frame = destination
                        .filter(|screen| screen.id != here)
                        .map_or(window.frame, |screen| {
                            fit_frame(window.frame, screen, screens)
                        });
                    self.floating_frames.insert(id, frame);
                    if frame != window.frame {
                        self.placed.insert(id);
                        moves.push(Move { id, frame });
                    }
                }
                let tracked_member = self.windows[&id].member.clone();
                if member != tracked_member {
                    let tracked = self.windows.get_mut(&id).expect("tracked above");
                    tracked.member = member;
                    tracked.float_moved = false;
                } else if member.is_none() {
                    let key = self.desks.tree_for(None, landing);
                    let enrolled = self.enrol(id, &key, None, false);
                    let tracked = self.windows.get_mut(&id).expect("tracked above");
                    tracked.member = enrolled;
                    tracked.float_moved = false;
                } else if !parked {
                    let was_moved = {
                        let tracked = self.windows.get_mut(&id).expect("tracked above");
                        if !still {
                            tracked.float_moved = true;
                            false
                        } else {
                            std::mem::take(&mut tracked.float_moved)
                        }
                    };
                    if was_moved
                        && let Some(desk) = member.as_deref()
                        && self.desks.is_desk(desk)
                        && self.desks.shown(desk)
                        && self.desks.display(desk) != here
                    {
                        let next = self.desks.tree_for(None, &here);
                        if self.desks.is_desk(&next) {
                            let enrolled = self.enrol(id, &next, member.as_ref(), true);
                            self.windows.get_mut(&id).expect("tracked above").member = enrolled;
                        }
                    }
                }
                continue;
            }
            let Some(key) = current else {
                let key = self.desks.tree_for(member.as_ref(), landing);
                let slot = self.float_slots.remove(&id).filter(|slot| slot.tree == key);
                let beside = slot.is_some_and(|slot| {
                    self.trees
                        .get_mut(&key)
                        .is_some_and(|tree| tree.insert_beside(slot.anchor, id, slot.after))
                });
                if !beside {
                    let mode = self.layout_for(screens, config, &key);
                    join(&mut self.trees, &key, id, mode);
                }
                let member = self.enrol(id, &key, member.as_ref(), false);
                let tracked = self.windows.get_mut(&id).expect("tracked above");
                tracked.tree = Some(key.clone());
                tracked.member = member;
                dirty.insert(key);
                continue;
            };
            let rehomed = tracked.target.is_none()
                && !self.desks.is_desk(&key)
                && member
                    .as_ref()
                    .is_some_and(|m| self.desks.is_desk(m) && self.desks.display(m) == here);
            if member != tracked.member || rehomed {
                tracked.member = member.clone();
                let next = self.desks.tree_for(member.as_ref(), &here);
                if next != key {
                    tracked.tree = Some(next.clone());
                    tracked.target = None;
                    tracked.settled = false;
                    self.leave(screens, id, &key);
                    let member = self.enrol(id, &next, member.as_ref(), false);
                    self.windows.get_mut(&id).expect("tracked above").member = member;
                    merges.push((order.get(&id).cloned(), id, next.clone()));
                    dirty.insert(next);
                }
                dirty.insert(key);
                continue;
            }
            let Some(target) = tracked.target else {
                dirty.insert(key);
                continue;
            };
            if self.gliding.contains(&id) {
                tracked.settled = false;
                continue;
            }
            if window.frame.near(target, TOLERANCE) {
                tracked.settled = true;
            } else if self.button
                || !still
                || (tracked.settled
                    && released
                    && (!resized(window.frame, target) || self.held_move == Some(id))
                    && !self.dropped.as_ref().is_some_and(|drop| drop.id == id))
            {
            } else if tracked.settled {
                tracked.settled = false;
                tracked.target = None;
                let drop = self.take_drop(id);
                let resized = drop.is_none() && resized(window.frame, target);
                if resized
                    && self.desks.display(&key) == here
                    && self.fullscreen.get(&key) != Some(&id)
                    && let (Some(tree), Some((_, area, inner))) =
                        (self.trees.get_mut(&key), self.areas.get(&key))
                {
                    let minimums = &self.minimums;
                    tree.resize(&tree::Resize {
                        area: *area,
                        inner: *inner,
                        padding: config.accordion_padding,
                        id,
                        from: target,
                        to: window.frame,
                        minimum: &|window| minimums.get(&window).copied().unwrap_or((0, 0)),
                    });
                    dirty.insert(key);
                    continue;
                }
                if self.fullscreen.get(&key) != Some(&id)
                    && let Some(hit) = drop.as_ref().and_then(|drop| drop.hit)
                {
                    let moved = self.drop_on(screens, config, id, &key, hit);
                    dirty.extend(moved);
                    continue;
                }
                let here = drop
                    .and_then(|drop| {
                        screens
                            .iter()
                            .find(|s| s.work_area.contains(drop.point.0, drop.point.1))
                    })
                    .map_or(here.as_str(), |screen| screen.id.as_str());
                if self.desks.display(&key) != here {
                    let next = self.desks.tree_for(None, here);
                    self.windows.get_mut(&id).expect("tracked above").tree = Some(next.clone());
                    self.leave(screens, id, &key);
                    let mode = self.layout_for(screens, config, &next);
                    join(&mut self.trees, &next, id, mode);
                    let member = self.enrol(id, &next, member.as_ref(), true);
                    self.windows.get_mut(&id).expect("tracked above").member = member;
                    dirty.insert(next);
                }
                dirty.insert(key);
            } else if tracked.retries < RETRIES {
                tracked.retries += 1;
                again.push(Move { id, frame: target });
            } else if !tracked.learned {
                tracked.learned = true;
                let mut least = self.minimums.get(&id).copied().unwrap_or_default();
                let before = least;
                if window.frame.width > target.width {
                    least.0 = least.0.max(window.frame.width);
                }
                if window.frame.height > target.height {
                    least.1 = least.1.max(window.frame.height);
                }
                if least != before {
                    self.minimums.insert(id, least);
                    let minimums = &self.minimums;
                    if let (Some(tree), Some((_, area, inner))) =
                        (self.trees.get_mut(&key), self.areas.get(&key))
                        && self.fullscreen.get(&key) != Some(&id)
                    {
                        let mut apply = |to: Rect| {
                            tree.resize(&tree::Resize {
                                area: *area,
                                inner: *inner,
                                padding: config.accordion_padding,
                                id,
                                from: target,
                                to,
                                minimum: &|window| minimums.get(&window).copied().unwrap_or((0, 0)),
                            })
                        };
                        let mut moved = false;
                        if least.0 > target.width {
                            let wide = Rect {
                                width: least.0,
                                ..target
                            };
                            moved |= apply(wide)
                                || apply(Rect {
                                    x: target.x + target.width - least.0,
                                    ..wide
                                });
                        }
                        if least.1 > target.height {
                            let tall = Rect {
                                height: least.1,
                                ..target
                            };
                            moved |= apply(tall)
                                || apply(Rect {
                                    y: target.y + target.height - least.1,
                                    ..tall
                                });
                        }
                        if moved {
                            dirty.insert(key);
                        }
                    }
                }
            }
        }
        merges.sort();
        for (_, id, next) in merges {
            let mode = self.layout_for(screens, config, &next);
            join(&mut self.trees, &next, id, mode);
        }
        if let Some(focus) = self.focus
            && let Some(key) = self.windows.get(&focus).and_then(|t| t.tree.clone())
            && self.tree_focus.insert(key.clone(), focus) != Some(focus)
            && self.trees.get(&key).is_some_and(Container::has_accordion)
        {
            dirty.insert(key);
        }

        let keys: Vec<String> = self.trees.keys().cloned().collect();
        for key in keys {
            let display = self.desks.display(&key).to_owned();
            match screens
                .iter()
                .find(|s| s.id == display)
                .filter(|_| self.desks.shown(&key))
            {
                Some(screen) => {
                    let area = config.tiling_area(&screen.id, &screen.name, screen.work_area);
                    let inner = config.inner_for(&screen.id, &screen.name);
                    let placed = (display, area, inner);
                    if self.areas.get(&key) != Some(&placed) {
                        self.areas.insert(key.clone(), placed);
                        dirty.insert(key);
                    }
                }
                None => {
                    self.areas.remove(&key);
                    dirty.remove(&key);
                    for id in self.trees[&key].windows() {
                        if let Some(tracked) = self.windows.get_mut(&id) {
                            tracked.target = None;
                            tracked.settled = false;
                        }
                    }
                }
            }
        }

        for key in dirty {
            let Some(tree) = self.trees.get(&key) else {
                continue;
            };
            let Some((_, area, inner)) = self.areas.get(&key) else {
                continue;
            };
            let focus = self
                .tree_focus
                .get(&key)
                .copied()
                .filter(|id| tree.holds(*id));
            for (id, frame) in tree.frames(*area, *inner, config.accordion_padding, focus) {
                if self.parked.contains(&id) {
                    continue;
                }
                let Some(tracked) = self.windows.get_mut(&id) else {
                    continue;
                };
                let frame = if self.fullscreen.get(&key) == Some(&id) {
                    *area
                } else {
                    frame
                };
                if tracked.target != Some(frame) {
                    tracked.target = Some(frame);
                    tracked.settled = false;
                    tracked.retries = 0;
                    tracked.learned = false;
                    self.placed.insert(id);
                    moves.push(Move { id, frame });
                }
            }
        }
        again.retain(|m: &Move| {
            !self.parked.contains(&m.id)
                && !moves.iter().any(|n| n.id == m.id)
                && self.windows.get(&m.id).and_then(|t| t.target) == Some(m.frame)
        });
        moves.extend(again);
        self.seen.extend(excluded);
        if let Some(window) = focus {
            let frame = moves
                .iter()
                .find(|m| m.id == window.id)
                .map_or(window.frame, |m| m.frame);
            self.focus_display = Some(screen_for(screens, frame).id.clone());
        }
        self.trees.retain(|_, tree| !tree.children.is_empty());
        self.areas.retain(|key, _| self.trees.contains_key(key));
        self.tree_focus
            .retain(|key, _| self.trees.contains_key(key));
        moves.sort_by_key(|m| m.id);
        moves
    }

    fn tiles(&self) -> Vec<(WindowId, Rect)> {
        self.trees
            .iter()
            .filter(|(key, _)| self.areas.contains_key(*key))
            .flat_map(|(key, tree)| {
                tree.windows().into_iter().filter_map(move |id| {
                    let tracked = self.windows.get(&id)?;
                    let tile = tracked.target?;
                    (!self.parked.contains(&id)
                        && tracked.tree.as_deref() == Some(key.as_str())
                        && self.fullscreen.get(key) != Some(&id))
                    .then_some((id, tile))
                })
            })
            .collect()
    }

    fn take_drop(&mut self, id: WindowId) -> Option<Drop> {
        let drop = self.dropped.take_if(|drop| drop.id == id)?;
        (drop.at.elapsed() < DROP_LIFE).then_some(drop)
    }

    #[cfg(any(test, target_os = "macos"))]
    fn track_drag(&mut self, id: WindowId, frame: Rect) -> bool {
        if self
            .drag_target(id)
            .is_some_and(|target| !resized(frame, target) && !frame.near(target, TOLERANCE))
        {
            self.held_move = Some(id);
        }
        self.held_move == Some(id)
    }

    pub fn record_drop(&mut self, id: WindowId, frame: Rect, x: i32, y: i32) {
        self.dropped = self.is_drag(id, frame).then(|| Drop {
            id,
            point: (x, y),
            hit: self.drop_hit(id, x, y),
            at: std::time::Instant::now(),
        });
        self.held_move = None;
    }

    fn drop_hit(&self, dragged: WindowId, x: i32, y: i32) -> Option<dropzone::Hit> {
        dropzone::hit(&self.tiles(), dragged, x, y)
    }

    fn drop_on(
        &mut self,
        screens: &[Screen],
        config: &TilingConfig,
        id: WindowId,
        from: &str,
        hit: dropzone::Hit,
    ) -> Vec<String> {
        let Some(to) = self.windows.get(&hit.target).and_then(|t| t.tree.clone()) else {
            return vec![from.to_owned()];
        };
        let root = self.orientation(screens, &to);
        match hit.zone {
            dropzone::Zone::Swap => {
                if from == to {
                    if let Some(tree) = self.trees.get_mut(from) {
                        dropzone::swap(tree, None, id, hit.target);
                    }
                } else if let (Some(mut a), Some(mut b)) =
                    (self.trees.remove(from), self.trees.remove(&to))
                {
                    dropzone::swap(&mut a, Some(&mut b), id, hit.target);
                    self.trees.insert(from.to_owned(), a);
                    self.trees.insert(to.clone(), b);
                    self.transfer(id, &to);
                    self.transfer(hit.target, from);
                }
            }
            dropzone::Zone::Insert(edge) => {
                if from != to {
                    self.leave(screens, id, from);
                } else if let Some(tree) = self.trees.get_mut(from) {
                    tree.remove(id, root);
                }
                let placed = self
                    .trees
                    .get_mut(&to)
                    .is_some_and(|tree| dropzone::insert(tree, root, hit.target, id, edge));
                if !placed {
                    let mode = self.layout_for(screens, config, &to);
                    join(&mut self.trees, &to, id, mode);
                }
                if let Some(tree) = self.trees.get_mut(&to) {
                    tree.normalise(root);
                }
                self.transfer(id, &to);
            }
        }
        self.tree_focus.insert(to.clone(), id);
        vec![from.to_owned(), to]
    }

    fn transfer(&mut self, id: WindowId, key: &str) {
        let member = self.windows.get(&id).and_then(|t| t.member.clone());
        let member = self.enrol(id, key, member.as_ref(), true);
        if let Some(tracked) = self.windows.get_mut(&id) {
            tracked.tree = Some(key.to_owned());
            tracked.member = member;
            tracked.settled = false;
            tracked.target = None;
        }
    }

    pub fn drop_zone(
        &self,
        dragged: WindowId,
        frame: Rect,
        x: i32,
        y: i32,
    ) -> Option<dropzone::Hit> {
        self.is_drag(dragged, frame)
            .then(|| self.drop_hit(dragged, x, y))
            .flatten()
    }

    fn drag_target(&self, id: WindowId) -> Option<Rect> {
        let tracked = self.windows.get(&id)?;
        if tracked.tree.is_none() || self.parked.contains(&id) || self.gliding.contains(&id) {
            return None;
        }
        tracked.target
    }

    fn is_drag(&self, id: WindowId, frame: Rect) -> bool {
        self.drag_target(id).is_some_and(|target| {
            !frame.near(target, TOLERANCE)
                && (self.held_move == Some(id) || !resized(frame, target))
        })
    }

    pub fn invalidate(&mut self) {
        self.focus_display = None;
        for tracked in self.windows.values_mut() {
            tracked.target = None;
            tracked.settled = false;
            tracked.float_moved = false;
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

    pub fn restore(&mut self) -> Vec<Move> {
        let moves = self.original_moves();
        *self = Self::default();
        moves
    }

    #[cfg(unix)]
    fn moved_between_desks(&mut self, id: WindowId) {
        if let Some(tracked) = self.windows.get_mut(&id) {
            tracked.target = None;
            tracked.settled = false;
            tracked.float_moved = false;
        }
    }

    pub fn tiled(&self) -> usize {
        self.trees
            .iter()
            .filter(|(key, _)| self.desks.shown(key))
            .map(|(_, tree)| tree.windows().len())
            .sum()
    }
}

pub(crate) fn screen_for(screens: &[Screen], frame: Rect) -> &Screen {
    let (x, y) = frame.centre();
    screens
        .iter()
        .find(|s| s.work_area.contains(x, y))
        .or_else(|| screens.iter().find(|s| s.primary))
        .unwrap_or(&screens[0])
}

fn fit_frame(frame: Rect, target: &Screen, screens: &[Screen]) -> Rect {
    let area = target.work_area;
    let width = frame.width.min(area.width).max(0);
    let height = frame.height.min(area.height).max(0);
    let (cx, cy) = frame.centre();
    let (x, y) = if area.contains(cx, cy) {
        (
            frame.x.clamp(area.x, area.x + (area.width - width)),
            frame.y.clamp(area.y, area.y + (area.height - height)),
        )
    } else if let Some(source) = screens.iter().find(|s| s.work_area.contains(cx, cy)) {
        (
            area.x + (frame.x - source.work_area.x).clamp(0, area.width - width),
            area.y + (frame.y - source.work_area.y).clamp(0, area.height - height),
        )
    } else {
        (
            frame.x.clamp(area.x, area.x + (area.width - width)),
            frame.y.clamp(area.y, area.y + (area.height - height)),
        )
    };
    Rect {
        x,
        y,
        width,
        height,
    }
}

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

#[cfg(unix)]
#[derive(Debug, PartialEq, Eq)]
pub struct FocusedWindowApp {
    pub window: Option<WindowId>,
    pub name: Option<String>,
    pub bundle_id: Option<String>,
}

pub trait Desktop: Send {
    #[cfg(target_os = "macos")]
    fn identify(
        &mut self,
        _pid: i32,
        _element: core_foundation::base::CFType,
    ) -> Result<WindowId, String> {
        Err("Window identity is unavailable.".into())
    }
    #[cfg(target_os = "macos")]
    fn capture_elements(&self) -> Vec<(WindowId, core_foundation::base::CFType)> {
        Vec::new()
    }
    fn windows(&mut self) -> Result<Vec<Observed>, String>;
    fn focused(&self) -> Result<WindowId, String> {
        Err("No eligible focused window.".into())
    }
    #[cfg(unix)]
    fn focused_window_app(&self) -> Option<FocusedWindowApp> {
        None
    }
    fn pointer(&self) -> Option<(i32, i32)> {
        None
    }
    fn button_down(&self) -> bool {
        false
    }
    fn window_number(&self, _: WindowId) -> Option<u32> {
        None
    }
    fn live_frame(&self, _: WindowId) -> Result<Rect, String> {
        Err("Window frame is unavailable.".into())
    }
    fn focus(&self, _: WindowId) -> Result<(), String> {
        Err("Focus is unavailable.".into())
    }
    fn raise(&self, _: WindowId) -> Result<(), String> {
        Ok(())
    }
    fn close(&self, _: WindowId) -> Result<(), String> {
        Err("Close is unavailable.".into())
    }
    #[cfg(unix)]
    fn known_ids(&self) -> Option<BTreeSet<WindowId>> {
        None
    }

    #[cfg(unix)]
    fn set_overlay(&mut self, _: &str) {}
    fn stale(&self) -> BTreeSet<WindowId> {
        BTreeSet::new()
    }
    #[cfg(unix)]
    fn isolation_topology(&self) -> Result<isolation::Topology, String> {
        Err("Hiding Workspaces is unavailable on this system.".into())
    }
    #[cfg(unix)]
    fn recovery_topology(&self) -> Result<isolation::Topology, String> {
        self.isolation_topology()
    }
    #[cfg(unix)]
    fn fresh_isolation_snapshot(&self) -> bool {
        true
    }
    #[cfg(unix)]
    fn isolation_identity(
        &self,
        _: WindowId,
    ) -> Result<isolation::Identity, isolation::IdentityError> {
        Err(isolation::IdentityError::Read(
            "Window identity is unavailable on this system.".into(),
        ))
    }
    #[cfg(unix)]
    fn resolve_isolation(
        &mut self,
        _: &isolation::Identity,
    ) -> Result<Option<(WindowId, Rect)>, isolation::IdentityError> {
        Err(isolation::IdentityError::Read(
            "Workspace recovery is unavailable on this system.".into(),
        ))
    }
    fn place(&mut self, moves: &[Move]) -> Result<(), String> {
        self.apply(moves);
        Ok(())
    }
    fn gliding(&self) -> BTreeSet<WindowId> {
        BTreeSet::new()
    }
    fn finished_glides(&mut self) -> Vec<(WindowId, Rect)> {
        Vec::new()
    }
    fn apply(&mut self, moves: &[Move]);
    #[cfg(target_os = "macos")]
    fn layout_change(&self) -> Option<crate::highlight::LayoutChange> {
        None
    }
    fn apply_animated(&mut self, moves: &[Move], _animation: &animation::AnimationConfig) {
        self.apply(moves);
    }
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

pub fn system_desktop(_app: &tauri::AppHandle) -> Box<dyn Desktop> {
    #[cfg(target_os = "macos")]
    {
        Box::new(macos::AxDesktop::new(_app.clone()))
    }
    #[cfg(not(target_os = "macos"))]
    {
        Box::new(Unsupported)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Tick { active: bool },
    Restore,
}

pub struct Tiler {
    #[cfg(unix)]
    pub(crate) restart: restart::Restart,
    engine: Engine,
    desktop: Box<dyn Desktop>,
    active: bool,
    pub(crate) observed: Vec<Observed>,
    tiled_now: BTreeSet<WindowId>,
    parked_frames: BTreeMap<WindowId, (Rect, Rect)>,
}

impl Tiler {
    pub fn new(desktop: Box<dyn Desktop>) -> Self {
        Self {
            #[cfg(unix)]
            restart: restart::Restart::default(),
            engine: Engine::default(),
            desktop,
            active: false,
            observed: Vec::new(),
            tiled_now: BTreeSet::new(),
            parked_frames: BTreeMap::new(),
        }
    }

    #[cfg(any(test, target_os = "macos"))]
    pub(crate) fn overview_tiles(
        &self,
        desk: &str,
        screen: &Screen,
        config: &TilingConfig,
    ) -> Vec<crate::bar::overview::Tile> {
        let engine = &self.engine;
        let Some(tree) = engine.trees.get(desk) else {
            return Vec::new();
        };
        let area = config.tiling_area(&screen.id, &screen.name, screen.work_area);
        let inner = config.inner_for(&screen.id, &screen.name);
        let focus = engine
            .tree_focus
            .get(desk)
            .copied()
            .filter(|id| tree.holds(*id));
        let fullscreen = engine.fullscreen.get(desk);
        tree.frames(area, inner, config.accordion_padding, focus)
            .into_iter()
            .filter_map(|(id, frame)| {
                let app = &engine.apps.get(&id)?.1;
                let frame = if fullscreen == Some(&id) { area } else { frame };
                crate::bar::overview::Tile::new(id, app.clone(), frame, screen.work_area)
            })
            .collect()
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn identify(
        &mut self,
        pid: i32,
        element: core_foundation::base::CFType,
    ) -> Result<WindowId, String> {
        self.desktop.identify(pid, element)
    }

    #[cfg(unix)]
    pub(crate) fn desktop(&mut self) -> &mut dyn Desktop {
        &mut *self.desktop
    }

    #[cfg(unix)]
    pub(crate) fn set_parked(&mut self, isolation: &isolation::Isolation) {
        self.engine.parked = isolation.parked_ids();
        self.parked_frames = self
            .engine
            .parked
            .iter()
            .filter_map(|&id| Some((id, isolation.parked_geometry(id)?)))
            .collect();
    }

    fn logical_windows(&self, mut windows: Vec<Observed>) -> Result<Vec<Observed>, String> {
        if self.parked_frames.is_empty() {
            return Ok(windows);
        }
        let stale = self.desktop.stale();
        for window in &mut windows {
            if let Some((logical, parked)) = self.parked_frames.get(&window.id) {
                if stale.contains(&window.id) || window.frame != *parked {
                    return Err("Could not confirm the parked windows' current frames.".into());
                }
                window.frame = *logical;
            }
        }
        Ok(windows)
    }

    #[cfg(unix)]
    pub(crate) fn ready_for_isolation(&self) -> bool {
        self.active && self.engine.config.is_some()
    }

    #[cfg(unix)]
    pub(crate) fn isolation_candidates(&self, config: &TilingConfig) -> Vec<Observed> {
        self.observed
            .iter()
            .filter(|window| {
                !self.engine.is_excluded(window, config) && !self.engine.is_overlay(window, config)
            })
            .cloned()
            .collect()
    }

    #[cfg(unix)]
    pub(crate) fn managed_observed(&self, config: &TilingConfig) -> Vec<Observed> {
        self.observed
            .iter()
            .filter(|window| !self.engine.is_excluded(window, config))
            .cloned()
            .collect()
    }

    #[cfg(unix)]
    pub(crate) fn release_window(&mut self, screens: &[Screen], id: WindowId) {
        self.engine.release_window(screens, id);
    }

    #[cfg(any(target_os = "macos", test))]
    pub(crate) fn capture_order(&self) -> Vec<(WindowId, String, usize)> {
        let stale = self.desktop.stale();
        self.engine
            .trees
            .iter()
            .filter(|(desk, _)| self.engine.desks.is_desk(desk))
            .flat_map(|(desk, tree)| {
                tree.windows()
                    .into_iter()
                    .enumerate()
                    .filter(|(_, id)| {
                        self.engine.desks.members.get(id) == Some(desk)
                            && self.observed.iter().any(|window| window.id == *id)
                            && !stale.contains(id)
                    })
                    .map(|(order, id)| (id, desk.clone(), order))
            })
            .collect()
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn capture_elements(&self) -> Vec<(WindowId, core_foundation::base::CFType)> {
        self.desktop.capture_elements()
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn capture_windows(&self) -> Vec<(core_foundation::base::CFType, String, usize)> {
        let order = self.capture_order();
        self.desktop
            .capture_elements()
            .into_iter()
            .filter_map(|(id, element)| {
                let (_, desk, index) = order.iter().find(|(candidate, _, _)| *candidate == id)?;
                Some((element, desk.clone(), *index))
            })
            .collect()
    }

    #[cfg(unix)]
    pub(crate) fn rename_desk(&mut self, old: &str, new: &str) {
        if old == new {
            return;
        }
        let engine = &mut self.engine;
        if let Some(tree) = engine.trees.remove(old) {
            engine.trees.insert(new.into(), tree);
        }
        if let Some(area) = engine.areas.remove(old) {
            engine.areas.insert(new.into(), area);
        }
        if let Some(window) = engine.fullscreen.remove(old) {
            engine.fullscreen.insert(new.into(), window);
        }
        for tracked in engine.windows.values_mut() {
            for field in [&mut tracked.tree, &mut tracked.member] {
                if field.as_deref() == Some(old) {
                    *field = Some(new.into());
                }
            }
        }
    }

    #[cfg(unix)]
    pub(crate) fn window_apps(&self) -> Vec<(WindowId, String)> {
        let engine = &self.engine;
        let name = |id: WindowId| {
            engine
                .apps
                .get(&id)
                .map(|(_, app)| app.clone())
                .or_else(|| {
                    self.observed
                        .iter()
                        .find(|window| window.id == id)
                        .map(|window| window.app_name.clone())
                })
                .unwrap_or_default()
        };
        let mut listed = BTreeSet::new();
        let mut apps = Vec::new();
        let rest: BTreeSet<WindowId> = engine
            .apps
            .keys()
            .copied()
            .chain(self.observed.iter().map(|window| window.id))
            .collect();
        for id in engine
            .trees
            .values()
            .flat_map(Container::windows)
            .chain(rest)
        {
            if listed.insert(id) {
                apps.push((id, name(id)));
            }
        }
        apps
    }

    #[cfg(unix)]
    pub(crate) fn set_desks(&mut self, mut desks: DeskView) {
        for (id, desk) in &self.engine.reassigned {
            desks.members.insert(*id, desk.clone());
        }
        self.engine.desks = desks;
    }

    #[cfg(unix)]
    pub(crate) fn take_reassigned(&mut self) -> BTreeMap<WindowId, String> {
        std::mem::take(&mut self.engine.reassigned)
    }

    #[cfg(unix)]
    pub(crate) fn just_tiled(&self, id: WindowId) -> bool {
        self.tiled_now.contains(&id)
    }

    #[cfg(unix)]
    pub(crate) fn tiled(&self) -> usize {
        self.engine.tiled()
    }

    #[cfg(unix)]
    pub(crate) fn retile(
        &mut self,
        screens: &[Screen],
        config: Option<&TilingConfig>,
    ) -> Result<(), String> {
        let Some(config) = config
            .cloned()
            .or_else(|| self.engine.config.clone())
            .filter(|_| self.active)
        else {
            return Ok(());
        };
        let windows = self.desktop.windows()?;
        let windows = self.logical_windows(windows)?;
        self.engine.focus = self.focused();
        self.engine.gliding = self.desktop.gliding();
        self.engine.finished = self.desktop.finished_glides();
        let moves = self.engine.step(screens, &windows, &config);
        self.desktop.apply(&moves);
        self.tiled_now = moves.iter().map(|m| m.id).collect();
        self.observed = windows;
        Ok(())
    }

    #[cfg(unix)]
    pub(crate) fn known_ids(&self) -> Option<BTreeSet<WindowId>> {
        self.desktop.known_ids()
    }

    #[cfg(unix)]
    pub(crate) fn set_overlay(&mut self, overlay: &str) {
        self.engine.overlay = overlay.to_owned();
        self.desktop.set_overlay(overlay);
    }

    #[cfg(unix)]
    pub(crate) fn has_placements(&self) -> bool {
        !self.engine.placed.is_empty()
    }

    #[cfg(unix)]
    pub(crate) fn collect_stranded(
        &mut self,
        screens: &[Screen],
        config: &TilingConfig,
    ) -> Result<(), String> {
        if screens.is_empty() {
            return Err("No display is available for recovery.".into());
        }
        for w in self.desktop.windows()? {
            if config.excludes_macos(w.bundle_id.as_deref(), &w.app_name) {
                continue;
            }
            let (x, y) = w.frame.centre();
            if !screens.iter().any(|s| s.work_area.contains(x, y)) {
                self.engine.remember(&w);
                self.engine.placed.insert(w.id);
            }
        }
        Ok(())
    }

    #[cfg(unix)]
    pub(crate) fn sample(&mut self) -> Result<Option<WindowId>, String> {
        let windows = self.desktop.windows()?;
        self.observed = self.logical_windows(windows)?;
        Ok(self.focused())
    }

    #[cfg(unix)]
    pub(crate) fn focused(&self) -> Option<WindowId> {
        self.desktop
            .focused()
            .ok()
            .filter(|id| !self.engine.parked.contains(id))
    }

    #[cfg(unix)]
    pub(crate) fn focused_excluded(&self, config: &TilingConfig) -> Option<&Observed> {
        let id = self.focused()?;
        self.observed
            .iter()
            .find(|window| window.id == id)
            .filter(|window| config.excludes_macos(window.bundle_id.as_deref(), &window.app_name))
    }

    #[cfg(unix)]
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub(crate) fn drop_zone_now(&self) -> Option<(Rect, dropzone::Zone, Option<u32>)> {
        let (x, y) = self.desktop.pointer()?;
        let dragged = self.desktop.focused().ok()?;
        let frame = self.drag_frame(dragged)?;
        let hit = self.engine.drop_zone(dragged, frame, x, y)?;
        Some((hit.rect, hit.zone, self.desktop.window_number(dragged)))
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn track_drag(&mut self) -> bool {
        if !self.active {
            return false;
        }
        if self.engine.held_move.is_some() {
            return true;
        }
        let Ok(id) = self.desktop.focused() else {
            return false;
        };
        self.engine.drag_target(id).is_some()
            && self
                .drag_frame(id)
                .is_some_and(|frame| self.engine.track_drag(id, frame))
    }

    #[cfg(unix)]
    fn drag_frame(&self, id: WindowId) -> Option<Rect> {
        #[cfg(target_os = "macos")]
        if let Some(frame) = self.desktop.window_number(id).and_then(macos::server_frame) {
            return Some(frame);
        }
        self.desktop.live_frame(id).ok()
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn record_drop(&mut self, point: Option<(i32, i32)>) {
        let id = self
            .engine
            .held_move
            .or_else(|| self.desktop.focused().ok());
        if let (Some(id), Some((x, y))) = (id, point)
            && let Some(frame) = self.drag_frame(id)
        {
            self.engine.record_drop(id, frame, x, y);
        } else {
            self.engine.held_move = None;
        }
    }

    #[cfg(unix)]
    pub(crate) fn focus(&self, id: WindowId) -> Result<(), String> {
        self.desktop.focus(id)
    }

    #[cfg(unix)]
    pub(crate) fn raise(&self, ids: &[WindowId]) {
        for id in ids {
            let _ = self.desktop.raise(*id);
        }
    }

    #[cfg(unix)]
    pub(crate) fn record_transfers(&mut self, moves: &[Move]) {
        for m in moves {
            if let Some(w) = self.observed.iter().find(|w| w.id == m.id) {
                self.engine.remember(w);
                self.engine.placed.insert(w.id);
                self.engine.moved_between_desks(w.id);
                if let Some(tracked) = self.engine.windows.get_mut(&w.id) {
                    tracked.last = m.frame;
                }
            }
        }
    }

    #[cfg(unix)]
    pub(crate) fn place(&mut self, moves: &[Move], screens: &[Screen]) -> Result<(), String> {
        if moves.is_empty() {
            return Ok(());
        }
        self.record_transfers(moves);
        self.desktop.place(moves)?;
        let after = self.desktop.windows()?;
        match unplaced(screens, moves, &after, &self.desktop.stale()).len() {
            0 => Ok(()),
            1 => Err("A window did not reach its display.".into()),
            n => Err(format!("{n} windows did not reach their display.")),
        }
    }

    #[cfg(all(unix, any(target_os = "macos", test)))]
    pub(crate) fn acknowledge_placement(&mut self, id: WindowId) {
        if let Some(window) = self.observed.iter().find(|w| w.id == id) {
            if self
                .engine
                .config
                .as_ref()
                .is_some_and(|config| self.engine.is_excluded(window, config))
            {
                return;
            }
            self.engine.remember(window);
            self.engine.placed.insert(id);
        }
        if let Some(tracked) = self.engine.windows.get_mut(&id) {
            tracked.float_moved = false;
            match self.desktop.live_frame(id) {
                Ok(frame) => {
                    tracked.last = frame;
                    tracked.target = Some(frame);
                    tracked.settled = true;
                    tracked.retries = 0;
                    let is_ordinary_float = tracked.tree.is_none()
                        && self.observed.iter().find(|w| w.id == id).is_some_and(|w| {
                            self.engine
                                .config
                                .as_ref()
                                .is_none_or(|config| !self.engine.is_overlay(w, config))
                        });
                    if is_ordinary_float {
                        self.engine.floating_frames.insert(id, frame);
                    }
                }
                Err(_) => {
                    tracked.target = None;
                    tracked.settled = false;
                }
            }
        }
    }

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
        for m in &old {
            if let Some(tracked) = self.engine.windows.get_mut(&m.id) {
                tracked.last = m.frame;
                tracked.float_moved = false;
            }
        }
        self.desktop.place(&old)
    }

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
        let mut observed = self.logical_windows(observed)?;
        let id = match self.desktop.focused() {
            Ok(id) => id,
            Err(error) => {
                #[cfg(unix)]
                if let Some(app) = self.desktop.focused_window_app()
                    && config
                        .excludes_macos(app.bundle_id.as_deref(), app.name.as_deref().unwrap_or(""))
                {
                    let name = app
                        .name
                        .as_deref()
                        .or(app.bundle_id.as_deref())
                        .unwrap_or("This app");
                    return Err(format!("{name} is excluded."));
                }
                return Err(error);
            }
        };
        let Some(focused_window) = (!self.engine.parked.contains(&id))
            .then(|| observed.iter().find(|window| window.id == id).cloned())
            .flatten()
        else {
            return Err("Focus an eligible visible window first.".into());
        };
        if self.engine.is_excluded(&focused_window, config) {
            return Err(format!("{} is excluded.", focused_window.app_name));
        }
        #[cfg(target_os = "macos")]
        let _accordion_focus_change;
        if action == CloseOthers {
            let Some(own) = self.engine.windows.get(&id).and_then(|w| w.tree.clone()) else {
                return Err("Focus a tiled window first.".into());
            };
            let desk = self.engine.desks.is_desk(&own);
            let focused = self.desktop.live_frame(id)?.centre();
            let area = screens
                .iter()
                .map(|s| s.work_area)
                .find(|r| r.contains(focused.0, focused.1))
                .ok_or("Focused window is outside the connected displays.")?;
            for candidate in &observed {
                if self.engine.is_excluded(candidate, config) {
                    continue;
                }
                let Some(tree) = (candidate.id != id
                    && !self.engine.parked.contains(&candidate.id))
                .then(|| self.engine.windows.get(&candidate.id))
                .flatten()
                .and_then(|w| w.tree.as_ref()) else {
                    continue;
                };
                if desk != self.engine.desks.is_desk(tree) || (desk && *tree != own) {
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
        if action == Float && self.engine.is_overlay(&focused_window, config) {
            return Err("The overlay always follows focus.".into());
        }
        self.engine.focus = Some(id);
        self.engine.gliding = self.desktop.gliding();
        self.engine.finished = self.desktop.finished_glides();
        let moves = self.engine.step(screens, &observed, config);
        self.desktop.apply_animated(&moves, &config.animation);
        let tree = self.engine.windows[&id].tree.clone();
        if action == Float {
            let want_float = tree.is_some();
            let rule_floats = config.floats(
                focused_window.bundle_id.as_deref(),
                &focused_window.app_name,
            );
            if want_float == rule_floats {
                self.engine.float_overrides.remove(&id);
            } else {
                self.engine.float_overrides.insert(id, want_float);
            }
            if let Some(tree) = tree {
                if self.engine.fullscreen.get(&tree) == Some(&id) {
                    self.engine.fullscreen.remove(&tree);
                }
                if let Some(order) = self.engine.trees.get(&tree).map(Container::windows)
                    && let Some(index) = order.iter().position(|w| *w == id)
                {
                    let slot = match index {
                        0 => order.get(1).map(|&anchor| (anchor, false)),
                        _ => Some((order[index - 1], true)),
                    };
                    if let Some((anchor, after)) = slot {
                        self.engine.float_slots.insert(
                            id,
                            FloatSlot {
                                tree: tree.clone(),
                                anchor,
                                after,
                            },
                        );
                    }
                }
                let display = self.engine.desks.display(&tree).to_owned();
                if let Some(&frame) = self
                    .engine
                    .floating_frames
                    .get(&id)
                    .or_else(|| self.engine.originals.get(&id))
                {
                    let (x, y) = frame.centre();
                    let screen = screens
                        .iter()
                        .find(|s| s.id == display)
                        .or_else(|| screens.iter().find(|s| s.work_area.contains(x, y)))
                        .unwrap_or(&screens[0]);
                    let area = screen.work_area;
                    if area.width > 0 && area.height > 0 {
                        let reachable = fit_frame(frame, screen, screens);
                        self.desktop.apply(&[Move {
                            id,
                            frame: reachable,
                        }]);
                        self.engine.floating_frames.insert(id, reachable);
                        if let Some(w) = observed.iter_mut().find(|w| w.id == id) {
                            w.frame = reachable;
                        }
                        if let Some(tracked) = self.engine.windows.get_mut(&id) {
                            tracked.last = reachable;
                            tracked.float_moved = false;
                        }
                    }
                }
            } else {
                self.engine.floating_frames.insert(id, focused_window.frame);
            }
        } else {
            let key = tree.ok_or("Focus a tiled window first.")?;
            let (_, area, gap) = self
                .engine
                .areas
                .get(&key)
                .cloned()
                .ok_or("Focus a tiled window first.")?;
            let tree = self
                .engine
                .trees
                .get_mut(&key)
                .ok_or("No layout on this display.")?;
            match action {
                Fullscreen => {
                    if self.engine.fullscreen.remove(&key) != Some(id) {
                        self.engine.fullscreen.insert(key.clone(), id);
                    }
                }
                _ => {
                    if let Some(target) =
                        tree.edit(action, id, area, gap, config.accordion_padding)?
                    {
                        let accordion = tree.has_accordion();
                        #[cfg(target_os = "macos")]
                        if accordion {
                            _accordion_focus_change = self.desktop.layout_change();
                        }
                        self.desktop.focus(target)?;
                        self.engine.focus = Some(target);
                        if !accordion {
                            return Ok(());
                        }
                    } else {
                        self.engine.areas.remove(&key);
                    }
                }
            }
            if action == Fullscreen {
                self.engine.areas.remove(&key);
            }
        }
        self.engine.gliding = self.desktop.gliding();
        self.engine.finished = self.desktop.finished_glides();
        let moves = self.engine.step(screens, &observed, config);
        self.desktop.apply_animated(&moves, &config.animation);
        for m in &moves {
            if let Some(w) = observed.iter_mut().find(|w| w.id == m.id) {
                w.frame = m.frame;
            }
        }
        self.observed = observed;
        Ok(())
    }
    pub fn run(
        &mut self,
        command: Command,
        screens: &[Screen],
        config: &TilingConfig,
    ) -> Result<usize, String> {
        match command {
            Command::Restore => {
                if !self.engine.placed.is_empty() {
                    let live = self.desktop.windows()?;
                    let mut excluded: BTreeSet<WindowId> = live
                        .iter()
                        .filter(|w| config.excludes_macos(w.bundle_id.as_deref(), &w.app_name))
                        .map(|w| w.id)
                        .collect();
                    excluded.extend(self.engine.apps.iter().filter_map(|(&id, (bundle, name))| {
                        config.excludes_macos(bundle.as_deref(), name).then_some(id)
                    }));
                    for id in excluded {
                        self.engine.placed.remove(&id);
                        self.engine.originals.remove(&id);
                    }
                    if self.engine.placed.is_empty() {
                        self.engine = Engine::default();
                        self.active = false;
                        return Ok(0);
                    }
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
                        let mut kept = Engine::default();
                        for id in &stranded {
                            if let Some(frame) = self.engine.originals.get(id) {
                                kept.originals.insert(*id, *frame);
                                if let Some(app) = self.engine.apps.get(id) {
                                    kept.apps.insert(*id, app.clone());
                                }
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
                self.engine.held_move = None;
                self.engine.dropped = None;
                self.tiled_now.clear();
                Ok(self.engine.tiled())
            }
            Command::Tick { active: true } => {
                if !self.active {
                    self.engine.invalidate();
                    self.active = true;
                }
                let windows = self
                    .desktop
                    .windows()
                    .inspect_err(|_| self.active = false)?;
                let windows = self.logical_windows(windows)?;
                #[cfg(unix)]
                if !self.restore_restart(screens, &windows, config) {
                    return Ok(self.engine.tiled());
                }
                self.engine.focus = self.desktop.focused().ok();
                self.engine.button = self.desktop.button_down();
                self.engine.gliding = self.desktop.gliding();
                self.engine.finished = self.desktop.finished_glides();
                let moves = self.engine.step(screens, &windows, config);
                self.desktop.apply_animated(&moves, &config.animation);
                self.tiled_now = moves.iter().map(|m| m.id).collect();
                self.observed = windows;
                Ok(self.engine.tiled())
            }
        }
    }
}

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

    fn settle(windows: &mut [Observed], moves: &[Move]) {
        for m in moves {
            if let Some(w) = windows.iter_mut().find(|w| w.id == m.id) {
                w.frame = m.frame;
            }
        }
    }

    #[test]
    fn an_accordion_follows_focus_and_tiles_ignore_it() {
        let screens = [screen("A", "Built-in", rect(0, 0, 1000, 500), true)];
        let mut windows: Vec<Observed> = (1..=4)
            .map(|id| window(id, "Editor", rect(10 * id as i32, 10, 300, 300)))
            .collect();
        let config: TilingConfig = serde_json::from_value(
            serde_json::json!({"inner": 0, "outer": 0, "layout": "accordion", "accordionPadding": 30}),
        )
        .unwrap();
        let mut engine = Engine::default();
        let spans = |moves: &[Move]| {
            moves
                .iter()
                .map(|m| (m.id, m.frame.x, m.frame.x + m.frame.width))
                .collect::<Vec<_>>()
        };
        engine.focus = Some(1);
        let moves = engine.step(&screens, &windows, &config);
        settle(&mut windows, &moves);
        assert!(engine.step(&screens, &windows, &config).is_empty());
        engine.focus = Some(3);
        let moves = engine.step(&screens, &windows, &config);
        assert_eq!(spans(&moves), [(2, 0, 940)]);
        settle(&mut windows, &moves);
        assert!(engine.step(&screens, &windows, &config).is_empty());

        let tiles = no_gaps();
        let mut engine = Engine::default();
        let moves = engine.step(&screens, &windows, &tiles);
        settle(&mut windows, &moves);
        engine.focus = Some(2);
        assert!(engine.step(&screens, &windows, &tiles).is_empty());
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
    fn manual_drags_retile_once_and_refused_tiles_are_retried_a_few_times() {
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
        windows[1].frame = rect(400, 50, 400, 300);
        assert!(engine.step(&screens, &windows, &config).is_empty());
        windows[1].frame = rect(1300, 50, 400, 300);
        assert!(engine.step(&screens, &windows, &config).is_empty());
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
        windows[0].frame = rect(0, 0, 1000, 500);
        windows[1].frame = rect(1000, 0, 1000, 700);
        assert!(engine.step(&screens, &windows, &config).is_empty());
        for _ in 0..RETRIES {
            assert_eq!(
                engine.step(&screens, &windows, &config),
                vec![Move {
                    id: 2,
                    frame: rect(1000, 0, 1000, 500)
                }]
            );
        }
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
        windows[0].frame = rect(0, 0, 600, 500);
        assert!(engine.step(&screens, &windows, &config).is_empty());
        for _ in 0..RETRIES {
            assert_eq!(engine.step(&screens, &windows, &config).len(), 1);
        }
        let moves = engine.step(&screens, &windows, &config);
        assert!(moves.iter().any(|m| m.id == 2));
        settle(&mut windows, &moves);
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
        settle(&mut windows, &moves);
        config.displays[0].inner = Some(rules::InnerGapInput::Axes {
            horizontal: Some(20),
            vertical: None,
        });
        let moves = engine.step(&screens, &windows, &config);
        assert_eq!(
            moves,
            vec![
                Move {
                    id: 1,
                    frame: rect(1680, 50, 320, 450)
                },
                Move {
                    id: 5,
                    frame: rect(1000, 50, 320, 450)
                },
                Move {
                    id: 6,
                    frame: rect(1340, 50, 320, 450)
                },
            ]
        );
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
        let saved = std::mem::replace(&mut *windows.lock().unwrap(), Err("denied".into()));
        assert!(tiler.run(active, &screens, &config).is_err());
        assert_eq!(applied.lock().unwrap().len(), 1);
        *windows.lock().unwrap() = saved;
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

    #[test]
    fn restore_skips_an_excluded_window_tiled_before_the_rule_even_while_hidden() {
        let screens = [screen("A", "Built-in", rect(0, 0, 1000, 500), true)];
        let windows = Arc::new(Mutex::new(Ok(vec![
            window(1, "Editor", rect(5, 5, 50, 50)),
            window(2, "Grabit", rect(60, 5, 50, 50)),
        ])));
        let applied = Arc::new(Mutex::new(Vec::new()));
        let mut tiler = Tiler::new(Box::new(Fake {
            windows: windows.clone(),
            applied: applied.clone(),
        }));
        let config = no_gaps();
        assert_eq!(
            tiler.run(Command::Tick { active: true }, &screens, &config),
            Ok(2)
        );
        if let Ok(list) = &mut *windows.lock().unwrap() {
            list.retain(|w| w.id != 2);
        }
        let mut excluded = config.clone();
        excluded.exclude.push(AppRule {
            bundle_id: Some("com.example.Grabit".into()),
            ..AppRule::default()
        });
        applied.lock().unwrap().clear();
        assert_eq!(tiler.run(Command::Restore, &screens, &excluded), Ok(0));
        let moved: Vec<WindowId> = applied.lock().unwrap().iter().map(|m| m.id).collect();
        assert_eq!(moved, [1]);
    }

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
        assert_eq!(frame(), rect(10, 30, 980, 580));
        tiler.action(Action::Fullscreen, &screens, &config).unwrap();
        assert_eq!(frame(), tiled);
        tiler.action(Action::Float, &screens, &config).unwrap();
        assert_eq!(frame(), initial);
        tiler.action(Action::Float, &screens, &config).unwrap();
        assert_eq!(tiler.engine.tiled(), 3);
        assert_eq!(frame(), tiled);
        tiler
            .action(Action::CloseOthers, &screens, &config)
            .unwrap();
        assert_eq!(*closed.lock().unwrap(), vec![2]);
        closed.lock().unwrap().clear();
        windows.lock().unwrap()[1].frame = rect(1200, 30, 200, 150);
        tiler
            .action(Action::CloseOthers, &screens, &config)
            .unwrap();
        assert!(closed.lock().unwrap().is_empty());
        windows.lock().unwrap()[0].frame = rect(1300, 30, 200, 150);
        tiler
            .action(Action::CloseOthers, &screens, &config)
            .unwrap();
        assert_eq!(*closed.lock().unwrap(), vec![2, 3]);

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
    fn desks(
        members: &[(WindowId, &str)],
        displays: &[(&str, &str)],
        selected: &[(&str, &str)],
    ) -> DeskView {
        let owned = |pairs: &[(&str, &str)]| {
            pairs
                .iter()
                .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
                .collect()
        };
        DeskView {
            members: members
                .iter()
                .map(|(id, desk)| (*id, (*desk).to_owned()))
                .collect(),
            displays: owned(displays),
            selected: owned(selected),
            layouts: BTreeMap::new(),
        }
    }

    #[cfg(unix)]
    #[test]
    fn window_apps_follow_the_tiling_order_then_the_other_known_windows() {
        let mut tiler = Tiler::new(Box::new(Fake {
            windows: Arc::new(Mutex::new(Ok(Vec::new()))),
            applied: Arc::new(Mutex::new(Vec::new())),
        }));
        let mut design = Container::default();
        design.insert(5);
        design.insert(2);
        tiler.engine.trees.insert("Design".into(), design);
        tiler.engine.apps.insert(2, (None, "Safari".into()));
        tiler.engine.apps.insert(5, (None, "Mail".into()));
        tiler.observed = vec![window(1, "Notes", rect(0, 0, 10, 10))];
        assert_eq!(
            tiler.window_apps(),
            [
                (5, "Mail".to_owned()),
                (2, "Safari".to_owned()),
                (1, "Notes".to_owned())
            ]
        );
    }

    #[test]
    fn a_workspace_layout_wins_over_its_display_and_the_default() {
        let screens = vec![screen("B", "DELL", rect(0, 0, 1000, 500), true)];
        let mut windows = vec![
            window(1, "Editor", rect(10, 10, 100, 100)),
            window(2, "Browser", rect(20, 20, 100, 100)),
        ];
        let mut config = no_gaps();
        config.displays = vec![rules::DisplayRule {
            id: Some("B".into()),
            layout: Some(tree::Mode::Accordion),
            ..Default::default()
        }];
        let mut engine = Engine {
            desks: desks(
                &[(1, "Design"), (2, "Design")],
                &[("Design", "B")],
                &[("B", "Design")],
            ),
            ..Engine::default()
        };
        engine
            .desks
            .layouts
            .insert("Design".into(), tree::Mode::Tiles);
        let moves = engine.step(&screens, &windows, &config);
        settle(&mut windows, &moves);
        engine.step(&screens, &windows, &config);
        assert_eq!(engine.trees["Design"].mode, tree::Mode::Tiles);

        engine.trees.get_mut("Design").unwrap().mode = tree::Mode::Accordion;
        engine.step(&screens, &windows, &config);
        assert_eq!(engine.trees["Design"].mode, tree::Mode::Accordion);

        engine.trees.get_mut("Design").unwrap().mode = tree::Mode::Tiles;
        engine.desks.layouts.clear();
        engine.step(&screens, &windows, &config);
        assert_eq!(engine.trees["Design"].mode, tree::Mode::Accordion);

        config.displays.clear();
        config.layout = tree::Mode::Accordion;
        engine
            .desks
            .layouts
            .insert("Design".into(), tree::Mode::Tiles);
        engine.step(&screens, &windows, &config);
        assert_eq!(engine.trees["Design"].mode, tree::Mode::Tiles);
    }

    #[test]
    fn a_workspace_takes_the_layout_of_the_display_it_moves_to() {
        let screens = vec![
            screen("A", "Built-in", rect(0, 0, 1000, 500), true),
            screen("B", "DELL", rect(1000, 0, 1000, 500), false),
        ];
        let mut windows = vec![
            window(1, "Editor", rect(1100, 10, 100, 100)),
            window(2, "Browser", rect(1200, 20, 100, 100)),
        ];
        let mut config = no_gaps();
        config.displays = vec![rules::DisplayRule {
            id: Some("B".into()),
            layout: Some(tree::Mode::Accordion),
            ..Default::default()
        }];
        let mut engine = Engine {
            desks: desks(
                &[(1, "Design"), (2, "Design")],
                &[("Design", "B")],
                &[("B", "Design")],
            ),
            ..Engine::default()
        };
        let moves = engine.step(&screens, &windows, &config);
        settle(&mut windows, &moves);
        engine.step(&screens, &windows, &config);
        assert_eq!(engine.trees["Design"].mode, tree::Mode::Accordion);

        engine.desks.displays.insert("Design".into(), "A".into());
        engine.desks.selected.clear();
        engine.desks.selected.insert("A".into(), "Design".into());
        for _ in 0..3 {
            let moves = engine.step(&screens, &windows, &config);
            settle(&mut windows, &moves);
        }
        assert_eq!(engine.trees["Design"].mode, tree::Mode::Tiles);

        engine.desks.displays.insert("Design".into(), "B".into());
        engine.desks.selected.clear();
        engine.desks.selected.insert("B".into(), "Design".into());
        engine.step(&screens, &windows, &config);
        assert_eq!(engine.trees["Design"].mode, tree::Mode::Accordion);
    }

    #[test]
    fn a_gap_only_display_rule_keeps_the_trees() {
        let screens = vec![screen("A", "Built-in", rect(0, 0, 1000, 500), true)];
        let mut windows = vec![
            window(1, "Editor", rect(0, 0, 100, 100)),
            window(2, "Browser", rect(10, 10, 100, 100)),
        ];
        let mut config = no_gaps();
        let mut engine = Engine::default();
        let moves = engine.step(&screens, &windows, &config);
        settle(&mut windows, &moves);
        engine.step(&screens, &windows, &config);
        engine.trees.get_mut("A").unwrap().mode = tree::Mode::Accordion;
        config.displays = vec![rules::DisplayRule {
            id: Some("A".into()),
            inner: Some(rules::InnerGapInput::Axes {
                horizontal: Some(4),
                vertical: None,
            }),
            ..Default::default()
        }];
        engine.step(&screens, &windows, &config);
        assert_eq!(engine.trees["A"].mode, tree::Mode::Accordion);
        config.displays[0].layout = Some(tree::Mode::Tiles);
        engine.step(&screens, &windows, &config);
        assert_eq!(engine.trees["A"].mode, tree::Mode::Tiles);
    }

    #[test]
    fn capture_reads_both_desk_trees_without_placing_or_registering_windows() {
        struct CaptureDesktop;
        impl Desktop for CaptureDesktop {
            fn windows(&mut self) -> Result<Vec<Observed>, String> {
                panic!("capture must not enumerate")
            }
            fn apply(&mut self, _: &[Move]) {
                panic!("capture must not place")
            }
            fn stale(&self) -> BTreeSet<WindowId> {
                BTreeSet::from([2])
            }
        }
        let screens = [screen("A", "Built-in", rect(0, 0, 1000, 500), true)];
        let windows = vec![
            window(1, "Editor", rect(10, 10, 100, 100)),
            window(2, "Editor", rect(20, 20, 100, 100)),
            window(3, "Mail", rect(30, 30, 100, 100)),
        ];
        let mut tiler = Tiler::new(Box::new(CaptureDesktop));
        tiler.engine.desks = desks(
            &[(1, "1"), (2, "1"), (3, "2")],
            &[("1", "A"), ("2", "A")],
            &[("A", "1")],
        );
        tiler.engine.step(&screens, &windows, &no_gaps());
        tiler.observed = windows;
        assert_eq!(
            tiler.capture_order(),
            [(1, "1".into(), 0), (3, "2".into(), 0)]
        );
        tiler.engine.desks.members.remove(&1);
        assert_eq!(tiler.capture_order(), [(3, "2".into(), 0)]);
        tiler.observed.clear();
        assert!(tiler.capture_order().is_empty());
    }

    #[test]
    fn overview_projects_an_inactive_tree_without_observing_or_moving_windows() {
        struct OverviewDesktop;
        impl Desktop for OverviewDesktop {
            fn windows(&mut self) -> Result<Vec<Observed>, String> {
                panic!("the overview must use the existing tree")
            }
            fn apply(&mut self, _: &[Move]) {
                panic!("the overview must not move windows")
            }
        }
        let screens = [screen("A", "Built-in", rect(-1000, 0, 1000, 500), true)];
        let mut tiler = Tiler::new(Box::new(OverviewDesktop));
        tiler.engine.desks = desks(
            &[(7, "Hidden")],
            &[("Hidden", "A"), ("Shown", "A")],
            &[("A", "Shown")],
        );
        let config = no_gaps();
        let moves = tiler.engine.step(
            &screens,
            &[window(7, "Editor", rect(-990, 20, 100, 100))],
            &config,
        );
        assert!(moves.is_empty());
        let tiles = tiler.overview_tiles("Hidden", &screens[0], &config);
        assert_eq!(tiles.len(), 1);
        assert_eq!(tiles[0].id, 7);
        assert_eq!(tiles[0].app, "Editor");
        assert_eq!(
            (tiles[0].x, tiles[0].y, tiles[0].width, tiles[0].height),
            (0.0, 0.0, 1.0, 1.0)
        );
        assert!(
            tiler
                .overview_tiles("Shown", &screens[0], &config)
                .is_empty()
        );
    }

    #[test]
    fn each_desk_keeps_its_tree_and_only_the_shown_desk_is_tiled() {
        let screens = [screen("A", "Built-in", rect(0, 0, 1000, 500), true)];
        let mut windows = vec![
            window(1, "Editor", rect(10, 10, 100, 100)),
            window(2, "Editor", rect(20, 20, 100, 100)),
            window(3, "Mail", rect(30, 30, 100, 100)),
        ];
        let config = no_gaps();
        let mut engine = Engine {
            desks: desks(
                &[(1, "1"), (2, "1"), (3, "2")],
                &[("1", "A"), ("2", "A")],
                &[("A", "1")],
            ),
            ..Engine::default()
        };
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
            ]
        );
        assert_eq!(engine.tiled(), 2);
        assert!(engine.reassigned.is_empty());
        settle(&mut windows, &moves);
        assert!(engine.step(&screens, &windows, &config).is_empty());

        engine.desks.selected.insert("A".into(), "2".into());
        let moves = engine.step(&screens, &windows, &config);
        assert_eq!(
            moves,
            vec![Move {
                id: 3,
                frame: rect(0, 0, 1000, 500)
            }]
        );
        assert_eq!(engine.tiled(), 1);
        settle(&mut windows, &moves);

        engine.desks.members.insert(2, "2".into());
        let moves = engine.step(&screens, &windows, &config);
        assert_eq!(
            moves,
            vec![
                Move {
                    id: 2,
                    frame: rect(500, 0, 500, 500)
                },
                Move {
                    id: 3,
                    frame: rect(0, 0, 500, 500)
                },
            ]
        );
        settle(&mut windows, &moves);
        assert_eq!(windows[0].frame, rect(0, 0, 500, 500));

        engine.desks.selected.insert("A".into(), "1".into());
        let moves = engine.step(&screens, &windows, &config);
        assert_eq!(
            moves,
            vec![Move {
                id: 1,
                frame: rect(0, 0, 1000, 500)
            }]
        );
        settle(&mut windows, &moves);

        engine.desks.selected.insert("A".into(), "2".into());
        assert_eq!(
            engine.step(&screens, &windows, &config),
            vec![
                Move {
                    id: 2,
                    frame: rect(500, 0, 500, 500)
                },
                Move {
                    id: 3,
                    frame: rect(0, 0, 500, 500)
                },
            ]
        );

        windows.push(window(4, "Notes", rect(40, 40, 100, 100)));
        engine.step(&screens, &windows, &config);
        assert_eq!(engine.reassigned.get(&4).map(String::as_str), Some("2"));
        assert_eq!(engine.tiled(), 3);
    }

    #[test]
    fn a_new_float_starts_on_the_focused_display_and_keeps_its_size() {
        let screens = [
            screen("A", "Built-in", rect(0, 0, 1000, 500), true),
            screen("B", "External", rect(1000, 0, 1000, 500), false),
        ];
        let mut config = no_gaps();
        config.float.push(AppRule {
            app_name: Some("Notes".into()),
            ..Default::default()
        });
        let mut engine = Engine {
            focus: Some(1),
            ..Default::default()
        };
        let mut windows = vec![
            window(1, "Editor", rect(1300, 50, 100, 100)),
            window(2, "Mail", rect(40, 50, 100, 100)),
        ];
        let moves = engine.step(&screens, &windows, &config);
        settle(&mut windows, &moves);
        assert_eq!(windows[1].frame, screens[0].work_area);

        windows.push(window(3, "Notes", rect(40, 50, 120, 80)));
        assert_eq!(
            engine.step(&screens, &windows, &config),
            vec![Move {
                id: 3,
                frame: rect(1040, 50, 120, 80),
            }]
        );
        assert_eq!(engine.tiled(), 2);
    }

    #[test]
    fn a_window_dropped_on_another_display_joins_the_desk_shown_there() {
        let screens = [
            screen("A", "Built-in", rect(0, 0, 1000, 500), true),
            screen("B", "HISENSE", rect(1000, 0, 1000, 500), false),
        ];
        let mut windows = vec![
            window(1, "Editor", rect(0, 0, 100, 100)),
            window(2, "Editor", rect(0, 0, 100, 100)),
            window(3, "Mail", rect(1100, 0, 100, 100)),
        ];
        let config = no_gaps();
        let mut engine = Engine {
            desks: desks(
                &[(1, "1"), (2, "1"), (3, "6")],
                &[("1", "A"), ("6", "B")],
                &[("A", "1"), ("B", "6")],
            ),
            ..Engine::default()
        };
        let moves = engine.step(&screens, &windows, &config);
        settle(&mut windows, &moves);
        assert!(engine.step(&screens, &windows, &config).is_empty());
        windows[1].frame = rect(1300, 50, 400, 300);
        assert!(engine.step(&screens, &windows, &config).is_empty());
        assert_eq!(
            engine.step(&screens, &windows, &config),
            vec![
                Move {
                    id: 1,
                    frame: rect(0, 0, 1000, 500)
                },
                Move {
                    id: 2,
                    frame: rect(1500, 0, 500, 500)
                },
                Move {
                    id: 3,
                    frame: rect(1000, 0, 500, 500)
                },
            ]
        );
        assert_eq!(engine.reassigned.get(&2).map(String::as_str), Some("6"));
        assert_eq!(engine.desks.members[&2], "6");
    }

    #[test]
    fn an_unplugged_desk_keeps_its_tree_untiled_until_selected_on_the_fallback() {
        let both = [
            screen("A", "Built-in", rect(0, 0, 1000, 500), true),
            screen("B", "HISENSE", rect(1000, 0, 1000, 500), false),
        ];
        let mut windows = vec![
            window(1, "Editor", rect(0, 0, 100, 100)),
            window(2, "Mail", rect(1100, 0, 100, 100)),
            window(3, "Notes", rect(1200, 0, 100, 100)),
        ];
        let config = no_gaps();
        let mut engine = Engine::default();
        let members = [(1, "1"), (2, "6"), (3, "6")];
        engine.desks = desks(
            &members,
            &[("1", "A"), ("6", "B")],
            &[("A", "1"), ("B", "6")],
        );
        let tiled = engine.step(&both, &windows, &config);
        settle(&mut windows, &tiled);

        let only = [both[0].clone()];
        engine.desks = desks(&members, &[("1", "A"), ("6", "A")], &[("A", "1")]);
        assert!(engine.step(&only, &windows, &config).is_empty());
        assert_eq!(engine.tiled(), 1);
        windows[1].frame = rect(100, 0, 500, 500);
        windows[2].frame = rect(600, 0, 400, 500);
        assert!(engine.step(&only, &windows, &config).is_empty());

        engine.desks.selected.insert("A".into(), "6".into());
        let moves = engine.step(&only, &windows, &config);
        assert_eq!(
            moves,
            vec![
                Move {
                    id: 2,
                    frame: rect(0, 0, 500, 500)
                },
                Move {
                    id: 3,
                    frame: rect(500, 0, 500, 500)
                },
            ]
        );
        settle(&mut windows, &moves);

        engine.desks = desks(
            &members,
            &[("1", "A"), ("6", "B")],
            &[("A", "1"), ("B", "6")],
        );
        assert_eq!(engine.step(&both, &windows, &config), tiled);
    }

    #[test]
    fn a_desk_member_that_reappears_on_another_display_keeps_its_desk() {
        let screens = [
            screen("A", "Built-in", rect(0, 0, 1000, 500), true),
            screen("B", "HISENSE", rect(1000, 0, 1000, 500), false),
        ];
        let mut windows = vec![
            window(1, "Editor", rect(0, 0, 100, 100)),
            window(2, "Mail", rect(1100, 0, 100, 100)),
            window(3, "Notes", rect(1200, 0, 100, 100)),
        ];
        let config = no_gaps();
        let mut engine = Engine {
            desks: desks(
                &[(1, "1"), (2, "3"), (3, "3")],
                &[("1", "A"), ("3", "B"), ("4", "B")],
                &[("A", "1"), ("B", "4")],
            ),
            ..Engine::default()
        };
        let moves = engine.step(&screens, &windows, &config);
        settle(&mut windows, &moves);
        let hidden = windows.remove(1);
        engine.step(&screens, &windows, &config);
        windows.insert(
            1,
            Observed {
                frame: rect(300, 0, 100, 100),
                ..hidden
            },
        );
        assert!(engine.step(&screens, &windows, &config).is_empty());
        assert!(engine.reassigned.is_empty());
        assert_eq!(engine.desks.members[&2], "3");
        assert_eq!(engine.tiled(), 1);
        engine.desks.selected.insert("B".into(), "3".into());
        assert_eq!(
            engine.step(&screens, &windows, &config),
            vec![
                Move {
                    id: 2,
                    frame: rect(1500, 0, 500, 500)
                },
                Move {
                    id: 3,
                    frame: rect(1000, 0, 500, 500)
                },
            ]
        );
    }

    fn third_display() -> ([Screen; 3], Vec<Observed>, Engine) {
        let screens = [
            screen("A", "Built-in", rect(0, 0, 1000, 500), true),
            screen("B", "HISENSE", rect(1000, 0, 1000, 500), false),
            screen("C", "SAMSUNG", rect(2000, 0, 1000, 500), false),
        ];
        let windows = vec![
            window(1, "Editor", rect(2100, 0, 100, 100)),
            window(2, "Mail", rect(1100, 0, 100, 100)),
        ];
        let engine = Engine {
            desks: desks(
                &[(1, "3"), (2, "3")],
                &[("1", "A"), ("3", "B")],
                &[("A", "1"), ("B", "3")],
            ),
            ..Engine::default()
        };
        (screens, windows, engine)
    }

    #[cfg(unix)]
    #[test]
    fn a_display_tree_window_brought_to_its_desk_s_display_joins_its_desk() {
        let (screens, mut windows, mut engine) = third_display();
        let config = no_gaps();
        let moves = engine.step(&screens, &windows, &config);
        assert_eq!(
            moves,
            vec![
                Move {
                    id: 1,
                    frame: rect(2000, 0, 1000, 500)
                },
                Move {
                    id: 2,
                    frame: rect(1000, 0, 1000, 500)
                },
            ]
        );
        settle(&mut windows, &moves);
        assert!(engine.step(&screens, &windows, &config).is_empty());
        windows[0].frame = rect(1200, 0, 100, 100);
        engine.moved_between_desks(1);
        assert_eq!(
            engine.step(&screens, &windows, &config),
            vec![
                Move {
                    id: 1,
                    frame: rect(1500, 0, 500, 500)
                },
                Move {
                    id: 2,
                    frame: rect(1000, 0, 500, 500)
                },
            ]
        );
        assert!(engine.reassigned.is_empty());
        assert_eq!(engine.desks.members[&1], "3");
    }

    #[test]
    fn a_display_tree_window_dropped_on_a_desk_display_joins_the_desk_shown_there() {
        let (screens, mut windows, mut engine) = third_display();
        let config = no_gaps();
        let moves = engine.step(&screens, &windows, &config);
        settle(&mut windows, &moves);
        assert!(engine.step(&screens, &windows, &config).is_empty());
        windows[0].frame = rect(300, 50, 400, 300);
        assert!(engine.step(&screens, &windows, &config).is_empty());
        assert_eq!(
            engine.step(&screens, &windows, &config),
            vec![Move {
                id: 1,
                frame: rect(0, 0, 1000, 500)
            }]
        );
        assert_eq!(engine.reassigned.get(&1).map(String::as_str), Some("1"));
        assert_eq!(engine.desks.members[&1], "1");
    }

    #[test]
    fn windows_moved_to_another_desk_together_keep_their_layout_order() {
        let screens = [screen("A", "Built-in", rect(0, 0, 900, 500), true)];
        let config = no_gaps();
        let mut engine = Engine {
            desks: desks(
                &[(1, "4"), (2, "4"), (3, "5")],
                &[("4", "A"), ("5", "A")],
                &[("A", "4")],
            ),
            ..Engine::default()
        };
        let mut windows = vec![window(2, "Editor", rect(0, 0, 100, 100))];
        engine.step(&screens, &windows, &config);
        windows.push(window(1, "Editor", rect(0, 0, 100, 100)));
        windows.push(window(3, "Mail", rect(0, 0, 100, 100)));
        let moves = engine.step(&screens, &windows, &config);
        settle(&mut windows, &moves);
        assert_eq!(engine.trees["4"].windows(), [2, 1]);
        engine.desks.members.insert(1, "5".into());
        engine.desks.members.insert(2, "5".into());
        engine.desks.selected.insert("A".into(), "5".into());
        engine.step(&screens, &windows, &config);
        assert_eq!(engine.trees["5"].windows(), [3, 2, 1]);
    }

    #[test]
    fn a_refused_tile_is_not_asked_for_again_once_its_desk_is_hidden() {
        let screens = [screen("A", "Built-in", rect(0, 0, 1000, 500), true)];
        let mut windows = vec![
            window(1, "Edge", rect(0, 0, 100, 100)),
            window(2, "Mail", rect(0, 0, 100, 100)),
        ];
        let config = no_gaps();
        let mut engine = Engine {
            desks: desks(
                &[(1, "1"), (2, "2")],
                &[("1", "A"), ("2", "A")],
                &[("A", "1")],
            ),
            ..Engine::default()
        };
        engine.step(&screens, &windows, &config);
        windows[0].frame = rect(0, 0, 1200, 500);
        engine.step(&screens, &windows, &config);
        engine.desks.selected.insert("A".into(), "2".into());
        assert_eq!(
            engine.step(&screens, &windows, &config),
            vec![Move {
                id: 2,
                frame: rect(0, 0, 1000, 500)
            }]
        );
    }

    #[test]
    fn a_tile_clamped_while_crossing_displays_is_applied_again() {
        struct Oversize {
            windows: Vec<Observed>,
            writes: Arc<Mutex<usize>>,
        }
        impl Desktop for Oversize {
            fn windows(&mut self) -> Result<Vec<Observed>, String> {
                Ok(self.windows.clone())
            }
            fn apply(&mut self, moves: &[Move]) {
                let mut writes = self.writes.lock().unwrap();
                for m in moves {
                    *writes += 1;
                    let mut frame = m.frame;
                    if *writes == 1 {
                        frame.width += 34;
                        frame.height += 20;
                    }
                    settle(&mut self.windows, &[Move { id: m.id, frame }]);
                }
            }
        }
        let screens = [screen("A", "Built-in", rect(0, 0, 1000, 500), true)];
        let writes = Arc::new(Mutex::new(0));
        let mut tiler = Tiler::new(Box::new(Oversize {
            windows: vec![window(1, "TextEdit", rect(5, 5, 50, 50))],
            writes: writes.clone(),
        }));
        let config = no_gaps();
        for _ in 0..4 {
            tiler
                .run(Command::Tick { active: true }, &screens, &config)
                .unwrap();
        }
        assert_eq!(*writes.lock().unwrap(), 2);
        assert_eq!(
            tiler.desktop.windows().unwrap()[0].frame,
            rect(0, 0, 1000, 500)
        );
    }

    #[test]
    fn window_actions_stay_within_the_focused_window_s_desk() {
        use actions::Action;
        struct Desk {
            windows: Arc<Mutex<Vec<Observed>>>,
            focused: Arc<Mutex<WindowId>>,
            closed: Arc<Mutex<Vec<WindowId>>>,
        }
        impl Desktop for Desk {
            fn windows(&mut self) -> Result<Vec<Observed>, String> {
                Ok(self.windows.lock().unwrap().clone())
            }
            fn apply(&mut self, moves: &[Move]) {
                settle(&mut self.windows.lock().unwrap(), moves);
            }
            fn focused(&self) -> Result<WindowId, String> {
                Ok(*self.focused.lock().unwrap())
            }
            fn focus(&self, id: WindowId) -> Result<(), String> {
                *self.focused.lock().unwrap() = id;
                Ok(())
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
        let screens = [screen("A", "Built-in", rect(0, 0, 1000, 500), true)];
        let windows = Arc::new(Mutex::new(vec![
            window(1, "Editor", rect(10, 10, 100, 100)),
            window(2, "Editor", rect(20, 20, 100, 100)),
            window(3, "Mail", rect(30, 30, 100, 100)),
        ]));
        let focused = Arc::new(Mutex::new(2));
        let closed = Arc::new(Mutex::new(Vec::new()));
        let mut tiler = Tiler::new(Box::new(Desk {
            windows: windows.clone(),
            focused: focused.clone(),
            closed: closed.clone(),
        }));
        tiler.engine.desks = desks(
            &[(1, "1"), (2, "1"), (3, "2")],
            &[("1", "A"), ("2", "A")],
            &[("A", "1")],
        );
        let config = no_gaps();
        tiler
            .run(Command::Tick { active: true }, &screens, &config)
            .unwrap();
        tiler.action(Action::Next, &screens, &config).unwrap();
        assert_eq!(*focused.lock().unwrap(), 1);
        tiler.action(Action::Next, &screens, &config).unwrap();
        assert_eq!(*focused.lock().unwrap(), 2);
        tiler
            .action(Action::CloseOthers, &screens, &config)
            .unwrap();
        assert_eq!(*closed.lock().unwrap(), vec![1]);
        *focused.lock().unwrap() = 3;
        assert!(tiler.action(Action::Balance, &screens, &config).is_err());
        assert_eq!(windows.lock().unwrap()[2].frame, rect(30, 30, 100, 100));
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

    #[test]
    fn ordinary_floats_keep_hand_moved_frames_across_toggles_and_keep_close_others_tiled_only() {
        use actions::Action;

        struct Desk {
            windows: Arc<Mutex<Vec<Observed>>>,
            focused: Arc<Mutex<WindowId>>,
            closed: Arc<Mutex<Vec<WindowId>>>,
        }
        impl Desktop for Desk {
            fn windows(&mut self) -> Result<Vec<Observed>, String> {
                Ok(self.windows.lock().unwrap().clone())
            }
            fn apply(&mut self, moves: &[Move]) {
                settle(&mut self.windows.lock().unwrap(), moves);
            }
            fn focused(&self) -> Result<WindowId, String> {
                Ok(*self.focused.lock().unwrap())
            }
            fn focus(&self, id: WindowId) -> Result<(), String> {
                *self.focused.lock().unwrap() = id;
                Ok(())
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

        let screens = [screen("A", "HISENSE", rect(0, 0, 1000, 600), true)];
        let windows = Arc::new(Mutex::new(vec![
            window(1, "Ghostty", rect(10, 10, 200, 200)),
            window(2, "Safari", rect(20, 20, 200, 200)),
            window(10, "Rider", rect(50, 50, 400, 300)),
            window(11, "Rider", rect(60, 60, 320, 240)),
            window(99, "OpenWhispr", rect(400, 520, 120, 40)),
        ]));
        let focused = Arc::new(Mutex::new(11));
        let closed = Arc::new(Mutex::new(Vec::new()));
        let mut tiler = Tiler::new(Box::new(Desk {
            windows: windows.clone(),
            focused: focused.clone(),
            closed: closed.clone(),
        }));
        #[cfg(unix)]
        tiler.set_overlay("OpenWhispr");
        tiler.engine.desks = desks(
            &[(1, "1"), (2, "1"), (10, "1"), (11, "1")],
            &[("1", "A")],
            &[("A", "1")],
        );
        let config: TilingConfig = serde_json::from_value(serde_json::json!({
            "inner": 0,
            "outer": 0,
            "float": [{"appName": "Rider"}, {"appName": "OpenWhispr"}]
        }))
        .unwrap();
        let frame_of = |id: WindowId| {
            windows
                .lock()
                .unwrap()
                .iter()
                .find(|w| w.id == id)
                .unwrap()
                .frame
        };

        assert_eq!(
            tiler.run(Command::Tick { active: true }, &screens, &config),
            Ok(2)
        );
        assert_eq!(frame_of(1), rect(0, 0, 500, 600));
        assert_eq!(frame_of(2), rect(500, 0, 500, 600));
        assert_eq!(frame_of(10), rect(50, 50, 400, 300));
        assert_eq!(frame_of(11), rect(60, 60, 320, 240));
        assert_eq!(
            tiler.capture_order(),
            [(1, "1".into(), 0), (2, "1".into(), 1)]
        );

        let moved_primary = rect(140, 80, 440, 310);
        let moved_secondary = rect(580, 140, 360, 260);
        for w in windows.lock().unwrap().iter_mut() {
            if w.id == 10 {
                w.frame = moved_primary;
            } else if w.id == 11 {
                w.frame = moved_secondary;
            }
        }
        assert_eq!(
            tiler.run(Command::Tick { active: true }, &screens, &config),
            Ok(2)
        );
        assert_eq!(frame_of(10), moved_primary);
        assert_eq!(frame_of(11), moved_secondary);

        tiler.action(Action::Float, &screens, &config).unwrap();
        assert_eq!(tiler.engine.tiled(), 3);
        assert_eq!(frame_of(10), moved_primary);
        assert_ne!(frame_of(11), moved_secondary);

        tiler.action(Action::Float, &screens, &config).unwrap();
        assert_eq!(tiler.engine.tiled(), 2);
        assert_eq!(frame_of(11), moved_secondary);
        assert_eq!(frame_of(10), moved_primary);

        *focused.lock().unwrap() = 2;
        tiler.action(Action::Float, &screens, &config).unwrap();
        assert_eq!(tiler.engine.tiled(), 1);
        let safari_moved = rect(210, 95, 340, 230);
        windows
            .lock()
            .unwrap()
            .iter_mut()
            .find(|w| w.id == 2)
            .unwrap()
            .frame = safari_moved;
        tiler
            .run(Command::Tick { active: true }, &screens, &config)
            .unwrap();
        tiler.action(Action::Float, &screens, &config).unwrap();
        assert_eq!(tiler.engine.tiled(), 2);
        tiler.action(Action::Float, &screens, &config).unwrap();
        assert_eq!(frame_of(2), safari_moved);

        assert!(
            tiler
                .action(Action::CloseOthers, &screens, &config)
                .is_err()
        );
        tiler.action(Action::Float, &screens, &config).unwrap();
        assert_eq!(tiler.engine.tiled(), 2);
        *focused.lock().unwrap() = 1;
        tiler
            .action(Action::CloseOthers, &screens, &config)
            .unwrap();
        assert_eq!(*closed.lock().unwrap(), vec![2]);

        #[cfg(unix)]
        {
            *focused.lock().unwrap() = 99;
            assert!(tiler.action(Action::Float, &screens, &config).is_err());
            assert_eq!(tiler.engine.tiled(), 2);
            let candidate_ids: Vec<WindowId> = tiler
                .isolation_candidates(&config)
                .into_iter()
                .map(|w| w.id)
                .collect();
            assert_eq!(candidate_ids, vec![1, 2, 10, 11]);
        }
    }

    #[test]
    fn manual_float_stays_on_current_desk_display_and_rule_changes_only_clear_affected_overrides() {
        use actions::Action;

        struct Simple {
            windows: Arc<Mutex<Vec<Observed>>>,
            focused: Arc<Mutex<WindowId>>,
        }
        impl Desktop for Simple {
            fn windows(&mut self) -> Result<Vec<Observed>, String> {
                Ok(self.windows.lock().unwrap().clone())
            }
            fn apply(&mut self, moves: &[Move]) {
                settle(&mut self.windows.lock().unwrap(), moves);
            }
            fn focused(&self) -> Result<WindowId, String> {
                Ok(*self.focused.lock().unwrap())
            }
        }

        let screens = [
            screen("A", "HISENSE", rect(0, 0, 1000, 800), true),
            screen("B", "Built-in", rect(1000, 0, 800, 500), false),
        ];
        let windows = Arc::new(Mutex::new(vec![
            window(1, "Editor", rect(100, 100, 900, 700)),
            window(2, "Rider", rect(120, 120, 300, 200)),
        ]));
        let focused = Arc::new(Mutex::new(1));
        let mut tiler = Tiler::new(Box::new(Simple {
            windows: windows.clone(),
            focused: focused.clone(),
        }));
        tiler.engine.desks = desks(
            &[(1, "6"), (2, "1")],
            &[("1", "A"), ("6", "B")],
            &[("A", "1"), ("B", "6")],
        );
        let mut config = no_gaps();
        tiler
            .run(Command::Tick { active: true }, &screens, &config)
            .unwrap();
        tiler.action(Action::Float, &screens, &config).unwrap();
        let floated = windows.lock().unwrap()[0].frame;
        assert_eq!(floated, rect(1000, 0, 800, 500));

        *focused.lock().unwrap() = 2;
        tiler.action(Action::Float, &screens, &config).unwrap();
        tiler.action(Action::Float, &screens, &config).unwrap();
        assert_eq!(tiler.engine.tiled(), 1);
        config.float = vec![rules::FloatRule {
            app_name: Some("Rider".into()),
            ..Default::default()
        }];
        tiler
            .run(Command::Tick { active: true }, &screens, &config)
            .unwrap();
        assert_eq!(tiler.engine.tiled(), 0);
    }

    #[test]
    fn an_ordinary_float_dragged_across_displays_joins_the_destination_desk_without_tiling() {
        let screens = [
            screen("A", "HISENSE", rect(0, 0, 1000, 800), true),
            screen("B", "Built-in", rect(1000, 0, 800, 500), false),
        ];
        let mut windows = vec![
            window(1, "Editor", rect(10, 10, 200, 200)),
            window(2, "Rider", rect(150, 100, 400, 300)),
        ];
        let config: TilingConfig = serde_json::from_value(serde_json::json!({
            "inner": 0,
            "outer": 0,
            "float": [{"appName": "Rider"}]
        }))
        .unwrap();
        let mut engine = Engine {
            desks: desks(
                &[(1, "1"), (2, "1")],
                &[("1", "A"), ("6", "B")],
                &[("A", "1"), ("B", "6")],
            ),
            ..Engine::default()
        };
        let moves = engine.step(&screens, &windows, &config);
        settle(&mut windows, &moves);
        assert_eq!(engine.tiled(), 1);

        let dragged = rect(1150, 80, 400, 300);
        windows[1].frame = dragged;
        assert!(engine.step(&screens, &windows, &config).is_empty());
        assert!(engine.reassigned.is_empty());
        assert!(engine.step(&screens, &windows, &config).is_empty());
        assert_eq!(engine.reassigned.get(&2).map(String::as_str), Some("6"));
        assert_eq!(engine.desks.members[&2], "6");
        assert_eq!(windows[1].frame, dragged);
        assert_eq!(engine.tiled(), 1);
    }

    #[test]
    fn closing_a_float_prunes_its_floating_frame_while_parking_retains_it() {
        let screens = [screen("A", "HISENSE", rect(0, 0, 1000, 800), true)];
        let rider = rect(180, 120, 420, 300);
        let mut windows = vec![
            window(1, "Editor", rect(10, 10, 200, 200)),
            window(2, "Rider", rider),
        ];
        let config: TilingConfig = serde_json::from_value(serde_json::json!({
            "inner": 0,
            "outer": 0,
            "float": [{"appName": "Rider"}]
        }))
        .unwrap();
        let mut engine = Engine::default();
        engine.step(&screens, &windows, &config);
        assert_eq!(engine.floating_frames.get(&2), Some(&rider));

        engine.parked.insert(2);
        windows.retain(|w| w.id != 2);
        engine.step(&screens, &windows, &config);
        assert_eq!(engine.floating_frames.get(&2), Some(&rider));

        engine.parked.remove(&2);
        engine.step(&screens, &windows, &config);
        assert!(!engine.floating_frames.contains_key(&2));
    }

    #[cfg(unix)]
    #[test]
    fn excluded_windows_win_over_float_overlay_and_toggles_and_never_move_raise_or_close() {
        use actions::{Action, Direction};

        #[derive(Default)]
        struct Recorded {
            windows: Vec<Observed>,
            focused: Option<WindowId>,
            applied: Vec<Move>,
            raised: Vec<WindowId>,
            closed: Vec<WindowId>,
        }
        struct RecordingDesktop(Arc<Mutex<Recorded>>);
        impl Desktop for RecordingDesktop {
            fn windows(&mut self) -> Result<Vec<Observed>, String> {
                Ok(self.0.lock().unwrap().windows.clone())
            }
            fn focused(&self) -> Result<WindowId, String> {
                self.0
                    .lock()
                    .unwrap()
                    .focused
                    .ok_or_else(|| "No eligible focused window.".into())
            }
            fn live_frame(&self, id: WindowId) -> Result<Rect, String> {
                self.0
                    .lock()
                    .unwrap()
                    .windows
                    .iter()
                    .find(|w| w.id == id)
                    .map(|w| w.frame)
                    .ok_or_else(|| "Window frame is unavailable.".into())
            }
            fn focus(&self, id: WindowId) -> Result<(), String> {
                let mut state = self.0.lock().unwrap();
                state.focused = Some(id);
                state.raised.push(id);
                Ok(())
            }
            fn raise(&self, id: WindowId) -> Result<(), String> {
                self.0.lock().unwrap().raised.push(id);
                Ok(())
            }
            fn close(&self, id: WindowId) -> Result<(), String> {
                self.0.lock().unwrap().closed.push(id);
                Ok(())
            }
            fn apply(&mut self, moves: &[Move]) {
                let mut state = self.0.lock().unwrap();
                for &movement in moves {
                    state.applied.push(movement);
                    if let Some(w) = state.windows.iter_mut().find(|w| w.id == movement.id) {
                        w.frame = movement.frame;
                    }
                }
            }
        }

        let screens = [
            screen("A", "HISENSE", rect(0, 0, 1000, 800), true),
            screen("B", "Built-in", rect(1000, 0, 800, 500), false),
        ];
        let excl_frame = rect(220, 180, 340, 260);
        let stranded_excl = rect(5000, 5000, 300, 200);
        let state = Arc::new(Mutex::new(Recorded {
            windows: vec![
                Observed {
                    id: 1,
                    app_name: "Ghostty".into(),
                    bundle_id: Some("com.mitchellh.ghostty".into()),
                    frame: rect(10, 10, 400, 400),
                },
                Observed {
                    id: 2,
                    app_name: "Safari".into(),
                    bundle_id: Some("com.apple.Safari".into()),
                    frame: rect(40, 40, 400, 400),
                },
                Observed {
                    id: 3,
                    app_name: "Grab-it".into(),
                    bundle_id: Some("com.grabit.app".into()),
                    frame: excl_frame,
                },
                Observed {
                    id: 4,
                    app_name: "OpenWhispr".into(),
                    bundle_id: Some("com.openwhispr.app".into()),
                    frame: stranded_excl,
                },
            ],
            focused: Some(1),
            ..Recorded::default()
        }));

        let mut tiler = Tiler::new(Box::new(RecordingDesktop(state.clone())));
        tiler.set_overlay("OpenWhispr");
        let excluded_cfg: TilingConfig = serde_json::from_value(serde_json::json!({
            "inner": 0,
            "outer": 0,
            "float": [{"bundleId": "com.grabit.app"}],
            "exclude": [
                {"bundleId": "com.grabit.app"},
                {"bundleId": "com.grabit.app"},
                {"appName": "OpenWhispr"}
            ]
        }))
        .unwrap();

        tiler
            .run(Command::Tick { active: true }, &screens, &excluded_cfg)
            .unwrap();
        assert_eq!(tiler.engine.tiled(), 2);
        assert!(
            tiler
                .isolation_candidates(&excluded_cfg)
                .iter()
                .all(|w| w.id != 3 && w.id != 4)
        );
        {
            let rec = state.lock().unwrap();
            assert!(rec.applied.iter().all(|m| m.id != 3 && m.id != 4));
            assert_eq!(rec.windows[2].frame, excl_frame);
            assert_eq!(rec.windows[3].frame, stranded_excl);
        }

        tiler.collect_stranded(&screens, &excluded_cfg).unwrap();
        assert!(
            state
                .lock()
                .unwrap()
                .applied
                .iter()
                .all(|m| m.id != 3 && m.id != 4)
        );

        state.lock().unwrap().focused = Some(3);
        state.lock().unwrap().applied.clear();
        state.lock().unwrap().raised.clear();
        state.lock().unwrap().closed.clear();
        for action in [
            Action::Float,
            Action::Fullscreen,
            Action::CloseOthers,
            Action::Grow,
            Action::Focus(Direction::Right),
            Action::Move(Direction::Left),
        ] {
            let err = tiler.action(action, &screens, &excluded_cfg).unwrap_err();
            assert!(
                err.contains("excluded"),
                "expected excluded refusal, got {err}"
            );
        }
        {
            let rec = state.lock().unwrap();
            assert!(rec.applied.is_empty());
            assert!(rec.raised.is_empty());
            assert!(rec.closed.is_empty());
        }

        state.lock().unwrap().focused = Some(1);
        tiler
            .action(Action::CloseOthers, &screens, &excluded_cfg)
            .unwrap();
        assert_eq!(state.lock().unwrap().closed, [2]);
        assert!(
            state
                .lock()
                .unwrap()
                .applied
                .iter()
                .all(|m| m.id != 3 && m.id != 4)
        );

        tiler
            .run(Command::Tick { active: true }, &screens[..1], &excluded_cfg)
            .unwrap();
        tiler
            .run(Command::Restore, &screens[..1], &excluded_cfg)
            .unwrap();
        {
            let rec = state.lock().unwrap();
            assert!(rec.applied.iter().all(|m| m.id != 3 && m.id != 4));
            assert!(rec.raised.iter().all(|&id| id != 3 && id != 4));
            assert!(rec.closed.iter().all(|&id| id != 3 && id != 4));
            assert_eq!(rec.windows[2].frame, excl_frame);
            assert_eq!(rec.windows[3].frame, stranded_excl);
        }

        let rejoined_cfg = no_gaps();
        state
            .lock()
            .unwrap()
            .windows
            .retain(|w| w.id == 1 || w.id == 3);
        tiler
            .run(Command::Tick { active: true }, &screens[..1], &rejoined_cfg)
            .unwrap();
        assert_eq!(tiler.engine.tiled(), 2);
        assert_eq!(
            state.lock().unwrap().windows[1].frame,
            rect(500, 0, 500, 800)
        );

        state.lock().unwrap().focused = Some(3);
        tiler
            .action(Action::Float, &screens[..1], &rejoined_cfg)
            .unwrap();
        let hand_frame = rect(310, 210, 320, 240);
        state.lock().unwrap().windows[1].frame = hand_frame;
        state.lock().unwrap().applied.clear();
        tiler
            .run(Command::Tick { active: true }, &screens[..1], &excluded_cfg)
            .unwrap();
        assert_eq!(tiler.engine.tiled(), 1);
        assert!(state.lock().unwrap().applied.iter().all(|m| m.id != 3));
        assert_eq!(state.lock().unwrap().windows[1].frame, hand_frame);
    }

    #[test]
    fn a_hand_resize_of_a_shared_edge_becomes_weights() {
        let screens = [screen("A", "Built-in", rect(0, 0, 1000, 500), true)];
        let mut windows = vec![
            window(1, "Editor", rect(10, 10, 300, 300)),
            window(2, "Editor", rect(20, 10, 300, 300)),
        ];
        let config = no_gaps();
        let mut engine = Engine::default();
        let moves = engine.step(&screens, &windows, &config);
        settle(&mut windows, &moves);
        assert!(engine.step(&screens, &windows, &config).is_empty());

        windows[0].frame = rect(0, 0, 700, 500);
        assert!(engine.step(&screens, &windows, &config).is_empty());
        let moves = engine.step(&screens, &windows, &config);
        assert!(moves.contains(&Move {
            id: 2,
            frame: rect(700, 0, 300, 500)
        }));
        settle(&mut windows, &moves);
        assert!(engine.step(&screens, &windows, &config).is_empty());
        assert!(engine.step(&screens, &windows, &config).is_empty());
    }

    #[test]
    fn a_hand_resize_of_an_outer_edge_tiles_back() {
        let screens = [screen("A", "Built-in", rect(0, 0, 1000, 500), true)];
        let mut windows = vec![
            window(1, "Editor", rect(10, 10, 300, 300)),
            window(2, "Editor", rect(20, 10, 300, 300)),
        ];
        let config = no_gaps();
        let mut engine = Engine::default();
        let moves = engine.step(&screens, &windows, &config);
        settle(&mut windows, &moves);
        engine.step(&screens, &windows, &config);

        windows[0].frame = rect(50, 0, 450, 500);
        engine.step(&screens, &windows, &config);
        let moves = engine.step(&screens, &windows, &config);
        assert_eq!(
            moves,
            vec![Move {
                id: 1,
                frame: rect(0, 0, 500, 500)
            }]
        );
    }

    fn two_tiles() -> (Engine, Vec<Screen>, Vec<Observed>, TilingConfig) {
        let screens = vec![screen("A", "Built-in", rect(0, 0, 1000, 500), true)];
        let mut windows = vec![
            window(1, "Editor", rect(10, 10, 300, 300)),
            window(2, "Editor", rect(20, 10, 300, 300)),
        ];
        let config = no_gaps();
        let mut engine = Engine::default();
        let moves = engine.step(&screens, &windows, &config);
        settle(&mut windows, &moves);
        assert!(engine.step(&screens, &windows, &config).is_empty());
        (engine, screens, windows, config)
    }

    fn refusing() -> (Engine, Vec<Screen>, Vec<Observed>, TilingConfig) {
        let screens = vec![screen("A", "Built-in", rect(0, 0, 1000, 500), true)];
        let mut windows = vec![
            window(1, "Editor", rect(10, 10, 300, 300)),
            window(2, "Editor", rect(20, 10, 300, 300)),
        ];
        let config = no_gaps();
        let mut engine = Engine::default();
        engine.step(&screens, &windows, &config);
        windows[0].frame = rect(0, 0, 500, 500);
        windows[1].frame = rect(400, 0, 600, 500);
        (engine, screens, windows, config)
    }

    #[test]
    fn a_refused_tile_teaches_a_minimum_and_the_neighbour_gives_way() {
        let (mut engine, screens, windows, config) = refusing();
        let mut moves = Vec::new();
        for _ in 0..6 {
            moves.extend(engine.step(&screens, &windows, &config));
        }
        assert_eq!(engine.minimums.get(&2), Some(&(600, 0)));
        assert!(moves.contains(&Move {
            id: 1,
            frame: rect(0, 0, 400, 500)
        }));
        assert!(moves.contains(&Move {
            id: 2,
            frame: rect(400, 0, 600, 500)
        }));
    }

    #[test]
    fn a_hand_resize_after_a_refusal_never_raises_the_minimum() {
        let (mut engine, screens, mut windows, config) = refusing();
        for _ in 0..6 {
            engine.step(&screens, &windows, &config);
        }
        windows[0].frame = rect(0, 0, 400, 500);
        engine.step(&screens, &windows, &config);
        engine.step(&screens, &windows, &config);
        windows[1].frame = rect(200, 0, 800, 500);
        for _ in 0..4 {
            engine.step(&screens, &windows, &config);
        }
        assert_eq!(engine.minimums.get(&2), Some(&(600, 0)));
    }

    #[test]
    fn a_hand_resize_leaves_a_neighbour_its_minimum() {
        let (mut engine, screens, mut windows, config) = two_tiles();
        engine.minimums.insert(2, (450, 0));
        windows[0].frame = rect(0, 0, 800, 500);
        engine.step(&screens, &windows, &config);
        let moves = engine.step(&screens, &windows, &config);
        assert!(moves.contains(&Move {
            id: 2,
            frame: rect(550, 0, 450, 500)
        }));
    }

    type Glided = Arc<Mutex<Vec<(Vec<Move>, bool)>>>;

    struct Gliding {
        windows: Vec<Observed>,
        instant: Arc<Mutex<Vec<Move>>>,
        glided: Glided,
        gliding: Arc<Mutex<BTreeSet<WindowId>>>,
    }

    impl Desktop for Gliding {
        fn windows(&mut self) -> Result<Vec<Observed>, String> {
            Ok(self.windows.clone())
        }
        fn focused(&self) -> Result<WindowId, String> {
            Ok(1)
        }
        fn gliding(&self) -> BTreeSet<WindowId> {
            self.gliding.lock().unwrap().clone()
        }
        fn apply(&mut self, moves: &[Move]) {
            self.instant.lock().unwrap().extend_from_slice(moves);
        }
        fn apply_animated(&mut self, moves: &[Move], animation: &animation::AnimationConfig) {
            self.glided
                .lock()
                .unwrap()
                .push((moves.to_vec(), animation.enabled()));
        }
    }

    #[test]
    fn the_tick_and_command_paths_hand_retiles_to_the_animation() {
        let screens = [screen("A", "Built-in", rect(0, 0, 1000, 500), true)];
        let instant = Arc::new(Mutex::new(Vec::new()));
        let glided = Arc::new(Mutex::new(Vec::new()));
        let mut tiler = Tiler::new(Box::new(Gliding {
            windows: vec![
                window(1, "Editor", rect(5, 5, 50, 50)),
                window(2, "Notes", rect(60, 5, 50, 50)),
            ],
            instant: instant.clone(),
            glided: glided.clone(),
            gliding: Arc::default(),
        }));
        let mut config = no_gaps();
        config.animation.retile = true;
        tiler
            .run(Command::Tick { active: true }, &screens, &config)
            .unwrap();
        assert_eq!(glided.lock().unwrap().len(), 1);
        assert!(glided.lock().unwrap()[0].1, "the tick passes the setting");
        assert!(instant.lock().unwrap().is_empty());
        tiler
            .action(actions::Action::Fullscreen, &screens, &config)
            .unwrap();
        let glided = glided.lock().unwrap();
        assert!(glided.len() >= 2, "the command retiled");
        assert!(
            glided.iter().all(|(_, enabled)| *enabled),
            "commands pass the setting"
        );
        assert!(instant.lock().unwrap().is_empty());
    }

    #[derive(Clone, Copy, PartialEq)]
    enum Arrival {
        Instant,
        Glided,
        Reported,
    }

    fn refused_after_glide(arrival: Arrival) -> (Engine, Vec<Move>, bool) {
        let (mut engine, screens, mut windows, config) = refusing();
        if arrival != Arrival::Instant {
            windows[0].frame = rect(0, 0, 500, 500);
            windows[1].frame = rect(500, 0, 500, 500);
            engine.gliding = [1, 2].into();
            for _ in 0..3 {
                assert!(engine.step(&screens, &windows, &config).is_empty());
            }
            engine.gliding.clear();
            windows[1].frame = rect(400, 0, 600, 500);
            if arrival == Arrival::Reported {
                engine.finished = vec![(2, windows[1].frame)];
            }
        }
        let mut moves = engine.step(&screens, &windows, &config);
        let settled = engine.windows[&2].settled;
        for _ in 1..6 {
            moves.extend(engine.step(&screens, &windows, &config));
        }
        (engine, moves, settled)
    }

    #[test]
    fn a_refused_final_frame_after_a_glide_learns_like_animation_off() {
        let (plain, plain_moves, _) = refused_after_glide(Arrival::Instant);
        let (glided, glided_moves, _) = refused_after_glide(Arrival::Glided);
        assert_eq!(glided.minimums.get(&2), Some(&(600, 0)));
        assert_eq!(glided.minimums, plain.minimums);
        assert_eq!(glided_moves, plain_moves);
    }

    #[test]
    fn a_finished_glide_read_off_its_tile_is_not_settled_and_learns_like_animation_off() {
        let (plain, plain_moves, _) = refused_after_glide(Arrival::Instant);
        let (glided, glided_moves, settled) = refused_after_glide(Arrival::Reported);
        assert!(!settled);
        assert_eq!(glided.minimums.get(&2), Some(&(600, 0)));
        assert_eq!(glided.minimums, plain.minimums);
        assert_eq!(glided_moves, plain_moves);
    }

    #[test]
    fn a_gliding_window_is_never_settled_or_read_as_a_hand_move() {
        let (mut engine, screens, mut windows, config) = two_tiles();
        engine.gliding = [2].into();
        windows[1].frame = rect(700, 0, 300, 500);
        for _ in 0..4 {
            assert!(engine.step(&screens, &windows, &config).is_empty());
        }
        assert!(!engine.windows[&2].settled);
        assert!(engine.minimums.is_empty());
        assert!(engine.gliding.contains(&2));
    }

    #[test]
    fn a_window_pressed_on_mid_glide_is_on_its_tile_and_can_be_dropped_to_swap() {
        let (mut engine, screens, mut windows, config) = pair();
        let tile = windows[0].frame;
        engine.gliding = [1].into();
        windows[0].frame = rect(120, 0, 380, 500);
        assert!(engine.step(&screens, &windows, &config).is_empty());
        engine.gliding.clear();
        engine.finished = vec![(1, tile)];
        windows[0].frame = rect(600, 100, 500, 500);
        engine.record_drop(1, windows[0].frame, 750, 250);
        assert!(engine.step(&screens, &windows, &config).is_empty());
        assert_eq!(
            engine.step(&screens, &windows, &config),
            vec![
                Move {
                    id: 1,
                    frame: rect(500, 0, 500, 500)
                },
                Move {
                    id: 2,
                    frame: rect(0, 0, 500, 500)
                },
            ]
        );
    }

    #[test]
    fn a_window_pressed_on_mid_glide_and_resized_at_once_moves_its_neighbour() {
        let (mut engine, screens, mut windows, config) = two_tiles();
        engine.gliding = [1].into();
        windows[0].frame = rect(0, 0, 380, 500);
        assert!(engine.step(&screens, &windows, &config).is_empty());
        engine.gliding.clear();
        engine.finished = vec![(1, rect(0, 0, 500, 500))];
        windows[0].frame = rect(0, 0, 400, 500);
        let mut moves = Vec::new();
        for _ in 0..3 {
            moves.extend(engine.step(&screens, &windows, &config));
        }
        assert!(moves.contains(&Move {
            id: 2,
            frame: rect(400, 0, 600, 500)
        }));
    }

    #[test]
    fn a_click_during_a_glide_leaves_the_layout_as_animation_off_would() {
        let (mut engine, screens, mut windows, config) = two_tiles();
        engine.gliding = [1, 2].into();
        windows[1].frame = rect(650, 0, 350, 500);
        engine.step(&screens, &windows, &config);
        engine.gliding.clear();
        windows[1].frame = rect(500, 0, 500, 500);
        engine.button = true;
        let mut moves = engine.step(&screens, &windows, &config);
        engine.button = false;
        for _ in 0..4 {
            moves.extend(engine.step(&screens, &windows, &config));
        }
        assert!(moves.is_empty(), "{moves:?}");
        assert!(engine.minimums.is_empty());
    }

    #[test]
    fn closed_windows_forget_their_minimum() {
        let (mut engine, screens, mut windows, config) = two_tiles();
        engine.minimums.insert(2, (450, 0));
        windows.pop();
        engine.step(&screens, &windows, &config);
        assert!(engine.minimums.is_empty());
    }

    #[test]
    fn a_hand_resize_inside_a_nested_group_moves_that_group_s_edge() {
        let screens = [screen("A", "Built-in", rect(0, 0, 1000, 600), true)];
        let mut windows: Vec<Observed> = (1..=3)
            .map(|id| window(id, "Editor", rect(10 * id as i32, 10, 300, 300)))
            .collect();
        let config = no_gaps();
        let mut engine = Engine::default();
        let moves = engine.step(&screens, &windows, &config);
        settle(&mut windows, &moves);
        let tree = engine.trees.get_mut("A").unwrap();
        tree.children.truncate(1);
        tree.children.push(tree::Child {
            node: tree::Node::Container(Container {
                orientation: Some(Orientation::Vertical),
                mode: tree::Mode::Tiles,
                children: vec![
                    tree::Child {
                        node: tree::Node::Window(2),
                        weight: 1.0,
                    },
                    tree::Child {
                        node: tree::Node::Window(3),
                        weight: 1.0,
                    },
                ],
            }),
            weight: 1.0,
        });
        engine.invalidate();
        let moves = engine.step(&screens, &windows, &config);
        settle(&mut windows, &moves);
        assert!(engine.step(&screens, &windows, &config).is_empty());
        let top = windows.iter().position(|w| w.id == 2).unwrap();
        let from = windows[top].frame;
        windows[top].frame = Rect {
            height: from.height + 100,
            ..from
        };
        engine.step(&screens, &windows, &config);
        let moves = engine.step(&screens, &windows, &config);
        assert!(moves.contains(&Move {
            id: 3,
            frame: rect(500, from.height + 100, 500, 600 - from.height - 100)
        }));
        assert!(moves.iter().all(|m| m.id != 1));
    }

    #[test]
    fn a_full_screen_window_tiles_back_after_a_hand_resize() {
        let screens = [screen("A", "Built-in", rect(0, 0, 1000, 500), true)];
        let mut windows = vec![
            window(1, "Editor", rect(10, 10, 300, 300)),
            window(2, "Editor", rect(20, 10, 300, 300)),
        ];
        let config = no_gaps();
        let mut engine = Engine::default();
        engine.fullscreen.insert("A".into(), 1);
        let moves = engine.step(&screens, &windows, &config);
        settle(&mut windows, &moves);
        assert!(engine.step(&screens, &windows, &config).is_empty());
        windows[0].frame = rect(0, 0, 700, 500);
        engine.step(&screens, &windows, &config);
        let moves = engine.step(&screens, &windows, &config);
        assert_eq!(
            moves,
            vec![Move {
                id: 1,
                frame: rect(0, 0, 1000, 500)
            }]
        );
    }

    #[test]
    fn an_accordion_window_tiles_back_after_a_hand_resize() {
        let screens = [screen("A", "Built-in", rect(0, 0, 1000, 500), true)];
        let mut windows = vec![
            window(1, "Editor", rect(10, 10, 300, 300)),
            window(2, "Editor", rect(20, 10, 300, 300)),
        ];
        let config: TilingConfig = serde_json::from_value(
            serde_json::json!({"inner": 0, "outer": 0, "layout": "accordion", "accordionPadding": 30}),
        )
        .unwrap();
        let mut engine = Engine::default();
        let moves = engine.step(&screens, &windows, &config);
        settle(&mut windows, &moves);
        assert!(engine.step(&screens, &windows, &config).is_empty());
        let tile = windows[0].frame;
        windows[0].frame = Rect {
            width: tile.width - 200,
            ..tile
        };
        engine.step(&screens, &windows, &config);
        let moves = engine.step(&screens, &windows, &config);
        assert_eq!(moves, vec![Move { id: 1, frame: tile }]);
    }

    #[test]
    fn a_window_that_refuses_both_axes_gets_room_on_each() {
        let screens = [screen("A", "Built-in", rect(0, 0, 1000, 600), true)];
        let mut windows: Vec<Observed> = (1..=3)
            .map(|id| window(id, "Editor", rect(10 * id as i32, 10, 300, 300)))
            .collect();
        let config = no_gaps();
        let mut engine = Engine::default();
        engine.step(&screens, &windows, &config);
        let tree = engine.trees.get_mut("A").unwrap();
        tree.children.truncate(1);
        tree.children.push(tree::Child {
            node: tree::Node::Container(Container {
                orientation: Some(Orientation::Vertical),
                mode: tree::Mode::Tiles,
                children: vec![
                    tree::Child {
                        node: tree::Node::Window(2),
                        weight: 1.0,
                    },
                    tree::Child {
                        node: tree::Node::Window(3),
                        weight: 1.0,
                    },
                ],
            }),
            weight: 1.0,
        });
        engine.invalidate();
        engine.step(&screens, &windows, &config);
        windows[0].frame = rect(0, 0, 500, 600);
        windows[1].frame = rect(400, 0, 600, 400);
        windows[2].frame = rect(500, 300, 500, 300);
        let mut moves = Vec::new();
        for _ in 0..6 {
            moves.extend(engine.step(&screens, &windows, &config));
        }
        assert_eq!(engine.minimums.get(&2), Some(&(600, 400)));
        assert!(moves.contains(&Move {
            id: 1,
            frame: rect(0, 0, 400, 600)
        }));
        assert!(moves.contains(&Move {
            id: 2,
            frame: rect(400, 0, 600, 400)
        }));
        assert!(moves.contains(&Move {
            id: 3,
            frame: rect(400, 400, 600, 200)
        }));
    }

    fn pair() -> (Engine, [Screen; 1], Vec<Observed>, TilingConfig) {
        let screens = [screen("A", "Built-in", rect(0, 0, 1000, 500), true)];
        let mut windows = vec![
            window(1, "Editor", rect(0, 0, 100, 100)),
            window(2, "Mail", rect(0, 0, 100, 100)),
        ];
        let config = no_gaps();
        let mut engine = Engine::default();
        let moves = engine.step(&screens, &windows, &config);
        settle(&mut windows, &moves);
        assert!(engine.step(&screens, &windows, &config).is_empty());
        (engine, screens, windows, config)
    }

    #[test]
    fn a_drop_recorded_at_release_swaps_whatever_the_pointer_does_next() {
        let (mut engine, screens, mut windows, config) = pair();
        windows[0].frame = rect(600, 100, 500, 500);
        engine.record_drop(1, windows[0].frame, 750, 250);
        assert!(engine.step(&screens, &windows, &config).is_empty());
        assert_eq!(
            engine.step(&screens, &windows, &config),
            vec![
                Move {
                    id: 1,
                    frame: rect(500, 0, 500, 500)
                },
                Move {
                    id: 2,
                    frame: rect(0, 0, 500, 500)
                },
            ]
        );
    }

    #[test]
    fn a_move_nobody_dragged_tiles_back_even_over_another_tile() {
        let (mut engine, screens, mut windows, config) = pair();
        windows[0].frame = rect(600, 100, 500, 500);
        assert!(engine.step(&screens, &windows, &config).is_empty());
        assert_eq!(
            engine.step(&screens, &windows, &config),
            vec![Move {
                id: 1,
                frame: rect(0, 0, 500, 500)
            }]
        );
        assert!(engine.dropped.is_none());
    }

    #[test]
    fn a_drop_on_an_edge_inserts_above_and_the_dropped_window_keeps_focus() {
        let (mut engine, screens, mut windows, config) = pair();
        windows[0].frame = rect(600, 0, 500, 500);
        engine.record_drop(1, windows[0].frame, 750, 20);
        assert!(engine.step(&screens, &windows, &config).is_empty());
        assert_eq!(
            engine.step(&screens, &windows, &config),
            vec![
                Move {
                    id: 1,
                    frame: rect(0, 0, 1000, 250)
                },
                Move {
                    id: 2,
                    frame: rect(0, 250, 1000, 250)
                },
            ]
        );
        assert_eq!(engine.tree_focus.get("A"), Some(&1));
    }

    #[test]
    fn a_drop_on_a_floating_window_has_no_tile_hit_and_tiles_back() {
        let screens = [screen("A", "Built-in", rect(0, 0, 2000, 500), true)];
        let mut config = no_gaps();
        config.float.push(AppRule {
            app_name: Some("Mail".into()),
            ..AppRule::default()
        });
        let mut windows = vec![
            window(1, "Editor", rect(0, 0, 100, 100)),
            window(2, "Mail", rect(1200, 0, 300, 300)),
        ];
        let mut engine = Engine::default();
        let moves = engine.step(&screens, &windows, &config);
        settle(&mut windows, &moves);
        assert!(engine.step(&screens, &windows, &config).is_empty());
        assert_eq!(engine.tiles().len(), 1);
        windows[0].frame = rect(300, 0, 2000, 500);
        engine.record_drop(1, windows[0].frame, 1300, 100);
        assert!(
            engine
                .dropped
                .as_ref()
                .is_some_and(|drop| drop.hit.is_none())
        );
        assert!(engine.step(&screens, &windows, &config).is_empty());
        assert_eq!(
            engine.step(&screens, &windows, &config),
            vec![Move {
                id: 1,
                frame: rect(0, 0, 2000, 500)
            }]
        );
    }

    fn mixed_display_drag(occupied: bool) -> (Engine, [Screen; 2], Vec<Observed>, TilingConfig) {
        let screens = [
            screen("built-in", "Built-in", rect(0, 38, 2056, 1291), true),
            screen("external", "HISENSE", rect(-3200, 0, 3200, 1800), false),
        ];
        let config = serde_json::from_value(serde_json::json!({"inner": 12, "outer": 12})).unwrap();
        let mut windows = vec![window(1, "Fixture", rect(-3100, 100, 600, 432))];
        if occupied {
            windows.push(window(2, "Neighbour", rect(300, 150, 610, 420)));
        }
        let mut engine = Engine::default();
        let moves = engine.step(&screens, &windows, &config);
        settle(&mut windows, &moves);
        assert!(engine.step(&screens, &windows, &config).is_empty());
        (engine, screens, windows, config)
    }

    #[test]
    fn an_empty_destination_follows_the_release_point_not_the_window_centre() {
        let (mut engine, screens, mut windows, config) = mixed_display_drag(false);
        engine.button = true;
        windows[0].frame = rect(-3037, 82, 3176, 1776);
        assert!(engine.track_drag(1, windows[0].frame));
        assert!(engine.step(&screens, &windows, &config).is_empty());
        windows[0].frame = rect(-461, 82, 600, 432);
        engine.button = false;
        assert!(engine.step(&screens, &windows, &config).is_empty());
        engine.record_drop(1, windows[0].frame, 100, 200);
        assert_eq!(
            engine.step(&screens, &windows, &config),
            vec![Move {
                id: 1,
                frame: rect(12, 50, 2032, 1267),
            }]
        );
    }

    #[test]
    fn a_title_bar_drag_can_swap_after_macos_resizes_the_window_at_release() {
        let (mut engine, screens, mut windows, config) = mixed_display_drag(true);
        engine.button = true;
        windows[0].frame = rect(-2029, 681, 3176, 1776);
        assert!(engine.track_drag(1, windows[0].frame));
        assert!(engine.step(&screens, &windows, &config).is_empty());
        windows[0].frame = rect(547, 681, 600, 432);
        engine.record_drop(1, windows[0].frame, 1028, 683);
        engine.button = false;
        assert!(engine.step(&screens, &windows, &config).is_empty());
        assert_eq!(
            engine.step(&screens, &windows, &config),
            vec![
                Move {
                    id: 1,
                    frame: rect(12, 50, 2032, 1267)
                },
                Move {
                    id: 2,
                    frame: rect(-3188, 12, 3176, 1776)
                },
            ]
        );
    }

    #[test]
    fn a_window_dropped_on_a_tile_on_another_display_swaps_across() {
        let (mut engine, screens, mut windows, config) = three();
        windows[1].frame = rect(1300, 50, 500, 500);
        engine.record_drop(2, windows[1].frame, 1500, 250);
        assert!(engine.step(&screens, &windows, &config).is_empty());
        assert_eq!(
            engine.step(&screens, &windows, &config),
            vec![
                Move {
                    id: 2,
                    frame: rect(1000, 0, 1000, 500)
                },
                Move {
                    id: 3,
                    frame: rect(500, 0, 500, 500)
                },
            ]
        );
    }

    #[test]
    fn a_window_dropped_on_a_tile_s_edge_on_another_display_inserts_there() {
        let (mut engine, screens, mut windows, config) = three();
        windows[1].frame = rect(1300, 50, 500, 500);
        engine.record_drop(2, windows[1].frame, 1010, 250);
        assert!(engine.step(&screens, &windows, &config).is_empty());
        assert_eq!(
            engine.step(&screens, &windows, &config),
            vec![
                Move {
                    id: 1,
                    frame: rect(0, 0, 1000, 500)
                },
                Move {
                    id: 2,
                    frame: rect(1000, 0, 500, 500)
                },
                Move {
                    id: 3,
                    frame: rect(1500, 0, 500, 500)
                },
            ]
        );
        assert_eq!(engine.tree_focus.get("B"), Some(&2));
        assert_eq!(engine.tiled(), 3);
    }

    fn three() -> (Engine, [Screen; 2], Vec<Observed>, TilingConfig) {
        let screens = [
            screen("A", "Built-in", rect(0, 0, 1000, 500), true),
            screen("B", "HISENSE", rect(1000, 0, 1000, 500), false),
        ];
        let mut windows = vec![
            window(1, "Editor", rect(0, 0, 100, 100)),
            window(2, "Editor", rect(0, 0, 100, 100)),
            window(3, "Mail", rect(1100, 0, 100, 100)),
        ];
        let config = no_gaps();
        let mut engine = Engine::default();
        let moves = engine.step(&screens, &windows, &config);
        settle(&mut windows, &moves);
        assert!(engine.step(&screens, &windows, &config).is_empty());
        (engine, screens, windows, config)
    }

    #[test]
    fn the_overlay_asks_about_a_moved_tiled_window_not_a_resized_one() {
        let screens = [screen("A", "Built-in", rect(0, 0, 1000, 500), true)];
        let mut windows = vec![
            window(1, "Editor", rect(0, 0, 100, 100)),
            window(2, "Mail", rect(0, 0, 100, 100)),
        ];
        let config = no_gaps();
        let mut engine = Engine::default();
        let moves = engine.step(&screens, &windows, &config);
        settle(&mut windows, &moves);
        let moved = rect(300, 100, 500, 500);
        let hit = engine.drop_zone(1, moved, 750, 250).unwrap();
        assert_eq!((hit.target, hit.zone), (2, dropzone::Zone::Swap));
        let left = engine.drop_zone(1, moved, 510, 250).unwrap();
        assert_eq!(left.zone, dropzone::Zone::Insert(dropzone::Edge::Left));
        assert_eq!(left.rect, rect(500, 0, 250, 500));
        assert_eq!(engine.drop_zone(1, rect(0, 0, 700, 500), 600, 250), None);
        assert_eq!(engine.drop_zone(9, moved, 600, 250), None);
    }

    #[test]
    fn a_window_held_away_from_its_tile_is_left_alone_until_the_button_is_up() {
        let (mut engine, screens, mut windows, config) = pair();
        windows[0].frame = rect(600, 100, 500, 500);
        engine.button = true;
        engine.record_drop(1, windows[0].frame, 750, 250);
        for _ in 0..6 {
            assert!(engine.step(&screens, &windows, &config).is_empty());
        }
        assert!(engine.minimums.is_empty());
        engine.button = false;
        assert_eq!(
            engine.step(&screens, &windows, &config),
            vec![
                Move {
                    id: 1,
                    frame: rect(500, 0, 500, 500)
                },
                Move {
                    id: 2,
                    frame: rect(0, 0, 500, 500)
                },
            ]
        );
    }

    #[test]
    fn a_drop_recorded_just_after_release_still_swaps() {
        let (mut engine, screens, mut windows, config) = pair();
        windows[0].frame = rect(600, 100, 500, 500);
        engine.button = true;
        for _ in 0..4 {
            assert!(engine.step(&screens, &windows, &config).is_empty());
        }
        engine.button = false;
        assert!(engine.step(&screens, &windows, &config).is_empty());
        engine.record_drop(1, windows[0].frame, 750, 250);
        assert_eq!(
            engine.step(&screens, &windows, &config),
            vec![
                Move {
                    id: 1,
                    frame: rect(500, 0, 500, 500)
                },
                Move {
                    id: 2,
                    frame: rect(0, 0, 500, 500)
                },
            ]
        );
    }

    #[test]
    fn a_release_over_nothing_tiles_back_one_step_later() {
        let (mut engine, screens, mut windows, config) = pair();
        windows[0].frame = rect(200, 100, 500, 500);
        engine.button = true;
        for _ in 0..4 {
            assert!(engine.step(&screens, &windows, &config).is_empty());
        }
        engine.button = false;
        assert!(engine.step(&screens, &windows, &config).is_empty());
        assert_eq!(
            engine.step(&screens, &windows, &config),
            vec![Move {
                id: 1,
                frame: rect(0, 0, 500, 500)
            }]
        );
    }

    #[test]
    fn a_held_resize_waits_for_the_button_then_becomes_weights() {
        let (mut engine, screens, mut windows, config) = pair();
        let tiles = engine.tiles();
        windows[0].frame = rect(0, 0, 700, 500);
        engine.button = true;
        assert!(!engine.track_drag(1, windows[0].frame));
        for _ in 0..6 {
            assert!(engine.step(&screens, &windows, &config).is_empty());
        }
        assert_eq!(engine.tiles(), tiles);
        assert!(engine.minimums.is_empty());
        engine.record_drop(1, windows[0].frame, 700, 250);
        assert!(engine.dropped.is_none());
        engine.button = false;
        let moves = engine.step(&screens, &windows, &config);
        assert!(moves.contains(&Move {
            id: 2,
            frame: rect(700, 0, 300, 500)
        }));
        settle(&mut windows, &moves);
        assert!(engine.step(&screens, &windows, &config).is_empty());
        assert_eq!(
            engine.tiles(),
            vec![(1, rect(0, 0, 700, 500)), (2, rect(700, 0, 300, 500))]
        );
    }

    #[test]
    fn the_zone_waits_until_the_window_has_left_its_tile() {
        let (engine, _, _, _) = pair();
        assert_eq!(engine.drop_zone(1, rect(0, 0, 500, 500), 750, 250), None);
        assert!(
            engine
                .drop_zone(1, rect(30, 0, 500, 500), 750, 250)
                .is_some()
        );
    }
}
