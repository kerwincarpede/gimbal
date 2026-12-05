//! Register only the chords used by the current mode. Dispatch events on the manager thread.
use super::Event;
use crate::{
    leader::shortcut::parse,
    tiling::{
        actions::{Action, DeskCommand},
        rules::{ShortcutConfig, ShortcutValue},
    },
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::mpsc::Sender,
    time::{Duration, Instant},
};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

/// What a pressed shortcut does.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) enum Binding {
    Window(Action),
    Desk(DeskCommand),
    /// A shell command from `{ run = "..." }`.
    Run(String),
    Escape,
}
type Bindings = BTreeMap<u32, (Shortcut, Binding)>;

/// A window or desk command, named the same way as on the command line.
fn command(text: &str) -> Result<Binding, String> {
    if let Some(action) = Action::parse(text) {
        return Ok(Binding::Window(action));
    }
    DeskCommand::parse(text)
        .map(Binding::Desk)
        .ok_or_else(|| format!("Unknown window command: {text}"))
}

/// The key that shows or hides Nimble's main window until tiling.toml binds
/// `toggle-nimble` itself or gives the key to another command: ⌥ ` on macOS.
pub(crate) const DEFAULT_TOGGLE_NIMBLE: Option<&str> = if cfg!(target_os = "macos") {
    Some("Alt+Backquote")
} else {
    None
};

/// The built-in `toggle-nimble` key, unless the settings bind the command
/// anywhere or `taken` already holds the chord.
fn default_toggle(
    config: &ShortcutConfig,
    taken: impl Fn(u32) -> bool,
) -> Option<(Shortcut, Binding)> {
    let named = |text: &str| Action::parse(text.trim()) == Some(Action::ToggleNimble);
    let configured = config.direct.values().any(|value| match value {
        ShortcutValue::Command(text) => named(text),
        ShortcutValue::Run(_) => false,
    }) || config.service.values().any(|text| named(text));
    let key = parse(DEFAULT_TOGGLE_NIMBLE?).ok()?;
    (!configured && !taken(key.id())).then_some((key, Binding::Window(Action::ToggleNimble)))
}

fn bindings(config: &ShortcutConfig, service: bool) -> Result<Bindings, String> {
    let mut out = Bindings::new();
    if service {
        let escape = parse("Escape")?;
        out.insert(escape.id(), (escape, Binding::Escape));
    }
    let entries: Vec<(&String, Result<Binding, String>)> = if service {
        config
            .service
            .iter()
            .map(|(chord, text)| (chord, command(text)))
            .collect()
    } else {
        config
            .direct
            .iter()
            .map(|(chord, value)| {
                let binding = match value {
                    ShortcutValue::Command(text) => command(text),
                    ShortcutValue::Run(run) if run.run.trim().is_empty() => {
                        Err(format!("Shortcut {chord} needs a command to run."))
                    }
                    ShortcutValue::Run(run) => Ok(Binding::Run(run.run.clone())),
                };
                (chord, binding)
            })
            .collect()
    };
    for (chord, binding) in entries {
        let key = parse(chord)?;
        if !service && key.mods.is_empty() {
            return Err(format!("Direct shortcut {chord} needs a modifier."));
        }
        let binding = binding?;
        if service && binding == Binding::Window(Action::Service) {
            return Err("Service shortcuts must select an action.".into());
        }
        if out.insert(key.id(), (key, binding)).is_some() {
            return Err(format!("Shortcut collision: {chord}"));
        }
    }
    if !service && let Some((key, binding)) = default_toggle(config, |id| out.contains_key(&id)) {
        out.insert(key.id(), (key, binding));
    }
    Ok(out)
}

/// The keys that work while Nimble does not manage windows: those that show
/// or hide Nimble. A mistake elsewhere in the settings does not stop them.
fn standing(config: &ShortcutConfig) -> Bindings {
    let mut out = Bindings::new();
    let mut taken = BTreeSet::new();
    for (chord, value) in &config.direct {
        let Ok(key) = parse(chord) else { continue };
        taken.insert(key.id());
        if let ShortcutValue::Command(text) = value
            && !key.mods.is_empty()
            && Action::parse(text.trim()) == Some(Action::ToggleNimble)
        {
            out.insert(key.id(), (key, Binding::Window(Action::ToggleNimble)));
        }
    }
    if let Some((key, binding)) = default_toggle(config, |id| taken.contains(&id)) {
        out.insert(key.id(), (key, binding));
    }
    out
}

