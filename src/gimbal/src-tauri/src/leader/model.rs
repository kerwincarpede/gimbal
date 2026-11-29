//! The leader menu tree as stored in the `leader` configuration namespace.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use tauri_plugin_global_shortcut::Code;

use crate::runtime::action::{Action, Platform, Target};

/// When the overlay lists the current options.
///
/// Mirrored by `HelpMode` in `src/leader/types.ts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum HelpMode {
    #[default]
    Delayed,
    Always,
    Never,
}

/// What a workspace item does with its saved profile.
///
/// Mirrored by `WorkspaceMode` in `src/leader/types.ts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum WorkspaceMode {
    /// Launches the profile's items and restores its layout, as the
    /// workspace page's Activate does.
    #[default]
    Activate,
    /// Moves existing windows into the saved layout without launching
    /// anything, as the workspace page's Restore layout does.
    Restore,
}

/// One entry in a menu: an action, a workspace profile or a nested menu,
/// under one key.
///
/// Mirrored by `MenuItem` in `src/leader/types.ts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum MenuItem {
    Action {
        key: String,
        /// Boxed: an action is much larger than a submenu entry.
        action: Box<Action>,
    },
    /// Starts a saved workspace profile. Only its ID is stored, and the
    /// workspace feature resolves it when the item runs, so a renamed
    /// profile keeps working and a removed one is reported, never guessed.
    Workspace {
        key: String,
        label: String,
        profile_id: String,
        #[serde(default)]
        mode: WorkspaceMode,
    },
    Submenu {
        key: String,
        label: String,
        items: Vec<MenuItem>,
    },
}

impl MenuItem {
    /// The key that picks this item.
    pub fn key(&self) -> &str {
        match self {
            Self::Action { key, .. } | Self::Workspace { key, .. } | Self::Submenu { key, .. } => {
                key
            }
        }
    }
}

/// The default duration before holding a key opens its menu.
pub const DEFAULT_HOLD_MS: u64 = 300;

/// How a saved trigger opens its menu. Mirrors `TriggerMode` in `src/leader/types.ts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TriggerMode {
    Shortcut,
    Tap,
    Hold,
}

/// The key and submenu path for one trigger. Mirrors `LeaderTrigger` in `src/leader/types.ts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LeaderTrigger {
    pub key: String,
    pub mode: TriggerMode,
    #[serde(default)]
    pub path: Vec<String>,
    #[serde(default = "default_hold_duration")]
    pub hold_ms: u64,
}

fn default_hold_duration() -> u64 {
    DEFAULT_HOLD_MS
}

/// A physical key that native adapters can handle. The list also gives the
/// editor a portable set of recorded keys before checking local capabilities.
pub fn native_code(key: &str) -> Option<Code> {
    let code = match key {
        "MetaRight" => Code::MetaRight,
        key => super::shortcut::parse(key).ok()?.key,
    };
    match code {
        Code::Tab
        | Code::Space
        | Code::F1
        | Code::F2
        | Code::F3
        | Code::F4
        | Code::F5
        | Code::F6
        | Code::F7
        | Code::F8
        | Code::F9
        | Code::F10
        | Code::F11
        | Code::F12
        | Code::MetaRight
            if !key.contains('+') =>
        {
            Some(code)
        }
        _ => None,
    }
}

/// The native default on a Mac; other systems start without a trigger.
pub fn default_trigger() -> Option<LeaderTrigger> {
    cfg!(target_os = "macos").then(|| LeaderTrigger {
        key: "MetaRight".into(),
        mode: TriggerMode::Tap,
        path: Vec::new(),
        hold_ms: DEFAULT_HOLD_MS,
    })
}

/// The leader configuration.
///
/// Mirrored by `LeaderConfig` in `src/leader/types.ts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LeaderConfig {
    /// Older files used one root shortcut. An explicit trigger list supersedes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root_shortcut: Option<String>,
    /// An absent list gets the legacy shortcut or the local default; an empty list disables all.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub triggers: Option<Vec<LeaderTrigger>>,
    #[serde(default)]
    pub help_mode: HelpMode,
    #[serde(default = "default_help_delay")]
    pub help_delay_ms: u64,
    #[serde(default)]
    pub items: Vec<MenuItem>,
}

