//! Nimble's own settings, shared by every computer that uses the folder,
//! with per-computer overrides.
//!
//! Each setting resolves as this computer's override in `computers.toml`,
//! then `settings.toml`, then the feature's default. A save goes to this
//! computer's override when it has one for that setting, and to
//! `settings.toml` otherwise. Some settings, such as the keyboard, always
//! belong to one computer and are saved only as overrides. A computer is
//! named by its host name until it is renamed in Settings, General; its
//! entry in `computers.toml` appears with its first override.

use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::config::{self, ConfigError, ConfigStore};

/// The namespace holding the shared settings, in `settings.toml`.
pub const SETTINGS: &str = "settings";
/// The namespace holding each computer's overrides, in `computers.toml`.
pub const COMPUTERS: &str = "computers";
/// Where this computer's name is kept, beside `config-location.json`.
pub const COMPUTER_FILE: &str = "computer.json";

/// The settings `settings.toml` may hold, for its schema and for checking
/// it. Every field is optional: a missing one is the feature's default.
#[derive(Debug, Default, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SharedSettings {
    /// The text size, as a percentage from 85 to 130.
    pub text_scale: Option<u8>,
    /// Light, dark, or following the computer (`system`).
    pub theme: Option<crate::appearance::Theme>,
    /// How the leader menu looks.
    pub menu: Option<crate::leader::menu::MenuSettings>,
    /// The Hyper key.
    pub hyper: Option<crate::leader::hyper::HyperConfig>,
    /// Which releases Nimble updates to.
    pub update_channel: Option<crate::update::UpdateChannel>,
    /// Whether Nimble starts at login.
    pub start_at_login: Option<bool>,
    /// Whether Leader Cuts saves each change on its own.
    pub autosave: Option<bool>,
    /// How the focused window is marked.
    pub highlight: Option<crate::highlight::HighlightSettings>,
}

/// One computer's entry in `computers.toml`: any shared setting, plus the
/// ones that always belong to one computer.
#[derive(Debug, Default, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ComputerSettings {
    #[serde(flatten)]
    pub shared: SharedSettings,
    /// The keyboard Leader Cuts draws.
    pub keyboard: Option<String>,
    /// The display each workspace prefers on this computer, by workspace name.
    #[serde(rename = "workspaceDisplays", alias = "deskDisplays")]
    pub desk_displays: Option<std::collections::BTreeMap<String, String>>,
}

/// Whether `value` reads as `settings.toml`.
pub fn check_settings(value: &Value) -> Result<(), String> {
    serde_json::from_value::<SharedSettings>(value.clone())
        .map(|_| ())
        .map_err(|e| format!("A setting is not valid: {e}"))
}

/// Whether `value` reads as `computers.toml`: a table per computer.
pub fn check_computers(value: &Value) -> Result<(), String> {
    serde_json::from_value::<std::collections::BTreeMap<String, ComputerSettings>>(value.clone())
        .map(|_| ())
        .map_err(|e| format!("A computer's setting is not valid: {e}"))
}

#[derive(Debug, Serialize, Deserialize)]
struct Computer {
    name: String,
}

/// This computer's host name, or `"this-computer"` when it has none.
pub fn host_name() -> String {
    let name = gethostname::gethostname()
        .to_string_lossy()
        .trim()
        .to_owned();
    if name.is_empty() {
        "this-computer".into()
    } else {
        name
    }
}

/// This computer's name: the one chosen in Settings, or its host name.
pub fn computer_name(app_config: &Path) -> String {
    std::fs::read(app_config.join(COMPUTER_FILE))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Computer>(&bytes).ok())
        .map(|computer| computer.name.trim().to_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(host_name)
}

/// Renames this computer, moving its overrides in `computers.toml` to the
/// new name.
pub fn rename_computer(
    app_config: &Path,
    store: &ConfigStore,
    name: &str,
) -> Result<String, ConfigError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(ConfigError::Invalid("A computer needs a name.".into()));
    }
    let old = computer_name(app_config);
    if old != name && store.read_namespace(COMPUTERS)?.is_some() {
        store.modify_namespace(COMPUTERS, |value| {
            if let Some(Value::Object(computers)) = value
                && let Some(Value::Object(moved)) = computers.remove(&old)
            {
                // A name that already has overrides keeps them; this
                // computer's own win where both set the same one.
                let entry = computers
                    .entry(name.to_owned())
                    .or_insert_with(|| Value::Object(Map::new()));
                if !entry.is_object() {
                    *entry = Value::Object(Map::new());
                }
                if let Some(fields) = entry.as_object_mut() {
                    fields.extend(moved);
                }
            }
        })?;
    }
    let bytes = serde_json::to_vec(&Computer {
        name: name.to_owned(),
    })
    .map_err(|e| ConfigError::Invalid(e.to_string()))?;
    config::write_atomic(&app_config.join(COMPUTER_FILE), &bytes)?;
    Ok(name.to_owned())
}