/// Which keys Nimble holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Scope {
    /// None, such as while the person records a key.
    Off,
    /// Only the keys that show or hide Nimble, while it manages no windows.
    Nimble,
    /// Every configured key, while Nimble manages windows.
    All,
}

/// How often a chord the system refused is tried again.
const RETRY_REFUSED: Duration = Duration::from_secs(10);

/// Where chords are registered: the system, or a stand-in in tests.
pub(super) trait Registrar {
    fn register(&self, key: Shortcut, tx: &Sender<Event>) -> Result<(), String>;
    fn unregister(&self, key: Shortcut) -> Result<(), String>;
}

impl Registrar for tauri::AppHandle {
    fn register(&self, key: Shortcut, tx: &Sender<Event>) -> Result<(), String> {
        let plugin = self.global_shortcut();
        if plugin.is_registered(key) {
            return Err("already registered in Nimble".to_owned());
        }
        let sender = tx.clone();
        plugin
            .on_shortcut(key, move |_, key, event| {
                let _ = sender.send(Event::Key(
                    key.id(),
                    event.state() == ShortcutState::Pressed,
                ));
            })
            .map_err(|e| e.to_string())
    }
    fn unregister(&self, key: Shortcut) -> Result<(), String> {
        self.global_shortcut()
            .unregister(key)
            .map_err(|e| e.to_string())
    }
}

#[derive(Default)]
pub(super) struct Shortcuts {
    /// The chords registered now, with what each does.
    registered: Bindings,
    /// The chords the current mode asks for, registered or not.
    wanted: Bindings,
    /// Which chords the system refused, and when to try them again.
    refused: Option<String>,
    retry_at: Option<Instant>,
    service: bool,
    held: BTreeSet<u32>,
    repeat: Option<(u32, Action, Instant)>,
}
impl Shortcuts {
    pub(super) fn has_registered(&self) -> bool {
        !self.registered.is_empty()
    }

    /// A currently registered direct key for the action, if there is one.
    #[cfg(any(test, target_os = "macos"))]
    pub(super) fn direct_chord(&self, action: Action) -> Option<Shortcut> {
        if self.service {
            return None;
        }
        self.registered
            .values()
            .find_map(|(key, binding)| (*binding == Binding::Window(action)).then_some(*key))
    }