impl LeaderConfig {
    /// Resolves the initial default or the one shortcut stored by older releases.
    pub fn bindings(&self) -> Vec<LeaderTrigger> {
        if let Some(triggers) = &self.triggers {
            return triggers.clone();
        }
        if let Some(key) = &self.root_shortcut {
            return vec![LeaderTrigger {
                key: key.clone(),
                mode: TriggerMode::Shortcut,
                path: Vec::new(),
                hold_ms: DEFAULT_HOLD_MS,
            }];
        }
        default_trigger().into_iter().collect()
    }

    /// Checks triggers against the saved menu tree and detects duplicate bindings.
    pub fn validate_triggers(&self) -> Result<(), String> {
        let mut seen = BTreeSet::new();
        for trigger in self.bindings() {
            let (key, modifiers) = if trigger.mode == TriggerMode::Shortcut {
                let parsed = super::shortcut::parse(&trigger.key)?;
                (parsed.key, parsed.mods.bits())
            } else {
                let code = native_code(&trigger.key).ok_or_else(|| {
                    format!(
                        "{} is not supported for tap or hold. Choose a shortcut instead.",
                        trigger.key
                    )
                })?;
                (code, 0)
            };
            if matches!(key, Code::Escape | Code::Backspace) || trigger.key.ends_with("+?") {
                return Err(format!("{} is reserved for menu navigation.", trigger.key));
            }
            if !seen.insert((key as u32, modifiers)) {
                return Err(format!("Two triggers use {}.", trigger.key));
            }
            if trigger.mode == TriggerMode::Hold && !(1..=5000).contains(&trigger.hold_ms) {
                return Err("Set the hold threshold between 1 ms and 5000 ms.".into());
            }
            if menu_at(&self.items, &trigger.path).is_none() {
                return Err(format!("The menu for {} could not be found.", trigger.key));
            }
        }
        Ok(())
    }
}

/// Resolves a submenu path relative to the root.
pub fn menu_at<'a>(mut items: &'a [MenuItem], path: &[String]) -> Option<&'a [MenuItem]> {
    for key in path {
        let MenuItem::Submenu {
            items: children, ..
        } = items.iter().find(|item| item.key() == key)?
        else {
            return None;
        };
        items = children;
    }
    Some(items)
}

fn default_help_delay() -> u64 {
    2000
}

impl Default for LeaderConfig {
    fn default() -> Self {
        Self {
            root_shortcut: None,
            triggers: None,
            help_mode: HelpMode::Delayed,
            help_delay_ms: default_help_delay(),
            items: Vec::new(),
        }
    }
}

/// Keys the overlay keeps for itself: help, cancel and up.
pub const RESERVED_KEYS: &[&str] = &["?", "Escape", "Backspace"];

/// Checks every menu: keys are single, unreserved and unique among
/// siblings, and every action is valid.
pub fn validate(items: &[MenuItem]) -> Result<(), String> {
    let mut seen = BTreeSet::new();
    for item in items {
        let key = item.key();
        if key.chars().count() != 1 || key.trim().is_empty() {
            return Err(format!("\"{key}\" is not a single key."));
        }
        if RESERVED_KEYS.contains(&key) {
            return Err(format!("{key} is kept for help, cancel and going up."));
        }
        if !seen.insert(key.to_string()) {
            return Err(format!("Two items in one menu use {key}."));
        }
        match item {
            MenuItem::Action { action, .. } => {
                action.validate().map_err(|e| e.to_string())?;
                for platform in [Platform::Macos, Platform::Windows, Platform::Linux] {
                    if let Target::Url { url } = action.targets.for_platform(platform) {
                        let lower = url.to_ascii_lowercase();
                        if lower.starts_with("raycast:")
                            && lower
                                .strip_prefix("raycast://")
                                .and_then(|rest| rest.chars().next())
                                .is_none_or(|first| {
                                    matches!(first, '/' | '?' | '#') || first.is_whitespace()
                                })
                        {
                            return Err("Paste the full Raycast deeplink.".into());
                        }
                    }
                }
            }
            MenuItem::Workspace {
                label, profile_id, ..
            } => {
                if label.trim().is_empty() {
                    return Err("Give the action a label.".into());
                }
                if profile_id.trim().is_empty() {
                    return Err(format!("{label}: choose a workspace profile."));
                }
            }
            MenuItem::Submenu { label, items, .. } => {
                if label.trim().is_empty() {
                    return Err("Give the menu a label.".into());
                }
                validate(items)?;
            }
        }
    }
    Ok(())
}

