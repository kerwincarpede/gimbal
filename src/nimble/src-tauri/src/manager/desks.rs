//! Named desks are focus groups of live windows. Desk membership is independent
//! of visibility, and a switch never invokes a workspace recipe.
use std::collections::{BTreeMap, BTreeSet};

use crate::tiling::{
    DeskView, Move, Observed, Rect, Screen, WindowId, rules::named_display, screen_for,
};
use serde_json::{Value, json};

pub(super) use super::desk_config::{Config, Named};

impl Config {
    fn index(&self, name: &str) -> Option<usize> {
        self.named.iter().position(|desk| desk.name == name)
    }

    pub fn overlay(&self, window: &Observed) -> bool {
        !self.overlay.is_empty()
            && (window.app_name.eq_ignore_ascii_case(&self.overlay)
                || window.bundle_id.as_deref() == Some(&self.overlay))
    }
}

impl Named {
    /// The display this desk prefers: by ID, exact name or `built-in`, else
    /// the one display whose name contains the configured part, else the
    /// primary display.
    fn preferred_screen<'a>(&self, screens: &'a [Screen]) -> Option<&'a Screen> {
        screens
            .iter()
            .find(|s| {
                s.id == self.display
                    || s.name.eq_ignore_ascii_case(&self.display)
                    || (self.display == "built-in" && s.built_in)
            })
            .or_else(|| named_display(&self.display, screens, |s| &s.name))
    }

    fn screen<'a>(&self, screens: &'a [Screen]) -> Option<&'a Screen> {
        self.preferred_screen(screens)
            .or_else(|| screens.iter().find(|s| s.primary))
            .or_else(|| screens.first())
    }
}

pub(super) struct Switch {
    pub moves: Vec<Move>,
    /// The destination display affected by this command.
    pub display: String,
    /// Windows to bring to the front, bottom first, so the desk shown is on
    /// top of the windows of other desks on its display.
    pub raise: Vec<WindowId>,
    pub focus: Option<WindowId>,
}

#[derive(Default, Clone)]
pub(super) struct Desks {
    pub config: Config,
    members: BTreeMap<WindowId, String>,
    active: BTreeMap<String, Vec<String>>,
    previous_screens: Vec<Screen>,
    current: String,
    previous: String,
    /// Each desk's recently focused windows, most recent first.
    last: BTreeMap<String, Vec<WindowId>>,
    observed_focus: Option<WindowId>,
    excluded: BTreeSet<WindowId>,
    /// Last on-screen observations of excluded windows, which the tiler
    /// does not track. Absence from a sample ends drop detection.
    excluded_frames: BTreeMap<WindowId, Rect>,
    /// Windows a topology change left to rehome, with the moves tried so far.
    /// A window stays here while minimised or refusing a move, so a later
    /// tick still brings it to its desk's display.
    pending: BTreeMap<WindowId, u8>,
}

/// How many moves a rehomed window gets before it is left where it settled,
/// so a window that cannot fit never causes a move loop.
const REHOME_ATTEMPTS: u8 = 3;

/// How many recently focused windows each desk remembers.
const HISTORY: usize = 16;

impl Desks {
    /// The colour of the desk holding `id`, for the focus highlight.
    pub fn color_of(&self, id: WindowId) -> Option<String> {
        let desk = self.members.get(&id)?;
        let position = self.config.index(desk)?;
        super::desk_config::desk_color(&self.config.named, position)
    }

    /// The desk holding `id`, if any.
    #[cfg(any(test, target_os = "macos"))]
    pub fn desk_of(&self, id: WindowId) -> Option<&str> {
        self.members.get(&id).map(String::as_str)
    }

    /// Puts `id` in `desk`, as the manager does when it first sees a window.
    #[cfg(all(test, target_os = "macos"))]
    pub fn place(&mut self, id: WindowId, desk: &str) {
        self.members.insert(id, desk.to_owned());
    }

    /// The focused desk and the window last seen with focus, for the hooks.
    pub fn focus(&self) -> (&str, Option<WindowId>) {
        (self.current(), self.observed_focus)
    }

    /// Whether this window belongs to a desk other than the focused one.
    pub fn belongs_to_other_desk(&self, id: WindowId) -> bool {
        self.members
            .get(&id)
            .is_some_and(|desk| desk != self.current() && self.config.index(desk).is_some())
    }

    fn current(&self) -> &str {
        if self.config.index(&self.current).is_some() {
            &self.current
        } else {
            self.config
                .named
                .first()
                .map_or("", |desk| desk.name.as_str())
        }
    }

    fn active_on(&self, screen: &str, screens: &[Screen]) -> Option<&str> {
        let mut local = self
            .config
            .named
            .iter()
            .filter(|d| d.screen(screens).is_some_and(|s| s.id == screen));
        self.active
            .get(screen)
            .and_then(|history| {
                history
                    .iter()
                    .rev()
                    .find_map(|name| local.clone().find(|d| &d.name == name))
            })
            .or_else(|| local.next())
            .map(|d| d.name.as_str())
    }

    fn select(&mut self, name: &str, screens: &[Screen]) {
        let Some(index) = self.config.index(name) else {
            return;
        };
        if self.current() != name {
            self.previous = self.current().into();
        }
        self.current = name.into();
        if let Some(screen) = self.config.named[index].screen(screens) {
            self.select_on(&screen.id, name);
        }
    }

    fn select_on(&mut self, screen: &str, name: &str) {
        let history = self.active.entry(screen.to_owned()).or_default();
        history.retain(|n| n != name && self.config.index(n).is_some());
        history.push(name.into());
    }