    pub fn service(&mut self) {
        self.service = true;
        self.repeat = None;
    }
    pub fn in_service(&self) -> bool {
        self.service
    }
    pub fn cancel(&mut self) {
        self.service = false;
        self.repeat = None;
        self.held.clear();
    }
    /// Registers the chords the current mode uses and releases the rest.
    ///
    /// Keys are registered one at a time: when the system refuses a chord,
    /// the others still work, and the refused ones are reported as
    /// `Ok(Some(..))` and retried every few seconds. A settings error, or a
    /// refusal while a one-shot service key waits, is an `Err`; the caller
    /// then releases every key.
    pub fn sync(
        &mut self,
        keys: &impl Registrar,
        tx: &Sender<Event>,
        config: &ShortcutConfig,
        scope: Scope,
        now: Instant,
    ) -> Result<Option<String>, String> {
        let next = match scope {
            Scope::All => bindings(config, self.service)?,
            Scope::Nimble => {
                self.cancel();
                standing(config)
            }
            Scope::Off => {
                self.cancel();
                Bindings::new()
            }
        };
        let retry = self.retry_at.is_some_and(|at| now >= at);
        if self.wanted == next && !retry {
            return Ok(self.refused.clone());
        }
        let mut changed = false;
        let obsolete: Vec<_> = self
            .registered
            .iter()
            .filter(|(id, _)| !next.contains_key(*id))
            .map(|(&id, (key, _))| (id, *key))
            .collect();
        for (id, key) in obsolete {
            keys.unregister(key)
                .map_err(|e| format!("Cannot release {key}: {e}"))?;
            self.registered.remove(&id);
            changed = true;
        }
        let mut refused = Vec::new();
        let mut reason = String::new();
        for (&id, (key, binding)) in &next {
            if let Some((_, old)) = self.registered.get_mut(&id) {
                *old = binding.clone();
                continue;
            }
            match keys.register(*key, tx) {
                Ok(()) => {
                    self.registered.insert(id, (*key, binding.clone()));
                    changed = true;
                }
                Err(e) => {
                    if refused.is_empty() {
                        reason = e;
                    }
                    refused.push(key.to_string());
                }
            }
        }
        if changed {
            self.held.clear();
            self.repeat = None;
        }
        self.wanted = next;
        if refused.is_empty() {
            self.refused = None;
            self.retry_at = None;
            return Ok(None);
        }
        let message = format!("Cannot register {}: {reason}", refused.join(", "));
        if self.service {
            // Reconcile temporary registrations even when the normal
            // bindings are empty or agree with the last wanted set.
            self.retry_at = Some(now);
            return Err(message);
        }
        self.refused = Some(message);
        self.retry_at = Some(now + RETRY_REFUSED);
        Ok(self.refused.clone())
    }
    /// What a key event does: a press runs its binding once until the key
    /// is released, and a resize key repeats while held.
    pub fn key(&mut self, id: u32, pressed: bool, now: Instant) -> Option<Binding> {
        if !pressed {
            self.held.remove(&id);
            if self.repeat.is_some_and(|(held, _, _)| held == id) {
                self.repeat = None;
            }
            return None;
        }
        let (_, binding) = self.registered.get(&id)?.clone();
        if !self.held.insert(id) {
            return None;
        }
        let one_shot = self.service;
        self.service = false;
        if binding == Binding::Escape {
            return None;
        }
        if let Binding::Window(action @ (Action::Grow | Action::Shrink)) = binding
            && !one_shot
        {
            self.repeat = Some((id, action, now + Duration::from_millis(350)));
        }
        Some(binding)
    }
    pub fn repeat_at(&self) -> Option<Instant> {
        self.repeat.map(|(_, _, at)| at)
    }
    pub fn repeat(&mut self, now: Instant) -> Option<Action> {
        let (_, action, at) = self.repeat.as_mut()?;
        if now < *at {
            return None;
        }
        *at = now + Duration::from_millis(90);
        Some(*action)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, sync::mpsc};

    /// Registers every chord except the refused ones, and keeps a log.
    #[derive(Default)]
    struct Fake {
        refused: RefCell<BTreeSet<String>>,
        live: RefCell<BTreeSet<String>>,
    }
    impl Registrar for Fake {
        fn register(&self, key: Shortcut, _: &Sender<Event>) -> Result<(), String> {
            if self.refused.borrow().contains(&key.to_string()) {
                return Err("HotKey already registered".into());
            }
            self.live.borrow_mut().insert(key.to_string());
            Ok(())
        }
        fn unregister(&self, key: Shortcut) -> Result<(), String> {
            self.live.borrow_mut().remove(&key.to_string());
            Ok(())
        }
    }

    #[test]
    fn a_refused_chord_leaves_the_other_keys_working_and_is_retried() {
        let (tx, _rx) = mpsc::channel();
        let fake = Fake::default();
        let taken = parse("Alt+1").unwrap();
        fake.refused.borrow_mut().insert(taken.to_string());
        let mut keys = Shortcuts::default();
        let now = Instant::now();
        let refused = keys.sync(&fake, &tx, &config(), Scope::All, now).unwrap();
        assert_eq!(
            refused.as_deref(),
            Some(format!("Cannot register {taken}: HotKey already registered").as_str())
        );
        assert_eq!(fake.live.borrow().len(), config().direct.len() - 1);
        let tab = parse("Alt+Tab").unwrap();
        assert_eq!(
            keys.key(tab.id(), true, now),
            Some(Binding::Desk(DeskCommand::parse("desk-back").unwrap()))
        );
        assert_eq!(keys.key(taken.id(), true, now), None);
        // The same refusal is reported without asking the system again.
        fake.refused.borrow_mut().clear();
        assert!(
            keys.sync(&fake, &tx, &config(), Scope::All, now)
                .unwrap()
                .is_some()
        );
        assert!(!fake.live.borrow().contains(&taken.to_string()));
        // A few seconds later the chord is tried again.
        let later = now + RETRY_REFUSED;
        assert_eq!(
            keys.sync(&fake, &tx, &config(), Scope::All, later).unwrap(),
            None
        );
        assert!(fake.live.borrow().contains(&taken.to_string()));
        // Turning keys off releases every one.
        assert_eq!(
            keys.sync(&fake, &tx, &config(), Scope::Off, later).unwrap(),
            None
        );
        assert!(fake.live.borrow().is_empty());
    }

