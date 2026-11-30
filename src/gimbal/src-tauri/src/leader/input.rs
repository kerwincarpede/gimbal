//! Native capture decisions are synchronous. Hooks keep their OS event in a
//! local buffer while the gate decides whether to pass, replay or consume it.

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "linux")]
mod x11;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::Code;

use super::model::{LeaderTrigger, TriggerMode, native_code};
use super::{LeaderState, TRIGGER_STATUS_EVENT, activate_native, choose_native, lock};

/// The kind of desktop session determines the available capture route.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Session {
    Macos,
    Windows,
    X11,
    Wayland,
}

/// Distinguishes Linux desktop sessions without opening a display connection.
pub fn session_from(wayland_display: Option<&str>, session_type: Option<&str>) -> Session {
    if cfg!(target_os = "macos") {
        Session::Macos
    } else if cfg!(target_os = "windows") {
        Session::Windows
    } else if wayland_display.is_some_and(|v| !v.is_empty()) || session_type == Some("wayland") {
        Session::Wayland
    } else {
        Session::X11
    }
}

/// The desktop session Gimbal is running in now.
pub fn session() -> Session {
    session_from(
        std::env::var("WAYLAND_DISPLAY").ok().as_deref(),
        std::env::var("XDG_SESSION_TYPE").ok().as_deref(),
    )
}

#[derive(Default)]
struct Rules {
    bindings: HashMap<Code, LeaderTrigger>,
    /// The keys of the menu each binding's path opens, which can be pressed
    /// while its trigger is held to choose straight away.
    chords: HashMap<Vec<String>, HashSet<String>>,
    version: u64,
    cancelled: u64,
    paused: bool,
    menu_open: bool,
    /// Caps Lock is remapped and acts as Hyper.
    hyper: bool,
}

/// Native capabilities and bindings shared with the hook thread.
#[derive(Clone, Default)]
pub struct NativeInput {
    rules: Arc<Mutex<Rules>>,
    capability: Arc<Mutex<Capability>>,
    #[cfg(target_os = "linux")]
    x11_applied: Arc<X11Applied>,
}

#[cfg(target_os = "linux")]
#[derive(Default)]
struct X11Applied {
    status: Mutex<(u64, Option<String>)>,
    changed: std::sync::Condvar,
}

#[derive(Default, Clone, PartialEq, Eq)]
pub(super) struct Capability {
    pub available: bool,
    pub error: Option<String>,
}

impl NativeInput {
    pub(super) fn capability(&self) -> Capability {
        lock(&self.capability).clone()
    }

    pub(super) fn is_current(&self, generation: u64) -> bool {
        lock(&self.rules).cancelled == generation
    }

    pub(super) fn triggers(&self) -> Vec<LeaderTrigger> {
        lock(&self.rules).bindings.values().cloned().collect()
    }

    pub(super) fn apply(&self, triggers: &[LeaderTrigger]) -> Result<(), String> {
        self.configure(triggers);
        #[cfg(target_os = "linux")]
        if session() == Session::X11 && self.capability().available {
            let (version, paused) = {
                let rules = lock(&self.rules);
                (rules.version, rules.paused)
            };
            if !paused {
                let applied = &self.x11_applied;
                let (status, _) = applied
                    .changed
                    .wait_timeout_while(
                        lock(&applied.status),
                        Duration::from_secs(1),
                        |(installed, _)| *installed < version,
                    )
                    .unwrap_or_else(|p| p.into_inner());
                if status.0 < version {
                    return Err("X11 did not finish updating the leader keys.".into());
                }
                if let Some(error) = &status.1 {
                    return Err(error.clone());
                }
            }
        }
        Ok(())
    }

    pub(super) fn configure(&self, triggers: &[LeaderTrigger]) {
        let bindings = triggers
            .iter()
            .filter(|trigger| trigger.mode != TriggerMode::Shortcut)
            .filter_map(|trigger| Some((native_code(&trigger.key)?, trigger.clone())))
            .collect();
        let mut rules = lock(&self.rules);
        if rules.bindings != bindings {
            rules.bindings = bindings;
            rules.version += 1;
            rules.cancelled += 1;
        }
    }

    /// The menu keys that pick an item while a trigger is held, by the
    /// path each binding opens.
    pub(super) fn set_chords(&self, chords: HashMap<Vec<String>, HashSet<String>>) {
        lock(&self.rules).chords = chords;
    }

    pub(super) fn pause(&self, paused: bool) {
        let mut rules = lock(&self.rules);
        if paused != rules.paused {
            rules.paused = paused;
            rules.version += 1;
            rules.cancelled += 1;
        }
    }

    /// Starts or stops treating the remapped Caps Lock as Hyper. Either way
    /// any Hyper gesture in progress is cancelled.
    pub(super) fn hyper(&self, on: bool) {
        let mut rules = lock(&self.rules);
        if rules.hyper != on {
            rules.hyper = on;
            rules.cancelled += 1;
        }
    }

    pub(super) fn menu(&self, open: bool) {
        let mut rules = lock(&self.rules);
        rules.menu_open = open;
        rules.cancelled += 1;
    }
}