    pub fn prune(&mut self, live: Option<BTreeSet<WindowId>>) {
        if let Some(live) = live {
            self.members.retain(|id, _| live.contains(id));
            for history in self.last.values_mut() {
                history.retain(|id| live.contains(id));
            }
            self.last.retain(|_, history| !history.is_empty());
            self.pending.retain(|id, _| live.contains(id));
        }
    }

    /// Exclusions take precedence over the sticky overlay, but keep Workspace membership.
    pub fn update_exclusions(
        &mut self,
        windows: &[Observed],
        config: &crate::tiling::TilingConfig,
    ) {
        self.excluded = windows
            .iter()
            .filter(|w| config.excludes_macos(w.bundle_id.as_deref(), &w.app_name))
            .map(|w| w.id)
            .collect();
    }

    /// Whether the latest sample matched an automatic placement exclusion.
    pub fn is_excluded(&self, id: WindowId) -> bool {
        self.excluded.contains(&id)
    }

    fn overlay(&self, window: &Observed) -> bool {
        !self.is_excluded(window.id) && self.config.overlay(window)
    }

    #[cfg(test)]
    pub fn observe(&mut self, windows: &[Observed], focused: Option<WindowId>, screens: &[Screen]) {
        self.observe_with_mode(windows, focused, screens, false);
    }

    pub fn observe_with_mode(
        &mut self,
        windows: &[Observed],
        focused: Option<WindowId>,
        screens: &[Screen],
        isolated: bool,
    ) {
        if screens.is_empty() {
            return;
        }
        self.members
            .retain(|_, name| self.config.index(name).is_some());
        if self.config.named.is_empty() {
            self.excluded_frames.clear();
            self.observed_focus = focused;
            return;
        }
        let previous_excluded = std::mem::take(&mut self.excluded_frames);
        let mut focus_moved = false;
        for w in windows {
            if self.overlay(w) {
                self.members.remove(&w.id);
                continue;
            }
            let excluded = self.is_excluded(w.id);
            if !self.members.contains_key(&w.id) {
                let screen = screen_for(screens, w.frame);
                if let Some(desk) = self
                    .active_on(&screen.id, screens)
                    .or_else(|| self.config.index(self.current()).map(|_| self.current()))
                    .map(str::to_owned)
                {
                    self.members.insert(w.id, desk);
                }
            }
            if excluded {
                let previous = previous_excluded.get(&w.id).copied();
                focus_moved |=
                    self.observe_excluded_position(w, screens, previous) && focused == Some(w.id);
            }
        }
        if focused != self.observed_focus || focus_moved {
            self.observed_focus = focused;
            if let Some((id, desk)) =
                focused.and_then(|id| self.members.get(&id).cloned().map(|d| (id, d)))
            {
                let already_selected = self
                    .config
                    .index(&desk)
                    .and_then(|index| self.config.named[index].screen(screens))
                    .is_some_and(|screen| {
                        self.active_on(&screen.id, screens) == Some(desk.as_str())
                    });
                if !isolated || already_selected {
                    self.select(&desk, screens);
                    self.remember(&desk, id);
                }
            }
        }
    }

    /// Update Workspace membership when an excluded window changes displays
    /// by hand. A window brought to its assigned display keeps its Workspace.
    fn observe_excluded_position(
        &mut self,
        window: &Observed,
        screens: &[Screen],
        previous: Option<Rect>,
    ) -> bool {
        let here = screen_for(screens, window.frame);
        let (x, y) = window.frame.centre();
        if !here.work_area.contains(x, y) {
            if let Some(frame) = previous {
                self.excluded_frames.insert(window.id, frame);
            }
            return false;
        }
        self.excluded_frames.insert(window.id, window.frame);
        let crossed = previous.is_some_and(|frame| {
            let (x, y) = frame.centre();
            screens
                .iter()
                .find(|screen| screen.work_area.contains(x, y))
                .is_some_and(|screen| screen.id != here.id)
        });
        if !crossed {
            return false;
        }
        let assigned = self
            .members
            .get(&window.id)
            .and_then(|name| self.config.index(name))
            .and_then(|index| self.config.named[index].screen(screens));
        if assigned.is_none_or(|screen| screen.id == here.id) {
            return false;
        }
        let Some(desk) = self.active_on(&here.id, screens).map(str::to_owned) else {
            return false;
        };
        self.assign(window.id, &desk);
        true
    }

    /// What the tiler needs to know: each window's desk, each desk's display
    /// and each display's selected desk.
    pub fn view(&self, screens: &[Screen]) -> DeskView {
        DeskView {
            members: self.members.clone(),
            displays: self
                .config
                .named
                .iter()
                .filter_map(|d| Some((d.name.clone(), d.screen(screens)?.id.clone())))
                .collect(),
            selected: screens
                .iter()
                .filter_map(|s| Some((s.id.clone(), self.active_on(&s.id, screens)?.to_owned())))
                .collect(),
        }
    }

    /// Puts a window on a desk the tiler chose for it, such as the desk
    /// shown on the display it was dropped on.
    pub fn assign(&mut self, id: WindowId, desk: &str) {
        if self.config.index(desk).is_some() {
            self.members.insert(id, desk.to_owned());
            for (name, history) in &mut self.last {
                if name != desk {
                    history.retain(|w| *w != id);
                }
            }
        }
    }

