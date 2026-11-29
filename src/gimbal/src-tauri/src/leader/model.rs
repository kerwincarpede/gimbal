//! The leader menu tree as stored in the `leader` configuration namespace.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::runtime::action::Action;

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

/// One entry in a menu: an action or a nested menu, under one key.
///
/// Mirrored by `MenuItem` in `src/leader/types.ts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum MenuItem {
    Action {
        key: String,
        /// Boxed: an action is much larger than a submenu entry.
        action: Box<Action>,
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
            Self::Action { key, .. } | Self::Submenu { key, .. } => key,
        }
    }
}

/// The leader configuration.
///
/// Mirrored by `LeaderConfig` in `src/leader/types.ts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LeaderConfig {
    /// The shortcut that opens the root menu, as the user chose it; none
    /// until they do, so no key is reserved silently.
    #[serde(default)]
    pub root_shortcut: Option<String>,
    #[serde(default)]
    pub help_mode: HelpMode,
    #[serde(default = "default_help_delay")]
    pub help_delay_ms: u64,
    #[serde(default)]
    pub items: Vec<MenuItem>,
}

fn default_help_delay() -> u64 {
    2000
}

impl Default for LeaderConfig {
    fn default() -> Self {
        Self {
            root_shortcut: None,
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
            MenuItem::Action { action, .. } => action.validate().map_err(|e| e.to_string())?,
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

/// The action reached by pressing `keys` from the root, if any.
pub fn find_action<'a>(items: &'a [MenuItem], keys: &[String]) -> Option<&'a Action> {
    let (first, rest) = keys.split_first()?;
    match items.iter().find(|item| item.key() == first)? {
        MenuItem::Action { action, .. } if rest.is_empty() => Some(action.as_ref()),
        MenuItem::Submenu { items, .. } => find_action(items, rest),
        MenuItem::Action { .. } => None,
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

    #[test]
    fn a_new_config_reserves_no_shortcut_and_waits_two_seconds() {
        let config: LeaderConfig = serde_json::from_str("{}").unwrap();
        assert_eq!(config, LeaderConfig::default());
        assert_eq!(config.root_shortcut, None);
        assert_eq!(config.help_delay_ms, 2000);
    }
}
