//! Register only the chords used by the current mode. Dispatch events on the manager thread.
use super::Event;
use crate::{
    leader::shortcut::parse,
    tiling::{actions::Action, rules::ShortcutConfig},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::mpsc::Sender,
    time::{Duration, Instant},
};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Binding {
    Run(Action),
    Escape,
}
type Bindings = BTreeMap<u32, (Shortcut, Binding)>;

fn bindings(config: &ShortcutConfig, service: bool) -> Result<Bindings, String> {
    let mut out = Bindings::new();
    if service {
        let escape = parse("Escape")?;
        out.insert(escape.id(), (escape, Binding::Escape));
    }
    let entries = if service {
        &config.service
    } else {
        &config.direct
    };
    for (chord, command) in entries {
        let key = parse(chord)?;
        if !service && key.mods.is_empty() {
            return Err(format!("Direct shortcut {chord} needs a modifier."));
        }
        let action =
            Action::parse(command).ok_or_else(|| format!("Unknown window command: {command}"))?;
        if service && action == Action::Service {
            return Err("Service shortcuts must select an action.".into());
        }
        if out.insert(key.id(), (key, Binding::Run(action))).is_some() {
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
        for (&id, &(key, binding)) in &next {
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
            self.registered.insert(id, (key, binding));
            added.push((id, key));
        }
        let obsolete: Vec<_> = self
            .registered
            .iter()
            .filter(|(id, _)| !next.contains_key(*id))
            .map(|(&id, &(key, _))| (id, key))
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
    pub fn key(&mut self, id: u32, pressed: bool, now: Instant) -> Option<Action> {
        if !pressed {
            self.held.remove(&id);
            if self.repeat.is_some_and(|(held, _, _)| held == id) {
                self.repeat = None;
            }
            return None;
        }
        let (_, binding) = *self.registered.get(&id)?;
        if !self.held.insert(id) {
            return None;
        }
        let one_shot = self.service;
        self.service = false;
        let Binding::Run(action) = binding else {
            return None;
        };
        if !one_shot && matches!(action, Action::Grow | Action::Shrink) {
            self.repeat = Some((id, action, now + Duration::from_millis(350)));
        }
        Some(action)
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
            "direct":{"Alt+Equal":"resize grow","Alt+Semicolon":"service","Alt+J":"focus left"},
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
        assert_eq!(keys.key(id, true, now), Some(Action::Grow));
        assert_eq!(keys.key(id, true, now), None);
        assert_eq!(keys.repeat(now), None);
        assert_eq!(
            keys.repeat(now + Duration::from_secs(1)),
            Some(Action::Grow)
        );
        keys.key(id, false, now);
        assert_eq!(keys.repeat(now + Duration::from_secs(2)), None);
        let focus = parse("Alt+J").unwrap().id();
        assert_eq!(keys.key(focus, true, now), Action::parse("focus left"));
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
            Some(Action::Service)
        );
        keys.service();
        keys.registered = bindings(&cfg, true).unwrap();
        assert_eq!(keys.key(j, true, now), Action::parse("join left"));
        assert!(!keys.service);
        keys.service();
        assert_eq!(keys.key(parse("Escape").unwrap().id(), true, now), None);
        assert!(!keys.service);
        keys.cancel();
        assert!(keys.held.is_empty());
        assert_eq!(keys.repeat_at(), None);
    }
    #[test]
    fn aliases_reserved_keys_and_unknown_commands_have_diagnostics() {
        let mut cfg = config();
        cfg.direct.insert("Option+KeyJ".into(), "next".into());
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
    }
}
