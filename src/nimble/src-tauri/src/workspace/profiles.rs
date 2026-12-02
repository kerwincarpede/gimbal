//! Workspace's part of the shared configuration document.

use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::runtime::{
    action::{Action, CommandSpec, Target},
    config::{ConfigError, ConfigStore},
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
    /// The plate colour, 1 to 6, so the bench is recognisable in lists
    /// and leader menus.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<i64>,
    /// The plate shape, one of [`GLYPHS`], so colour is never the only cue.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub glyph: Option<String>,
    /// Named workspace (`[workspaces]` in `tiling.toml`) to switch to when this bench finishes.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        rename = "landingDesk",
        alias = "landingWorkspace"
    )]
    #[schemars(rename = "landingWorkspace")]
    pub landing_desk: Option<String>,
    /// Item IDs (folders, websites or commands) to run again on a warm bench switch.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        rename = "rerunOnSwitch"
    )]
    pub rerun_on_switch: Vec<String>,
}

/// The glyph shapes a bench can show. Mirrors `GlyphShape` in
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
                return Err("Enter a bench name.".into());
            }
            if !names.insert(name.to_lowercase()) {
                return Err(format!("A bench named {name} already exists."));
            }
            if profile.id.trim().is_empty() || !ids.insert(&profile.id) {
                return Err("Each bench needs a unique ID.".into());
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
        if self
            .landing_desk
            .as_deref()
            .is_some_and(|desk| desk.trim().is_empty())
        {
            return Err("Choose a landing workspace, or leave it unset.".into());
        }
        let mut rerun = HashSet::new();
        for id in &self.rerun_on_switch {
            if !rerun.insert(id) {
                return Err("List each rerun item at most once.".into());
            }
            let Some(item) = self.items.iter().find(|item| &item.id == id) else {
                return Err("Each rerun item must belong to this bench.".into());
            };
            let has_non_app = [
                &item.targets.windows,
                &item.targets.macos,
                &item.targets.linux,
            ]
            .into_iter()
            .any(|target| {
                matches!(
                    target,
                    Target::Folder { .. }
                        | Target::Url { .. }
                        | Target::Urls { .. }
                        | Target::Command { .. }
                )
            });
            if !has_non_app {
                return Err("Only folders, websites and commands can rerun on switch.".into());
            }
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

/// Whether `value` reads as benches with unique IDs and names.
pub(super) fn check_namespace(value: &serde_json::Value) -> Result<(), String> {
    serde_json::from_value::<WorkspaceConfig>(value.clone())
        .map_err(|error| format!("Benches could not be read. {error}"))?
        .validate_structure()
}

pub(super) fn load(store: &ConfigStore) -> Result<WorkspaceSnapshot, String> {
    let snapshot = store.load().map_err(|error| error.to_string())?;
    if let Some(error) = snapshot.bench_error {
        return Err(error);
    }
    let config = snapshot
        .document
        .namespaces
        .get(NAMESPACE)
        .cloned()
        .map(serde_json::from_value::<WorkspaceConfig>)
        .transpose()
        .map_err(|error| format!("Benches could not be read. {error}"))?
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
        return Err("The configuration folder changed. Reload benches before saving.".into());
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
        .update_namespace(NAMESPACE, based_on, |raw| preserve_unknown(raw, value))
        .map_err(|error| error.to_string())?;
    Ok(WorkspaceSnapshot {
        folder,
        revision,
        recovered_from: None,
        config,
        profile_errors,
    })
}

/// Applies the typed editor's changes to the raw configuration. Comparing
/// with the old typed projection distinguishes a deleted known property
/// from one this version of the editor never saw.
fn preserve_unknown(
    raw: Option<serde_json::Value>,
    edited: serde_json::Value,
) -> Result<serde_json::Value, ConfigError> {
    let Some(raw) = raw else { return Ok(edited) };
    let project = || {
        let typed = serde_json::from_value::<WorkspaceConfig>(raw.clone())?;
        serde_json::to_value(typed)
    };
    let previous = project().map_err(|error| ConfigError::Invalid(error.to_string()))?;
    Ok(apply_edits(&raw, &previous, edited))
}

fn apply_edits(
    raw: &serde_json::Value,
    previous: &serde_json::Value,
    edited: serde_json::Value,
) -> serde_json::Value {
    use serde_json::Value;
    if *previous == edited {
        return raw.clone();
    }
    match (raw, previous, edited) {
        (Value::Object(raw), Value::Object(previous), Value::Object(edited)) => {
            let mut result = raw.clone();
            for key in previous.keys().filter(|key| !edited.contains_key(*key)) {
                result.remove(key);
            }
            for (key, value) in edited {
                let old = previous.get(&key);
                if old != Some(&value) {
                    let value = match (raw.get(&key), old) {
                        (Some(raw), Some(old)) => apply_edits(raw, old, value),
                        _ => value,
                    };
                    result.insert(key, value);
                }
            }
            Value::Object(result)
        }
        (Value::Array(raw), Value::Array(previous), Value::Array(edited)) => Value::Array(
            edited
                .into_iter()
                .map(|entry| {
                    let old = previous.iter().position(|old| same_entry(&entry, old));
                    match old.and_then(|i| raw.get(i).zip(previous.get(i))) {
                        Some((raw, previous)) => apply_edits(raw, previous, entry),
                        None => entry,
                    }
                })
                .collect(),
        ),
        (_, _, edited) => edited,
    }
}

fn same_entry(entry: &serde_json::Value, old: &serde_json::Value) -> bool {
    if let Some(id) = entry.get("id") {
        return old.get("id") == Some(id);
    }
    fn topology(value: &serde_json::Value) -> Option<std::collections::BTreeSet<&str>> {
        value
            .get("displays")?
            .as_array()?
            .iter()
            .map(serde_json::Value::as_str)
            .collect()
    }
    entry
        .get("platform")
        .is_some_and(|platform| old.get("platform") == Some(platform))
        && topology(entry).is_some_and(|displays| topology(old).as_ref() == Some(&displays))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::action::{PlatformTargets, Target};
    use serde_json::json;

    #[test]
    fn editing_a_bench_keeps_existing_targets_spelling_comments_and_unknown_fields() {
        let (dir, store) = {
            let dir = tempfile::tempdir().unwrap();
            let store = ConfigStore::new(dir.path());
            (dir, store)
        };
        let legacy = include_str!("../../tests/fixtures/workspace-names/v1/workspaces.toml");
        let canonical = legacy
            .replace("landingDesk", "landingWorkspace")
            .replace("desk =", "workspace =");
        for (file, text, landing, slot) in [
            ("workspaces.toml", legacy, "landingDesk", "desk"),
            (
                "benches.toml",
                canonical.as_str(),
                "landingWorkspace",
                "workspace",
            ),
        ] {
            let path = dir.path().join(file);
            std::fs::write(&path, text).unwrap();
            let mut before = load(&store).unwrap();
            assert!(
                before.profile_errors.is_empty(),
                "{:?}",
                before.profile_errors
            );
            let profile = &mut before.config.profiles[0];
            assert_eq!(profile.landing_desk.as_deref(), Some("Code"));
            assert_eq!(
                profile.layouts[0].placements[0].desk.as_deref(),
                Some("Code")
            );
            profile.name = "Edited".into();
            profile.layouts[0].placements[0].desk = Some("Review".into());
            let saved = save(&store, before.config, before.folder, &before.revision).unwrap();
            let again = load(&store).unwrap();
            assert_eq!(again.config.profiles, saved.config.profiles);
            let text = std::fs::read_to_string(&path).unwrap();
            assert!(
                text.contains(&format!("{landing} = \"Code\" # Keep this landing target.")),
                "{text}"
            );
            assert!(
                text.contains(&format!("{slot} = \"Review\" # Keep this slot target.")),
                "{text}"
            );
            assert!(text.contains("futureSlot = true"), "{text}");
            assert!(text.contains("futureSetting = \"keep me\""), "{text}");
            assert!(text.contains("itemId = \"editor\""), "{text}");
            assert!(text.contains("id = \"bench-code\""), "{text}");

            let mut cleared = again.config;
            cleared.profiles[0].landing_desk = None;
            save(&store, cleared, again.folder, &again.revision).unwrap();
            assert!(!std::fs::read_to_string(&path).unwrap().contains(landing));
            std::fs::remove_file(path).unwrap();
        }
    }

    #[test]
    fn reordering_same_platform_layouts_keeps_each_slots_spelling_and_comments() {
        let dir = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(dir.path());
        let path = dir.path().join("benches.toml");
        let fixture = include_str!("../../tests/fixtures/workspace-names/v1/workspaces.toml");
        let mut source = fixture.to_owned();
        source.push_str(
            r#"

# External layout
[[profiles.layouts]]
platform = "macos"
displays = ["external"]

[[profiles.layouts.placements]]
id = "slot-editor"
itemId = "editor"
title = "Editor"
displayId = "external"
rect = { x = 0, y = 0, width = 50, height = 100 }
workspace = "External" # External comment
futureSlot = false
"#,
        );
        std::fs::write(&path, source).unwrap();
        let mut snapshot = load(&store).unwrap();
        let layouts = &mut snapshot.config.profiles[0].layouts;
        layouts.swap(0, 1);
        layouts[0].placements[0].desk = Some("Review".into());
        save(&store, snapshot.config, snapshot.folder, &snapshot.revision).unwrap();
        let written = std::fs::read_to_string(path).unwrap();
        let external = written.find("# External layout").unwrap();
        let original = written.find("displays = [\"main\"]").unwrap();
        assert!(external < original, "{written}");
        assert!(written[external..original].contains("workspace = \"Review\" # External comment"));
        assert!(written[external..original].contains("futureSlot = false"));
        assert!(written[original..].contains("desk = \"Code\" # Keep this slot target."));
        assert!(written[original..].contains("futureSlot = true"));
    }

    #[test]
    fn new_benches_write_the_public_filename_and_target_fields() {
        let dir = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(dir.path());
        let mut bench = config();
        bench.profiles[0].landing_desk = Some("Code".into());
        save(&store, bench, dir.path().display().to_string(), "none").unwrap();
        assert!(!dir.path().join("workspaces.toml").exists());
        assert!(
            std::fs::read_to_string(dir.path().join("benches.toml"))
                .unwrap()
                .contains("landingWorkspace")
        );
    }

    fn config() -> WorkspaceConfig {
        WorkspaceConfig {
            profiles: vec![Profile {
                id: "work".into(),
                name: "Work".into(),
                layouts: Vec::new(),
                wayland_command: None,
                color: None,
                glyph: None,
                landing_desk: None,
                rerun_on_switch: Vec::new(),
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
        assert!(loaded.config.profiles[0].landing_desk.is_none());
        assert!(loaded.config.profiles[0].rerun_on_switch.is_empty());
    }

    #[test]
    fn landing_desk_and_rerun_on_switch_are_validated_and_round_tripped() {
        let mut bad_desk = config();
        bad_desk.profiles[0].landing_desk = Some("   ".into());
        assert!(bad_desk.profiles[0].validate_items().is_err());

        let mut dup_rerun = config();
        dup_rerun.profiles[0].rerun_on_switch = vec!["site".into(), "site".into()];
        assert!(dup_rerun.profiles[0].validate_items().is_err());

        let mut unknown_rerun = config();
        unknown_rerun.profiles[0].rerun_on_switch = vec!["missing".into()];
        assert!(unknown_rerun.profiles[0].validate_items().is_err());

        let mut app_rerun = config();
        app_rerun.profiles[0].items.push(Action {
            id: "editor".into(),
            label: "Editor".into(),
            targets: PlatformTargets {
                linux: Target::App {
                    app: crate::runtime::action::AppId::DesktopId {
                        id: "org.example.Editor".into(),
                    },
                },
                ..PlatformTargets::default()
            },
        });
        app_rerun.profiles[0].rerun_on_switch = vec!["editor".into()];
        assert!(app_rerun.profiles[0].validate_items().is_err());

        let home = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(home.path());
        let empty = load(&store).unwrap();
        let mut valid = config();
        valid.profiles[0].landing_desk = Some("dev".into());
        valid.profiles[0].rerun_on_switch = vec!["site".into()];
        let saved = save(&store, valid, empty.folder, &empty.revision).unwrap();
        assert_eq!(
            saved.config.profiles[0].landing_desk.as_deref(),
            Some("dev")
        );
        assert_eq!(saved.config.profiles[0].rerun_on_switch, ["site"]);
        let raw = serde_json::to_value(&saved.config.profiles[0]).unwrap();
        assert_eq!(raw["landingDesk"], "dev");
        assert_eq!(raw["rerunOnSwitch"], json!(["site"]));
    }
}