#[derive(Clone)]
struct Driver {
    input: NativeInput,
    activate: Arc<dyn Fn(Vec<String>, u64) + Send + Sync>,
    /// Picks `key` in the menu at a path without showing the menu.
    choose: Arc<dyn Fn(Vec<String>, String, u64) + Send + Sync>,
    notify: Arc<dyn Fn() + Send + Sync>,
}

impl Driver {
    fn capability(&self, available: bool, error: Option<String>) {
        let next = Capability { available, error };
        let changed = {
            let mut current = lock(&self.input.capability);
            if *current == next {
                false
            } else {
                *current = next;
                true
            }
        };
        if changed {
            (self.notify)();
        }
    }

    fn event(&self, gate: &mut InputGate, event: KeyEvent) -> (Response, u64) {
        let rules = lock(&self.input.rules);
        gate.sync_cancel(rules.cancelled);
        let binding = if rules.paused || rules.menu_open {
            None
        } else {
            event.code.and_then(|code| rules.bindings.get(&code))
        };
        let chords = binding.and_then(|binding| rules.chords.get(&binding.path));
        let response = gate.decide_with(event, binding, chords, Instant::now());
        let generation = rules.cancelled;
        // The choice reads the rules again, so it starts only once they are
        // unlocked.
        drop(rules);
        if let Some((path, key)) = gate.chosen.take() {
            (self.choose)(path, key, generation);
        }
        (response, generation)
    }

    /// One physical edge seen by the Hyper gate before the leader gate.
    /// `hyper_key` marks the key Caps Lock is remapped to.
    #[cfg(any(test, target_os = "macos"))]
    fn hyper_event(
        &self,
        gate: &mut HyperGate,
        hyper_key: bool,
        down: bool,
        repeat: bool,
    ) -> (HyperResponse, u64) {
        let rules = lock(&self.input.rules);
        gate.sync_cancel(rules.cancelled);
        if !rules.hyper {
            return (HyperResponse::Pass, rules.cancelled);
        }
        let binding = if rules.paused || rules.menu_open {
            None
        } else {
            rules.bindings.get(&Code::CapsLock)
        };
        (
            gate.decide(hyper_key, down, repeat, binding),
            rules.cancelled,
        )
    }

    fn expire(&self, gate: &mut InputGate) -> (Option<Vec<String>>, u64) {
        let generation = lock(&self.input.rules).cancelled;
        gate.sync_cancel(generation);
        (gate.expire(Instant::now()), generation)
    }

    #[cfg(any(test, target_os = "macos", target_os = "windows"))]
    fn tick(&self, gate: &mut InputGate) {
        let (path, generation) = self.expire(gate);
        self.open(path, generation);
    }

    fn open(&self, path: Option<Vec<String>>, generation: u64) {
        if let Some(path) = path {
            (self.activate)(path, generation);
        }
    }
}

/// Starts native interception away from the app's UI thread. Wayland
/// keeps keyboard input under the compositor and uses explicit shortcuts.
pub fn start(app: &AppHandle) {
    let input = app.state::<LeaderState>().native.clone();
    let on_activate = app.clone();
    let on_change = app.clone();
    let on_choose = app.clone();
    let driver = Driver {
        input,
        activate: Arc::new(move |path, generation| {
            let app = on_activate.clone();
            let _ =
                on_activate.run_on_main_thread(move || activate_native(&app, &path, generation));
        }),
        choose: Arc::new(move |path, key, generation| {
            let app = on_choose.clone();
            let _ =
                on_choose.run_on_main_thread(move || choose_native(&app, path, key, generation));
        }),
        notify: Arc::new(move || {
            let _ = on_change.emit(TRIGGER_STATUS_EVENT, ());
        }),
    };
    if session() == Session::Wayland {
        driver.capability(
            false,
            Some("Wayland does not allow Gimbal to capture key holds.".into()),
        );
        return;
    }
    #[cfg(target_os = "linux")]
    x11::start(driver);
    #[cfg(target_os = "macos")]
    macos::start(driver);
    #[cfg(target_os = "windows")]
    windows::start(driver);
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    driver.capability(
        false,
        Some("This system does not support native key capture.".into()),
    );
}