/// One namespace as its file holds it, or its last good copy when the file
/// is broken; an unreadable file counts as empty, so the other file still
/// applies.
fn namespace(store: &ConfigStore, name: &str) -> Map<String, Value> {
    match store.read_namespace(name) {
        Ok(Some(Value::Object(fields))) => fields,
        _ => Map::new(),
    }
}

fn overrides(store: &ConfigStore, computer: &str) -> Map<String, Value> {
    match namespace(store, COMPUTERS).remove(computer) {
        Some(Value::Object(fields)) => fields,
        _ => Map::new(),
    }
}

fn override_key(key: &str) -> &str {
    match key {
        "workspaceDisplays" => "deskDisplays",
        _ => key,
    }
}

/// `computer`'s own override for `key`, if any.
pub fn own(store: &ConfigStore, computer: &str, key: &str) -> Option<Value> {
    overrides(store, computer).remove(override_key(key))
}

/// The setting `key` for `computer`: its override, then the shared value.
/// `None` means the feature's default. Each file is read on its own, so a
/// broken one never hides the other.
pub fn resolve(store: &ConfigStore, computer: &str, key: &str) -> Option<Value> {
    own(store, computer, key).or_else(|| namespace(store, SETTINGS).remove(key))
}

/// Whether `computer` overrides `key`.
pub fn overridden(store: &ConfigStore, computer: &str, key: &str) -> bool {
    overrides(store, computer).contains_key(override_key(key))
}

/// Saves the setting `key`: to `computer`'s override when it has one,
/// otherwise to `settings.toml`. Returns the configuration's revision.
pub fn save(
    store: &ConfigStore,
    computer: &str,
    key: &str,
    value: Value,
) -> Result<String, ConfigError> {
    if overridden(store, computer, key) {
        return save_override(store, computer, key, value);
    }
    store.modify_namespace(SETTINGS, |current| {
        let mut settings = match current.take() {
            Some(Value::Object(fields)) => fields,
            _ => Map::new(),
        };
        settings.insert(key.to_owned(), value);
        *current = Some(Value::Object(settings));
    })
}

