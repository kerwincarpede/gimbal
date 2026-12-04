//! Opt-in tiling of visible windows, driven by the window manager loop.
//!
//! The engine is platform-independent: each tick it receives the displays and
//! the eligible windows and returns the moves that bring them into their
//! tiles. Only displays whose windows, area or settings changed are laid out
//! again, and only windows whose tile changed are moved. A window that does
//! not take its tile is left where it settled instead of being retried, so a
//! minimum size can never cause a move loop. Automatic ticks preserve focus.

pub mod actions;
pub mod animation;
pub mod dropzone;
#[cfg(unix)]
pub(crate) mod isolation;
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

/// What the desk manager tells the tiler: the desk each window belongs to,
/// the display each desk resolves to now and the desk each display shows.
/// Empty when desks are off, so each display keeps one tree of its own.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeskView {
    pub members: BTreeMap<WindowId, String>,
    /// Desk name to display ID.
    pub displays: BTreeMap<String, String>,
    /// Display ID to the desk it shows.
    pub selected: BTreeMap<String, String>,
}

impl DeskView {
    fn is_desk(&self, key: &str) -> bool {
        self.displays.contains_key(key)
    }

    /// The display a tree is laid out on: its desk's display, or the
    /// display a display tree is named after.
    fn display<'a>(&'a self, key: &'a str) -> &'a str {
        self.displays.get(key).map_or(key, String::as_str)
    }

    /// Whether a tree is tiled now. A desk is tiled only while its display
    /// shows it; a display tree always is.
    fn shown(&self, key: &str) -> bool {
        self.displays
            .get(key)
            .is_none_or(|display| self.selected.get(display).is_some_and(|desk| desk == key))
    }

    /// The tree a window joins on `here`. A window keeps its own desk, even
    /// while it sits on another display, unless that display shows no desk
    /// at all. A window without a desk joins the desk this display shows,
    /// else the display's own tree.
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
    /// The tree holding the window: a desk name, or a display ID when no
    /// desk is shown on its display. `None` while floating.
    tree: Option<String>,
    /// The desk membership last seen for the window, so a desk command
    /// that moves it to another desk is noticed.
    member: Option<String>,
    /// The frame at the previous tick, to tell a moving window from one
    /// that has come to rest.
    last: Rect,
    target: Option<Rect>,
    settled: bool,
    /// How many times the current tile was asked for again after the window
    /// came to rest elsewhere.
    retries: u8,
    /// Whether an ordinary floating window moved from its settled frame and is
    /// waiting to come to rest before checking if it was dropped onto another
    /// display.
    float_moved: bool,
    /// Whether the size this window refused its current tile at has been
    /// recorded, so later hand changes never count as a minimum.
    learned: bool,
}

/// How many times a tile is asked for again when a window comes to rest
/// elsewhere, such as one whose size was clamped while it crossed displays.
/// A window that still refuses, such as one with a larger minimum size, is
/// then left where it settled, so it never causes a move loop.
const RETRIES: u8 = 2;

/// Whether a window at `frame` has a different size from its tile `target`,
/// so it was resized rather than only moved.
fn resized(frame: Rect, target: Rect) -> bool {
    (frame.width - target.width).abs() > TOLERANCE
        || (frame.height - target.height).abs() > TOLERANCE
}

/// How long a recorded drop waits for its window to come to rest.
const DROP_LIFE: std::time::Duration = std::time::Duration::from_secs(3);

/// The tiling state for one session: a tree per desk, or per display when
/// desks are off, and what Nimble last asked of each window.
#[derive(Default)]
pub struct Engine {
    trees: BTreeMap<String, Container>,
    windows: BTreeMap<WindowId, Tracked>,
    /// Where each shown tree was last laid out: its display, tiling area
    /// and inner gaps.
    areas: BTreeMap<String, (String, Rect, InnerGaps)>,
    config: Option<TilingConfig>,
    /// Each window's frame when Nimble first saw it, kept for the session so
    /// a window that is hidden or minimised for a while still restores.
    originals: BTreeMap<WindowId, Rect>,
    /// Each ordinary float's last logical floating frame, kept independently of
    /// tile frames and parked corner frames, including secondary windows.
    floating_frames: BTreeMap<WindowId, Rect>,
    /// Windows Nimble has tiled, which a restore puts back.
    placed: BTreeSet<WindowId>,
    /// The app of each window with an original frame, so a restore can skip
    /// an excluded app's window even while it is hidden from the sample.
    apps: BTreeMap<WindowId, (Option<String>, String)>,
    float_overrides: BTreeMap<WindowId, bool>,
    /// The sticky overlay app name or bundle ID, which never tiles, never
    /// joins a desk, and is never parked.
    overlay: String,
    fullscreen: BTreeMap<String, WindowId>,
    /// Where a window toggled to float sat in its tree, so tiling it again
    /// puts it back beside the same neighbour instead of at the end.
    float_slots: BTreeMap<WindowId, FloatSlot>,
    /// The focused window as the tiler last read it, and each tree's last
    /// focused window, which an accordion lays out around.
    focus: Option<WindowId>,
    /// The last focused display, before a new window can take focus itself.
    focus_display: Option<String>,
    /// Seen windows keep their placement policy when they reappear or a
    /// rule starts managing them again.
    seen: BTreeSet<WindowId>,
    tree_focus: BTreeMap<String, WindowId>,
    desks: DeskView,
    /// Windows the engine put on another desk, such as one dropped on
    /// another display, for the desk manager to record.
    reassigned: BTreeMap<WindowId, String>,
    parked: BTreeSet<WindowId>,
    /// The least width and height each window has shown it accepts, learned
    /// when it stopped larger than its tile, so a hand resize leaves its
    /// neighbour only what is left.
    minimums: BTreeMap<WindowId, (i32, i32)>,
    /// A window seen translating at its tile size while the button was held.
    held_move: Option<WindowId>,
    /// A confirmed drag's release point, including releases over empty space.
    dropped: Option<Drop>,
    /// Whether the left mouse button was down when the desktop was read. A
    /// window away from its tile is left alone until it is up.
    button: bool,
    /// Windows gliding to their tiles, from the desktop. Their frames are
    /// somewhere along the way: they are never settled, never read as a hand
    /// move or resize, and never taught as a minimum.
    gliding: BTreeSet<WindowId>,
    /// Glides that finished since the last step, each with the frame read
    /// back right after its exact placement. Taken by the next step.
    finished: Vec<(WindowId, Rect)>,
    /// Whether the button was down at the previous step. The watcher
    /// records a drop a few milliseconds after release, so a step that sees
    /// the button just come up before then waits one more step.
    held: bool,
}