    #[test]
    fn reports_only_a_registered_direct_key_for_display_awake() {
        let (tx, _rx) = mpsc::channel();
        let fake = Fake::default();
        let config = serde_json::from_value(serde_json::json!({
            "direct": { "Alt+C": "toggle-display-awake" },
            "service": { "C": "toggle-display-awake" },
        }))
        .unwrap();
        let mut keys = Shortcuts::default();
        let now = Instant::now();
        let action = Action::ToggleDisplayAwake;
        let chord = parse("Alt+C").unwrap();
        fake.refused.borrow_mut().insert(chord.to_string());
        keys.sync(&fake, &tx, &config, Scope::All, now).unwrap();
        assert_eq!(keys.direct_chord(action), None);

        fake.refused.borrow_mut().clear();
        let later = now + RETRY_REFUSED;
        keys.sync(&fake, &tx, &config, Scope::All, later).unwrap();
        assert_eq!(keys.direct_chord(action), Some(chord));
        assert_eq!(
            keys.key(chord.id(), true, later),
            Some(Binding::Window(action))
        );
        assert_eq!(keys.key(chord.id(), true, later), None);

        keys.service();
        keys.sync(&fake, &tx, &config, Scope::All, later).unwrap();
        assert_eq!(keys.direct_chord(action), None);
        keys.sync(&fake, &tx, &config, Scope::Off, later).unwrap();
        assert_eq!(keys.direct_chord(action), None);
    }

