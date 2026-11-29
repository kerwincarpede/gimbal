//! Synchronous decisions for native key hooks.
//!
//! A native hook calls [`InputGate::decide`] for every key event and must
//! act on the answer before returning: pass the event on, swallow it, or
//! replay events it held back. Gimbal's own replayed events carry a tag and
//! always pass, so they can never loop. While a menu is open every key is
//! swallowed; cancelling or shutting down releases each key the menu
//! swallowed a press for, so no key is left stuck down.
//!
//! This build activates menus through a global shortcut (see
//! [`super::shortcut`]); the gate is the contract native interception
//! plugs into.

use std::collections::BTreeSet;

/// One key event as a native hook sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyEvent {
    pub key: String,
    pub down: bool,
    /// Set on events Gimbal injected itself.
    pub injected: bool,
}

/// What the hook does with an event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    Pass,
    Consume,
    /// Swallow this event and inject these instead, tagged as Gimbal's.
    Replay(Vec<KeyEvent>),
}

/// Whether a menu is open, and which keys it holds down.
#[derive(Debug, Default)]
pub struct InputGate {
    active: bool,
    held: BTreeSet<String>,
}

impl InputGate {
    /// Opens a menu: from now on keys go to the overlay.
    pub fn activate(&mut self) {
        self.active = true;
    }

    /// Whether a menu is open.
    pub fn is_active(&self) -> bool {
        self.active
    }

    /// Decides what happens to one event. Never blocks.
    pub fn decide(&mut self, event: &KeyEvent) -> Decision {
        if event.injected {
            return Decision::Pass;
        }
        if !self.active {
            // A release for a key the menu swallowed must not reach the app
            // without its press.
            if !event.down && self.held.remove(&event.key) {
                return Decision::Consume;
            }
            return Decision::Pass;
        }
        if event.down {
            self.held.insert(event.key.clone());
        } else {
            self.held.remove(&event.key);
        }
        Decision::Consume
    }

    /// Closes the menu. Returns releases for keys still held, to inject, so
    /// the system never sees them stuck down.
    pub fn cancel(&mut self) -> Vec<KeyEvent> {
        self.active = false;
        std::mem::take(&mut self.held)
            .into_iter()
            .map(|key| KeyEvent {
                key,
                down: false,
                injected: true,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(key: &str, down: bool) -> KeyEvent {
        KeyEvent {
            key: key.into(),
            down,
            injected: false,
        }
    }

    #[test]
    fn idle_keys_pass_untouched() {
        let mut gate = InputGate::default();
        assert_eq!(gate.decide(&key("a", true)), Decision::Pass);
        assert_eq!(gate.decide(&key("a", false)), Decision::Pass);
    }

    #[test]
    fn active_menus_swallow_keys_and_release_them_on_cancel() {
        let mut gate = InputGate::default();
        gate.activate();
        assert_eq!(gate.decide(&key("a", true)), Decision::Consume);
        assert_eq!(gate.decide(&key("b", true)), Decision::Consume);
        assert_eq!(gate.decide(&key("b", false)), Decision::Consume);
        let released = gate.cancel();
        assert_eq!(released.len(), 1);
        assert_eq!(released[0].key, "a");
        assert!(released[0].injected && !released[0].down);
        assert!(!gate.is_active());
    }

    #[test]
    fn injected_events_always_pass() {
        let mut gate = InputGate::default();
        gate.activate();
        let mut event = key("a", true);
        event.injected = true;
        assert_eq!(gate.decide(&event), Decision::Pass);
    }

    #[test]
    fn a_release_after_cancel_is_not_sent_without_its_press() {
        let mut gate = InputGate::default();
        gate.activate();
        gate.decide(&key("a", true));
        gate.active = false;
        assert_eq!(gate.decide(&key("a", false)), Decision::Consume);
        assert_eq!(gate.decide(&key("a", false)), Decision::Pass);
    }
}
