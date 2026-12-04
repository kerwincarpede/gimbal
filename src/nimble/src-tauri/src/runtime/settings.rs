//! Nimble's own settings, in `settings.toml`: the text size, theme, menu,
//! Hyper key, update channel, Start at login, autosave, focus highlight, the
//! keyboard Leader Cuts draws and each Workspace's preferred display on this
//! setup. Every setting is optional; a missing one is the feature's default.
//!
//! Earlier releases kept the settings that belonged to one computer in
//! `computers.toml`. [`absorb_computers`] copies this computer's entry into
//! `settings.toml` once and leaves the old file alone.

use std::collections::BTreeSet;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::config::{self, ConfigError, ConfigStore};

/// The namespace holding the settings, in `settings.toml`.
pub const SETTINGS: &str = "settings";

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
    /// Whether to show the Workspace bar.
    pub bar: Option<crate::bar::settings::BarSettings>,
    /// AI usage providers, check interval and display.
    pub ai_usage: Option<crate::bar::ai_usage::AiUsageSettings>,
    /// The keyboard Leader Cuts draws.
    pub keyboard: Option<String>,
    /// The display each workspace prefers, by workspace name.
    #[serde(rename = "workspaceDisplays", alias = "deskDisplays")]
    pub desk_displays: Option<std::collections::BTreeMap<String, String>>,
}

/// The keys of `settings.toml`, as Nimble reads them.
const KEYS: [&str; 12] = [
    "textScale",
    "theme",
    "menu",
    "hyper",
    "updateChannel",
    "startAtLogin",
    "autosave",
    "highlight",
    "bar",
    "aiUsage",
    "keyboard",
    "deskDisplays",
];

/// Whether `value` reads as `settings.toml`.
pub fn check_settings(value: &Value) -> Result<(), String> {
    serde_json::from_value::<SharedSettings>(value.clone())
        .map(|_| ())
        .map_err(|e| format!("A setting is not valid: {e}"))
}

/// One namespace as its file holds it, or its last good copy when the file
/// is broken; an unreadable file counts as empty.
fn namespace(store: &ConfigStore) -> Map<String, Value> {
    match store.read_namespace(SETTINGS) {
        Ok(Some(Value::Object(fields))) => fields,
        _ => Map::new(),
    }
}

/// The setting `key`. `None` means the feature's default.
pub fn resolve(store: &ConfigStore, key: &str) -> Option<Value> {
    namespace(store).remove(key)
}

/// Saves the setting `key` to `settings.toml`. Returns the configuration's
/// revision.
pub fn save(store: &ConfigStore, key: &str, value: Value) -> Result<String, ConfigError> {
    store.modify_namespace(SETTINGS, |current| {
        let mut settings = match current.take() {
            Some(Value::Object(fields)) => fields,
            _ => Map::new(),
        };
        settings.insert(key.to_owned(), value);
        *current = Some(Value::Object(settings));
    })
}

const COMPUTERS_FILE: &str = "computers";
/// Where this computer's earlier name was kept, beside `config-location.json`.
const COMPUTER_FILE: &str = "computer.json";
/// Which folders already had this computer's entry copied, in the app's data
/// folder.
const MERGED: &str = "computers-merged-v1.json";

#[derive(Default, Serialize, Deserialize)]
struct Merged {
    #[serde(default)]
    folders: BTreeSet<String>,
}

#[derive(Deserialize)]
struct EarlierName {
    name: String,
}

/// The name this computer's entry had in `computers.toml`: the one chosen in
/// an earlier release's Settings, or its host name.
fn earlier_name(app_config: &Path) -> String {
    std::fs::read(app_config.join(COMPUTER_FILE))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<EarlierName>(&bytes).ok())
        .map(|computer| computer.name.trim().to_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| {
            let host = gethostname::gethostname()
                .to_string_lossy()
                .trim()
                .to_owned();
            if host.is_empty() {
                "this-computer".into()
            } else {
                host
            }
        })
}

