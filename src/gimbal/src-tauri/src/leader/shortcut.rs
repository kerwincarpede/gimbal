//! The root shortcut: the activation route that works everywhere a global
//! shortcut can be registered, and the fallback where native interception
//! is unavailable (Wayland, or a denied permission).

use tauri::{AppHandle, Runtime};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutEvent, ShortcutState};

/// Shortcuts offered at first run. None is registered until the user picks
/// one, so Gimbal never reserves a key silently.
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
pub fn parse(text: &str) -> Result<Shortcut, String> {
    text.parse::<Shortcut>()
        .map_err(|_| format!("\"{text}\" is not a shortcut Gimbal can register."))
}

/// Replaces the registered root shortcut. When the new one cannot be
/// registered (another app owns it), the old one is registered again.
pub fn replace<R: Runtime>(
    app: &AppHandle<R>,
    old: Option<&str>,
    new: Option<&str>,
) -> Result<(), String> {
    let shortcuts = app.global_shortcut();
    let old = old.and_then(|o| parse(o).ok());
    if let Some(new) = new {
        // Checked before anything changes.
        parse(new)?;
    }
    if let Some(old) = old {
        let _ = shortcuts.unregister(old);
    }
    let Some(new) = new else { return Ok(()) };
    shortcuts.register(parse(new)?).map_err(|e| {
        if let Some(old) = old {
            let _ = shortcuts.register(old);
        }
        format!(
            "Could not use {new}: another app may already use it. Choose another shortcut. ({e})"
        )
    })
}

/// The plugin's handler: opens the root menu when the shortcut is pressed.
pub fn on_shortcut<R: Runtime>(app: &AppHandle<R>, _shortcut: &Shortcut, event: ShortcutEvent) {
    if event.state() == ShortcutState::Pressed {
        super::activate(app);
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
    fn nonsense_is_refused_with_a_message() {
        assert!(parse("Banana+").unwrap_err().contains("Banana+"));
    }
}