/// Physical edge from the adapter. `key` is the adapter's raw key
/// identifier, while `code` identifies a key Gimbal can bind.
#[derive(Debug, Clone, Copy)]
struct KeyEvent {
    key: u32,
    code: Option<Code>,
    down: bool,
    repeat: bool,
    injected: bool,
    modified: bool,
    /// The character the key types, where the adapter knows it.
    text: Option<char>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Decision {
    Pass,
    /// Hold this original press in case it needs to be replayed.
    Defer,
    Consume,
    /// Deliver the deferred press, followed by this event, in that order.
    Replay,
}

#[derive(Debug, PartialEq, Eq)]
struct Response {
    decision: Decision,
    open: Option<Vec<String>>,
}

impl From<Decision> for Response {
    fn from(decision: Decision) -> Self {
        Self {
            decision,
            open: None,
        }
    }
}

struct Pending {
    key: u32,
    deadline: Option<Instant>,
    path: Vec<String>,
    /// Keys of the menu at `path` that choose an item while this is held.
    chords: HashSet<String>,
}

/// A trigger still held after it chose an item: more of its menu keys
/// choose again until it is released.
struct Holding {
    key: u32,
    path: Vec<String>,
    chords: HashSet<String>,
}

/// Lifetime of one deferred key. Modifiers already held when it starts
/// bypass capture; a second physical key also breaks a pending trigger.
#[derive(Default)]
struct InputGate {
    pending: Option<Pending>,
    down: HashSet<u32>,
    swallowed: HashSet<u32>,
    holding: Option<Holding>,
    /// A menu key pressed while its trigger was held, as the trigger's path
    /// and the key, for the driver to act on.
    chosen: Option<(Vec<String>, String)>,
    cancelled: u64,
}

/// The menu key `text` names in `chords`, if it chooses an item there.
fn chord_key(chords: &HashSet<String>, text: Option<char>) -> Option<String> {
    let key = text?.to_string();
    chords.contains(&key).then_some(key)
}

impl InputGate {
    #[cfg(test)]
    fn decide(
        &mut self,
        event: KeyEvent,
        binding: Option<&LeaderTrigger>,
        now: Instant,
    ) -> Response {
        self.decide_with(event, binding, None, now)
    }

    /// Decides one edge. `chords` are the menu keys of the menu `binding`
    /// opens, which choose an item when pressed while it is held.
    fn decide_with(
        &mut self,
        event: KeyEvent,
        binding: Option<&LeaderTrigger>,
        chords: Option<&HashSet<String>>,
        now: Instant,
    ) -> Response {
        use Decision::{Consume, Defer, Pass, Replay};
        if event.injected {
            return Pass.into();
        }
        if let Some(holding) = &self.holding {
            if holding.key == event.key {
                // The trigger's press never reached an app, so neither do
                // its repeats or its release.
                if !event.down {
                    self.down.remove(&event.key);
                    self.holding = None;
                }
                return Consume.into();
            }
            if event.down
                && !event.repeat
                && !self.down.contains(&event.key)
                && let Some(key) = chord_key(&holding.chords, event.text)
            {
                self.down.insert(event.key);
                self.swallowed.insert(event.key);
                self.chosen = Some((holding.path.clone(), key));
                return Consume.into();
            }
        }

        let alone = self.down.is_empty() && self.swallowed.is_empty();
        let repeat = if event.down {
            !self.down.insert(event.key) || event.repeat
        } else {
            self.down.remove(&event.key);
            false
        };
        if self.swallowed.contains(&event.key) {
            if !event.down {
                self.swallowed.remove(&event.key);
            }
            return Consume.into();
        }
        if let Some(pending) = &self.pending {
            if pending.key == event.key {
                if event.down {
                    return Consume.into();
                }
                let Some(pending) = self.pending.take() else {
                    return Pass.into();
                };
                return if pending.deadline.is_none_or(|deadline| now >= deadline) {
                    Response {
                        decision: Consume,
                        open: Some(pending.path),
                    }
                } else {
                    Replay.into()
                };
            }
            if event.down && !repeat {
                if let Some(key) = chord_key(&pending.chords, event.text) {
                    // Held, not tapped: the key chooses in the menu, and
                    // neither key reaches an app.
                    let Some(pending) = self.pending.take() else {
                        return Pass.into();
                    };
                    self.swallowed.insert(event.key);
                    self.chosen = Some((pending.path.clone(), key));
                    self.holding = Some(Holding {
                        key: pending.key,
                        path: pending.path,
                        chords: pending.chords,
                    });
                    return Consume.into();
                }
                self.pending = None;
                return Replay.into();
            }
        }
        if !event.down || repeat || !alone || event.modified {
            return Pass.into();
        }
        if let Some(binding) = binding {
            let deadline = (binding.mode == TriggerMode::Hold)
                .then(|| now + Duration::from_millis(binding.hold_ms));
            self.pending = Some(Pending {
                key: event.key,
                deadline,
                path: binding.path.clone(),
                chords: chords.cloned().unwrap_or_default(),
            });
            return Defer.into();
        }
        Pass.into()
    }

    /// Prunes keys from `down` that the OS no longer reports as physically held
    /// after lock screen, UAC, or Secure Event Input drops a key-up.
    #[cfg(any(test, target_os = "macos", target_os = "windows"))]
    fn reconcile_down(&mut self, mut is_down: impl FnMut(u32) -> bool) {
        if self.pending.is_none() && !self.down.is_empty() {
            self.down.retain(|&key| is_down(key));
        }
    }

    // The OS adapters save the original edge until this gesture resolves.
    // A consumed repeat must leave the original press available for replay.
    #[cfg(any(test, target_os = "macos", target_os = "windows"))]
    fn update_deferred<E>(
        &self,
        decision: Decision,
        deferred: &mut Option<E>,
        original: impl FnOnce() -> E,
    ) -> Option<E> {
        match decision {
            Decision::Defer => *deferred = Some(original()),
            Decision::Replay => return deferred.take(),
            Decision::Pass | Decision::Consume if self.pending.is_none() => *deferred = None,
            Decision::Pass | Decision::Consume => {}
        }
        None
    }

