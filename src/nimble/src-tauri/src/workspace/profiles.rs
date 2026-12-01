//! Workspace's part of the shared configuration document.

use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::runtime::{
    action::{Action, CommandSpec},
    config::ConfigStore,
};

use super::layout::{self, SavedLayout};

const NAMESPACE: &str = "workspace";

/// Mirrors `Profile` in `src/workspace/api.ts`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize, schemars::JsonSchema)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub items: Vec<Action>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layouts: Vec<SavedLayout>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        rename = "waylandCommand"
    )]
    pub wayland_command: Option<CommandSpec>,
    /// The plate colour, 1 to 6, so the profile is recognisable in lists
    /// and leader menus.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<i64>,
    /// The plate shape, one of [`GLYPHS`], so colour is never the only cue.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub glyph: Option<String>,
}

/// The glyph shapes a profile can show. Mirrors `GlyphShape` in
/// `src/workspace/api.ts`.
pub const GLYPHS: &[&str] = &["ring", "square", "tri", "diamond", "bars", "cross"];

/// Mirrors `WorkspaceConfig` in `src/workspace/api.ts`.
#[derive(Debug, Default, Deserialize, Serialize, schemars::JsonSchema)]
pub struct WorkspaceConfig {
    #[serde(default)]
    pub profiles: Vec<Profile>,
}

/// Mirrors `WorkspaceSnapshot` in `src/workspace/api.ts`.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct WorkspaceSnapshot {
    pub(super) folder: String,
    pub(super) revision: String,
    pub(super) recovered_from: Option<String>,
    pub(super) config: WorkspaceConfig,
    pub(super) profile_errors: BTreeMap<String, String>,
}

impl WorkspaceConfig {
    fn validate_structure(&self) -> Result<(), String> {
        let mut ids = HashSet::new();
        let mut names = HashSet::new();
        for profile in &self.profiles {
            let name = profile.name.trim();
            if name.is_empty() {
                return Err("Enter a profile name.".into());
            }
            if !names.insert(name.to_lowercase()) {
                return Err(format!("A profile named {name} already exists."));
            }
            if profile.id.trim().is_empty() || !ids.insert(&profile.id) {
                return Err("Each profile needs a unique ID.".into());
            }
        }
        Ok(())
    }
}

impl Profile {
    fn validate_items(&self) -> Result<(), String> {
        if self.color.is_some_and(|color| !(1..=6).contains(&color)) {
            return Err("Choose one of the six colours.".into());
        }
        if self
            .glyph
            .as_deref()
            .is_some_and(|glyph| !GLYPHS.contains(&glyph))
        {
            return Err("Choose one of the glyph shapes.".into());
        }
        let mut ids = HashSet::new();
        for item in &self.items {
            if !ids.insert(&item.id) {
                return Err(format!("Each item in {} needs a unique ID.", self.name));
            }
            item.validate().map_err(|error| error.to_string())?;
        }
        layout::validate(self)
    }
}

impl WorkspaceConfig {
    fn profile_errors(&self) -> BTreeMap<String, String> {
        self.profiles
            .iter()
            .filter_map(|profile| {
                profile
                    .validate_items()
                    .err()
                    .map(|error| (profile.id.clone(), error))
            })
            .collect()
    }
}

/// Whether `value` reads as workspace profiles with unique IDs and names.
pub(super) fn check_namespace(value: &serde_json::Value) -> Result<(), String> {
    serde_json::from_value::<WorkspaceConfig>(value.clone())
        .map_err(|error| format!("Workspace profiles could not be read. {error}"))?
        .validate_structure()
}

pub(super) fn load(store: &ConfigStore) -> Result<WorkspaceSnapshot, String> {
    let snapshot = store.load().map_err(|error| error.to_string())?;
    let config = snapshot
        .document
        .namespaces
        .get(NAMESPACE)
        .cloned()
        .map(serde_json::from_value::<WorkspaceConfig>)
        .transpose()
        .map_err(|error| format!("Workspace profiles could not be read. {error}"))?
        .unwrap_or_default();
    // IDs must resolve to a single stored profile and render as stable keys.
    config.validate_structure()?;
    let profile_errors = config.profile_errors();
    Ok(WorkspaceSnapshot {
        folder: snapshot.folder,
        revision: snapshot.revision,
        recovered_from: snapshot.recovered_from,
        config,
        profile_errors,
    })
}