/// Saves `key` as `computer`'s own override, adding its entry to
/// `computers.toml` if this is its first.
pub fn save_override(
    store: &ConfigStore,
    computer: &str,
    key: &str,
    value: Value,
) -> Result<String, ConfigError> {
    store.modify_namespace(COMPUTERS, |current| {
        let mut computers = match current.take() {
            Some(Value::Object(fields)) => fields,
            _ => Map::new(),
        };
        let entry = computers
            .entry(computer.to_owned())
            .or_insert_with(|| Value::Object(Map::new()));
        if !entry.is_object() {
            *entry = Value::Object(Map::new());
        }
        if let Some(fields) = entry.as_object_mut() {
            fields.insert(override_key(key).to_owned(), value);
        }
        *current = Some(Value::Object(computers));
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_setting_resolves_override_then_shared_then_default() {
        let dir = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(dir.path());
        assert_eq!(resolve(&store, "mac", "textScale"), None);
        save(&store, "mac", "textScale", json!(110)).unwrap();
        assert_eq!(resolve(&store, "mac", "textScale"), Some(json!(110)));
        assert_eq!(resolve(&store, "pc", "textScale"), Some(json!(110)));
        assert!(!dir.path().join("computers.toml").exists());
        save_override(&store, "pc", "textScale", json!(125)).unwrap();
        assert_eq!(resolve(&store, "pc", "textScale"), Some(json!(125)));
        assert_eq!(resolve(&store, "mac", "textScale"), Some(json!(110)));
        // A computer with an override keeps saving there.
        save(&store, "pc", "textScale", json!(130)).unwrap();
        assert_eq!(resolve(&store, "pc", "textScale"), Some(json!(130)));
        assert_eq!(resolve(&store, "mac", "textScale"), Some(json!(110)));
        let text = std::fs::read_to_string(dir.path().join("computers.toml")).unwrap();
        assert!(text.contains("[pc]"), "{text}");
    }

    #[test]
    fn a_broken_file_falls_back_to_its_last_good_copy_and_never_hides_the_other() {
        let dir = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(dir.path());
        save(&store, "mac", "textScale", json!(110)).unwrap();
        save_override(&store, "mac", "keyboard", json!("iso")).unwrap();
        std::fs::write(dir.path().join("computers.toml"), "broken = ").unwrap();
        assert_eq!(resolve(&store, "mac", "textScale"), Some(json!(110)));
        assert_eq!(resolve(&store, "mac", "keyboard"), Some(json!("iso")));
        std::fs::write(dir.path().join("settings.toml"), "textScale = ").unwrap();
        assert_eq!(resolve(&store, "mac", "textScale"), Some(json!(110)));
        // Without a last good copy, the broken file counts as empty.
        std::fs::remove_file(dir.path().join("computers.last-good.toml")).unwrap();
        assert_eq!(resolve(&store, "mac", "keyboard"), None);
        assert_eq!(resolve(&store, "mac", "textScale"), Some(json!(110)));
        // A broken file is refused, not overwritten.
        assert!(save_override(&store, "mac", "keyboard", json!("ansi")).is_err());
        assert_eq!(
            std::fs::read_to_string(dir.path().join("computers.toml")).unwrap(),
            "broken = "
        );
    }

    #[test]
    fn saves_made_at_once_are_all_kept() {
        let dir = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(dir.path());
        let threads: Vec<_> = (0..8)
            .map(|i| {
                let store = store.clone();
                std::thread::spawn(move || {
                    save(&store, "mac", &format!("k{i}"), json!(i)).unwrap();
                    save_override(&store, &format!("pc{i}"), "keyboard", json!(i)).unwrap();
                })
            })
            .collect();
        for thread in threads {
            thread.join().unwrap();
        }
        for i in 0..8 {
            assert_eq!(resolve(&store, "mac", &format!("k{i}")), Some(json!(i)));
            assert_eq!(own(&store, &format!("pc{i}"), "keyboard"), Some(json!(i)));
        }
    }

    #[test]
    fn settings_and_overrides_are_checked_by_type() {
        assert!(check_settings(&json!({"textScale": 110, "updateChannel": "edge"})).is_ok());
        assert!(check_settings(&json!({"hyper": 3})).is_err());
        assert!(check_settings(&json!({"theme": "dark"})).is_ok());
        assert!(check_settings(&json!({"theme": "neon"})).is_err());
        assert!(check_settings(&json!({"updateChannel": "nightly"})).is_err());
        assert!(check_computers(&json!({"mac": {"keyboard": "iso", "textScale": 120}})).is_ok());
        assert!(check_computers(&json!({"mac": {"deskDisplays": 1}})).is_err());
        assert!(check_computers(&json!({"mac": 1})).is_err());
        assert!(check_settings(&json!({"highlight": {"enabled": true, "mark": "aura"}})).is_ok());
        assert!(check_settings(&json!({"highlight": {"mark": "neon"}})).is_err());
        assert!(check_settings(&json!({"highlight": {"dimOthers": "lots"}})).is_err());
        assert!(check_settings(&json!({"highlight": {"roundness": "auto"}})).is_ok());
        assert!(check_settings(&json!({"highlight": {"roundness": 12}})).is_ok());
        assert!(
            check_computers(&json!({"mac": {"highlight": {"enabled": true, "width": 2}}})).is_ok()
        );
    }

    #[test]
    fn renaming_onto_a_name_with_overrides_merges_them() {
        let config = tempfile::tempdir().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(dir.path());
        let first = computer_name(config.path());
        save_override(&store, &first, "keyboard", json!("iso")).unwrap();
        save_override(&store, &first, "textScale", json!(110)).unwrap();
        save_override(&store, "Work laptop", "textScale", json!(130)).unwrap();
        save_override(
            &store,
            "Work laptop",
            "deskDisplays",
            json!({"Code": "DELL"}),
        )
        .unwrap();
        rename_computer(config.path(), &store, "Work laptop").unwrap();
        assert_eq!(own(&store, "Work laptop", "keyboard"), Some(json!("iso")));
        assert_eq!(own(&store, "Work laptop", "textScale"), Some(json!(110)));
        assert_eq!(
            own(&store, "Work laptop", "deskDisplays"),
            Some(json!({"Code": "DELL"}))
        );
        assert_eq!(own(&store, &first, "keyboard"), None);
    }

    #[test]
    fn renaming_a_computer_moves_its_overrides() {
        let config = tempfile::tempdir().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(dir.path());
        let first = computer_name(config.path());
        assert_eq!(first, host_name());
        save_override(&store, &first, "keyboard", json!("iso")).unwrap();
        rename_computer(config.path(), &store, "Work laptop").unwrap();
        assert_eq!(computer_name(config.path()), "Work laptop");
        assert_eq!(
            resolve(&store, "Work laptop", "keyboard"),
            Some(json!("iso"))
        );
        assert!(rename_computer(config.path(), &store, " ").is_err());
    }
}
