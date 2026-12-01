//! Named desks are focus groups of live windows. Desk membership is independent
//! of visibility, and a switch never invokes a workspace recipe.
use std::collections::{BTreeMap, BTreeSet};

use crate::tiling::{Move, Observed, Rect, Screen, WindowId, screen_for};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
struct Named {
    name: String,
    #[serde(default)]
    display: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub(super) struct Config {
    named: Vec<Named>,
    pub overlay: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            named: (1..=7)
                .map(|i| Named {
                    name: i.to_string(),
                    display: if i < 6 { "HISENSE" } else { "built-in" }.into(),
                })
                .collect(),
            overlay: "OpenWhispr".into(),
        }
    }
}

impl Config {
    /// Uses this computer's displays for the desks it names, from its
    /// `deskDisplays` override in computers.toml (desk name to display).
    pub fn with_displays(mut self, displays: Option<&Value>) -> Self {
        let Some(displays) = displays.and_then(Value::as_object) else {
            return self;
        };
        for desk in &mut self.named {
            if let Some(display) = displays.get(&desk.name).and_then(Value::as_str) {
                desk.display = display.to_owned();
            }
        }
        self
    }

    pub fn parse(value: Option<&Value>) -> Result<Self, String> {
        let Some(value) = value else {
            return Ok(Self::default());
        };
        let config: Self = serde_json::from_value(value.clone())
            .map_err(|e| format!("Invalid desk settings: {e}"))?;
        let mut names = BTreeSet::new();
        if config.named.is_empty()
            || config
                .named
                .iter()
                .any(|d| d.name.trim().is_empty() || !names.insert(&d.name))
        {
            return Err("Each desk needs a unique, non-empty name.".into());
        }
        Ok(config)
    }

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
    fn screen<'a>(&self, screens: &'a [Screen]) -> Option<&'a Screen> {
        screens
            .iter()
            .find(|s| {
                s.id == self.display
                    || s.name.eq_ignore_ascii_case(&self.display)
                    || (self.display == "built-in" && s.built_in)
            })
            .or_else(|| screens.iter().find(|s| s.primary))
            .or_else(|| screens.first())
    }
}

pub(super) struct Switch {
    pub moves: Vec<Move>,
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
    last: BTreeMap<String, WindowId>,
    observed_focus: Option<WindowId>,
    /// Windows a topology change left to rehome, with the moves tried so far.
    /// A window stays here while minimised or refusing a move, so a later
    /// tick still brings it to its desk's display.
    pending: BTreeMap<WindowId, u8>,
}

/// How many moves a rehomed window gets before it is left where it settled,
/// so a window that cannot fit never causes a move loop.
const REHOME_ATTEMPTS: u8 = 3;

impl Desks {
    fn current(&self) -> &str {
        if self.config.index(&self.current).is_some() {
            &self.current
        } else {
            &self.config.named[0].name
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
            let history = self.active.entry(screen.id.clone()).or_default();
            history.retain(|n| n != name && self.config.index(n).is_some());
            history.push(name.into());
        }
    }

    pub fn prune(&mut self, live: Option<BTreeSet<WindowId>>) {
        if let Some(live) = live {
            self.members.retain(|id, _| live.contains(id));
            self.last.retain(|_, id| live.contains(id));
            self.pending.retain(|id, _| live.contains(id));
        }
    }

    pub fn observe(&mut self, windows: &[Observed], focused: Option<WindowId>, screens: &[Screen]) {
        if screens.is_empty() {
            return;
        }
        self.members
            .retain(|_, name| self.config.index(name).is_some());
        for w in windows {
            if self.config.overlay(w) {
                self.members.remove(&w.id);
            } else if !self.members.contains_key(&w.id) {
                let screen = screen_for(screens, w.frame);
                let desk = self
                    .active_on(&screen.id, screens)
                    .unwrap_or(self.current())
                    .to_owned();
                self.members.insert(w.id, desk);
            }
        }
        if focused != self.observed_focus {
            self.observed_focus = focused;
            if let Some((id, desk)) =
                focused.and_then(|id| self.members.get(&id).cloned().map(|d| (id, d)))
            {
                self.select(&desk, screens);
                self.last.insert(desk, id);
            }
        }
    }

