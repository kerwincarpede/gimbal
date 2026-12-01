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
    let mut computers = namespace(store, COMPUTERS)?;
    if old != name
        && let Some(overrides) = computers.remove(&old)
    {
        computers.insert(name.to_owned(), overrides);
        let based_on = store.current_revision()?;
        store.save_namespace(COMPUTERS, Value::Object(computers), &based_on)?;
    }
    let bytes = serde_json::to_vec(&Computer {
        name: name.to_owned(),
    })
    .map_err(|e| ConfigError::Invalid(e.to_string()))?;
    config::write_atomic(&app_config.join(COMPUTER_FILE), &bytes)?;
    Ok(name.to_owned())
}

fn namespace(store: &ConfigStore, name: &str) -> Result<Map<String, Value>, ConfigError> {
    Ok(match store.peek_namespace(name)? {
        Some(Value::Object(fields)) => fields,
        _ => Map::new(),
    })
}

fn overrides(store: &ConfigStore, computer: &str) -> Result<Map<String, Value>, ConfigError> {
    Ok(match namespace(store, COMPUTERS)?.remove(computer) {
        Some(Value::Object(fields)) => fields,
        _ => Map::new(),
    })
}

/// The setting `key` for `computer`: its override, then the shared value.
/// `None` means the feature's default.
pub fn resolve(store: &ConfigStore, computer: &str, key: &str) -> Option<Value> {
    if let Some(value) = overrides(store, computer).ok()?.remove(key) {
        return Some(value);
    }
    namespace(store, SETTINGS).ok()?.remove(key)
}

/// `computer`'s own override for `key`, if any.
pub fn own(store: &ConfigStore, computer: &str, key: &str) -> Option<Value> {
    overrides(store, computer).ok()?.remove(key)
}

/// Whether `computer` overrides `key`.
pub fn overridden(store: &ConfigStore, computer: &str, key: &str) -> bool {
    overrides(store, computer).is_ok_and(|o| o.contains_key(key))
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
    let mut settings = namespace(store, SETTINGS)?;
    settings.insert(key.to_owned(), value);
    let based_on = store.current_revision()?;
    store.save_namespace(SETTINGS, Value::Object(settings), &based_on)
}

/// Saves `key` as `computer`'s own override, adding its entry to
/// `computers.toml` if this is its first.
pub fn save_override(
    store: &ConfigStore,
    computer: &str,
    key: &str,
    value: Value,
) -> Result<String, ConfigError> {
    let mut computers = namespace(store, COMPUTERS)?;
    let entry = computers
        .entry(computer.to_owned())
        .or_insert_with(|| Value::Object(Map::new()));
    if !entry.is_object() {
        *entry = Value::Object(Map::new());
    }
    if let Some(fields) = entry.as_object_mut() {
        fields.insert(key.to_owned(), value);
    }
    let based_on = store.current_revision()?;
    store.save_namespace(COMPUTERS, Value::Object(computers), &based_on)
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
