//! Configurable shortcut activation for desktops that can register global
//! keys, with menu-specific destinations and conflict reporting.

use tauri::{AppHandle, Runtime};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutEvent, ShortcutState};

use super::model::{LeaderTrigger, TriggerMode};

/// Shortcut choices for someone configuring their first leader.
pub fn suggestions() -> Vec<&'static str> {
    if cfg!(target_os = "macos") {
        vec!["Alt+Space", "Super+Shift+Space", "Control+Alt+Space"]
    } else {
        vec![
            "Control+Alt+Space",
            "Control+Shift+Space",
            "Alt+Shift+Space",
        ]
    }
}

/// Parses a shortcut as the editor records it, such as `Control+Alt+Space`.
/// `Hyper` stands for all four modifiers, as Caps Lock sends them on macOS,
/// so `Hyper+KeyK` and `Control+Alt+Shift+Super+KeyK` are the same shortcut.
pub fn parse(text: &str) -> Result<Shortcut, String> {
    expand_hyper(text)
        .parse::<Shortcut>()
        .map_err(|_| format!("\"{text}\" is not a shortcut Gimbal can register."))
}

/// Spells `Hyper` out as Control, Alt, Shift and Super.
pub fn expand_hyper(text: &str) -> String {
    text.split('+')
        .map(|part| {
            if part.eq_ignore_ascii_case("hyper") {
                "Control+Alt+Shift+Super"
            } else {
                part
            }
        })
        .collect::<Vec<_>>()
        .join("+")
}

pub(super) fn bindings(
    triggers: &[LeaderTrigger],
) -> Result<Vec<(Shortcut, &LeaderTrigger)>, String> {
    triggers
        .iter()
        .filter(|trigger| trigger.mode == TriggerMode::Shortcut)
        .map(|trigger| Ok((parse(&trigger.key)?, trigger)))
        .collect()
}

/// Keeps unchanged registrations and preserves the old shortcuts if a new
/// shortcut is taken. The caller publishes the new destinations after save.
pub fn replace<R: Runtime>(
    app: &AppHandle<R>,
    old: &[Shortcut],
    new: &[Shortcut],
) -> Result<(), String> {
    let plugin = app.global_shortcut();
    let mut added = Vec::new();
    for &shortcut in new.iter().filter(|key| !old.contains(key)) {
        if let Err(error) = plugin.register(shortcut) {
            for registered in added {
                let _ = plugin.unregister(registered);
            }
            return Err(format!(
                "Could not use {shortcut}. Choose another shortcut or check your desktop settings. ({error})"
            ));
        }
        added.push(shortcut);
    }
    let mut removed = Vec::new();
    for &shortcut in old.iter().filter(|key| !new.contains(key)) {
        if let Err(error) = plugin.unregister(shortcut) {
            for key in removed {
                let _ = plugin.register(key);
            }
            for key in added {
                let _ = plugin.unregister(key);
            }
            return Err(error.to_string());
        }
        removed.push(shortcut);
    }
    Ok(())
}

/// Dispatches the saved destination for a pressed global shortcut.
pub fn on_shortcut<R: Runtime>(app: &AppHandle<R>, shortcut: &Shortcut, event: ShortcutEvent) {
    if event.state() == ShortcutState::Pressed {
        super::activate_shortcut(app, shortcut.id());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_suggestion_parses() {
        for text in suggestions() {
            assert!(parse(text).is_ok(), "{text}");
        }
    }

    #[test]
    fn recording_and_legacy_spellings_share_an_identity() {
        assert_eq!(
            parse("Control+Alt+KeyK").unwrap().id(),
            parse("Option+Ctrl+K").unwrap().id()
        );
    }

    #[test]
    fn hyper_is_all_four_modifiers() {
        assert_eq!(expand_hyper("Hyper+KeyK"), "Control+Alt+Shift+Super+KeyK");
        assert_eq!(
            parse("Hyper+KeyK").unwrap().id(),
            parse("Control+Alt+Shift+Super+KeyK").unwrap().id()
        );
        assert_ne!(
            parse("Hyper+KeyK").unwrap().id(),
            parse("Control+Alt+Shift+KeyK").unwrap().id()
        );
    }

    #[test]
    fn nonsense_is_refused_with_a_message() {
        assert!(parse("Banana+").unwrap_err().contains("Banana+"));
    }
}