/// The action or workspace item reached by pressing `keys` from the root.
/// A submenu is never a leaf, so a path that stops at one finds nothing.
pub fn find_leaf<'a>(items: &'a [MenuItem], keys: &[String]) -> Option<&'a MenuItem> {
    let (first, rest) = keys.split_first()?;
    match items.iter().find(|item| item.key() == first)? {
        MenuItem::Submenu { items, .. } => find_leaf(items, rest),
        leaf if rest.is_empty() => Some(leaf),
        _ => None,
    }
}

/// The portable action reached by pressing `keys` from the root, if any.
pub fn find_action<'a>(items: &'a [MenuItem], keys: &[String]) -> Option<&'a Action> {
    match find_leaf(items, keys)? {
        MenuItem::Action { action, .. } => Some(action.as_ref()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::action::PlatformTargets;

    fn action(key: &str) -> MenuItem {
        MenuItem::Action {
            key: key.into(),
            action: Box::new(Action {
                id: key.into(),
                label: key.into(),
                targets: PlatformTargets::default(),
            }),
        }
    }

    #[test]
    fn duplicate_and_reserved_keys_are_refused() {
        assert!(validate(&[action("a"), action("a")]).is_err());
        assert!(validate(&[action("?")]).is_err());
        assert!(validate(&[action("ab")]).is_err());
        assert!(validate(&[action("a"), action("b")]).is_ok());
    }

    #[test]
    fn nested_keys_find_their_action() {
        let items = vec![MenuItem::Submenu {
            key: "o".into(),
            label: "Open".into(),
            items: vec![action("b")],
        }];
        let keys = |k: &[&str]| k.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(find_action(&items, &keys(&["o", "b"])).unwrap().id, "b");
        assert!(find_action(&items, &keys(&["o"])).is_none());
        assert!(find_action(&items, &keys(&["o", "b", "c"])).is_none());
        assert!(find_action(&items, &keys(&["x"])).is_none());
    }

    fn workspace(key: &str, profile_id: &str) -> MenuItem {
        MenuItem::Workspace {
            key: key.into(),
            label: "Work".into(),
            profile_id: profile_id.into(),
            mode: WorkspaceMode::Activate,
        }
    }

    #[test]
    fn workspace_items_store_only_the_profile_id_and_mode() {
        let item = workspace("w", "profile-1");
        let value = serde_json::to_value(&item).unwrap();
        assert_eq!(
            value,
            serde_json::json!({
                "type": "workspace",
                "key": "w",
                "label": "Work",
                "profileId": "profile-1",
                "mode": "activate",
            })
        );
        // Files written before the mode existed activate the profile.
        let older: MenuItem = serde_json::from_value(serde_json::json!({
            "type": "workspace", "key": "w", "label": "Work", "profileId": "p"
        }))
        .unwrap();
        assert!(matches!(
            older,
            MenuItem::Workspace {
                mode: WorkspaceMode::Activate,
                ..
            }
        ));
        let restore: MenuItem = serde_json::from_value(serde_json::json!({
            "type": "workspace", "key": "w", "label": "Work", "profileId": "p", "mode": "restore"
        }))
        .unwrap();
        assert!(matches!(
            restore,
            MenuItem::Workspace {
                mode: WorkspaceMode::Restore,
                ..
            }
        ));
    }

    #[test]
    fn workspace_items_need_a_label_and_a_profile() {
        assert!(validate(&[workspace("w", "p")]).is_ok());
        assert!(
            validate(&[workspace("w", " ")])
                .unwrap_err()
                .contains("choose a workspace profile")
        );
        let unlabelled = MenuItem::Workspace {
            key: "w".into(),
            label: " ".into(),
            profile_id: "p".into(),
            mode: WorkspaceMode::Restore,
        };
        assert!(validate(&[unlabelled]).is_err());
        assert!(validate(&[workspace("w", "p"), action("w")]).is_err());
    }

    #[test]
    fn keys_find_workspace_leaves_but_not_as_portable_actions() {
        let items = vec![MenuItem::Submenu {
            key: "o".into(),
            label: "Open".into(),
            items: vec![workspace("w", "p"), action("b")],
        }];
        let keys = |k: &[&str]| k.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(matches!(
            find_leaf(&items, &keys(&["o", "w"])),
            Some(MenuItem::Workspace { profile_id, .. }) if profile_id == "p"
        ));
        assert!(find_action(&items, &keys(&["o", "w"])).is_none());
        assert!(find_leaf(&items, &keys(&["o"])).is_none());
        assert!(find_leaf(&items, &keys(&["o", "w", "x"])).is_none());
        assert!(matches!(
            find_leaf(&items, &keys(&["o", "b"])),
            Some(MenuItem::Action { .. })
        ));
    }

    #[test]
    fn a_new_config_reserves_no_shortcut_and_waits_two_seconds() {
        let config: LeaderConfig = serde_json::from_str("{}").unwrap();
        assert_eq!(config, LeaderConfig::default());
        assert_eq!(config.root_shortcut, None);
        assert_eq!(config.help_delay_ms, 2000);
    }

    #[test]
    fn legacy_root_shortcut_migrates_and_explicit_triggers_take_precedence() {
        let legacy: LeaderConfig =
            serde_json::from_str(r#"{"rootShortcut":"Control+Alt+Space"}"#).unwrap();
        assert_eq!(
            legacy.bindings(),
            vec![LeaderTrigger {
                key: "Control+Alt+Space".into(),
                mode: TriggerMode::Shortcut,
                path: Vec::new(),
                hold_ms: DEFAULT_HOLD_MS,
            }]
        );

        let cleared: LeaderConfig =
            serde_json::from_str(r#"{"rootShortcut":"Control+Alt+Space","triggers":[]}"#).unwrap();
        assert!(cleared.bindings().is_empty());

        let fresh = LeaderConfig::default();
        assert_eq!(
            fresh.bindings(),
            default_trigger().into_iter().collect::<Vec<_>>()
        );
    }

    #[test]
    fn trigger_validation_checks_modes_thresholds_conflicts_and_targets() {
        let submenu = MenuItem::Submenu {
            key: "w".into(),
            label: "Work".into(),
            items: vec![action("b")],
        };
        let mut config = LeaderConfig {
            triggers: Some(vec![
                LeaderTrigger {
                    key: "Control+Alt+KeyK".into(),
                    mode: TriggerMode::Shortcut,
                    path: Vec::new(),
                    hold_ms: DEFAULT_HOLD_MS,
                },
                LeaderTrigger {
                    key: "Tab".into(),
                    mode: TriggerMode::Hold,
                    path: vec!["w".into()],
                    hold_ms: 300,
                },
            ]),
            items: vec![submenu],
            ..LeaderConfig::default()
        };
        assert!(config.validate_triggers().is_ok());
        assert!(menu_at(&config.items, &[]).is_some());
        assert!(menu_at(&config.items, &["w".into()]).is_some());
        assert!(menu_at(&config.items, &["w".into(), "b".into()]).is_none());

        // Alias conflict across different spellings.
        config.triggers = Some(vec![
            LeaderTrigger {
                key: "Control+Alt+KeyK".into(),
                mode: TriggerMode::Shortcut,
                path: Vec::new(),
                hold_ms: DEFAULT_HOLD_MS,
            },
            LeaderTrigger {
                key: "Option+Ctrl+K".into(),
                mode: TriggerMode::Shortcut,
                path: vec!["w".into()],
                hold_ms: DEFAULT_HOLD_MS,
            },
        ]);
        assert!(
            config
                .validate_triggers()
                .unwrap_err()
                .contains("Two triggers")
        );

        // Cross-mode conflict on the same key.
        config.triggers = Some(vec![
            LeaderTrigger {
                key: "Tab".into(),
                mode: TriggerMode::Shortcut,
                path: Vec::new(),
                hold_ms: DEFAULT_HOLD_MS,
            },
            LeaderTrigger {
                key: "Tab".into(),
                mode: TriggerMode::Hold,
                path: vec!["w".into()],
                hold_ms: 300,
            },
        ]);
        assert!(
            config
                .validate_triggers()
                .unwrap_err()
                .contains("Two triggers")
        );

        // Reserved navigation keys.
        for reserved in ["Escape", "Backspace", "Control+?"] {
            config.triggers = Some(vec![LeaderTrigger {
                key: reserved.into(),
                mode: TriggerMode::Shortcut,
                path: Vec::new(),
                hold_ms: DEFAULT_HOLD_MS,
            }]);
            assert!(config.validate_triggers().is_err(), "{reserved}");
        }

        // Unsupported native tap/hold keys.
        for bad in ["KeyA", "Shift+Tab"] {
            config.triggers = Some(vec![LeaderTrigger {
                key: bad.into(),
                mode: TriggerMode::Hold,
                path: Vec::new(),
                hold_ms: 300,
            }]);
            assert!(
                config
                    .validate_triggers()
                    .unwrap_err()
                    .contains("not supported")
            );
        }

        // Hold threshold bounds: 1..=5000 ms.
        for (ms, ok) in [
            (0, false),
            (1, true),
            (300, true),
            (5000, true),
            (5001, false),
        ] {
            config.triggers = Some(vec![LeaderTrigger {
                key: "Tab".into(),
                mode: TriggerMode::Hold,
                path: Vec::new(),
                hold_ms: ms,
            }]);
            assert_eq!(config.validate_triggers().is_ok(), ok, "hold_ms={ms}");
        }

        // Missing or non-submenu target path.
        for path in [vec!["missing".into()], vec!["w".into(), "b".into()]] {
            config.triggers = Some(vec![LeaderTrigger {
                key: "Tab".into(),
                mode: TriggerMode::Tap,
                path,
                hold_ms: 300,
            }]);
            assert!(
                config
                    .validate_triggers()
                    .unwrap_err()
                    .contains("could not be found")
            );
        }
    }

    #[test]
    fn native_codes_accept_only_unmodified_supported_keys() {
        for key in ["Tab", "Space", "MetaRight", "F1", "F12"] {
            assert!(native_code(key).is_some(), "{key}");
        }
        for key in ["Control+Tab", "KeyA", "Escape", ""] {
            assert!(native_code(key).is_none(), "{key}");
        }
    }

    #[test]
    fn raycast_deeplinks_must_include_a_command_target() {
        let with_url = |url: &str| MenuItem::Action {
            key: "r".into(),
            action: Box::new(Action {
                id: "r".into(),
                label: "Raycast".into(),
                targets: PlatformTargets {
                    macos: Target::Url { url: url.into() },
                    ..PlatformTargets::default()
                },
            }),
        };
        assert!(
            validate(&[with_url(
                "raycast://extensions/author/ext/cmd?arguments=%7B%22a%22%3A1%7D"
            )])
            .is_ok()
        );
        for incomplete in [
            "raycast://",
            "raycast:///ext",
            "raycast://?arguments=%7B%7D",
            "raycast://#frag",
        ] {
            assert!(
                validate(&[with_url(incomplete)])
                    .unwrap_err()
                    .contains("full Raycast deeplink"),
                "{incomplete}"
            );
        }
    }
}