    fn expire(&mut self, now: Instant) -> Option<Vec<String>> {
        let deadline = self.pending.as_ref()?.deadline?;
        if now < deadline {
            return None;
        }
        let pending = self.pending.take()?;
        self.swallowed.insert(pending.key);
        Some(pending.path)
    }

    fn sync_cancel(&mut self, version: u64) {
        if self.cancelled != version {
            self.cancelled = version;
            self.down.clear();
            self.chosen = None;
            if let Some(holding) = self.holding.take() {
                self.swallowed.insert(holding.key);
            }
            if let Some(pending) = self.pending.take() {
                // The press never left the hook. Swallow its eventual release
                // too, instead of injecting an unmatched release on cancel.
                self.swallowed.insert(pending.key);
            }
        }
    }
}

/// What the Hyper gate does with one edge.
#[derive(Debug, PartialEq, Eq)]
#[cfg(any(test, target_os = "macos"))]
enum HyperResponse {
    /// Not Hyper's: the leader gate decides.
    Pass,
    /// The Hyper key itself, which never reaches an app. A solo tap also
    /// opens the leader bound to Caps Lock, if there is one.
    Consume { open: Option<Vec<String>> },
    /// Another key while Hyper is held: add all four modifiers to it.
    Chord,
}

/// Tells a solo Caps Lock tap from a chord. Modifiers are added to each
/// chorded key event rather than pressed separately, so there is nothing
/// held to release when a gesture is cancelled or capture is lost.
#[derive(Default)]
#[cfg(any(test, target_os = "macos"))]
struct HyperGate {
    held: bool,
    chorded: bool,
    /// A cancelled hold whose release must open nothing.
    stale: bool,
    cancelled: u64,
}

#[cfg(any(test, target_os = "macos"))]
impl HyperGate {
    fn decide(
        &mut self,
        hyper_key: bool,
        down: bool,
        repeat: bool,
        binding: Option<&LeaderTrigger>,
    ) -> HyperResponse {
        if !hyper_key {
            if self.held {
                self.chorded = true;
                return HyperResponse::Chord;
            }
            return HyperResponse::Pass;
        }
        if down {
            if !repeat && !self.held {
                self.held = true;
                self.chorded = false;
                self.stale = false;
            }
            return HyperResponse::Consume { open: None };
        }
        let solo = self.held && !self.chorded && !self.stale;
        self.held = false;
        self.chorded = false;
        self.stale = false;
        HyperResponse::Consume {
            open: binding.filter(|_| solo).map(|trigger| trigger.path.clone()),
        }
    }