    /// Carries membership and focus history through a rename or removal.
    pub fn retarget(&mut self, old: &str, target: Option<&str>, removing: bool) {
        self.members.retain(|id, name| {
            if name != old {
                return true;
            }
            let Some(target) = target else {
                self.pending.remove(id);
                return false;
            };
            *name = target.into();
            if removing {
                self.pending.insert(*id, 0);
            }
            true
        });
        for name in [&mut self.current, &mut self.previous] {
            if name == old {
                *name = target.unwrap_or_default().into();
            }
        }
        for history in self.active.values_mut() {
            for name in history.iter_mut().filter(|name| *name == old) {
                *name = target.unwrap_or_default().into();
            }
            let mut seen = BTreeSet::new();
            history.reverse();
            history.retain(|name| !name.is_empty() && seen.insert(name.clone()));
            history.reverse();
        }
        if let Some(history) = self.last.remove(old)
            && let Some(target) = target
        {
            let destination = self.last.entry(target.into()).or_default();
            destination.extend(history);
            destination.truncate(HISTORY);
        }
    }

    /// A surviving display keeps its current desk when another is unplugged.
    /// A display that never recorded a selection keeps the desk it showed
    /// before, so desks falling back onto it do not take its place.
    pub fn reconcile_selection(&mut self, screens: &[Screen]) {
        let before = self.previous_screens.clone();
        for screen in screens
            .iter()
            .filter(|s| before.iter().any(|b| b.id == s.id))
        {
            if self.active.get(&screen.id).is_none_or(|h| h.is_empty())
                && let Some(shown) = self.active_on(&screen.id, &before).map(str::to_owned)
            {
                self.active
                    .entry(screen.id.clone())
                    .or_default()
                    .push(shown);
            }
        }
        let Some(current) = self
            .config
            .index(self.current())
            .map(|index| &self.config.named[index])
        else {
            return;
        };
        if let Some(screen) = current.screen(screens)
            && let Some(active) = self.active_on(&screen.id, screens)
            && active != self.current()
        {
            self.current = active.to_owned();
        }
    }

    /// Rehomes members when an edit changes their resolved display.
    pub fn replace_config(&mut self, config: Config, screens: &[Screen]) {
        if self.config == config {
            return;
        }
        for (id, name) in &self.members {
            let display = |config: &Config| {
                config
                    .named
                    .iter()
                    .find(|desk| &desk.name == name)
                    .and_then(|desk| desk.screen(screens))
                    .map(|screen| &screen.id)
            };
            if display(&config) != display(&self.config) {
                self.pending.insert(*id, 0);
            }
        }
        self.members.retain(|_, name| config.index(name).is_some());
        self.config = config;
    }

    pub fn snapshot(&self, screens: &[Screen]) -> Value {
        self.config
            .named
            .iter()
            .map(|d| {
                let screen = d.screen(screens);
                json!({"name":d.name, "displayId": screen.map(|s| &s.id),
                "appKitScreenIndex": screen.and_then(|s| s.app_kit_screen_index),
                "active":screen.is_some_and(|s| self.active_on(&s.id, screens) == Some(&d.name)),
                "focused":self.current() == d.name,
                "lastFocusedWindow":self.last.get(&d.name).and_then(|h| h.first())})
            })
            .collect()
    }

    /// The bar's display assignments and occupied counts in configured order.
    #[cfg(any(test, target_os = "macos"))]
    pub(super) fn bar_rows(&self, screens: &[Screen]) -> Vec<crate::bar::Workspace> {
        let showing: BTreeSet<_> = screens
            .iter()
            .filter_map(|screen| self.active_on(&screen.id, screens))
            .collect();
        let mut counts = BTreeMap::<&str, usize>::new();
        for member in self.members.values() {
            *counts.entry(member).or_default() += 1;
        }
        let current = self.current();
        self.config
            .named
            .iter()
            .map(|desk| crate::bar::Workspace {
                name: desk.name.clone(),
                display_id: desk.screen(screens).map(|screen| screen.id.clone()),
                focused: desk.name == current,
                showing: showing.contains(desk.name.as_str()),
                windows: counts.get(desk.name.as_str()).copied().unwrap_or(0),
            })
            .collect()
    }

    /// Adds editor-only detail without changing the CLI subscription's revisions.
    pub fn describe(&self, row: &mut Value, screens: &[Screen]) {
        let Some(name) = row["name"].as_str() else {
            return;
        };
        if let Some(desk) = self.config.named.iter().find(|desk| desk.name == name) {
            let members = self
                .members
                .values()
                .filter(|member| *member == name)
                .count();
            row["fallback"] = json!(
                !desk.display.is_empty()
                    && desk.preferred_screen(screens).is_none()
                    && !screens.is_empty()
            );
            row["members"] = json!(members);
        }
    }

    /// Records implicit choices so a reorder cannot switch a display.
    pub fn remember_selection(&mut self, screens: &[Screen]) {
        self.current = self.current().to_owned();
        for screen in screens {
            if let Some(name) = self.active_on(&screen.id, screens).map(str::to_owned) {
                self.select_on(&screen.id, &name);
            }
        }
    }