    /// A surviving display keeps its current desk when another is unplugged.
    pub fn reconcile_selection(&mut self, screens: &[Screen]) {
        let current = &self.config.named[self.config.index(self.current()).unwrap()];
        if let Some(screen) = current.screen(screens)
            && let Some(active) = self.active_on(&screen.id, screens)
            && active != self.current()
        {
            self.current = active.to_owned();
        }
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
                "lastFocusedWindow":self.last.get(&d.name)})
            })
            .collect()
    }

    pub fn switch(
        &mut self,
        command: &str,
        target: Option<&str>,
        windows: &[Observed],
        focused: Option<WindowId>,
        screens: &[Screen],
    ) -> Result<Switch, String> {
        let current = self.current().to_owned();
        let count = self.config.named.len();
        let index = self.config.index(&current).unwrap_or(0);
        let name = match command {
            "desk-next" => &self.config.named[(index + 1) % count].name,
            "desk-previous" => &self.config.named[(index + count - 1) % count].name,
            "desk-back" if self.config.index(&self.previous).is_some() => &self.previous,
            "desk-back" => return Err("There is no previous desk.".into()),
            "desk-switch" | "desk-send-and-follow" | "desk-move-all-then-switch" => {
                let index = target
                    .and_then(|name| self.config.index(name))
                    .ok_or("Unknown desk.")?;
                &self.config.named[index].name
            }
            _ => return Err("Unknown desk command.".into()),
        }
        .clone();
        let screen = self.config.named[self.config.index(&name).unwrap()]
            .screen(screens)
            .ok_or("No display is available.")?;
        let send = command == "desk-send-and-follow";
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
                self.last.retain(|desk, id| *id != w.id || *desk == name);
                if Some(w.id) == focused {
                    self.last.insert(name.clone(), w.id);
                }
            }
            if (transfer || self.config.overlay(w))
                && let Some(m) = move_to(w, screen, screens)
            {
                moves.push(m);
            }
        }
        let mut eligible = windows
            .iter()
            .filter(|w| self.members.get(&w.id) == Some(&name));
        let focus = eligible
            .clone()
            .find(|w| Some(&w.id) == self.last.get(&name))
            .or_else(|| eligible.next())
            .map(|w| w.id);
        self.select(&name, screens);
        if let Some(id) = focus {
            self.last.insert(name, id);
        }
        Ok(Switch { moves, focus })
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
            let overlay = self.config.overlay(w);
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

    #[test]
    fn this_computer_s_displays_win_for_the_desks_it_names() {
        let config = Config::parse(Some(&json!({"named": [
            {"name": "Code", "display": "HISENSE"},
            {"name": "Notes", "display": "built-in"}
        ]})))
        .unwrap()
        .with_displays(Some(&json!({"Code": "DELL"})));
        assert_eq!(config.named[0].display, "DELL");
        assert_eq!(config.named[1].display, "built-in");
        assert_eq!(Config::default().with_displays(None), Config::default());
    }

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
    fn transfer_follows_the_focused_window_and_the_overlay_stays_floating() {
        let windows = [
            window(1, "Editor", 10),
            window(2, "Editor", 20),
            window(3, "OpenWhispr", 80),
        ];
        let screens = screens();
        let mut desks = Desks::default();
        desks.observe(&windows, Some(2), &screens);
        let sent = desks
            .switch(
                "desk-send-and-follow",
                Some("7"),
                &windows,
                Some(2),
                &screens,
            )
            .unwrap();
        assert_eq!(sent.focus, Some(2));
        assert_eq!(sent.moves.len(), 2);
        assert_eq!((sent.moves[0].id, sent.moves[0].frame.x), (2, 1020));
        assert_eq!((sent.moves[1].id, sent.moves[1].frame.x), (3, 1080));
        assert_eq!(desks.members.get(&1).unwrap(), "1");
        assert!(!desks.members.contains_key(&3));
        let back = desks
            .switch("desk-back", None, &windows, Some(2), &screens)
            .unwrap();
        assert_eq!(back.focus, Some(1));
        let all = desks
            .switch(
                "desk-move-all-then-switch",
                Some("7"),
                &windows,
                Some(1),
                &screens,
            )
            .unwrap();
        assert_eq!(all.focus, Some(1));
        assert_eq!(desks.members.get(&1).unwrap(), "7");
        assert_eq!(desks.members.get(&2).unwrap(), "7");
        assert!(
            desks
                .switch("desk-switch", Some("1"), &windows, None, &screens)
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
        let mut desks = Desks::default();
        desks.observe(&windows, Some(2), &screens);
        desks
            .switch("desk-switch", Some("3"), &windows, None, &screens)
            .unwrap();
        desks
            .switch("desk-switch", Some("7"), &windows, None, &screens)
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
        let mut desks = Desks::default();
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
    fn ordered_named_desks_wrap_and_invalid_settings_are_reported() {
        let mut desks = Desks {config: Config::parse(Some(&json!({"named":[{"name":"Edit","display":"ext"},{"name":"Chat","display":"int"}],"overlay":""}))).unwrap(),..Default::default()};
        for (command, name) in [
            ("desk-previous", "Chat"),
            ("desk-next", "Edit"),
            ("desk-back", "Chat"),
        ] {
            let switched = desks.switch(command, None, &[], None, &screens()).unwrap();
            assert_eq!(desks.current(), name);
            assert_eq!(switched.focus, None);
        }
        assert!(
            desks
                .switch("desk-send-and-follow", Some("Chat"), &[], None, &screens())
                .is_err()
        );
        assert!(
            desks
                .switch("desk-switch", Some("Absent"), &[], None, &screens())
                .is_err()
        );
        for invalid in [
            json!({"named":[]}),
            json!({"named":[{"name":" " }]}),
            json!({"named":[{"name":"Edit"},{"name":"Edit"}]}),
        ] {
            assert!(Config::parse(Some(&invalid)).is_err());
        }
    }
}