    #[test]
    fn a_refused_service_key_is_an_error() {
        let (tx, _rx) = mpsc::channel();
        let fake = Fake::default();
        fake.refused
            .borrow_mut()
            .insert(parse("J").unwrap().to_string());
        let mut keys = Shortcuts::default();
        keys.service();
        let error = keys
            .sync(&fake, &tx, &config(), Scope::All, Instant::now())
            .unwrap_err();
        assert!(error.starts_with("Cannot register "), "{error}");
    }
    fn config() -> ShortcutConfig {
        serde_json::from_value(serde_json::json!({
            "direct":{"Alt+Equal":"resize grow","Alt+Semicolon":"service","Alt+J":"focus left",
                "Alt+1":"desk-switch 1","Alt+Shift+1":"desk-send 1","Alt+Tab":"desk-back",
                "Alt+Comma":"desk-previous","Alt+Period":"desk-next","Alt+Enter":{"run":"open -a Terminal"},
                "Alt+C":{"run":"open -a Calendar"},"Alt+Shift+N":"toggle-nimble"},
            "service":{"J":"join left"}
        }))
        .unwrap()
    }
    #[test]
    fn resize_repeats_only_while_pressed() {
        let mut keys = Shortcuts {
            registered: bindings(&config(), false).unwrap(),
            ..Default::default()
        };
        let id = parse("Alt+Equal").unwrap().id();
        let now = Instant::now();
        assert_eq!(keys.key(id, true, now), Some(Binding::Window(Action::Grow)));
        assert_eq!(keys.key(id, true, now), None);
        assert_eq!(keys.repeat(now), None);
        assert_eq!(
            keys.repeat(now + Duration::from_secs(1)),
            Some(Action::Grow)
        );
        keys.key(id, false, now);
        assert_eq!(keys.repeat(now + Duration::from_secs(2)), None);
        let focus = parse("Alt+J").unwrap().id();
        assert_eq!(
            keys.key(focus, true, now),
            Action::parse("focus left").map(Binding::Window)
        );
        assert_eq!(keys.repeat_at(), None);
    }
    #[test]
    fn service_exits_after_one_action_or_escape() {
        let cfg = config();
        let mut keys = Shortcuts {
            registered: bindings(&cfg, false).unwrap(),
            ..Default::default()
        };
        let now = Instant::now();
        let j = parse("J").unwrap().id();
        assert_eq!(keys.key(j, true, now), None);
        assert_eq!(
            keys.key(parse("Alt+Semicolon").unwrap().id(), true, now),
            Some(Binding::Window(Action::Service))
        );
        keys.service();
        keys.registered = bindings(&cfg, true).unwrap();
        assert_eq!(
            keys.key(j, true, now),
            Action::parse("join left").map(Binding::Window)
        );
        assert!(!keys.service);
        keys.service();
        assert_eq!(keys.key(parse("Escape").unwrap().id(), true, now), None);
        assert!(!keys.service);
        keys.cancel();
        assert!(keys.held.is_empty());
        assert_eq!(keys.repeat_at(), None);
    }
    #[test]
    fn desk_and_command_keys_run_once_per_press() {
        let mut keys = Shortcuts {
            registered: bindings(&config(), false).unwrap(),
            ..Default::default()
        };
        let now = Instant::now();
        let one = parse("Alt+1").unwrap().id();
        assert_eq!(
            keys.key(one, true, now),
            DeskCommand::parse("desk-switch 1").map(Binding::Desk)
        );
        assert_eq!(keys.key(one, true, now), None);
        assert_eq!(keys.repeat_at(), None);
        keys.key(one, false, now);
        assert!(keys.key(one, true, now).is_some());
        let back = parse("Alt+Tab").unwrap().id();
        assert_eq!(
            keys.key(back, true, now),
            DeskCommand::parse("desk-back").map(Binding::Desk)
        );
        for (chord, command) in [
            ("Alt+Shift+1", "desk-send 1"),
            ("Alt+Comma", "desk-previous"),
            ("Alt+Period", "desk-next"),
        ] {
            assert_eq!(
                keys.key(parse(chord).unwrap().id(), true, now),
                DeskCommand::parse(command).map(Binding::Desk)
            );
        }
        let mut bounded = config();
        bounded
            .direct
            .insert("Alt+Comma".into(), "workspace-previous --no-wrap".into());
        bounded
            .direct
            .insert("Alt+Period".into(), "workspace-next --no-wrap".into());
        bounded
            .direct
            .insert("Alt+Shift+Comma".into(), "desk-previous --no-wrap".into());
        bounded
            .direct
            .insert("Alt+Shift+Period".into(), "desk-next --no-wrap".into());
        let mut bounded_keys = Shortcuts {
            registered: bindings(&bounded, false).unwrap(),
            ..Default::default()
        };
        for (chord, command) in [
            ("Alt+Comma", "workspace-previous --no-wrap"),
            ("Alt+Period", "workspace-next --no-wrap"),
            ("Alt+Shift+Comma", "desk-previous --no-wrap"),
            ("Alt+Shift+Period", "desk-next --no-wrap"),
        ] {
            assert_eq!(
                bounded_keys.key(parse(chord).unwrap().id(), true, now),
                DeskCommand::parse(command).map(Binding::Desk)
            );
        }
        let run = parse("Alt+C").unwrap().id();
        assert_eq!(
            keys.key(run, true, now),
            Some(Binding::Run("open -a Calendar".into()))
        );
        assert_eq!(keys.key(run, true, now), None);
        assert_eq!(keys.repeat(now + Duration::from_secs(1)), None);
    }