/// Copies this computer's entry from an earlier release's `computers.toml`
/// into `settings.toml`, once for each folder, so nothing it kept there is
/// lost. Its values win over `settings.toml`'s, as they did on this
/// computer. The old file is left as it is and no longer read. `data` is
/// this computer's own data folder, which remembers the folders done.
pub fn absorb_computers(
    store: &ConfigStore,
    app_config: &Path,
    data: &Path,
) -> Result<(), ConfigError> {
    let key = store.folder().display().to_string();
    let record = data.join(MERGED);
    let mut merged: Merged = std::fs::read(&record)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    if merged.folders.contains(&key) {
        return Ok(());
    }
    let text = match std::fs::read_to_string(store.file(COMPUTERS_FILE)) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(ConfigError::Io(error.to_string())),
    };
    let earlier = text
        .parse::<toml::Table>()
        .map_err(|error| ConfigError::Invalid(format!("computers.toml is not valid: {error}")))?;
    let mut own = Map::new();
    if let Some(entry) = earlier
        .get(&earlier_name(app_config))
        .and_then(toml::Value::as_table)
    {
        for (field, value) in entry {
            let field = if field == "workspaceDisplays" {
                "deskDisplays"
            } else {
                field
            };
            if KEYS.contains(&field)
                && let Ok(value) = serde_json::to_value(value)
            {
                own.insert(field.to_owned(), value);
            }
        }
    }
    if !own.is_empty() {
        check_settings(&Value::Object(own.clone())).map_err(ConfigError::Invalid)?;
        store.modify_namespace(SETTINGS, |current| {
            let mut settings = match current.take() {
                Some(Value::Object(fields)) => fields,
                _ => Map::new(),
            };
            settings.extend(own);
            *current = Some(Value::Object(settings));
        })?;
    }
    merged.folders.insert(key);
    config::write_atomic(
        &record,
        &serde_json::to_vec(&merged).expect("the record serialises"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_setting_is_saved_to_settings_toml_and_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(dir.path());
        assert_eq!(resolve(&store, "textScale"), None);
        save(&store, "textScale", json!(110)).unwrap();
        save(&store, "keyboard", json!("iso")).unwrap();
        assert_eq!(resolve(&store, "textScale"), Some(json!(110)));
        assert_eq!(resolve(&store, "keyboard"), Some(json!("iso")));
        assert!(!dir.path().join("computers.toml").exists());
    }

    #[test]
    fn a_broken_file_falls_back_to_its_last_good_copy() {
        let dir = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(dir.path());
        save(&store, "textScale", json!(110)).unwrap();
        std::fs::write(dir.path().join("settings.toml"), "textScale = ").unwrap();
        assert_eq!(resolve(&store, "textScale"), Some(json!(110)));
        // Without a last good copy, the broken file counts as empty.
        std::fs::remove_file(dir.path().join("settings.last-good.toml")).unwrap();
        assert_eq!(resolve(&store, "textScale"), None);
        // A broken file is refused, not overwritten.
        assert!(save(&store, "keyboard", json!("ansi")).is_err());
        assert_eq!(
            std::fs::read_to_string(dir.path().join("settings.toml")).unwrap(),
            "textScale = "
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
                    save(&store, &format!("k{i}"), json!(i)).unwrap();
                })
            })
            .collect();
        for thread in threads {
            thread.join().unwrap();
        }
        for i in 0..8 {
            assert_eq!(resolve(&store, &format!("k{i}")), Some(json!(i)));
        }
    }

    #[test]
    fn settings_are_checked_by_type() {
        assert!(check_settings(&json!({"textScale": 110, "updateChannel": "edge"})).is_ok());
        assert!(check_settings(&json!({"hyper": 3})).is_err());
        assert!(check_settings(&json!({"theme": "dark"})).is_ok());
        assert!(check_settings(&json!({"theme": "neon"})).is_err());
        assert!(check_settings(&json!({"updateChannel": "nightly"})).is_err());
        assert!(check_settings(&json!({"keyboard": "iso"})).is_ok());
        assert!(check_settings(&json!({"keyboard": 3})).is_err());
        assert!(check_settings(&json!({"deskDisplays": {"Code": "DELL"}})).is_ok());
        assert!(check_settings(&json!({"workspaceDisplays": {"Code": "DELL"}})).is_ok());
        assert!(check_settings(&json!({"deskDisplays": 1})).is_err());
        assert!(check_settings(&json!({"highlight": {"enabled": true, "mark": "aura"}})).is_ok());
        assert!(check_settings(&json!({"highlight": {"mark": "neon"}})).is_err());
        assert!(check_settings(&json!({"highlight": {"dimOthers": "lots"}})).is_err());
        assert!(check_settings(&json!({"highlight": {"roundness": "auto"}})).is_ok());
        assert!(check_settings(&json!({"highlight": {"roundness": 12}})).is_ok());
        assert!(check_settings(&json!({"highlight": {"enabled": true, "width": 2}})).is_ok());
    }

    #[test]
    fn this_computers_earlier_entry_moves_into_settings_once() {
        let config = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(dir.path());
        std::fs::write(
            config.path().join(COMPUTER_FILE),
            r#"{"name": "Work laptop"}"#,
        )
        .unwrap();
        save(&store, "textScale", json!(100)).unwrap();
        save(&store, "theme", json!("dark")).unwrap();
        let old = "version = 1\n\n[\"Work laptop\"]\nkeyboard = \"iso\"\ntextScale = 120\nworkspaceDisplays = { Code = \"DELL\" }\nunknown = 1\n\n[Other]\nkeyboard = \"ansi\"\n";
        std::fs::write(dir.path().join("computers.toml"), old).unwrap();
        absorb_computers(&store, config.path(), data.path()).unwrap();
        assert_eq!(resolve(&store, "keyboard"), Some(json!("iso")));
        assert_eq!(resolve(&store, "textScale"), Some(json!(120)));
        assert_eq!(resolve(&store, "theme"), Some(json!("dark")));
        assert_eq!(
            resolve(&store, "deskDisplays"),
            Some(json!({"Code": "DELL"}))
        );
        assert_eq!(resolve(&store, "unknown"), None);
        // The old file stays, and a later change is not undone by a restart.
        assert_eq!(
            std::fs::read_to_string(dir.path().join("computers.toml")).unwrap(),
            old
        );
        save(&store, "keyboard", json!("macbook")).unwrap();
        absorb_computers(&store, config.path(), data.path()).unwrap();
        assert_eq!(resolve(&store, "keyboard"), Some(json!("macbook")));
    }

    #[test]
    fn nothing_moves_without_an_earlier_file_or_entry() {
        let config = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(dir.path());
        absorb_computers(&store, config.path(), data.path()).unwrap();
        assert!(!dir.path().join("settings.toml").exists());
        assert!(!data.path().join(MERGED).exists());
        std::fs::write(
            dir.path().join("computers.toml"),
            "version = 1\n\n[Other]\nkeyboard = \"ansi\"\n",
        )
        .unwrap();
        absorb_computers(&store, config.path(), data.path()).unwrap();
        assert!(!dir.path().join("settings.toml").exists());
        assert!(data.path().join(MERGED).exists());
    }

    #[test]
    fn a_broken_earlier_file_or_entry_is_reported_and_tried_again() {
        let config = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(dir.path());
        std::fs::write(dir.path().join("computers.toml"), "broken = ").unwrap();
        assert!(absorb_computers(&store, config.path(), data.path()).is_err());
        let name = earlier_name(config.path());
        std::fs::write(
            dir.path().join("computers.toml"),
            format!("version = 1\n\n[\"{name}\"]\nkeyboard = 3\n"),
        )
        .unwrap();
        assert!(absorb_computers(&store, config.path(), data.path()).is_err());
        assert!(!data.path().join(MERGED).exists());
        assert!(!dir.path().join("settings.toml").exists());
    }

    #[test]
    fn an_unnamed_computer_uses_its_host_name() {
        let config = tempfile::tempdir().unwrap();
        assert!(!earlier_name(config.path()).is_empty());
        std::fs::write(config.path().join(COMPUTER_FILE), r#"{"name": " "}"#).unwrap();
        assert!(!earlier_name(config.path()).trim().is_empty());
    }
}
