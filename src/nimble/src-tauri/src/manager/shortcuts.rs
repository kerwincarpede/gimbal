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
    Ok(out)
}

#[derive(Default)]
pub(super) struct Shortcuts {
    registered: Bindings,
    service: bool,
    held: BTreeSet<u32>,
    repeat: Option<(u32, Action, Instant)>,
}
impl Shortcuts {
    pub fn service(&mut self) {
        self.service = true;
        self.repeat = None;
    }
    pub fn cancel(&mut self) {
        self.service = false;
        self.repeat = None;
        self.held.clear();
    }
    pub fn sync(
        &mut self,
        app: &tauri::AppHandle,
        tx: &Sender<Event>,
        config: &ShortcutConfig,
        active: bool,
    ) -> Result<(), String> {
        let next = if active {
            bindings(config, self.service)?
        } else {
            self.cancel();
            Bindings::new()
        };
        if self.registered == next {
            return Ok(());
        }
        let plugin = app.global_shortcut();
        // Track each successful operation immediately. If the OS refuses a
        // later one, cleanup can still release every registration we own.
        let mut added = Vec::new();
        for (&id, (key, binding)) in &next {
            let key = *key;
            if self.registered.contains_key(&id) {
                continue;
            }
            let sender = tx.clone();
            let result = if plugin.is_registered(key) {
                Err("already registered in Nimble".to_owned())
            } else {
                plugin
                    .on_shortcut(key, move |_, key, event| {
                        let _ = sender.send(Event::Key(
                            key.id(),
                            event.state() == ShortcutState::Pressed,
                        ));
                    })
                    .map_err(|e| e.to_string())
            };
            if let Err(e) = result {
                for (id, key) in added {
                    if plugin.unregister(key).is_ok() {
                        self.registered.remove(&id);
                    }
                }
                return Err(format!("Cannot register {key}: {e}"));
            }
            self.registered.insert(id, (key, binding.clone()));
            added.push((id, key));
        }
        let obsolete: Vec<_> = self
            .registered
            .iter()
            .filter(|(id, _)| !next.contains_key(*id))
            .map(|(&id, (key, _))| (id, *key))
            .collect();
        for (id, key) in obsolete {
            plugin
                .unregister(key)
                .map_err(|e| format!("Cannot release {key}: {e}"))?;
            self.registered.remove(&id);
        }
        self.registered = next;
        self.held.clear();
        self.repeat = None;
        Ok(())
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
    fn config() -> ShortcutConfig {
        serde_json::from_value(serde_json::json!({
            "direct":{"Alt+Equal":"resize grow","Alt+Semicolon":"service","Alt+J":"focus left",
                "Alt+1":"desk-switch 1","Alt+Shift+1":"desk-send 1","Alt+Tab":"desk-back",
                "Alt+Comma":"desk-previous","Alt+Period":"desk-next","Alt+Enter":{"run":"open -a Terminal"},
                "Alt+C":{"run":"open -a Calendar"}},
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
}
