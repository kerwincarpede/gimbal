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

/// The desktop session Nimble is running in now.
pub fn session() -> Session {
    session_from(
        std::env::var("WAYLAND_DISPLAY").ok().as_deref(),
        std::env::var("XDG_SESSION_TYPE").ok().as_deref(),
    )
}

/// Live Hyper key behaviour for the native event tap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HyperRuntime {
    pub key: super::hyper::HyperKey,
    pub quick_press: super::hyper::QuickPress,
    pub include_shift: bool,
    pub secure_input: bool,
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
    /// Active Hyper key configuration, if live.
    hyper: Option<HyperRuntime>,
}

/// Native capabilities and bindings shared with the hook thread.
#[derive(Clone, Default)]
pub struct NativeInput {
    rules: Arc<Mutex<Rules>>,
    capability: Arc<Mutex<Capability>>,
    #[cfg(target_os = "linux")]
    x11_applied: Arc<X11Applied>,
    #[cfg(target_os = "windows")]
    windows_applied: Arc<WindowsApplied>,
}

#[cfg(target_os = "linux")]
#[derive(Default)]
struct X11Applied {
    status: Mutex<X11Status>,
    changed: std::sync::Condvar,
}

#[cfg(target_os = "linux")]
#[derive(Clone, Default)]
struct X11Status {
    version: u64,
    leader_error: Option<String>,
    hyper_error: Option<String>,
}