    /// Runs a desk command. Returns `Ok(None)` when stepping with `--no-wrap`
    /// is already at the boundary (or when no desks are configured), leaving
    /// selection, back history and focus unchanged.
    pub fn switch(
        &mut self,
        command: &str,
        target: Option<&str>,
        no_wrap: bool,
        windows: &[Observed],
        focused: Option<WindowId>,
        screens: &[Screen],
    ) -> Result<Option<Switch>, String> {
        if no_wrap && !crate::tiling::actions::desk_steps(command) {
            return Err(format!("{command} does not accept --no-wrap."));
        }
        let current = self.current().to_owned();
        let count = self.config.named.len();
        let index = self.config.index(&current).unwrap_or(0);
        let name = match command {
            "desk-next" => {
                if count == 0 || (no_wrap && index + 1 >= count) {
                    return Ok(None);
                }
                &self.config.named[(index + 1) % count].name
            }
            "desk-previous" => {
                if count == 0 || (no_wrap && index == 0) {
                    return Ok(None);
                }
                &self.config.named[(index + count - 1) % count].name
            }
            "desk-back" if self.config.index(&self.previous).is_some() => &self.previous,
            "desk-back" => return Err("There is no previous Workspace.".into()),
            "desk-switch" | "desk-send" | "desk-send-and-follow" | "desk-move-all-then-switch" => {
                let index = target
                    .and_then(|name| self.config.index(name))
                    .ok_or("Unknown Workspace.")?;
                &self.config.named[index].name
            }
            _ => return Err("Unknown Workspace command.".into()),
        }
        .clone();
        let screen = self.config.named[self.config.index(&name).unwrap()]
            .screen(screens)
            .ok_or("No display is available.")?;
        // `desk-send` keeps the selection, so focus stays on this desk.
        let stay = command == "desk-send";
        let send = stay || command == "desk-send-and-follow";
        let all = command == "desk-move-all-then-switch";
        if send
            && !windows
                .iter()
                .any(|w| Some(w.id) == focused && self.members.contains_key(&w.id))
        {
            return Err("No eligible window has focus.".into());
        }
        let mut moves = Vec::new();
        for w in windows {
            let transfer = (send && Some(w.id) == focused)
                || (all && self.members.get(&w.id) == Some(&current));
            if transfer {
                self.members.insert(w.id, name.clone());
                self.forget(w.id);
                if Some(w.id) == focused && !stay {
                    self.remember(&name, w.id);
                }
            }
            if (transfer || (!stay && self.overlay(w)))
                && let Some(m) = move_to(w, screen, screens)
            {
                if transfer && self.is_excluded(w.id) {
                    self.excluded_frames.insert(w.id, m.frame);
                }
                moves.push(m);
            }
        }
        // The desk to show on top: the destination, or for `desk-send` this
        // desk, so focus and the top of the stack do not follow the window
        // that was sent. Its last-focused window still here gets focus.
        let shown = if stay { current } else { name };
        let display = self.config.named[self.config.index(&shown).unwrap()]
            .screen(screens)
            .map(|s| s.id.clone());
        let mut raise: Vec<WindowId> = windows
            .iter()
            .filter(|w| {
                self.members.get(&w.id) == Some(&shown)
                    && !(stay && Some(w.id) == focused)
                    && (display.as_ref() == Some(&screen_for(screens, w.frame).id)
                        || moves.iter().any(|m| m.id == w.id))
            })
            .map(|w| w.id)
            .collect();
        let history = self.last.get(&shown).cloned().unwrap_or_default();
        let recency = |id: &WindowId| history.iter().position(|h| h == id);
        // Least recently focused first, so the most recent ends on top.
        raise.sort_by_key(|id| std::cmp::Reverse(recency(id).unwrap_or(usize::MAX)));
        let eligible = windows
            .iter()
            .filter(|w| self.members.get(&w.id) == Some(&shown) && !(stay && Some(w.id) == focused))
            .map(|w| w.id);
        let focus = eligible
            .clone()
            .filter(|id| recency(id).is_some())
            .min_by_key(|id| recency(id))
            .or_else(|| eligible.clone().next());
        raise.retain(|id| Some(*id) != focus);
        if !stay {
            self.select(&shown, screens);
        }
        if let Some(id) = focus {
            self.remember(&shown, id);
        }
        Ok(Some(Switch {
            moves,
            display: screen.id.clone(),
            raise,
            focus,
        }))
    }

    /// Makes a window the most recent in its desk's focus history.
    fn remember(&mut self, desk: &str, id: WindowId) {
        self.forget(id);
        let history = self.last.entry(desk.to_owned()).or_default();
        history.insert(0, id);
        history.truncate(HISTORY);
    }

    /// Drops a window from every desk's focus history.
    fn forget(&mut self, id: WindowId) {
        for history in self.last.values_mut() {
            history.retain(|w| *w != id);
        }
        self.last.retain(|_, history| !history.is_empty());
    }

    /// Records where focus is after a desk command, whether or not the
    /// window asked for took it, so the next observation does not select
    /// a desk again because of the focus the command left behind.
    pub fn acknowledge_focus(&mut self, focused: Option<WindowId>) {
        self.observed_focus = focused;
    }

    /// Move on-screen only. On a topology change, rehome the windows of
    /// desks whose resolved monitor changed, keeping other displays still.
    /// Every affected member is remembered, including windows hidden at the
    /// change, until it is seen on its desk's display.
    pub fn follow(&mut self, screens: &[Screen], windows: &[Observed]) -> Vec<Move> {
        if screens != self.previous_screens {
            for (id, name) in &self.members {
                let Some(desk) = self.config.index(name).map(|i| &self.config.named[i]) else {
                    continue;
                };
                let previous = desk.screen(&self.previous_screens);
                if previous.is_some_and(|p| desk.screen(screens).is_some_and(|s| s.id != p.id)) {
                    self.pending.insert(*id, 0);
                }
            }
            for w in windows {
                let (x, y) = w.frame.centre();
                if self.members.contains_key(&w.id)
                    && !screens.iter().any(|s| s.work_area.contains(x, y))
                {
                    self.pending.insert(w.id, 0);
                }
            }
            self.previous_screens = screens.to_vec();
        }
        let mut moves = Vec::new();
        for w in windows {
            let overlay = self.overlay(w);
            let Some(name) = (if overlay {
                Some(self.current())
            } else if self.pending.contains_key(&w.id) {
                self.members.get(&w.id).map(String::as_str)
            } else {
                None
            }) else {
                continue;
            };
            let Some(target) = self
                .config
                .index(name)
                .and_then(|i| self.config.named[i].screen(screens))
            else {
                continue;
            };
            let m = move_to(w, target, screens);
            if !overlay && let Some(attempts) = self.pending.get_mut(&w.id) {
                if m.is_none() || *attempts >= REHOME_ATTEMPTS {
                    self.pending.remove(&w.id);
                    continue;
                }
                *attempts += 1;
            }
            moves.extend(m);
        }
        moves
    }
}