    #[test]
    fn aliases_reserved_keys_and_unknown_commands_have_diagnostics() {
        let mut cfg = config();
        cfg.direct.insert("Option+KeyJ".into(), "next".into());
        cfg.direct.remove("Alt+C");
        assert!(bindings(&cfg, false).unwrap_err().contains("collision"));
        cfg.service.insert("Escape".into(), "next".into());
        assert!(bindings(&cfg, true).unwrap_err().contains("collision"));
        cfg.direct.clear();
        cfg.direct.insert("Alt+J".into(), "resize forever".into());
        assert!(
            bindings(&cfg, false)
                .unwrap_err()
                .contains("resize forever")
        );
        cfg.direct = [("J".into(), "next".into())].into();
        assert!(bindings(&cfg, false).unwrap_err().contains("modifier"));
        for bad in [
            "desk-switch",
            "workspace-switch",
            "desk-next 2",
            "workspace-next 2",
            "desk-next --wrap",
            "workspace-next --wrap",
            "desk-previous --no-wrap 1",
            "workspace-previous --no-wrap 1",
            "desk-next --no-wrap --no-wrap",
            "workspace-next --no-wrap --no-wrap",
            "desk-back --no-wrap",
            "workspace-back --no-wrap",
            "desk-jump 1",
        ] {
            cfg.direct = [("Alt+J".into(), bad.into())].into();
            assert!(bindings(&cfg, false).unwrap_err().contains(bad), "{bad}");
        }
        cfg.direct = [(
            "Alt+J".into(),
            ShortcutValue::Run(crate::tiling::rules::RunCommand { run: " ".into() }),
        )]
        .into();
        assert!(
            bindings(&cfg, false)
                .unwrap_err()
                .contains("needs a command")
        );
        cfg.service = [
            ("D".into(), "workspace-next".into()),
            ("E".into(), "workspace-previous --no-wrap".into()),
            ("F".into(), "desk-next --no-wrap".into()),
        ]
        .into();
        assert!(bindings(&cfg, true).is_ok());
    }

    fn direct(value: serde_json::Value) -> ShortcutConfig {
        serde_json::from_value(serde_json::json!({ "direct": value })).unwrap()
    }

    fn toggles(keys: &Bindings) -> Vec<String> {
        keys.values()
            .filter(|(_, binding)| *binding == Binding::Window(Action::ToggleNimble))
            .map(|(key, _)| key.to_string())
            .collect()
    }

    #[test]
    fn toggle_nimble_has_a_default_key_on_macos_only() {
        let keys = bindings(&ShortcutConfig::default(), false).unwrap();
        let expected: Vec<String> = DEFAULT_TOGGLE_NIMBLE
            .map(|chord| parse(chord).unwrap().to_string())
            .into_iter()
            .collect();
        assert_eq!(toggles(&keys), expected);
        assert_eq!(cfg!(target_os = "macos"), DEFAULT_TOGGLE_NIMBLE.is_some());
        // Service mode has only its own keys.
        assert!(toggles(&bindings(&ShortcutConfig::default(), true).unwrap()).is_empty());
    }

    #[test]
    fn a_configured_toggle_key_or_chord_replaces_the_default() {
        let moved = bindings(
            &direct(serde_json::json!({"Alt+N": "toggle-nimble"})),
            false,
        )
        .unwrap();
        assert_eq!(toggles(&moved), vec![parse("Alt+N").unwrap().to_string()]);

        let service: ShortcutConfig =
            serde_json::from_value(serde_json::json!({"service": {"N": "toggle-nimble"}})).unwrap();
        assert!(toggles(&bindings(&service, false).unwrap()).is_empty());

        let taken = bindings(&direct(serde_json::json!({"Alt+Backquote": "next"})), false).unwrap();
        assert!(toggles(&taken).is_empty());
        assert_eq!(
            taken[&parse("Alt+Backquote").unwrap().id()].1,
            Binding::Window(Action::Next)
        );
    }

    #[test]
    fn only_toggle_keys_stay_while_nimble_manages_no_windows() {
        let (tx, _rx) = mpsc::channel();
        let fake = Fake::default();
        let mut keys = Shortcuts::default();
        let now = Instant::now();
        let config = direct(serde_json::json!({
            "Alt+J": "focus left",
            "Alt+N": "toggle-nimble",
            "Alt+Shift+J": "no such command",
        }));
        assert_eq!(keys.sync(&fake, &tx, &config, Scope::Nimble, now), Ok(None));
        assert_eq!(
            *fake.live.borrow(),
            [parse("Alt+N").unwrap().to_string()].into()
        );
        assert_eq!(
            keys.key(parse("Alt+N").unwrap().id(), true, now),
            Some(Binding::Window(Action::ToggleNimble))
        );
        keys.sync(&fake, &tx, &config, Scope::Off, now).unwrap();
        assert!(fake.live.borrow().is_empty());

        // With nothing configured, the default key stays on macOS.
        keys.sync(&fake, &tx, &ShortcutConfig::default(), Scope::Nimble, now)
            .unwrap();
        assert_eq!(
            fake.live.borrow().len(),
            usize::from(DEFAULT_TOGGLE_NIMBLE.is_some())
        );
    }
}