struct Drop {
    id: WindowId,
    point: (i32, i32),
    hit: Option<dropzone::Hit>,
    at: std::time::Instant,
}

/// A floated window's tree and the window it sat after, or before when it
/// was first.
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

    /// Keeps a window's first frame and its app for a later restore.
    fn remember(&mut self, window: &Observed) {
        self.seen.insert(window.id);
        self.originals.entry(window.id).or_insert(window.frame);
        self.apps.insert(
            window.id,
            (window.bundle_id.clone(), window.app_name.clone()),
        );
    }

    /// Removes a window from every managed structure without moving it,
    /// returning the tree it left so remaining tiles can reflow.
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

    /// Takes a window out of its tree, if it is in one.
    fn leave(&mut self, screens: &[Screen], id: WindowId, key: &str) {
        let orientation = self.orientation(screens, key);
        if let Some(tree) = self.trees.get_mut(key) {
            tree.remove(id, orientation);
        }
    }

    /// Records a window's tree. A window without a desk, or one `dropped`
    /// on another display, moves to the desk of a desk tree.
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

    /// The moves this tick needs.
    pub fn step(
        &mut self,
        screens: &[Screen],
        observed: &[Observed],
        config: &TilingConfig,
    ) -> Vec<Move> {
        // The button came up since the previous step.
        let released = std::mem::replace(&mut self.held, self.button) && !self.button;
        if screens.is_empty() {
            self.focus_display = None;
            return Vec::new();
        }
        let focus = self
            .focus
            .filter(|id| !self.parked.contains(id))
            .and_then(|id| observed.iter().find(|window| window.id == id));
        // The first snapshot adopts existing windows where they are. Later
        // a new focused window inherits the display that had focus before it.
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
                // When a float or exclude rule changes for a window, let the
                // edited rule take effect instead of keeping an older manual toggle.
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
            if previous
                .as_ref()
                .is_none_or(|p| p.float != config.float || p.layout != config.layout)
            {
                // Float rules or the layout mode change which windows tile
                // and how, so start the trees again in the same order.
                self.trees.clear();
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
            // Gap changes reach only the trees whose area or inner gaps
            // changed, through the area check below.
        }

        // Release unparked excluded windows before membership, trees or reflow.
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

        // A display tree whose display is gone, or now shows a desk, hands
        // its windows to the tree of the display they now sit on. Desk trees
        // stay, so a desk keeps its layout while its display is unplugged.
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

        // Closed windows leave their trees and release cached floating frames.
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

        // Each window's place in its tree before this step, so windows moved
        // to another desk together join it in the order they had.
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
            let tracked = self.windows.entry(id).or_insert_with(|| Tracked {
                tree: None,
                member: None,
                last: window.frame,
                target: None,
                settled: false,
                retries: 0,
                float_moved: false,
                learned: false,
            });
            // A glide that finished since the last step was placed exactly,
            // so the window is settled as if read at that frame, and a drop
            // or resize that follows at once is the user's.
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
                    join(&mut self.trees, &key, id, config.layout);
                }
                let member = self.enrol(id, &key, member.as_ref(), false);
                let tracked = self.windows.get_mut(&id).expect("tracked above");
                tracked.tree = Some(key.clone());
                tracked.member = member;
                dirty.insert(key);
                continue;
            };
            // A window in a display's own tree that the desk manager moved
            // onto its desk's display, so it has no tile to keep. A window
            // dragged there by hand is a drop, handled below.
            let rehomed = tracked.target.is_none()
                && !self.desks.is_desk(&key)
                && member
                    .as_ref()
                    .is_some_and(|m| self.desks.is_desk(m) && self.desks.display(m) == here);
            if member != tracked.member || rehomed {
                // A desk command moved it to another desk, or the desk
                // manager brought it to its desk's display: it joins the end
                // of that desk's tree.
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
                // On its way to its tile: wait for it to arrive. Whatever
                // frame it is read at proves nothing yet.
                tracked.settled = false;
                continue;
            }
            if window.frame.near(target, TOLERANCE) {
                tracked.settled = true;
            } else if self.button {
                // Held by hand, even at rest: neither tiled back nor learned
                // from. It is handled once the button is up.
            } else if !still {
                // Still moving, such as mid-drag: wait for it to stop.
            } else if tracked.settled
                && released
                && (!resized(window.frame, target) || self.held_move == Some(id))
                && !self.dropped.as_ref().is_some_and(|drop| drop.id == id)
            {
                // Moved by hand and just let go, but the drop is not recorded
                // yet: the watcher records it moments after release, and its
                // wake places the window from it.
            } else if tracked.settled {
                // Moved by hand after it was placed and now at rest: a window
                // dropped on another display joins the desk shown there, then
                // goes into a tile once.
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
                    // Resized by hand: the shared edges it moved become
                    // weights. Anything else tiles back as before.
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
                    join(&mut self.trees, &next, id, config.layout);
                    let member = self.enrol(id, &next, member.as_ref(), true);
                    self.windows.get_mut(&id).expect("tracked above").member = member;
                    dirty.insert(next);
                }
                dirty.insert(key);
            } else if tracked.retries < RETRIES {
                // It came to rest short of its tile, as when a size is
                // clamped while crossing displays: ask again.
                tracked.retries += 1;
                again.push(Move { id, frame: target });
            } else if !tracked.learned {
                // It refused the tile Nimble wrote: remember the size it
                // will not go below, once, for a neighbour's hand resize.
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
                    // Its neighbours give up what the window needs.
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
                        // Each axis on its own: the right or bottom edge
                        // first, then the left or top for what is missing.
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
            join(&mut self.trees, &next, id, config.layout);
        }
        // An accordion follows focus, so its tree is laid out again when the
        // focused window inside it changes.
        if let Some(focus) = self.focus
            && let Some(key) = self.windows.get(&focus).and_then(|t| t.tree.clone())
            && self.tree_focus.insert(key.clone(), focus) != Some(focus)
            && self.trees.get(&key).is_some_and(Container::has_accordion)
        {
            dirty.insert(key);
        }

        // Only the trees their displays show are laid out. The windows of
        // other desks keep their frames and their place in their tree, and
        // are placed again when their desk is shown.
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
                // Fullscreen fills the tiling area, keeping the edge gaps,
                // as AeroSpace's `fullscreen` does without `--no-outer-gaps`.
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
        // Ask again only for tiles still wanted: a desk this step stopped
        // showing has cleared its windows' targets, and they stay put.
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

    /// The tiles a dragged window could be dropped on: every tiled window of
    /// a shown tree with a tile, in tree order. Floats and excluded windows
    /// have no tree, so they never appear.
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

    /// The recorded drop of `id`, if it was recorded just now.
    fn take_drop(&mut self, id: WindowId) -> Option<Drop> {
        let drop = self.dropped.take_if(|drop| drop.id == id)?;
        (drop.at.elapsed() < DROP_LIFE).then_some(drop)
    }

    /// A tile translating without changing size proves this is a move, even
    /// if macOS later resizes it when the title bar crosses displays.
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

    /// Records the drop of a moved tile, even when no other tile is under the pointer.
    pub fn record_drop(&mut self, id: WindowId, frame: Rect, x: i32, y: i32) {
        self.dropped = self.is_drag(id, frame).then(|| Drop {
            id,
            point: (x, y),
            hit: self.drop_hit(id, x, y),
            at: std::time::Instant::now(),
        });
        self.held_move = None;
    }

    /// What dropping `dragged` with the pointer at `(x, y)` would do.
    fn drop_hit(&self, dragged: WindowId, x: i32, y: i32) -> Option<dropzone::Hit> {
        dropzone::hit(&self.tiles(), dragged, x, y)
    }

    /// Swaps or inserts a dropped window, across displays too. Returns the
    /// trees to lay out again.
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
                    join(&mut self.trees, &to, id, config.layout);
                }
                if let Some(tree) = self.trees.get_mut(&to) {
                    tree.normalise(root);
                }
                self.transfer(id, &to);
            }
        }
        // Focus stays with the dropped window.
        self.tree_focus.insert(to.clone(), id);
        vec![from.to_owned(), to]
    }

    /// Puts `id` in tree `key`, and on its desk when the tree is one.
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

    /// What dropping `dragged`, whose frame is `frame` now, with the pointer
    /// at `(x, y)` would do, for the overlay that shows it. `None` when the
    /// window is not tiled or is being resized, not moved.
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

    /// Forgets what was asked of each window, so the next step places every
    /// window again. Used when Nimble takes ownership back.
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

    /// The moves that return each tiled window to its original frame.
    pub fn restore(&mut self) -> Vec<Move> {
        let moves = self.original_moves();
        *self = Self::default();
        moves
    }

    /// A desk command moved this window explicitly. It keeps its place in
    /// its desk's tree and is placed again on the next step, instead of
    /// counting as a window dragged by hand.
    #[cfg(unix)]
    fn moved_between_desks(&mut self, id: WindowId) {
        if let Some(tracked) = self.windows.get_mut(&id) {
            tracked.target = None;
            tracked.settled = false;
            tracked.float_moved = false;
        }
    }

    /// How many windows are tiled now: those in the trees their displays
    /// show.
    pub fn tiled(&self) -> usize {
        self.trees
            .iter()
            .filter(|(key, _)| self.desks.shown(key))
            .map(|(_, tree)| tree.windows().len())
            .sum()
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

/// Fits a saved floating frame onto `target`, keeping its size up to the
/// destination work area and preserving its relative offset when coming from
/// another connected display.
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

/// Metadata from a live focused window, independent of tiling eligibility.
#[cfg(unix)]
#[derive(Debug, PartialEq, Eq)]
pub struct FocusedWindowApp {
    /// The tiler's session ID, when it knows this exact window.
    pub window: Option<WindowId>,
    pub name: Option<String>,
    pub bundle_id: Option<String>,
}

/// Reads and moves windows. The macOS implementation uses Accessibility.
pub trait Desktop: Send {
    /// Resolves a bench's AX handle in this desktop's session-local identity table.
    #[cfg(target_os = "macos")]
    fn identify(
        &mut self,
        _pid: i32,
        _element: core_foundation::base::CFType,
    ) -> Result<WindowId, String> {
        Err("Window identity is unavailable.".into())
    }
    /// Retained AX identities for read-only bench capture. Never registers a window.
    #[cfg(target_os = "macos")]
    fn capture_elements(&self) -> Vec<(WindowId, core_foundation::base::CFType)> {
        Vec::new()
    }
    /// The eligible windows now, or why they cannot be read.
    fn windows(&mut self) -> Result<Vec<Observed>, String>;
    fn focused(&self) -> Result<WindowId, String> {
        Err("No eligible focused window.".into())
    }
    /// The app that owns the focused window, including floating and unmanaged windows.
    #[cfg(unix)]
    fn focused_window_app(&self) -> Option<FocusedWindowApp> {
        None
    }
    /// Read the live eligible frame without using a previous observation.
    /// Where the pointer is in desktop points, when it can be read.
    fn pointer(&self) -> Option<(i32, i32)> {
        None
    }
    /// Whether the left mouse button is held down. Off macOS nothing is
    /// dragged by hand here, so it is never.
    fn button_down(&self) -> bool {
        false
    }
    /// The window server's number for a window, to stack an overlay by it.
    fn window_number(&self, _: WindowId) -> Option<u32> {
        None
    }
    fn live_frame(&self, _: WindowId) -> Result<Rect, String> {
        Err("Window frame is unavailable.".into())
    }
    fn focus(&self, _: WindowId) -> Result<(), String> {
        Err("Focus is unavailable.".into())
    }
    /// Brings a window to the front of the windows on its display without
    /// focusing it.
    fn raise(&self, _: WindowId) -> Result<(), String> {
        Ok(())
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
    /// Native full display bounds and IDs, in AX coordinates.
    #[cfg(unix)]
    fn isolation_topology(&self) -> Result<isolation::Topology, String> {
        Err("Hiding Workspaces is unavailable on this system.".into())
    }
    /// Full bounds of drawable desktops, including the display sharing a
    /// desktop with a mirrored group. Recovery can use a visible display
    /// even when the whole arrangement does not permit parking.
    #[cfg(unix)]
    fn recovery_topology(&self) -> Result<isolation::Topology, String> {
        self.isolation_topology()
    }
    /// Whether all apps in the latest Accessibility sample were read.
    #[cfg(unix)]
    fn fresh_isolation_snapshot(&self) -> bool {
        true
    }
    /// An identity that can be resolved without this tiler's session IDs.
    #[cfg(unix)]
    fn isolation_identity(
        &self,
        _: WindowId,
    ) -> Result<isolation::Identity, isolation::IdentityError> {
        Err(isolation::IdentityError::Read(
            "Window identity is unavailable on this system.".into(),
        ))
    }
    /// Finds a uniquely identified eligible window. Only a positively gone
    /// identity returns None; unavailable or ambiguous data returns an error.
    #[cfg(unix)]
    fn resolve_isolation(
        &mut self,
        _: &isolation::Identity,
    ) -> Result<Option<(WindowId, Rect)>, isolation::IdentityError> {
        Err(isolation::IdentityError::Read(
            "Workspace recovery is unavailable on this system.".into(),
        ))
    }
    /// Returns placement failures to explicit desk and recovery requests.
    fn place(&mut self, moves: &[Move]) -> Result<(), String> {
        self.apply(moves);
        Ok(())
    }
    /// Windows gliding to their tiles now.
    fn gliding(&self) -> BTreeSet<WindowId> {
        BTreeSet::new()
    }
    /// Glides that finished since the last call, each with the frame read
    /// back right after its final placement.
    fn finished_glides(&mut self) -> Vec<(WindowId, Rect)> {
        Vec::new()
    }
    /// Applies moves without raising or focusing any window.
    fn apply(&mut self, moves: &[Move]);
    /// Hides the focus mark for a layout change that also changes focus.
    #[cfg(target_os = "macos")]
    fn layout_change(&self) -> Option<crate::highlight::LayoutChange> {
        None
    }
    /// Applies the moves of a retile, gliding the windows there when
    /// `animation` asks. Never blocks the caller, and every window ends on
    /// the exact frame `apply` would have set.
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

/// The desktop for this platform.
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
    /// The windows the latest tiling step moved.
    tiled_now: BTreeSet<WindowId>,
    parked_frames: BTreeMap<WindowId, (Rect, Rect)>,
}

impl Tiler {
    pub fn new(desktop: Box<dyn Desktop>) -> Self {
        Self {
            engine: Engine::default(),
            desktop,
            active: false,
            observed: Vec::new(),
            tiled_now: BTreeSet::new(),
            parked_frames: BTreeMap::new(),
        }
    }

    /// Projects a Workspace tree on its display without moving windows or
    /// sampling Accessibility. Parked windows keep their places in the tree.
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

    /// Resolves a bench window through the same AX identity table as tiling.
    #[cfg(target_os = "macos")]
    pub(crate) fn identify(
        &mut self,
        pid: i32,
        element: core_foundation::base::CFType,
    ) -> Result<WindowId, String> {
        self.desktop.identify(pid, element)
    }

    /// Returns the native desktop to the isolation transaction.
    #[cfg(unix)]
    pub(crate) fn desktop(&mut self) -> &mut dyn Desktop {
        &mut *self.desktop
    }

    /// Retains parked windows in the trees with their logical desktop frames.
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

    /// Applies logical frames when handing a fresh AX snapshot to the tree.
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

    /// Placement has sampled settings and windows for this ownership session.
    #[cfg(unix)]
    pub(crate) fn ready_for_isolation(&self) -> bool {
        self.active && self.engine.config.is_some()
    }

    /// Returns the eligible windows that belong to desks, including ordinary
    /// rule-floated and manually floated windows, while excluding excluded apps
    /// and the sticky overlay.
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

    /// Observed windows that are not excluded by `config`.
    #[cfg(unix)]
    pub(crate) fn managed_observed(&self, config: &TilingConfig) -> Vec<Observed> {
        self.observed
            .iter()
            .filter(|window| !self.engine.is_excluded(window, config))
            .cloned()
            .collect()
    }

    /// Drops a window from every managed tiling structure without moving it.
    #[cfg(unix)]
    pub(crate) fn release_window(&mut self, screens: &[Screen], id: WindowId) {
        self.engine.release_window(screens, id);
    }

    /// Live desk tree order, including desks not currently shown. Floating,
    /// stale and unobserved windows have no capturable tree position.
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

    /// Every retained Accessibility element the manager knows, by window.
    #[cfg(target_os = "macos")]
    pub(crate) fn capture_elements(&self) -> Vec<(WindowId, core_foundation::base::CFType)> {
        self.desktop.capture_elements()
    }

    /// Retained Accessibility elements and their live tree positions.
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

    /// Keeps a Workspace's existing tree, window frames and ordering through a rename.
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

    /// Gives the engine the desks to tile. Desk changes the engine made and
    /// the manager has not taken yet stay in force.
    #[cfg(unix)]
    pub(crate) fn set_desks(&mut self, mut desks: DeskView) {
        for (id, desk) in &self.engine.reassigned {
            desks.members.insert(*id, desk.clone());
        }
        self.engine.desks = desks;
    }

    /// The windows the engine put on another desk since the last call, such
    /// as one dropped on another display, by desk name.
    #[cfg(unix)]
    pub(crate) fn take_reassigned(&mut self) -> BTreeMap<WindowId, String> {
        std::mem::take(&mut self.engine.reassigned)
    }

    /// Whether the latest tiling step moved this window.
    #[cfg(unix)]
    pub(crate) fn just_tiled(&self, id: WindowId) -> bool {
        self.tiled_now.contains(&id)
    }

    /// How many windows are tiled now.
    #[cfg(unix)]
    pub(crate) fn tiled(&self) -> usize {
        self.engine.tiled()
    }

    /// Lays out the desks again straight after a desk command, so a desk it
    /// selects is tiled without waiting for the next tick. Does nothing
    /// unless tiling is running.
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

    /// After a host restart there are no AX identities to replay. An explicit
    /// recovery request also gathers live, stranded non-excluded windows from
    /// this sample.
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

    /// The focused window when it is excluded from management (for bar hooks).
    #[cfg(unix)]
    pub(crate) fn focused_excluded(&self, config: &TilingConfig) -> Option<&Observed> {
        let id = self.focused()?;
        self.observed
            .iter()
            .find(|window| window.id == id)
            .filter(|window| config.excludes_macos(window.bundle_id.as_deref(), &window.app_name))
    }

    /// What dropping the focused window with the pointer where it is now
    /// would do: the part of a tile to light up, what happens, the window
    /// server's number of the dragged window, and the hit itself. `None`
    /// when no tiled window is being moved over another tile.
    #[cfg(unix)]
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub(crate) fn drop_zone_now(&self) -> Option<(Rect, dropzone::Zone, Option<u32>)> {
        let (x, y) = self.desktop.pointer()?;
        let dragged = self.desktop.focused().ok()?;
        let frame = self.drag_frame(dragged)?;
        let hit = self.engine.drop_zone(dragged, frame, x, y)?;
        Some((hit.rect, hit.zone, self.desktop.window_number(dragged)))
    }

    /// Samples a held tile before macOS can resize it at mouse-up.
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

    /// Saves the release location before the manager applies a new layout.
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

    /// Brings windows to the front in order, so the last ends on top. A
    /// window that will not rise is skipped.
    #[cfg(unix)]
    pub(crate) fn raise(&self, ids: &[WindowId]) {
        for id in ids {
            let _ = self.desktop.raise(*id);
        }
    }

    /// Tracks the session frames for transfers completed by another placement path.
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

    /// Places windows for an explicit desk request and reads them back, so a
    /// frame the system clamped onto another display is reported as a failure.
    /// Ordinary tiling stays best effort and does not come through here.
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

    /// A per-monitor bench fallback was a programmatic move, not a manual
    /// drop onto another desk. Accept its live frame until the tree next
    /// reflows; subsequent manual moves still use normal drop detection.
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
                    // A busy/closing window must not turn into a manual drop
                    // either; normal reflow can retry when it answers.
                    tracked.target = None;
                    tracked.settled = false;
                }
            }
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
        for m in &old {
            if let Some(tracked) = self.engine.windows.get_mut(&m.id) {
                tracked.last = m.frame;
                tracked.float_moved = false;
            }
        }
        self.desktop.place(&old)
    }

    /// Apply an explicit command to the focused eligible window, within its
    /// desk's tree.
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
            // A drag changes the physical display before the next settled tiling tick.
            // Closing must never reflow a window first or rely on its saved display.
            let Some(own) = self.engine.windows.get(&id).and_then(|w| w.tree.clone()) else {
                return Err("Focus a tiled window first.".into());
            };
            // Only the focused window's desk; without desks, every display
            // tree, narrowed below to the display the window is on now.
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
                // Save the float's last hand-moved frame before tiling it.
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
                        // Only an accordion moves when focus does.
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
                    let live = self.desktop.windows()?;
                    // Excluded apps are never moved, including windows that
                    // were tiled before the rule and are hidden right now.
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
                        // Keep only the windows that did not return, so the
                        // next recovery request, or quitting, retries them.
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
                // A failed read, such as lost permission, moves nothing, and
                // the next successful read places every window again.
                let windows = self
                    .desktop
                    .windows()
                    .inspect_err(|_| self.active = false)?;
                let windows = self.logical_windows(windows)?;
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
        // Focusing window 3 moves only the window before it, which now
        // peeks out on the left; the last window already sits on the right.
        engine.focus = Some(3);
        let moves = engine.step(&screens, &windows, &config);
        assert_eq!(spans(&moves), [(2, 0, 940)]);
        settle(&mut windows, &moves);
        assert!(engine.step(&screens, &windows, &config).is_empty());

        // In tiles, focus never moves anything.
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
        // Window 2 keeps a minimum size and never reaches its tile: it is
        // asked again a few times once at rest, then left there.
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
        // It keeps a size it prefers: asked again a few times, then left.
        windows[0].frame = rect(0, 0, 600, 500);
        assert!(engine.step(&screens, &windows, &config).is_empty());
        for _ in 0..RETRIES {
            assert_eq!(engine.step(&screens, &windows, &config).len(), 1);
        }
        // Having learned the size it needs, the neighbour gives it room once.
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
        // Window 1 is dragged to B, with no drop recorded, and joins the
        // end of its layout.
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
        // Grabit is hidden (Cmd-H) when the rule arrives, so no sample sees it.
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
        // It fills the display inside the default 10-point edge gaps.
        assert_eq!(frame(), rect(10, 30, 980, 580));
        tiler.action(Action::Fullscreen, &screens, &config).unwrap();
        assert_eq!(frame(), tiled);
        tiler.action(Action::Float, &screens, &config).unwrap();
        assert_eq!(frame(), initial);
        tiler.action(Action::Float, &screens, &config).unwrap();
        assert_eq!(tiler.engine.tiled(), 3);
        // Tiling it again puts it back in its old slot, not at the end.
        assert_eq!(frame(), tiled);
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
        }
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
        // A newly floating or reassigned window is not inferred from its frame.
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

        // Switching to desk 2 tiles only its window; desk 1's stay put.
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

        // A window sent to desk 2 joins the end of its tree.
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
        // Window 1, on the desk not shown, was never moved.
        assert_eq!(windows[0].frame, rect(0, 0, 500, 500));

        // Desk 1 lost window 2, so its remaining window fills the display.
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

        // Back on desk 2, its windows return to the tiles they kept.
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

        // A new window joins the desk its display shows, and the desk
        // manager is told.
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

        // Display B goes away: desk 6 falls back to A, whose desk stays.
        let only = [both[0].clone()];
        engine.desks = desks(&members, &[("1", "A"), ("6", "A")], &[("A", "1")]);
        assert!(engine.step(&only, &windows, &config).is_empty());
        assert_eq!(engine.tiled(), 1);
        // Brought onto A by the desk manager, its windows stay untiled.
        windows[1].frame = rect(100, 0, 500, 500);
        windows[2].frame = rect(600, 0, 400, 500);
        assert!(engine.step(&only, &windows, &config).is_empty());

        // Selected on A, desk 6 uses A's area in its own order.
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

        // B returns: each desk goes back to its own display and tree.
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
        // Window 2 is minimised, then restored on A, where desk 1 is shown.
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
        // Desk 3 is shown on B: window 2 returns there, after window 3.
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

    /// Displays A and B show desks 1 and 3; C shows none. Window 1 belongs
    /// to desk 3 but sits on C, in C's own tree; window 2 is on desk 3.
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
        // The desk manager rehomes window 1 onto desk 3's display.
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
        // Dragged from C onto A, which shows desk 1.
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
        // Window 2 opens first, so desk 4 reads 2 then 1.
        let mut windows = vec![window(2, "Editor", rect(0, 0, 100, 100))];
        engine.step(&screens, &windows, &config);
        windows.push(window(1, "Editor", rect(0, 0, 100, 100)));
        windows.push(window(3, "Mail", rect(0, 0, 100, 100)));
        let moves = engine.step(&screens, &windows, &config);
        settle(&mut windows, &moves);
        assert_eq!(engine.trees["4"].windows(), [2, 1]);
        // Both move to desk 5, which is then shown.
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
        // Edge keeps a larger minimum width and comes to rest short of its tile.
        engine.step(&screens, &windows, &config);
        windows[0].frame = rect(0, 0, 1200, 500);
        engine.step(&screens, &windows, &config);
        // Desk 2 is shown while Edge still has retries left.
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
        /// Shrinks nothing but keeps the first frame it is given too large,
        /// as macOS can when a window lands on a display with another scale.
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
        // Desk 2's window sits on the same display but is not a neighbour.
        tiler.action(Action::Next, &screens, &config).unwrap();
        assert_eq!(*focused.lock().unwrap(), 1);
        tiler.action(Action::Next, &screens, &config).unwrap();
        assert_eq!(*focused.lock().unwrap(), 2);
        tiler
            .action(Action::CloseOthers, &screens, &config)
            .unwrap();
        assert_eq!(*closed.lock().unwrap(), vec![1]);
        // A window of the desk not shown is not tiled, so it has no layout.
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

        // Only Ghostty and Safari tile; both Rider windows float without entering tile trees.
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

        // Hand-move both Rider windows (primary and secondary) independently.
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

        // Un-float secondary Rider (Alt+X): it tiles while primary stays at its hand-moved frame.
        tiler.action(Action::Float, &screens, &config).unwrap();
        assert_eq!(tiler.engine.tiled(), 3);
        assert_eq!(frame_of(10), moved_primary);
        assert_ne!(frame_of(11), moved_secondary);

        // Re-float secondary Rider (Alt+X): it returns to its last hand-moved frame.
        tiler.action(Action::Float, &screens, &config).unwrap();
        assert_eq!(tiler.engine.tiled(), 2);
        assert_eq!(frame_of(11), moved_secondary);
        assert_eq!(frame_of(10), moved_primary);

        // Manually float Safari (Alt+X), move it by hand, un-float, and re-float.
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

        // Close others is tiled-only: refuses a focused float, and leaves floats untouched.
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

        // The sticky overlay never tiles on Alt+X.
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
        // Window 1 started on A at 900x700, tiled on desk 6 (display B).
        // Floating it keeps it on display B and fits its size into B's work area.
        tiler.action(Action::Float, &screens, &config).unwrap();
        let floated = windows.lock().unwrap()[0].frame;
        assert_eq!(floated, rect(1000, 0, 800, 500));

        // Toggle Rider (2) float on then off; then add Rider to config.float.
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
        // Rider now floats from the rule, while Editor keeps its manual float override.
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

        // User drags Rider onto display B and stops.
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

        // While parked, absence from observed must not prune its logical floating frame.
        engine.parked.insert(2);
        windows.retain(|w| w.id != 2);
        engine.step(&screens, &windows, &config);
        assert_eq!(engine.floating_frames.get(&2), Some(&rider));

        // Once unparked and closed, its floating frame entry is pruned.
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
        // Configure OpenWhispr as overlay AND Grab-it as float AND exclude both (with duplicates).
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

        // Stranded sweep must never collect or move excluded window 4.
        tiler.collect_stranded(&screens, &excluded_cfg).unwrap();
        assert!(
            state
                .lock()
                .unwrap()
                .applied
                .iter()
                .all(|m| m.id != 3 && m.id != 4)
        );

        // Focus excluded window 3: float toggle, fullscreen, resize, close-others, focus all refuse
        // without affecting neighbouring managed windows (1 and 2).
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

        // Focus managed window 1 and run close-others: closes only managed neighbour 2, never 3 or 4.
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

        // Hotplug to a single display and Restore must never move excluded windows 3 or 4.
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

        // Removing the exclude rule lets Grab-it rejoin default Workspace layout cleanly.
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

        // Re-adding the exclude rule (even after manually toggling float on 3) releases 3 without
        // moving it and reflows window 1 back to full width.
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
        // Still being dragged: wait.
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

    /// Two 500-wide tiles, placed and settled.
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

    /// Two tiles where window 2's app will not go below 600 wide, so it
    /// rests overlapping window 1 after the first placement.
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

    /// The moves of each animated write, and whether animation was asked for.
    type Glided = Arc<Mutex<Vec<(Vec<Move>, bool)>>>;

    /// A desktop that keeps what each kind of write was given.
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

    /// How window 2 reaches the size it refuses in [`refused_after_glide`].
    #[derive(Clone, Copy, PartialEq)]
    enum Arrival {
        /// Placed with animation off.
        Instant,
        /// Glided, and the end of the glide was not reported.
        Glided,
        /// Glided, and the finished glide was reported at the refused frame
        /// it was read back at, as macOS reports every finished glide.
        Reported,
    }

    /// The moves two refusing tiles ask for once window 2 rests at the size
    /// it refused, and whether window 2 was settled after the first of them.
    fn refused_after_glide(arrival: Arrival) -> (Engine, Vec<Move>, bool) {
        let (mut engine, screens, mut windows, config) = refusing();
        if arrival != Arrival::Instant {
            // Both windows read exactly at their tiles while gliding.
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
        // The same retries and the same neighbour giving way: the reading at
        // the target during the glide never became a hand resize.
        assert_eq!(glided_moves, plain_moves);
    }

    #[test]
    fn a_finished_glide_read_off_its_tile_is_not_settled_and_learns_like_animation_off() {
        let (plain, plain_moves, _) = refused_after_glide(Arrival::Instant);
        let (glided, glided_moves, settled) = refused_after_glide(Arrival::Reported);
        // Finished at a frame the app refused, not at its tile: it is not
        // settled there, so resting at that frame is no hand resize.
        assert!(!settled);
        assert_eq!(glided.minimums.get(&2), Some(&(600, 0)));
        assert_eq!(glided.minimums, plain.minimums);
        // The same retries and the same neighbour giving way as animation off.
        assert_eq!(glided_moves, plain_moves);
    }

    #[test]
    fn a_gliding_window_is_never_settled_or_read_as_a_hand_move() {
        let (mut engine, screens, mut windows, config) = two_tiles();
        // A new layout sends window 2 somewhere; it glides, read part way.
        engine.gliding = [2].into();
        windows[1].frame = rect(700, 0, 300, 500);
        for _ in 0..4 {
            assert!(engine.step(&screens, &windows, &config).is_empty());
        }
        assert!(!engine.windows[&2].settled);
        assert!(engine.minimums.is_empty());
        // Not held by anything: still gliding after the steps.
        assert!(engine.gliding.contains(&2));
    }

    #[test]
    fn a_window_pressed_on_mid_glide_is_on_its_tile_and_can_be_dropped_to_swap() {
        let (mut engine, screens, mut windows, config) = pair();
        let tile = windows[0].frame;
        // Gliding, read part way; then the press finishes it on its tile.
        engine.gliding = [1].into();
        windows[0].frame = rect(120, 0, 380, 500);
        assert!(engine.step(&screens, &windows, &config).is_empty());
        // The press finishes it on its tile, and it is dragged at once.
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
        // The press finishes both on their exact tiles.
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
        // Group windows 2 and 3 vertically beside window 1.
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
        // Window 1 beside a group of windows 2 and 3.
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
        // Window 2 needs 600 wide and 400 tall, more than its 500 by 300.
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

    /// Two 500-wide tiles on one 1000-wide display, placed and settled.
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
        // Released over the middle of window 2's tile, then the pointer moves
        // on: the step uses what was recorded, not where the pointer is now.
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

    /// Frames from a larger external display to a smaller built-in one.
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
        // macOS resized the window at mouse-up, but its centre is still left
        // of the seam. The title bar was let go on the built-in display.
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

    /// Windows 1 and 2 on display A, window 3 on display B, placed and settled.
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
        // Held at rest for many ticks: no retile and no minimums.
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
        // A tick between release and the watcher recording the drop: the
        // window waits instead of tiling back.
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
        // Held at its new size for many ticks: nothing moves and the tiles
        // keep their split.
        for _ in 0..6 {
            assert!(engine.step(&screens, &windows, &config).is_empty());
        }
        assert_eq!(engine.tiles(), tiles);
        assert!(engine.minimums.is_empty());
        // Even over the next tile, an edge resize is not a drop.
        engine.record_drop(1, windows[0].frame, 700, 250);
        assert!(engine.dropped.is_none());
        // Let go: the shared edge it moved becomes the new split at once.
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