fn move_to(window: &Observed, target: &Screen, screens: &[Screen]) -> Option<Move> {
    let (x, y) = window.frame.centre();
    if target.work_area.contains(x, y) {
        return None;
    }
    let area = target.work_area;
    let source = screen_for(screens, window.frame).work_area;
    let width = window.frame.width.min(area.width);
    let height = window.frame.height.min(area.height);
    Some(Move {
        id: window.id,
        frame: Rect {
            x: area.x + (window.frame.x - source.x).clamp(0, area.width - width),
            y: area.y + (window.frame.y - source.y).clamp(0, area.height - height),
            width,
            height,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screens() -> Vec<Screen> {
        crate::tiling::screens(&json!([
            {"id":"ext","name":"HISENSE","primary":true,"appKitScreenIndex":0,
             "workArea":{"x":0,"y":0,"width":1000,"height":800}},
            {"id":"int","name":"Retina","primary":false,"builtIn":true,"appKitScreenIndex":1,
             "workArea":{"x":1000,"y":0,"width":800,"height":500}}
        ]))
    }

    fn window(id: WindowId, name: &str, x: i32) -> Observed {
        Observed {
            id,
            app_name: name.into(),
            bundle_id: None,
            frame: Rect {
                x,
                y: 30,
                width: 100,
                height: 50,
            },
        }
    }

    #[test]
    fn the_bar_keeps_configured_order_and_distinguishes_display_selection_from_focus() {
        let screens = screens();
        let mut desks = Desks {
            config: Config::parse(Some(&json!({"named": [
                {"name": "Mail", "display": "ext"},
                {"name": "Code", "display": "int"},
                {"name": "Review", "display": "ext"}
            ]})))
            .unwrap(),
            ..Default::default()
        };
        desks.assign(1, "Mail");
        desks.assign(2, "Mail");
        desks.assign(3, "Code");
        desks.select("Review", &screens);
        desks.select("Code", &screens);

        let rows = desks.bar_rows(&screens);
        let values: Vec<_> = rows
            .iter()
            .map(|row| {
                (
                    row.name.as_str(),
                    row.display_id.as_deref(),
                    row.focused,
                    row.showing,
                    row.windows,
                )
            })
            .collect();
        assert_eq!(
            values,
            [
                ("Mail", Some("ext"), false, false, 2),
                ("Code", Some("int"), true, true, 1),
                ("Review", Some("ext"), false, true, 0),
            ]
        );
    }

    #[test]
    fn a_new_excluded_window_joins_its_display_and_takes_focus() {
        let screens = screens();
        let mut desks = Desks {
            config: Config::legacy(),
            ..Desks::default()
        };
        desks
            .switch("desk-switch", Some("7"), false, &[], None, &screens)
            .unwrap();
        desks
            .switch("desk-switch", Some("1"), false, &[], None, &screens)
            .unwrap();

        // Exclusion wins even when the same app is configured as the overlay.
        let windows = [window(9, "OpenWhispr", 1100)];
        let config = crate::tiling::TilingConfig::from_namespace(Some(&json!({
            "exclude":[{"appName":"OpenWhispr"}]
        })))
        .unwrap();
        desks.update_exclusions(&windows, &config);
        desks.observe_with_mode(&windows, Some(9), &screens, true);
        assert_eq!(desks.view(&screens).members[&9], "7");
        assert_eq!(desks.focus(), ("7", Some(9)));
        assert_eq!(desks.snapshot(&screens)[6]["lastFocusedWindow"], 9);

        let switched = desks
            .switch("desk-switch", Some("1"), false, &windows, Some(9), &screens)
            .unwrap()
            .unwrap();
        assert!(switched.moves.is_empty());
        let switched = desks
            .switch("desk-switch", Some("7"), false, &windows, None, &screens)
            .unwrap()
            .unwrap();
        assert_eq!(switched.focus, Some(9));
    }

    #[test]
    fn transfer_follows_the_focused_window_and_the_overlay_stays_floating() {
        let windows = [
            window(1, "Editor", 10),
            window(2, "Editor", 20),
            window(3, "OpenWhispr", 80),
        ];
        let screens = screens();
        let mut desks = Desks {
            config: Config::legacy(),
            ..Desks::default()
        };
        desks.observe(&windows, Some(2), &screens);
        let sent = desks
            .switch(
                "desk-send-and-follow",
                Some("7"),
                false,
                &windows,
                Some(2),
                &screens,
            )
            .unwrap()
            .unwrap();
        assert_eq!(sent.focus, Some(2));
        assert_eq!(sent.moves.len(), 2);
        assert_eq!((sent.moves[0].id, sent.moves[0].frame.x), (2, 1020));
        assert_eq!((sent.moves[1].id, sent.moves[1].frame.x), (3, 1080));
        assert_eq!(desks.members.get(&1).unwrap(), "1");
        assert!(!desks.members.contains_key(&3));
        let back = desks
            .switch("desk-back", None, false, &windows, Some(2), &screens)
            .unwrap()
            .unwrap();
        assert_eq!(back.focus, Some(1));
        let all = desks
            .switch(
                "desk-move-all-then-switch",
                Some("7"),
                false,
                &windows,
                Some(1),
                &screens,
            )
            .unwrap()
            .unwrap();
        assert_eq!(all.focus, Some(1));
        assert_eq!(desks.members.get(&1).unwrap(), "7");
        assert_eq!(desks.members.get(&2).unwrap(), "7");
        assert_eq!(desks.desk_of(1), Some("7"));
        assert_eq!(desks.desk_of(99), None);
        assert!(
            desks
                .switch("desk-switch", Some("1"), false, &windows, None, &screens)
                .unwrap()
                .unwrap()
                .focus
                .is_none()
        );
        assert_eq!(desks.snapshot(&screens).as_array().unwrap().len(), 7);
    }

    #[test]
    fn unplug_keeps_the_surviving_active_desk_and_recovers_visible_frames() {
        let screens = screens();
        let windows = [window(1, "Editor", 23), window(2, "Editor", 1090)];
        let mut desks = Desks {
            config: Config::legacy(),
            ..Desks::default()
        };
        desks.observe(&windows, Some(2), &screens);
        desks
            .switch("desk-switch", Some("3"), false, &windows, None, &screens)
            .unwrap();
        desks
            .switch("desk-switch", Some("7"), false, &windows, None, &screens)
            .unwrap();
        assert!(desks.follow(&screens, &windows).is_empty());
        let remaining = &screens[..1];
        desks.reconcile_selection(remaining);
        assert_eq!(desks.current(), "3");
        let moved = desks.follow(remaining, &windows);
        assert_eq!(moved.len(), 1);
        assert_eq!(moved[0].id, 2);
        let (x, y) = moved[0].frame.centre();
        assert!(remaining[0].work_area.contains(x, y));
        let snapshot = desks.snapshot(remaining);
        assert_eq!(snapshot[6]["appKitScreenIndex"], 0);
        desks.reconcile_selection(&screens);
        let snapshot = desks.snapshot(&screens);
        assert_eq!(snapshot[2]["active"], true);
        assert_eq!(snapshot[6]["active"], true);
        assert_eq!(snapshot[6]["appKitScreenIndex"], 1);
    }

    #[test]
    fn hotplug_rehomes_windows_that_reappear_or_refuse_the_first_move() {
        let screens = screens();
        let editor = window(1, "Editor", 23);
        let mut chat = window(2, "Editor", 1090);
        let mut desks = Desks {
            config: Config::legacy(),
            ..Desks::default()
        };
        desks.observe(&[editor.clone(), chat.clone()], Some(2), &screens);
        assert!(
            desks
                .follow(&screens, &[editor.clone(), chat.clone()])
                .is_empty()
        );

        // The built-in display goes away while the desk 7 window is minimised.
        let remaining = &screens[..1];
        assert!(
            desks
                .follow(remaining, std::slice::from_ref(&editor))
                .is_empty()
        );
        // It reappears on a later tick, still off every display.
        let first = desks.follow(remaining, &[editor.clone(), chat.clone()]);
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].id, 2);
        // The application refuses the move, so the next tick tries again.
        let retry = desks.follow(remaining, &[editor.clone(), chat.clone()]);
        assert_eq!(retry, first);
        chat.frame = retry[0].frame;
        assert!(
            desks
                .follow(remaining, &[editor.clone(), chat.clone()])
                .is_empty()
        );

        // Reconnected while minimised: reopening sends it back to its desk.
        assert!(
            desks
                .follow(&screens, std::slice::from_ref(&editor))
                .is_empty()
        );
        let back = desks.follow(&screens, &[editor.clone(), chat.clone()]);
        assert_eq!(back.len(), 1);
        let (x, y) = back[0].frame.centre();
        assert!(screens[1].work_area.contains(x, y));

        // A window that never fits is left where it settled after a few tries.
        for _ in 1..REHOME_ATTEMPTS {
            assert_eq!(
                desks
                    .follow(&screens, &[editor.clone(), chat.clone()])
                    .len(),
                1
            );
        }
        assert!(
            desks
                .follow(&screens, &[editor.clone(), chat.clone()])
                .is_empty()
        );
        assert!(desks.pending.is_empty());
    }

    #[test]
    fn desk_send_moves_the_window_without_following_it() {
        let windows = [
            window(1, "Editor", 10),
            window(2, "Editor", 20),
            window(3, "Editor", 1100),
        ];
        let screens = screens();
        let mut desks = Desks {
            config: Config::legacy(),
            ..Desks::default()
        };
        desks.observe(&windows, Some(2), &screens);
        desks.observe(&windows, Some(1), &screens);
        let sent = desks
            .switch("desk-send", Some("7"), false, &windows, Some(1), &screens)
            .unwrap()
            .unwrap();
        assert_eq!(sent.focus, Some(2));
        assert_eq!(sent.moves.len(), 1);
        assert_eq!((sent.moves[0].id, sent.moves[0].frame.x), (1, 1010));
        assert_eq!(desks.members[&1], "7");
        assert_eq!(desks.current(), "1");
        let view = desks.view(&screens);
        assert_eq!(view.selected["ext"], "1");
        assert_eq!(view.displays["7"], "int");
        assert_eq!(view.members[&1], "7");
        // Desk 7 is not current, so nothing remembers window 1 as its focus.
        assert!(!desks.last.contains_key("7"));
        assert!(sent.raise.is_empty());
        assert!(
            desks
                .switch("desk-send", Some("7"), false, &windows, Some(9), &screens)
                .is_err()
        );
    }

    #[test]
    fn desks_remember_their_focus_order_and_raise_their_windows_under_it() {
        // Desk 1 holds Edge (1), A (2) and B (3) on HISENSE.
        let windows = [
            window(1, "Edge", 10),
            window(2, "A", 20),
            window(3, "B", 30),
            window(4, "C", 1100),
        ];
        let screens = screens();
        let mut desks = Desks {
            config: Config::legacy(),
            ..Desks::default()
        };
        desks.observe(&windows, Some(3), &screens);
        desks.observe(&windows, Some(2), &screens);
        desks.assign(4, "1");
        // Sending A leaves B, the last focused window still on desk 1, with
        // focus, and raises Edge over the window sent.
        let sent = desks
            .switch("desk-send", Some("2"), false, &windows, Some(2), &screens)
            .unwrap()
            .unwrap();
        assert_eq!(sent.focus, Some(3));
        assert_eq!(sent.raise, [1]);
        // Back on desk 1, its windows on HISENSE rise least recent first and
        // the most recent takes focus; window 4 is on another display.
        desks.observe(&windows, Some(1), &screens);
        desks.observe(&windows, Some(3), &screens);
        desks
            .switch("desk-switch", Some("3"), false, &windows, Some(3), &screens)
            .unwrap();
        let back = desks
            .switch("desk-switch", Some("1"), false, &windows, None, &screens)
            .unwrap()
            .unwrap();
        assert_eq!(back.raise, [1]);
        assert_eq!(back.focus, Some(3));
        assert_eq!(desks.last["1"], [3, 1]);
    }

    #[test]
    fn desk_displays_match_a_unique_part_of_a_display_name() {
        let screens = crate::tiling::screens(&json!([
            {"id":"a","name":"HISENSE","primary":true,
             "workArea":{"x":0,"y":0,"width":1000,"height":800}},
            {"id":"b","name":"DELL U2720Q","primary":false,
             "workArea":{"x":1000,"y":0,"width":800,"height":500}},
            {"id":"c","name":"DELL P2419H","primary":false,
             "workArea":{"x":1800,"y":0,"width":800,"height":500}},
            {"id":"d","name":"Hisense 55","primary":false,
             "workArea":{"x":2600,"y":0,"width":800,"height":500}}
        ]));
        let display = |name: &str| {
            Named {
                name: "1".into(),
                display: name.into(),
                color: None,
                enter: Vec::new(),
                leave: Vec::new(),
            }
            .screen(&screens)
            .map(|s| s.id.clone())
        };
        assert_eq!(display("u2720").as_deref(), Some("b"));
        assert_eq!(display("hisense").as_deref(), Some("a"));
        assert_eq!(display("55").as_deref(), Some("d"));
        // A part two displays share falls back to the primary display.
        assert_eq!(display("dell").as_deref(), Some("a"));
        assert_eq!(display("").as_deref(), Some("a"));
    }

    #[test]
    fn unplug_and_replug_keep_membership_and_the_fallback_display_s_desk() {
        let config = Config::parse(Some(&json!({"named":[
            {"name":"Chat","display":"int"},{"name":"Code","display":"ext"}],"overlay":""})))
        .unwrap();
        let mut desks = Desks {
            config,
            ..Default::default()
        };
        let screens = screens();
        let windows = [window(1, "Editor", 23), window(2, "Editor", 1090)];
        desks.observe(&windows, None, &screens);
        desks.follow(&screens, &windows);
        assert_eq!(desks.view(&screens).selected["ext"], "Code");

        // Chat falls back onto the primary display, which keeps Code shown.
        let remaining = &screens[..1];
        desks.reconcile_selection(remaining);
        let view = desks.view(remaining);
        assert_eq!(view.displays["Chat"], "ext");
        assert_eq!(view.selected["ext"], "Code");
        desks.follow(remaining, &windows);

        desks.reconcile_selection(&screens);
        let view = desks.view(&screens);
        assert_eq!(view.selected["ext"], "Code");
        assert_eq!(view.selected["int"], "Chat");
        assert_eq!(view.members[&1], "Code");
        assert_eq!(view.members[&2], "Chat");

        // A window the tiler moved to another desk is recorded there.
        desks.assign(1, "Chat");
        desks.assign(2, "Absent");
        assert_eq!(desks.members[&1], "Chat");
        assert_eq!(desks.members[&2], "Chat");
    }

    #[test]
    fn editing_the_order_or_name_keeps_members_and_selection_on_the_same_screen() {
        let config = Config::parse(Some(&json!({"named":[
            {"name":"Code", "display":"ext"},
            {"name":"Chat", "display":"ext"},
            {"name":"Mail", "display":"int"}
        ]})))
        .unwrap();
        let mut desks = Desks {
            config,
            ..Desks::default()
        };
        let screens = screens();
        desks.assign(54, "Code");
        desks.remember("Code", 54);
        desks.remember_selection(&screens);
        desks.config.named.swap(0, 1);
        assert_eq!(desks.view(&screens).selected["ext"], "Code");
        desks.retarget("Code", Some("Review"), false);
        desks.config.named[1].name = "Review".into();
        assert_eq!(desks.focus().0, "Review");
        assert_eq!(desks.view(&screens).members[&54], "Review");
        assert_eq!(desks.view(&screens).selected["ext"], "Review");
        assert_eq!(desks.last["Review"], [54]);
        desks.retarget("Review", Some("Mail"), true);
        desks.config.named.remove(1);
        assert_eq!(desks.view(&screens).members[&54], "Mail");
        assert!(desks.pending.contains_key(&54));
    }

    #[test]
    fn ordered_named_desks_wrap_and_invalid_settings_are_reported() {
        let mut desks = Desks {config: Config::parse(Some(&json!({"named":[{"name":"Edit","display":"ext"},{"name":"Chat","display":"int"}],"overlay":""}))).unwrap(),..Default::default()};
        for (command, name) in [
            ("desk-previous", "Chat"),
            ("desk-next", "Edit"),
            ("desk-back", "Chat"),
        ] {
            let switched = desks
                .switch(command, None, false, &[], None, &screens())
                .unwrap()
                .unwrap();
            assert_eq!(desks.current(), name);
            assert_eq!(switched.focus, None);
        }
        assert!(
            desks
                .switch(
                    "desk-send-and-follow",
                    Some("Chat"),
                    false,
                    &[],
                    None,
                    &screens()
                )
                .is_err()
        );
        assert!(
            desks
                .switch("desk-switch", Some("Absent"), false, &[], None, &screens())
                .is_err()
        );
        assert!(
            desks
                .switch("desk-back", None, true, &[], None, &screens())
                .is_err()
        );
        for invalid in [
            json!({"named":[{"name":" " }]}),
            json!({"named":[{"name":"Edit"},{"name":"Edit"}]}),
        ] {
            assert!(Config::parse(Some(&invalid)).is_err());
        }
        assert!(Config::parse(Some(&json!({"named":[{"name":"Edit"},{"name":"edit"}]}))).is_ok());
    }

    #[test]
    fn no_wrap_stops_at_ordered_ends_without_touching_history_or_selection() {
        let screens = screens();
        let config = Config::parse(Some(&json!({
            "named": [
                {"name": "Zeta", "display": "ext"},
                {"name": "Alpha", "display": "ext"},
                {"name": "Notes", "display": "int"}
            ],
            "overlay": ""
        })))
        .unwrap();
        let windows = [window(1, "Editor", 10), window(2, "Notes", 1020)];
        let mut desks = Desks {
            config,
            ..Default::default()
        };
        desks.observe(&windows, Some(1), &screens);
        // Step forward to Alpha, then back to Zeta so back history holds Alpha.
        desks
            .switch("desk-next", None, true, &windows, Some(1), &screens)
            .unwrap()
            .unwrap();
        assert_eq!(desks.current(), "Alpha");
        desks
            .switch("desk-previous", None, true, &windows, Some(1), &screens)
            .unwrap()
            .unwrap();
        assert_eq!(desks.current(), "Zeta");
        assert_eq!(desks.previous, "Alpha");
        let before = desks.snapshot(&screens);
        // First boundary: no-op, preserving focus, back history and monitor selection.
        assert!(
            desks
                .switch("desk-previous", None, true, &windows, Some(1), &screens)
                .unwrap()
                .is_none()
        );
        assert_eq!(desks.current(), "Zeta");
        assert_eq!(desks.previous, "Alpha");
        assert_eq!(desks.snapshot(&screens), before);

        // Step across to the last workspace (Notes on int) and hit the far end.
        desks
            .switch("desk-next", None, true, &windows, Some(1), &screens)
            .unwrap()
            .unwrap();
        desks
            .switch("desk-next", None, true, &windows, Some(1), &screens)
            .unwrap()
            .unwrap();
        assert_eq!(desks.current(), "Notes");
        assert_eq!(desks.previous, "Alpha");
        assert_eq!(desks.view(&screens).selected["ext"], "Alpha");
        assert_eq!(desks.view(&screens).selected["int"], "Notes");
        let at_end = desks.snapshot(&screens);
        assert!(
            desks
                .switch("desk-next", None, true, &windows, Some(2), &screens)
                .unwrap()
                .is_none()
        );
        assert_eq!(desks.current(), "Notes");
        assert_eq!(desks.previous, "Alpha");
        assert_eq!(desks.view(&screens).selected["ext"], "Alpha");
        assert_eq!(desks.view(&screens).selected["int"], "Notes");
        assert_eq!(desks.snapshot(&screens), at_end);

        // Default wrapping still wraps from Notes back to Zeta and vice versa.
        desks
            .switch("desk-next", None, false, &windows, Some(2), &screens)
            .unwrap()
            .unwrap();
        assert_eq!(desks.current(), "Zeta");
        assert_eq!(desks.previous, "Notes");
        desks
            .switch("desk-previous", None, false, &windows, Some(1), &screens)
            .unwrap()
            .unwrap();
        assert_eq!(desks.current(), "Notes");
        assert_eq!(desks.previous, "Zeta");
    }

    #[test]
    fn no_wrap_handles_single_and_empty_workspaces() {
        let screens = screens();
        // Single workspace (with no windows): both ends are bounded no-ops.
        let mut single = Desks {
            config: Config::parse(Some(
                &json!({"named": [{"name": "Solo", "display": "ext"}]}),
            ))
            .unwrap(),
            ..Default::default()
        };
        assert!(
            single
                .switch("desk-previous", None, true, &[], None, &screens)
                .unwrap()
                .is_none()
        );
        assert!(
            single
                .switch("desk-next", None, true, &[], None, &screens)
                .unwrap()
                .is_none()
        );
        assert_eq!(single.current(), "Solo");
        assert_eq!(single.previous, "");

        // Empty workspace list: stepping never panics and returns a no-op.
        let mut empty = Desks {
            config: Config {
                named: Vec::new(),
                overlay: String::new(),
            },
            ..Default::default()
        };
        empty.observe(&[window(1, "Editor", 10)], Some(1), &screens);
        empty.reconcile_selection(&screens);
        for (command, no_wrap) in [
            ("desk-previous", true),
            ("desk-next", true),
            ("desk-previous", false),
            ("desk-next", false),
        ] {
            assert!(
                empty
                    .switch(command, None, no_wrap, &[], None, &screens)
                    .unwrap()
                    .is_none(),
                "{command} {no_wrap}"
            );
        }
        assert_eq!(empty.current(), "");
    }
}