#[cfg(target_os = "windows")]
#[derive(Default)]
struct WindowsApplied {
    version: Mutex<u64>,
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
            if !paused && let Some(error) = self.wait_for_x11(version)?.leader_error {
                return Err(error);
            }
        }
        Ok(())
    }

    #[cfg(target_os = "linux")]
    fn wait_for_x11(&self, version: u64) -> Result<X11Status, String> {
        let applied = &self.x11_applied;
        let (status, _) = applied
            .changed
            .wait_timeout_while(lock(&applied.status), Duration::from_secs(1), |status| {
                status.version < version
            })
            .unwrap_or_else(|p| p.into_inner());
        if status.version < version {
            return Err("X11 did not finish updating keyboard capture.".into());
        }
        Ok(status.clone())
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

    /// Updates the live Hyper key configuration. Any change cancels a Hyper
    /// gesture currently in progress.
    pub(super) fn set_hyper(&self, config: Option<HyperRuntime>) -> u64 {
        let mut rules = lock(&self.rules);
        if rules.hyper != config {
            rules.hyper = config;
            rules.version += 1;
            rules.cancelled += 1;
        }
        rules.version
    }

    /// Installs Hyper and waits for the adapter to finish changing capture.
    #[cfg(not(target_os = "macos"))]
    pub(super) fn apply_hyper(&self, config: Option<HyperRuntime>) -> Result<(), String> {
        let _version = self.set_hyper(config);
        #[cfg(target_os = "linux")]
        if session() == Session::X11
            && self.capability().available
            && let Some(error) = self.wait_for_x11(_version)?.hyper_error
        {
            return Err(error);
        }
        #[cfg(target_os = "windows")]
        if self.capability().available {
            let applied = &self.windows_applied;
            let (version, _) = applied
                .changed
                .wait_timeout_while(lock(&applied.version), Duration::from_secs(1), |version| {
                    *version < _version
                })
                .unwrap_or_else(|p| p.into_inner());
            if *version < _version {
                return Err("Windows did not finish updating keyboard capture.".into());
            }
        }
        Ok(())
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
    #[cfg(target_os = "macos")]
    secure_input: Arc<dyn Fn(bool) + Send + Sync>,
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

    /// Returns the active Hyper key runtime settings, if Hyper is live.
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    fn hyper_config(&self) -> Option<HyperRuntime> {
        lock(&self.input.rules).hyper
    }

    /// One physical edge seen by the Hyper gate before the leader gate.
    /// `hyper_key` marks the physical key (or the macOS remap target) used as Hyper.
    #[cfg(any(test, target_os = "macos", target_os = "windows", target_os = "linux"))]
    fn hyper_event(
        &self,
        gate: &mut HyperGate,
        hyper_key: bool,
        down: bool,
        repeat: bool,
        expected_generation: Option<u64>,
    ) -> (HyperResponse, u64) {
        let rules = lock(&self.input.rules);
        gate.sync_cancel(rules.cancelled);
        if expected_generation.is_some_and(|expected| expected != rules.cancelled) {
            return (HyperResponse::Pass, rules.cancelled);
        }
        let Some(config) = rules.hyper else {
            return (HyperResponse::Pass, rules.cancelled);
        };
        let binding = if rules.paused || rules.menu_open {
            None
        } else {
            rules
                .bindings
                .get(&Code::CapsLock)
                .filter(|trigger| trigger.mode == TriggerMode::Tap)
        };
        (
            gate.decide_at(hyper_key, down, repeat, binding, config, Instant::now()),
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
    #[cfg(target_os = "macos")]
    let on_secure = app.clone();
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
        #[cfg(target_os = "macos")]
        secure_input: Arc::new(move |active| {
            super::shortcut::set_secure_input_active(&on_secure, active);
        }),
    };
    if session() == Session::Wayland {
        driver.capability(
            false,
            Some("Wayland does not allow Nimble to capture key holds.".into()),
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
/// identifier, while `code` identifies a key Nimble can bind.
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

/// Maximum duration of a solo press that still counts as a Quick Press.
#[cfg(any(test, target_os = "macos", target_os = "windows", target_os = "linux"))]
const QUICK_PRESS_MAX: Duration = Duration::from_millis(300);

/// What a solo tap of the Hyper key should do on release.
#[derive(Debug, PartialEq, Eq)]
#[cfg(any(test, target_os = "macos", target_os = "windows", target_os = "linux"))]
enum HyperTap {
    None,
    OpenLeader(Vec<String>),
    SendEscape,
    ToggleCapsLock,
}

/// What the Hyper gate does with one edge.
#[derive(Debug, PartialEq, Eq)]
#[cfg(any(test, target_os = "macos", target_os = "windows", target_os = "linux"))]
enum HyperResponse {
    /// Not Hyper's: the leader gate decides.
    Pass,
    /// The Hyper key itself, which never reaches an app. A solo press may
    /// perform the Quick Press action or open a Caps Lock leader.
    Consume { tap: HyperTap },
    /// Another key while Hyper is held: add the configured Hyper modifiers.
    Chord {
        include_shift: bool,
        strip_right_control: bool,
    },
}

/// Tells a solo Hyper press from a chord. Each adapter delivers the
/// resulting chord with its own keyboard API.
#[derive(Default)]
#[cfg(any(test, target_os = "macos", target_os = "windows", target_os = "linux"))]
struct HyperGate {
    held: bool,
    chorded: bool,
    /// A cancelled hold whose release must trigger nothing.
    stale: bool,
    pressed_at: Option<Instant>,
    cancelled: u64,
}

#[cfg(any(test, target_os = "macos", target_os = "windows", target_os = "linux"))]
impl HyperGate {
    fn decide_at(
        &mut self,
        hyper_key: bool,
        down: bool,
        repeat: bool,
        binding: Option<&LeaderTrigger>,
        config: HyperRuntime,
        now: Instant,
    ) -> HyperResponse {
        use super::hyper::{HyperKey, QuickPress};
        if !hyper_key {
            if self.held {
                self.chorded = true;
                return HyperResponse::Chord {
                    include_shift: config.include_shift,
                    strip_right_control: config.secure_input,
                };
            }
            return HyperResponse::Pass;
        }
        if down {
            if !repeat && !self.held {
                self.held = true;
                self.chorded = false;
                self.stale = false;
                self.pressed_at = Some(now);
            }
            return HyperResponse::Consume {
                tap: HyperTap::None,
            };
        }
        let solo = self.held && !self.chorded && !self.stale;
        let quick = self
            .pressed_at
            .is_some_and(|at| now.saturating_duration_since(at) <= QUICK_PRESS_MAX);
        self.held = false;
        self.chorded = false;
        self.stale = false;
        self.pressed_at = None;
        let tap = if !solo {
            HyperTap::None
        } else {
            match config.quick_press {
                QuickPress::Escape if quick => HyperTap::SendEscape,
                QuickPress::CapsLock if quick => HyperTap::ToggleCapsLock,
                QuickPress::None if quick && config.key == HyperKey::CapsLock => binding
                    .map(|trigger| HyperTap::OpenLeader(trigger.path.clone()))
                    .unwrap_or(HyperTap::None),
                _ => HyperTap::None,
            }
        };
        HyperResponse::Consume { tap }
    }

    /// Clears a stuck `held` state when the OS reports the Hyper key is no
    /// longer physically held (for example after Secure Input drops a key-up).
    #[cfg(any(test, target_os = "macos", target_os = "linux"))]
    fn reconcile_held(&mut self, still_down: bool) {
        if self.held && !still_down {
            self.held = false;
            self.chorded = false;
            self.stale = false;
            self.pressed_at = None;
        }
    }

    /// A cancellation (menu opened, recording, rebinding, Hyper turned off)
    /// ends any hold: later keys get no modifiers and the release triggers nothing.
    fn sync_cancel(&mut self, version: u64) {
        if self.cancelled != version {
            self.cancelled = version;
            if self.held {
                self.held = false;
                self.stale = true;
                self.pressed_at = None;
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
            #[cfg(target_os = "macos")]
            secure_input: Arc::new(|_| {}),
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
            #[cfg(target_os = "macos")]
            secure_input: Arc::new(|_| {}),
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
        input.configure(&saved.bindings(true));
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

    fn default_hyper() -> HyperRuntime {
        HyperRuntime {
            key: super::super::hyper::HyperKey::CapsLock,
            quick_press: super::super::hyper::QuickPress::None,
            include_shift: true,
            secure_input: false,
        }
    }

    #[test]
    fn a_solo_caps_lock_tap_opens_its_leader_and_a_chord_does_not() {
        let mut gate = HyperGate::default();
        let leader = caps("caps");
        let cfg = default_hyper();
        let start = Instant::now();
        let consume = |tap: HyperTap| HyperResponse::Consume { tap };
        let chord = HyperResponse::Chord {
            include_shift: true,
            strip_right_control: false,
        };
        assert_eq!(
            gate.decide_at(true, true, false, Some(&leader), cfg, start),
            consume(HyperTap::None)
        );
        assert_eq!(
            gate.decide_at(true, true, true, Some(&leader), cfg, start),
            consume(HyperTap::None)
        );
        assert_eq!(
            gate.decide_at(true, false, false, Some(&leader), cfg, start),
            consume(HyperTap::OpenLeader(vec!["caps".into()]))
        );

        // Held with K: K gets all four modifiers, and the release opens nothing.
        assert_eq!(
            gate.decide_at(true, true, false, Some(&leader), cfg, start),
            consume(HyperTap::None)
        );
        assert_eq!(gate.decide_at(false, true, false, None, cfg, start), chord);
        assert_eq!(gate.decide_at(false, false, false, None, cfg, start), chord);
        assert_eq!(
            gate.decide_at(true, false, false, Some(&leader), cfg, start),
            consume(HyperTap::None)
        );

        // Released before K is: K's release is ordinary again.
        gate.decide_at(true, true, false, Some(&leader), cfg, start);
        assert_eq!(gate.decide_at(false, true, false, None, cfg, start), chord);
        assert_eq!(
            gate.decide_at(true, false, false, Some(&leader), cfg, start),
            consume(HyperTap::None)
        );
        assert_eq!(
            gate.decide_at(false, false, false, None, cfg, start),
            HyperResponse::Pass
        );

        // A hold released without a chord is longer than a quick tap.
        gate.decide_at(true, true, false, Some(&leader), cfg, start);
        assert_eq!(
            gate.decide_at(
                true,
                false,
                false,
                Some(&leader),
                cfg,
                start + QUICK_PRESS_MAX + Duration::from_millis(1)
            ),
            consume(HyperTap::None)
        );

        // Without a Caps Lock leader a tap is just swallowed.
        gate.decide_at(true, true, false, None, cfg, start);
        assert_eq!(
            gate.decide_at(true, false, false, None, cfg, start),
            consume(HyperTap::None)
        );
    }

    #[test]
    fn quick_press_options_include_shift_and_secure_input_are_respected() {
        let mut gate = HyperGate::default();
        let start = Instant::now();
        let esc_cfg = HyperRuntime {
            quick_press: super::super::hyper::QuickPress::Escape,
            include_shift: false,
            secure_input: true,
            ..default_hyper()
        };
        // Quick solo press fires Escape.
        gate.decide_at(true, true, false, None, esc_cfg, start);
        assert_eq!(
            gate.decide_at(
                true,
                false,
                false,
                None,
                esc_cfg,
                start + Duration::from_millis(120)
            ),
            HyperResponse::Consume {
                tap: HyperTap::SendEscape
            }
        );
        // A long hold released without a chord does not fire Escape.
        gate.decide_at(true, true, false, None, esc_cfg, start);
        assert_eq!(
            gate.decide_at(
                true,
                false,
                false,
                None,
                esc_cfg,
                start + Duration::from_millis(450)
            ),
            HyperResponse::Consume {
                tap: HyperTap::None
            }
        );
        // Chord carries include_shift=false and strip_right_control=true.
        gate.decide_at(true, true, false, None, esc_cfg, start);
        assert_eq!(
            gate.decide_at(false, true, false, None, esc_cfg, start),
            HyperResponse::Chord {
                include_shift: false,
                strip_right_control: true
            }
        );
        assert_eq!(
            gate.decide_at(true, false, false, None, esc_cfg, start),
            HyperResponse::Consume {
                tap: HyperTap::None
            }
        );
        // CapsLock quick press toggles Caps Lock on a quick solo tap.
        let caps_cfg = HyperRuntime {
            quick_press: super::super::hyper::QuickPress::CapsLock,
            ..default_hyper()
        };
        gate.decide_at(true, true, false, None, caps_cfg, start);
        assert_eq!(
            gate.decide_at(
                true,
                false,
                false,
                None,
                caps_cfg,
                start + Duration::from_millis(100)
            ),
            HyperResponse::Consume {
                tap: HyperTap::ToggleCapsLock
            }
        );
        // Reconciling clears a stuck hold after a missed key-up.
        gate.decide_at(true, true, false, None, caps_cfg, start);
        gate.reconcile_held(false);
        assert_eq!(
            gate.decide_at(false, true, false, None, caps_cfg, start),
            HyperResponse::Pass
        );
    }

    #[test]
    fn cancelling_a_hyper_hold_drops_modifiers_and_opens_nothing() {
        let mut gate = HyperGate::default();
        let leader = caps("caps");
        let cfg = default_hyper();
        let start = Instant::now();
        gate.decide_at(true, true, false, Some(&leader), cfg, start);
        gate.sync_cancel(1);
        assert_eq!(
            gate.decide_at(false, true, false, None, cfg, start),
            HyperResponse::Pass
        );
        assert_eq!(
            gate.decide_at(true, false, false, Some(&leader), cfg, start),
            HyperResponse::Consume {
                tap: HyperTap::None
            }
        );
        // A release with no press, as after capture is recreated, opens nothing.
        let mut fresh = HyperGate::default();
        assert_eq!(
            fresh.decide_at(true, false, false, Some(&leader), cfg, start),
            HyperResponse::Consume {
                tap: HyperTap::None
            }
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
            #[cfg(target_os = "macos")]
            secure_input: Arc::new(|_| {}),
        };
        input.configure(&[caps("caps")]);
        let mut gate = HyperGate::default();
        assert_eq!(
            driver.hyper_event(&mut gate, true, true, false, None).0,
            HyperResponse::Pass
        );
        driver.hyper_event(&mut gate, true, false, false, None);

        input.set_hyper(Some(default_hyper()));
        driver.hyper_event(&mut gate, true, true, false, None);
        let (response, generation) = driver.hyper_event(&mut gate, true, false, false, None);
        let HyperResponse::Consume {
            tap: HyperTap::OpenLeader(path),
        } = response
        else {
            panic!("the Hyper key should open its Caps Lock leader");
        };
        driver.open(Some(path), generation);
        assert_eq!(*lock(&activated), vec![vec!["caps".to_string()]]);

        // While the menu is open or a key is being recorded, a tap opens nothing.
        input.menu(true);
        driver.hyper_event(&mut gate, true, true, false, None);
        assert_eq!(
            driver.hyper_event(&mut gate, true, false, false, None).0,
            HyperResponse::Consume {
                tap: HyperTap::None
            }
        );
        input.menu(false);

        // Turning Hyper off mid-hold ends it; keys are ordinary at once.
        driver.hyper_event(&mut gate, true, true, false, None);
        input.set_hyper(None);
        assert_eq!(
            driver.hyper_event(&mut gate, false, true, false, None).0,
            HyperResponse::Pass
        );
    }
}