pub(super) fn save(
    store: &ConfigStore,
    config: WorkspaceConfig,
    folder: String,
    based_on: &str,
) -> Result<WorkspaceSnapshot, String> {
    if store.folder().to_string_lossy() != folder {
        return Err(
            "The configuration folder changed. Reload workspace profiles before saving.".into(),
        );
    }
    config.validate_structure()?;
    let profile_errors = config.profile_errors();
    if !profile_errors.is_empty() {
        // Preserve unchanged damaged profiles so each can be repaired or removed
        // independently, without accepting new invalid actions from the page.
        let previous = load(store)?.config;
        for profile in &config.profiles {
            if let Some(error) = profile_errors.get(&profile.id)
                && !previous.profiles.contains(profile)
            {
                return Err(error.clone());
            }
        }
    }
    let value = serde_json::to_value(&config).map_err(|error| error.to_string())?;
    let revision = store
        .save_namespace(NAMESPACE, value, based_on)
        .map_err(|error| error.to_string())?;
    Ok(WorkspaceSnapshot {
        folder,
        revision,
        recovered_from: None,
        config,
        profile_errors,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::action::{PlatformTargets, Target};
    use serde_json::json;

    fn config() -> WorkspaceConfig {
        WorkspaceConfig {
            profiles: vec![Profile {
                id: "work".into(),
                name: "Work".into(),
                layouts: Vec::new(),
                wayland_command: None,
                color: None,
                glyph: None,
                items: vec![Action {
                    id: "site".into(),
                    label: "Docs".into(),
                    targets: PlatformTargets {
                        linux: Target::Url {
                            url: "https://example.com".into(),
                        },
                        ..PlatformTargets::default()
                    },
                }],
            }],
        }
    }

    #[test]
    fn profiles_round_trip_alongside_other_namespaces() {
        let home = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(home.path());
        let empty = load(&store).unwrap();
        assert!(empty.config.profiles.is_empty());
        let revision = store
            .save_namespace("leader", json!({ "items": [] }), &empty.revision)
            .unwrap();
        let saved = save(&store, config(), empty.folder, &revision).unwrap();
        let reloaded = load(&store).unwrap();
        assert_eq!(saved.revision, reloaded.revision);
        assert_eq!(reloaded.config.profiles[0].name, "Work");
        assert_eq!(
            reloaded.config.profiles[0].items[0].targets,
            config().profiles[0].items[0].targets
        );
        assert_eq!(
            store.load().unwrap().document.namespaces["leader"],
            json!({ "items": [] })
        );
    }

    #[test]
    fn stale_revisions_and_folder_changes_refuse_to_overwrite() {
        let home = tempfile::tempdir().unwrap();
        let relocated = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(home.path());
        let empty = load(&store).unwrap();
        save(&store, config(), empty.folder.clone(), &empty.revision).unwrap();
        assert!(
            save(
                &store,
                WorkspaceConfig::default(),
                empty.folder.clone(),
                &empty.revision
            )
            .is_err()
        );
        assert!(
            save(
                &ConfigStore::new(relocated.path()),
                config(),
                empty.folder,
                &empty.revision
            )
            .is_err()
        );
        assert_eq!(load(&store).unwrap().config.profiles[0].name, "Work");
    }

    #[test]
    fn invalid_items_can_be_repaired_without_hiding_other_profiles() {
        let home = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(home.path());
        let mut imported = config();
        let mut broken = imported.profiles[0].clone();
        broken.id = "broken".into();
        broken.name = "Broken".into();
        broken.items[0].targets.linux = Target::Url {
            url: "example.com".into(),
        };
        imported.profiles.push(broken);
        store
            .save_namespace(NAMESPACE, serde_json::to_value(imported).unwrap(), "none")
            .unwrap();
        let mut loaded = load(&store).unwrap();
        assert!(!loaded.profile_errors.contains_key("work"));
        assert!(loaded.profile_errors.contains_key("broken"));
        loaded.config.profiles[0].name = "Renamed".into();
        let mut saved = save(&store, loaded.config, loaded.folder, &loaded.revision).unwrap();
        assert!(saved.profile_errors.contains_key("broken"));
        saved.config.profiles[1].items[0].targets.linux = Target::Url {
            url: "https://example.com".into(),
        };
        let repaired = save(&store, saved.config, saved.folder, &saved.revision).unwrap();
        assert!(repaired.profile_errors.is_empty());
    }

    #[test]
    fn profile_names_and_ids_are_unique_and_items_are_valid() {
        let mut next = config();
        let mut duplicate = next.profiles[0].clone();
        duplicate.id = "elsewhere".into();
        duplicate.name = " work ".into();
        next.profiles.push(duplicate);
        assert!(
            next.validate_structure()
                .unwrap_err()
                .contains("already exists")
        );
        next.profiles[1].name = "Personal".into();
        next.profiles[1].id = "work".into();
        assert!(next.validate_structure().unwrap_err().contains("unique ID"));
        next.profiles.pop();
        next.profiles[0].items[0].targets.linux = Target::Url {
            url: "example.com".into(),
        };
        assert!(next.profiles[0].validate_items().is_err());
    }

    #[test]
    fn colours_and_glyphs_are_optional_and_checked_per_profile() {
        let home = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(home.path());
        store
            .save_namespace(
                NAMESPACE,
                json!({
                    "profiles": [
                        { "id": "a", "name": "A", "items": [], "color": 3, "glyph": "diamond" },
                        { "id": "b", "name": "B", "items": [], "color": 7 },
                        { "id": "c", "name": "C", "items": [], "glyph": "star" },
                        { "id": "d", "name": "D", "items": [], "color": null, "glyph": null }
                    ]
                }),
                "none",
            )
            .unwrap();
        let loaded = load(&store).unwrap();
        assert_eq!(loaded.config.profiles[0].color, Some(3));
        assert_eq!(loaded.config.profiles[0].glyph.as_deref(), Some("diamond"));
        assert!(!loaded.profile_errors.contains_key("a"));
        assert_eq!(loaded.profile_errors["b"], "Choose one of the six colours.");
        assert_eq!(
            loaded.profile_errors["c"],
            "Choose one of the glyph shapes."
        );
        assert!(!loaded.profile_errors.contains_key("d"));
        // Unset values stay out of the saved file.
        let saved = serde_json::to_value(&loaded.config.profiles[3]).unwrap();
        assert!(saved.get("color").is_none() && saved.get("glyph").is_none());
        let mut next = config();
        next.profiles[0].color = Some(0);
        assert!(save(&store, next, loaded.folder, &loaded.revision).is_err());
    }

    #[test]
    fn layouts_and_wayland_command_round_trip_and_default_when_omitted() {
        let home = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(home.path());
        store
            .save_namespace(
                NAMESPACE,
                json!({
                    "profiles": [{
                        "id": "legacy",
                        "name": "Legacy",
                        "items": []
                    }]
                }),
                "none",
            )
            .unwrap();
        let loaded = load(&store).unwrap();
        assert!(loaded.config.profiles[0].layouts.is_empty());
        assert!(loaded.config.profiles[0].wayland_command.is_none());
    }
}