    /// A cancellation (menu opened, recording, rebinding, Hyper turned off)
    /// ends any hold: later keys get no modifiers and the release opens nothing.
    fn sync_cancel(&mut self, version: u64) {
        if self.cancelled != version {
            self.cancelled = version;
            if self.held {
                self.held = false;
                self.stale = true;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn wayland_is_told_apart_from_x11() {
        assert_eq!(session_from(Some("wayland-0"), None), Session::Wayland);
        assert_eq!(session_from(None, Some("wayland")), Session::Wayland);
        assert_eq!(session_from(None, Some("x11")), Session::X11);
        assert_eq!(session_from(Some(""), None), Session::X11);
    }

    fn key(key: u32, down: bool) -> KeyEvent {
        KeyEvent {
            key,
            code: Some(Code::Tab),
            down,
            repeat: false,
            injected: false,
            modified: false,
            text: None,
        }
    }

    fn trigger(mode: TriggerMode) -> LeaderTrigger {
        LeaderTrigger {
            key: "Tab".into(),
            mode,
            path: vec!["a".into()],
            hold_ms: 300,
        }
    }

    fn typing(key: u32, down: bool, text: char) -> KeyEvent {
        KeyEvent {
            code: None,
            modified: true,
            text: Some(text),
            ..super::tests::key(key, down)
        }
    }

    #[test]
    fn a_menu_key_pressed_while_the_trigger_is_held_chooses_it() {
        use Decision::{Consume, Defer, Pass, Replay};
        let mut gate = InputGate::default();
        let now = Instant::now();
        let tap = trigger(TriggerMode::Tap);
        let menu: HashSet<String> = ["1".into(), "2".into()].into();
        let decide = |gate: &mut InputGate, event| {
            gate.decide_with(event, Some(&tap), Some(&menu), now)
                .decision
        };
        assert_eq!(decide(&mut gate, key(0, true)), Defer);
        assert_eq!(decide(&mut gate, typing(18, true, '1')), Consume);
        assert_eq!(gate.chosen.take(), Some((vec!["a".into()], "1".into())));
        assert_eq!(decide(&mut gate, typing(18, false, '1')), Consume);
        // Still held: another menu key chooses again; others are typed.
        assert_eq!(decide(&mut gate, typing(19, true, '2')), Consume);
        assert_eq!(gate.chosen.take(), Some((vec!["a".into()], "2".into())));
        assert_eq!(decide(&mut gate, typing(19, false, '2')), Consume);
        assert_eq!(decide(&mut gate, typing(8, true, 'c')), Pass);
        assert_eq!(decide(&mut gate, typing(8, false, 'c')), Pass);
        // The trigger's release opens nothing and reaches no app.
        let up = gate.decide_with(key(0, false), Some(&tap), Some(&menu), now);
        assert_eq!(up, Consume.into());
        assert!(gate.holding.is_none() && gate.chosen.is_none());

        // A key the menu does not have is the ordinary shortcut, as before.
        assert_eq!(decide(&mut gate, key(0, true)), Defer);
        assert_eq!(decide(&mut gate, typing(8, true, 'c')), Replay);
        assert!(gate.chosen.is_none());
    }

    #[test]
    fn cancelling_while_held_swallows_the_trigger_release() {
        let mut gate = InputGate::default();
        let now = Instant::now();
        let tap = trigger(TriggerMode::Tap);
        let menu: HashSet<String> = ["a".into()].into();
        gate.decide_with(key(0, true), Some(&tap), Some(&menu), now);
        gate.decide_with(typing(1, true, 'a'), Some(&tap), Some(&menu), now);
        gate.sync_cancel(1);
        assert!(gate.holding.is_none() && gate.chosen.is_none());
        let up = gate.decide_with(key(0, false), Some(&tap), Some(&menu), now);
        assert_eq!(up.decision, Decision::Consume);
    }

    #[test]
    fn a_short_hold_replays_the_press_and_release_together() {
        let mut gate = InputGate::default();
        let start = Instant::now();
        let hold = trigger(TriggerMode::Hold);
        assert_eq!(
            gate.decide(key(0, true), Some(&hold), start).decision,
            Decision::Defer
        );
        assert_eq!(
            gate.decide(
                key(0, false),
                Some(&hold),
                start + Duration::from_millis(299)
            )
            .decision,
            Decision::Replay
        );
        assert!(gate.expire(start + Duration::from_millis(300)).is_none());
    }

    #[test]
    fn a_repeat_keeps_the_original_os_edge_for_short_hold_replay() {
        let mut gate = InputGate::default();
        let mut deferred = None;
        let start = Instant::now();
        let mut hold = trigger(TriggerMode::Hold);
        hold.hold_ms = 1_000;
        let events = [
            (key(0, true), 0, "press", Decision::Defer),
            (key(0, true), 500, "repeat", Decision::Consume),
            (
                KeyEvent {
                    injected: true,
                    ..key(1, true)
                },
                600,
                "injected",
                Decision::Pass,
            ),
            (key(0, false), 800, "release", Decision::Replay),
        ];
        for (event, millis, edge, expected) in events {
            let result = gate.decide(event, Some(&hold), start + Duration::from_millis(millis));
            assert_eq!(result.decision, expected);
            let replay = gate.update_deferred(result.decision, &mut deferred, || edge);
            assert_eq!(replay, (expected == Decision::Replay).then_some("press"));
        }
        assert!(deferred.is_none());
    }

    #[test]
    fn hold_fires_only_once_and_swallows_repeats_and_release() {
        let mut gate = InputGate::default();
        let start = Instant::now();
        let hold = trigger(TriggerMode::Hold);
        gate.decide(key(0, true), Some(&hold), start);
        assert!(gate.expire(start + Duration::from_millis(299)).is_none());
        assert_eq!(
            gate.expire(start + Duration::from_millis(300)),
            Some(hold.path.clone())
        );
        assert!(gate.expire(start + Duration::from_millis(301)).is_none());
        assert_eq!(
            gate.decide(key(0, true), Some(&hold), start).decision,
            Decision::Consume
        );
        assert_eq!(
            gate.decide(key(0, false), Some(&hold), start).decision,
            Decision::Consume
        );
    }

    #[test]
    fn release_at_the_boundary_activates_if_the_timer_has_not_run() {
        let mut gate = InputGate::default();
        let start = Instant::now();
        let hold = trigger(TriggerMode::Hold);
        gate.decide(key(0, true), Some(&hold), start);
        assert_eq!(
            gate.decide(
                key(0, false),
                Some(&hold),
                start + Duration::from_millis(300)
            )
            .open,
            Some(hold.path)
        );
    }

    #[test]
    fn modifiers_before_or_after_a_trigger_preserve_the_chord() {
        let mut gate = InputGate::default();
        let at = Instant::now();
        let tap = trigger(TriggerMode::Tap);
        let mut tab = key(0, true);
        tab.modified = true;
        assert_eq!(gate.decide(tab, Some(&tap), at).decision, Decision::Pass);
        gate.decide(key(0, false), None, at);
        assert_eq!(
            gate.decide(key(0, true), Some(&tap), at).decision,
            Decision::Defer
        );
        assert_eq!(
            gate.decide(key(1, true), None, at).decision,
            Decision::Replay
        );
        assert_eq!(
            gate.decide(key(0, false), Some(&tap), at).decision,
            Decision::Pass
        );
        assert_eq!(
            gate.decide(key(1, false), None, at).decision,
            Decision::Pass
        );
        gate.decide(key(0, true), Some(&tap), at);
        assert_eq!(
            gate.decide(key(0, false), Some(&tap), at).open,
            Some(tap.path)
        );
    }

    #[test]
    fn replayed_events_pass_and_cancellation_releases_the_gate() {
        let mut gate = InputGate::default();
        let at = Instant::now();
        let hold = trigger(TriggerMode::Hold);
        let mut tab = key(0, true);
        tab.injected = true;
        assert_eq!(gate.decide(tab, Some(&hold), at).decision, Decision::Pass);
        assert_eq!(
            gate.decide(key(0, true), Some(&hold), at).decision,
            Decision::Defer
        );
        gate.sync_cancel(1);
        assert!(gate.expire(at + Duration::from_secs(1)).is_none());
        assert_eq!(
            gate.decide(key(0, false), Some(&hold), at).decision,
            Decision::Consume
        );
        assert_eq!(
            gate.decide(key(0, true), Some(&hold), at).decision,
            Decision::Defer
        );
    }

    #[test]
    fn custom_hold_thresholds_and_rollover_chords_behave_cleanly() {
        let mut gate = InputGate::default();
        let start = Instant::now();
        let mut fast = trigger(TriggerMode::Hold);
        fast.hold_ms = 50;

        // Rollover: another key pressed while Tab is pending replays Tab then the other key.
        assert_eq!(
            gate.decide(key(0, true), Some(&fast), start).decision,
            Decision::Defer
        );
        let mut letter = key(1, true);
        letter.code = None;
        assert_eq!(
            gate.decide(letter, None, start + Duration::from_millis(20))
                .decision,
            Decision::Replay
        );
        // Releasing Tab afterwards passes through without opening the menu.
        let release = gate.decide(
            key(0, false),
            Some(&fast),
            start + Duration::from_millis(60),
        );
        assert_eq!(
            release,
            Response {
                decision: Decision::Pass,
                open: None
            }
        );
        let mut letter_up = key(1, false);
        letter_up.code = None;
        assert_eq!(
            gate.decide(letter_up, None, start + Duration::from_millis(65))
                .decision,
            Decision::Pass
        );

        // Pressing Tab while another key is already down passes through immediately.
        assert_eq!(
            gate.decide(letter, None, start + Duration::from_millis(70))
                .decision,
            Decision::Pass
        );
        assert_eq!(
            gate.decide(key(0, true), Some(&fast), start + Duration::from_millis(75))
                .decision,
            Decision::Pass
        );
        gate.decide(
            key(0, false),
            Some(&fast),
            start + Duration::from_millis(80),
        );
        gate.decide(letter_up, None, start + Duration::from_millis(85));

        // Custom 50 ms hold activates at 50 ms, not 49 ms.
        assert_eq!(
            gate.decide(
                key(0, true),
                Some(&fast),
                start + Duration::from_millis(100)
            )
            .decision,
            Decision::Defer
        );
        assert!(gate.expire(start + Duration::from_millis(149)).is_none());
        assert_eq!(
            gate.expire(start + Duration::from_millis(150)),
            Some(fast.path)
        );
    }

    #[test]
    fn cancel_clears_down_keys_so_subsequent_triggers_still_work() {
        let mut gate = InputGate::default();
        let at = Instant::now();
        let tap = trigger(TriggerMode::Tap);
        let mut other = key(9, true);
        other.code = None;
        assert_eq!(gate.decide(other, None, at).decision, Decision::Pass);
        // Simulate a missed key-up before cancel (e.g. menu transition or focus switch).
        gate.sync_cancel(1);
        assert_eq!(
            gate.decide(key(0, true), Some(&tap), at).decision,
            Decision::Defer
        );
        assert_eq!(
            gate.decide(key(0, false), Some(&tap), at).open,
            Some(tap.path)
        );
    }

    #[test]
    fn a_held_choice_reaches_the_driver_after_the_rules_are_unlocked() {
        let input = NativeInput::default();
        let chosen = Arc::new(Mutex::new(Vec::new()));
        let driver = Driver {
            input: input.clone(),
            activate: Arc::new(|_, _| {}),
            choose: {
                let input = input.clone();
                let chosen = chosen.clone();
                // A choice reads the rules again, as the real one does.
                Arc::new(move |path, key, generation| {
                    let unlocked = input.rules.try_lock().is_ok();
                    lock(&chosen).push((path, key, generation, unlocked));
                })
            },
            notify: Arc::new(|| {}),
        };
        input.configure(&[trigger(TriggerMode::Tap)]);
        input.set_chords([(vec!["a".to_owned()], ["1".to_owned()].into())].into());
        let generation = lock(&input.rules).cancelled;
        let mut gate = InputGate::default();
        driver.event(&mut gate, key(0, true));
        let (response, _) = driver.event(&mut gate, typing(18, true, '1'));
        assert_eq!(response.decision, Decision::Consume);
        assert_eq!(
            *lock(&chosen),
            [(vec!["a".to_owned()], "1".to_owned(), generation, true)]
        );
    }

    #[test]
    fn native_input_driver_tracks_capabilities_pause_and_menu_state() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        let input = NativeInput::default();
        let activated = Arc::new(Mutex::new(Vec::<Vec<String>>::new()));
        let notifications = Arc::new(AtomicUsize::new(0));
        let driver = Driver {
            input: input.clone(),
            activate: {
                let activated = activated.clone();
                Arc::new(move |path, _| lock(&activated).push(path))
            },
            choose: Arc::new(|_, _, _| {}),
            notify: {
                let notifications = notifications.clone();
                Arc::new(move || {
                    notifications.fetch_add(1, Ordering::SeqCst);
                })
            },
        };

        driver.capability(false, Some("Permission denied".into()));
        assert_eq!(notifications.load(Ordering::SeqCst), 1);
        // Identical capability update does not re-notify.
        driver.capability(false, Some("Permission denied".into()));
        assert_eq!(notifications.load(Ordering::SeqCst), 1);
        driver.capability(true, None);
        assert_eq!(notifications.load(Ordering::SeqCst), 2);
        assert!(input.capability().available);

        // Shortcut-only triggers are ignored by native bindings; hold/tap are tracked.
        input.configure(&[
            LeaderTrigger {
                key: "Control+Alt+Space".into(),
                mode: TriggerMode::Shortcut,
                path: vec![],
                hold_ms: 300,
            },
            LeaderTrigger {
                key: "Tab".into(),
                mode: TriggerMode::Tap,
                path: vec!["w".into()],
                hold_ms: 300,
            },
        ]);
        let mut gate = InputGate::default();
        assert_eq!(
            driver.event(&mut gate, key(0, true)).0.decision,
            Decision::Defer
        );

        // Pausing for recording cancels pending key and stops capturing new presses.
        input.pause(true);
        assert_eq!(
            driver.event(&mut gate, key(0, false)).0.decision,
            Decision::Consume
        );
        assert_eq!(
            driver.event(&mut gate, key(0, true)).0.decision,
            Decision::Pass
        );
        driver.event(&mut gate, key(0, false));

        // Unpausing restores tap capture; opening the menu suspends it again.
        input.pause(false);
        assert_eq!(
            driver.event(&mut gate, key(0, true)).0.decision,
            Decision::Defer
        );
        let (up, generation) = driver.event(&mut gate, key(0, false));
        assert!(input.is_current(generation));
        driver.open(up.open, generation);
        assert_eq!(*lock(&activated), vec![vec!["w".to_string()]]);

        input.menu(true);
        assert!(!input.is_current(generation));
        assert_eq!(
            driver.event(&mut gate, key(0, true)).0.decision,
            Decision::Pass
        );
        input.menu(false);
        driver.tick(&mut gate);
        assert_eq!(
            driver.event(&mut gate, key(0, true)).0.decision,
            Decision::Defer
        );
    }

    #[test]
    fn a_saved_hold_tab_leader_passes_short_taps_and_opens_when_held() {
        // The leader as the editor saves it after recording Hold Tab.
        let saved: super::super::model::LeaderConfig = serde_json::from_value(serde_json::json!({
            "leaders": [{
                "id": "tab",
                "name": "Workspaces",
                "trigger": { "key": "Tab", "mode": "hold", "holdMs": 300 },
                "helpMode": "delayed",
                "helpDelayMs": 2000,
                "items": []
            }]
        }))
        .unwrap();
        saved.validate_bindings().unwrap();

        // Recording pauses capture; saving applies the bindings and ends it.
        let input = NativeInput::default();
        input.pause(true);
        input.configure(&saved.bindings());
        input.pause(false);
        let binding = lock(&input.rules).bindings.get(&Code::Tab).cloned();
        assert_eq!(
            binding.as_ref().map(|trigger| trigger.path.clone()),
            Some(vec!["tab".to_string()])
        );
        let binding = binding.as_ref();

        // A short Tab still reaches the app in front, to move focus there.
        let mut gate = InputGate::default();
        let start = Instant::now();
        assert_eq!(
            gate.decide(key(0, true), binding, start).decision,
            Decision::Defer
        );
        assert_eq!(
            gate.decide(key(0, false), binding, start + Duration::from_millis(120))
                .decision,
            Decision::Replay
        );

        // Holding it opens the saved leader once and keeps its release.
        let held = start + Duration::from_millis(500);
        assert_eq!(
            gate.decide(key(0, true), binding, held).decision,
            Decision::Defer
        );
        assert!(gate.expire(held + Duration::from_millis(299)).is_none());
        assert_eq!(
            gate.expire(held + Duration::from_millis(300)),
            Some(vec!["tab".to_string()])
        );
        assert_eq!(
            gate.decide(key(0, false), binding, held + Duration::from_millis(400))
                .decision,
            Decision::Consume
        );
    }

    #[test]
    fn reconcile_down_prunes_stale_keys_without_breaking_held_rollover() {
        let mut gate = InputGate::default();
        let at = Instant::now();
        let tap = trigger(TriggerMode::Tap);
        let mut other = key(9, true);
        other.code = None;
        assert_eq!(gate.decide(other, None, at).decision, Decision::Pass);

        // While key 9 is genuinely held, reconcile keeps it and Tab passes through as rollover.
        gate.reconcile_down(|held| held == 9);
        assert_eq!(
            gate.decide(key(0, true), Some(&tap), at).decision,
            Decision::Pass
        );
        gate.decide(key(0, false), Some(&tap), at);

        // Once the OS reports key 9 is no longer held (missed key-up after lock/UAC/Secure Input),
        // reconcile prunes it so the next trigger press defers and activates normally.
        gate.reconcile_down(|_| false);
        assert_eq!(
            gate.decide(key(0, true), Some(&tap), at).decision,
            Decision::Defer
        );
        // Active pending state is not cleared by reconcile_down.
        gate.reconcile_down(|_| false);
        assert_eq!(
            gate.decide(key(0, false), Some(&tap), at).open,
            Some(tap.path)
        );
    }

    fn caps(path: &str) -> LeaderTrigger {
        LeaderTrigger {
            key: "CapsLock".into(),
            mode: TriggerMode::Tap,
            path: vec![path.into()],
            hold_ms: 300,
        }
    }

    #[test]
    fn a_solo_caps_lock_tap_opens_its_leader_and_a_chord_does_not() {
        let mut gate = HyperGate::default();
        let leader = caps("caps");
        let open = |path: Option<&str>| HyperResponse::Consume {
            open: path.map(|p| vec![p.to_string()]),
        };
        assert_eq!(gate.decide(true, true, false, Some(&leader)), open(None));
        assert_eq!(gate.decide(true, true, true, Some(&leader)), open(None));
        assert_eq!(
            gate.decide(true, false, false, Some(&leader)),
            open(Some("caps"))
        );

        // Held with K: K gets all four modifiers, and the release opens nothing.
        assert_eq!(gate.decide(true, true, false, Some(&leader)), open(None));
        assert_eq!(gate.decide(false, true, false, None), HyperResponse::Chord);
        assert_eq!(gate.decide(false, false, false, None), HyperResponse::Chord);
        assert_eq!(gate.decide(true, false, false, Some(&leader)), open(None));

        // Released before K is: K's release is ordinary again.
        gate.decide(true, true, false, Some(&leader));
        assert_eq!(gate.decide(false, true, false, None), HyperResponse::Chord);
        assert_eq!(gate.decide(true, false, false, Some(&leader)), open(None));
        assert_eq!(gate.decide(false, false, false, None), HyperResponse::Pass);

        // Without a Caps Lock leader a tap is just swallowed.
        gate.decide(true, true, false, None);
        assert_eq!(gate.decide(true, false, false, None), open(None));
    }

    #[test]
    fn cancelling_a_hyper_hold_drops_modifiers_and_opens_nothing() {
        let mut gate = HyperGate::default();
        let leader = caps("caps");
        gate.decide(true, true, false, Some(&leader));
        gate.sync_cancel(1);
        assert_eq!(gate.decide(false, true, false, None), HyperResponse::Pass);
        assert_eq!(
            gate.decide(true, false, false, Some(&leader)),
            HyperResponse::Consume { open: None }
        );
        // A release with no press, as after capture is recreated, opens nothing.
        let mut fresh = HyperGate::default();
        assert_eq!(
            fresh.decide(true, false, false, Some(&leader)),
            HyperResponse::Consume { open: None }
        );
    }

    #[test]
    fn hyper_only_runs_while_the_remap_is_on() {
        let input = NativeInput::default();
        let activated = Arc::new(Mutex::new(Vec::<Vec<String>>::new()));
        let driver = Driver {
            input: input.clone(),
            activate: {
                let activated = activated.clone();
                Arc::new(move |path, _| lock(&activated).push(path))
            },
            choose: Arc::new(|_, _, _| {}),
            notify: Arc::new(|| {}),
        };
        input.configure(&[caps("caps")]);
        let mut gate = HyperGate::default();
        assert_eq!(
            driver.hyper_event(&mut gate, true, true, false).0,
            HyperResponse::Pass
        );
        driver.hyper_event(&mut gate, true, false, false);

        input.hyper(true);
        driver.hyper_event(&mut gate, true, true, false);
        let (response, generation) = driver.hyper_event(&mut gate, true, false, false);
        let HyperResponse::Consume { open } = response else {
            panic!("the Hyper key is never passed on");
        };
        driver.open(open, generation);
        assert_eq!(*lock(&activated), vec![vec!["caps".to_string()]]);

        // While the menu is open or a key is being recorded, a tap opens nothing.
        input.menu(true);
        driver.hyper_event(&mut gate, true, true, false);
        assert_eq!(
            driver.hyper_event(&mut gate, true, false, false).0,
            HyperResponse::Consume { open: None }
        );
        input.menu(false);

        // Turning Hyper off mid-hold ends it; keys are ordinary at once.
        driver.hyper_event(&mut gate, true, true, false);
        input.hyper(false);
        assert_eq!(
            driver.hyper_event(&mut gate, false, true, false).0,
            HyperResponse::Pass
        );
    }
}
