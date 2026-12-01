//! Leaders and their menu trees as stored in the `leader` configuration namespace.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri_plugin_global_shortcut::Code;

use crate::runtime::action::{Action, Platform, Target};

/// When the overlay lists the current options.
///
/// Mirrored by `HelpMode` in `src/leader/types.ts`.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, schemars::JsonSchema,
)]
#[serde(rename_all = "camelCase")]
pub enum HelpMode {
    #[default]
    Delayed,
    Always,
    Never,
}

/// What a bench item does with its saved bench.
///
/// Mirrored by `WorkspaceMode` in `src/leader/types.ts`.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, schemars::JsonSchema,
)]
#[serde(rename_all = "camelCase")]
pub enum WorkspaceMode {
    /// Launches the bench's items and restores its layout, as the
    /// benches page's Launch does.
    #[default]
    Activate,
    /// Warm-switches to the bench: opens missing apps and keeps open
    /// windows in place.
    Switch,
    /// Moves existing windows into the saved layout without launching
    /// anything, as the benches page's Rearrange windows does.
    Restore,
}

/// Which session bench command a `bench` menu item runs.
///
/// Mirrored by `BenchRun` in `src/leader/types.ts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum BenchRun {
    /// Switches back to the previous bench in this session.
    Back,
    /// Restores the current bench's declared window placements.
    Reapply,
}

/// A session bench command (`back` or `reapply`) under one menu key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct BenchItem {
    pub key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_label: Option<bool>,
    pub label: String,
    pub run: BenchRun,
}

/// One entry in a menu: an action, a bench or a nested menu,
/// under one key.
///
/// Mirrored by `MenuItem` in `src/leader/types.ts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum MenuItem {
    Action {
        key: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        auto_label: Option<bool>,
        /// Boxed: an action is much larger than a submenu entry.
        action: Box<Action>,
    },
    /// Starts a saved bench. Only its ID is stored, and the
    /// bench feature resolves it when the item runs, so a renamed
    /// bench keeps working and a removed one is reported, never guessed.
    Workspace {
        key: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        auto_label: Option<bool>,
        label: String,
        profile_id: String,
        #[serde(default)]
        mode: WorkspaceMode,
    },
    /// Runs a session bench action (`back` or `reapply`) without a `profileId`.
    Bench(BenchItem),
    Submenu {
        key: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        auto_label: Option<bool>,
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
            Self::Bench(item) => &item.key,
        }
    }
}

/// The default duration before holding a key opens its menu.
pub const DEFAULT_HOLD_MS: u64 = 300;

/// How a saved trigger opens its menu. Mirrors `TriggerMode` in `src/leader/types.ts`.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, schemars::JsonSchema,
)]
#[serde(rename_all = "camelCase")]
pub enum TriggerMode {
    #[default]
    Shortcut,
    /// Each top-level item is a Hyper chord; submenus open after that chord.
    Hyper,
    Tap,
    Hold,
}

/// One key binding as the input backends see it: the key, how it opens its
/// menu, and the menu it opens. For a saved leader the path is the leader's
/// ID alone, since a leader's trigger always opens its own root.
///
/// Older files stored a list of these, with `path` naming a submenu. It also
/// reaches the page as `LeaderStatus.defaultTrigger`, mirrored by
/// `LeaderTrigger` in `src/leader/types.ts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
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

/// The portable set of keys understood by at least one native adapter.
pub(super) const NATIVE_CODES: &[Code] = &[
    Code::Tab,
    Code::Space,
    Code::MetaRight,
    Code::AltRight,
    Code::ControlRight,
    Code::ContextMenu,
    Code::CapsLock,
    Code::Insert,
    Code::Pause,
    Code::ScrollLock,
    Code::F1,
    Code::F2,
    Code::F3,
    Code::F4,
    Code::F5,
    Code::F6,
    Code::F7,
    Code::F8,
    Code::F9,
    Code::F10,
    Code::F11,
    Code::F12,
    Code::F13,
    Code::F14,
    Code::F15,
    Code::F16,
    Code::F17,
    Code::F18,
    Code::F19,
    Code::F20,
    Code::F21,
    Code::F22,
    Code::F23,
    Code::F24,
];

/// A physical key that native adapters can handle. The list also gives the
/// editor a portable set of recorded keys before checking local capabilities.
pub fn native_code(key: &str) -> Option<Code> {
    let code = match key {
        "MetaRight" => Code::MetaRight,
        "AltRight" => Code::AltRight,
        "ControlRight" => Code::ControlRight,
        "ContextMenu" => Code::ContextMenu,
        super::hyper::CAPS_LOCK => Code::CapsLock,
        key => super::shortcut::parse(key).ok()?.key,
    };
    (!key.contains('+') && NATIVE_CODES.contains(&code)).then_some(code)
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

/// The key that opens a leader and how it does so. An empty key means none
/// has been recorded yet, and the leader is simply not bound.
///
/// Mirrored by `Trigger` in `src/leader/types.ts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Trigger {
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub mode: TriggerMode,
    #[serde(default = "default_hold_duration")]
    pub hold_ms: u64,
}

impl Default for Trigger {
    fn default() -> Self {
        Self {
            key: String::new(),
            mode: TriggerMode::Shortcut,
            hold_ms: DEFAULT_HOLD_MS,
        }
    }
}

/// One leader: a named menu with its own trigger and help settings.
///
/// Mirrored by `Leader` in `src/leader/types.ts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Leader {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default)]
    pub trigger: Trigger,
    #[serde(default)]
    pub help_mode: HelpMode,
    #[serde(default = "default_help_delay")]
    pub help_delay_ms: u64,
    #[serde(default)]
    pub items: Vec<MenuItem>,
}

/// The whole `leader` namespace as saved: every leader, in the order the
/// editor lists them. The first one is what `nimble --leader` opens.
///
/// Mirrored by `LeaderConfig` in `src/leader/types.ts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LeaderConfig {
    pub leaders: Vec<Leader>,
}

impl LeaderConfig {
    /// Reads the `leader` namespace. A namespace saved before leaders
    /// existed is migrated with `default` as the platform's default trigger;
    /// see [`LegacyConfig::migrate`].
    pub fn from_namespace(
        namespace: Option<&Value>,
        default: Option<LeaderTrigger>,
    ) -> Result<Self, String> {
        match namespace {
            Some(value) if value.get("leaders").is_some() => {
                serde_json::from_value(value.clone()).map_err(|e| e.to_string())
            }
            Some(value) => serde_json::from_value::<LegacyConfig>(value.clone())
                .map(|legacy| legacy.migrate(default))
                .map_err(|e| e.to_string()),
            None => Ok(LegacyConfig::default().migrate(default)),
        }
    }

    /// The leader with this ID.
    pub fn leader(&self, id: &str) -> Option<&Leader> {
        self.leaders.iter().find(|leader| leader.id == id)
    }

    /// Each leader opens its root; a Hyper leader binds each top-level item.
    /// The modifier set follows this computer's Hyper settings.
    pub fn bindings(&self, include_shift: bool) -> Vec<LeaderTrigger> {
        self.leaders
            .iter()
            .flat_map(|leader| {
                if leader.trigger.mode == TriggerMode::Hyper {
                    let modifiers = if include_shift {
                        "Hyper"
                    } else {
                        "Control+Alt+Super"
                    };
                    leader
                        .items
                        .iter()
                        .map(|item| LeaderTrigger {
                            key: format!("{modifiers}+{}", shortcut_key(item.key())),
                            mode: TriggerMode::Shortcut,
                            path: vec![leader.id.clone(), item.key().to_owned()],
                            hold_ms: DEFAULT_HOLD_MS,
                        })
                        .collect::<Vec<_>>()
                } else if !leader.trigger.key.is_empty() {
                    vec![LeaderTrigger {
                        key: leader.trigger.key.clone(),
                        mode: leader.trigger.mode,
                        path: vec![leader.id.clone()],
                        hold_ms: leader.trigger.hold_ms,
                    }]
                } else {
                    Vec::new()
                }
            })
            .collect()
    }

    /// Checks everything a save needs: IDs and names, every leader's menu,
    /// and the keys across all leaders.
    pub fn validate(&self) -> Result<(), String> {
        for leader in &self.leaders {
            if leader.name.trim().is_empty() {
                return Err("Name each leader.".into());
            }
            validate(&leader.items)?;
        }
        self.validate_bindings()
    }

    /// Checks what binding the keys needs: unique IDs, and keys that can
    /// be bound, are not reserved and are not shared by two leaders.
    pub fn validate_bindings(&self) -> Result<(), String> {
        self.validate_hyper_bindings(true)?;
        self.validate_hyper_bindings(false)
    }

    fn validate_hyper_bindings(&self, include_shift: bool) -> Result<(), String> {
        let mut ids = BTreeSet::new();
        for leader in &self.leaders {
            if leader.id.trim().is_empty() {
                return Err("A leader is missing its ID. Reload Nimble and try again.".into());
            }
            if !ids.insert(leader.id.as_str()) {
                return Err("Two leaders share an ID. Reload Nimble and try again.".into());
            }
        }
        let mut seen = BTreeSet::new();
        for trigger in self.bindings(include_shift) {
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
            if key == Code::CapsLock && trigger.mode != TriggerMode::Tap {
                return Err(
                    "Caps Lock opens a leader with Tap. Hold it with a key for Hyper.".into(),
                );
            }
            if !seen.insert((key as u32, modifiers)) {
                return Err(format!("Two leaders use {}.", trigger.key));
            }
            if trigger.mode == TriggerMode::Hold && !(1..=5000).contains(&trigger.hold_ms) {
                return Err("Set the hold threshold between 1 ms and 5000 ms.".into());
            }
        }
        Ok(())
    }
}

/// The physical shortcut spelling for a menu key. Printable punctuation
/// follows the same US key positions as the keyboard map.
fn shortcut_key(key: &str) -> String {
    if key.len() == 1 {
        let ch = key.chars().next().unwrap();
        if ch.is_ascii_alphabetic() {
            return format!("Key{}", ch.to_ascii_uppercase());
        }
        if ch.is_ascii_digit() {
            return format!("Digit{ch}");
        }
    }
    match key {
        ";" => "Semicolon",
        "=" => "Equal",
        "," => "Comma",
        "-" => "Minus",
        "." => "Period",
        "/" => "Slash",
        "`" => "Backquote",
        "[" => "BracketLeft",
        "\\" => "Backslash",
        "]" => "BracketRight",
        "'" => "Quote",
        _ => key,
    }
    .to_owned()
}

/// The `leader` namespace as releases before several leaders saved it: one
/// menu tree, opened by a list of triggers or by one root shortcut.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
struct LegacyConfig {
    #[serde(default)]
    root_shortcut: Option<String>,
    /// An absent list gets the root shortcut or the local default; an
    /// empty list disables all.
    #[serde(default)]
    triggers: Option<Vec<LeaderTrigger>>,
    #[serde(default)]
    help_mode: HelpMode,
    #[serde(default = "default_help_delay")]
    help_delay_ms: u64,
    #[serde(default)]
    items: Vec<MenuItem>,
}

impl Default for LegacyConfig {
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

impl LegacyConfig {
    /// The triggers the old file bound: its list, else its root shortcut,
    /// else the platform default.
    fn bindings(&self, default: Option<LeaderTrigger>) -> Vec<LeaderTrigger> {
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
        default.into_iter().collect()
    }

    /// Turns each old trigger into a leader, `leader-1` onwards in trigger
    /// order. A root trigger gets the whole tree as "Main"; a submenu
    /// trigger gets a copy of that submenu under its label; a path that no
    /// longer resolves gets an empty menu. The result is the same on every
    /// read, so the overlay can find a leader by ID until the editor saves.
    fn migrate(self, default: Option<LeaderTrigger>) -> LeaderConfig {
        let bindings = self.bindings(default);
        let mut leaders = Vec::with_capacity(bindings.len().max(1));
        let mut names = BTreeSet::new();
        let mut add = |number: usize, name: String, trigger: Trigger, items: Vec<MenuItem>| {
            let name = unique_name(&mut names, name);
            leaders.push(Leader {
                id: format!("leader-{number}"),
                name,
                description: None,
                trigger,
                help_mode: self.help_mode,
                help_delay_ms: self.help_delay_ms,
                items,
            });
        };
        // The root menu was always reachable (`nimble --leader` opened it),
        // so when no trigger opened it, it stays as a first leader with no
        // key instead of being lost on the next save.
        if !self.items.is_empty() && !bindings.iter().any(|binding| binding.path.is_empty()) {
            add(
                bindings.len() + 1,
                "Main".into(),
                Trigger::default(),
                self.items.clone(),
            );
        }
        for (index, binding) in bindings.iter().enumerate() {
            let number = index + 1;
            let fallback = || format!("Leader {number}");
            let (name, items) = match binding.path.split_last() {
                None => ("Main".to_string(), self.items.clone()),
                Some((last, parent)) => match menu_at(&self.items, parent)
                    .and_then(|menu| menu.iter().find(|item| item.key() == last))
                {
                    Some(MenuItem::Submenu { label, items, .. }) => {
                        let label = label.trim();
                        let name = if label.is_empty() {
                            fallback()
                        } else {
                            label.to_string()
                        };
                        (name, items.clone())
                    }
                    _ => (fallback(), Vec::new()),
                },
            };
            let trigger = Trigger {
                key: binding.key.clone(),
                mode: binding.mode,
                hold_ms: binding.hold_ms,
            };
            add(number, name, trigger, items);
        }
        LeaderConfig { leaders }
    }
}

/// `name`, or `name 2`, `name 3` and so on when it is already taken.
fn unique_name(taken: &mut BTreeSet<String>, name: String) -> String {
    let mut candidate = name.clone();
    let mut suffix = 2;
    while taken.contains(&candidate) {
        candidate = format!("{name} {suffix}");
        suffix += 1;
    }
    taken.insert(candidate.clone());
    candidate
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

/// Keys the overlay keeps for itself: help, cancel and up.
pub const RESERVED_KEYS: &[&str] = &["?", "Escape", "Backspace"];

/// Named keys a menu item can use besides one printable character:
/// function, editing, navigation, whitespace and numpad keys. A numpad key
/// keeps its physical name, so `Numpad5` and `5` are different keys.
///
/// Mirrored by `MENU_KEY_NAMES` in `src/leader/menuKeys.ts`.
pub const MENU_KEY_NAMES: &[&str] = &[
    "F1",
    "F2",
    "F3",
    "F4",
    "F5",
    "F6",
    "F7",
    "F8",
    "F9",
    "F10",
    "F11",
    "F12",
    "F13",
    "F14",
    "F15",
    "F16",
    "F17",
    "F18",
    "F19",
    "F20",
    "F21",
    "F22",
    "F23",
    "F24",
    "Insert",
    "Delete",
    "Home",
    "End",
    "PageUp",
    "PageDown",
    "ArrowUp",
    "ArrowDown",
    "ArrowLeft",
    "ArrowRight",
    "Tab",
    "Space",
    "Enter",
    "Numpad0",
    "Numpad1",
    "Numpad2",
    "Numpad3",
    "Numpad4",
    "Numpad5",
    "Numpad6",
    "Numpad7",
    "Numpad8",
    "Numpad9",
    "NumpadDecimal",
    "NumpadAdd",
    "NumpadSubtract",
    "NumpadMultiply",
    "NumpadDivide",
    "NumpadEnter",
    "NumpadEqual",
];

/// Why `key` cannot pick a menu item: it must be one printable character
/// or a named key, and not one the overlay keeps for itself.
fn menu_key_problem(key: &str) -> Option<String> {
    if RESERVED_KEYS.contains(&key) {
        return Some(format!("{key} is kept for help, cancel and going up."));
    }
    if MENU_KEY_NAMES.contains(&key) {
        return None;
    }
    (key.chars().count() != 1 || key.trim().is_empty())
        .then(|| format!("\"{key}\" is not a single key."))
}

/// Checks every menu: keys are single or named, unreserved and unique
/// among siblings, and every action is valid.
pub fn validate(items: &[MenuItem]) -> Result<(), String> {
    let mut seen = BTreeSet::new();
    for item in items {
        let key = item.key();
        if let Some(problem) = menu_key_problem(key) {
            return Err(problem);
        }
        if !seen.insert(key.to_string()) {
            return Err(format!("Two items in one menu use {key}."));
        }
        match item {
            MenuItem::Action { action, .. } => {
                action.validate().map_err(|e| e.to_string())?;
                for platform in [Platform::Macos, Platform::Windows, Platform::Linux] {
                    let urls = match action.targets.for_platform(platform) {
                        Target::Url { url } => std::slice::from_ref(url),
                        Target::Urls { urls } => urls.as_slice(),
                        _ => &[],
                    };
                    for url in urls {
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
                    return Err(format!("{label}: choose a bench."));
                }
            }
            MenuItem::Bench(item) => {
                if item.label.trim().is_empty() {
                    return Err("Give the action a label.".into());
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
    use serde_json::json;

    fn action(key: &str) -> MenuItem {
        MenuItem::Action {
            auto_label: None,
            key: key.into(),
            action: Box::new(Action {
                id: key.into(),
                label: key.into(),
                targets: PlatformTargets::default(),
            }),
        }
    }

    #[test]
    fn hyper_leaders_bind_each_top_level_key_with_the_local_modifier_set() {
        let group: Leader = serde_json::from_value(json!({
            "id": "hyper", "name": "Hyper shortcuts", "trigger": { "mode": "hyper" },
            "items": [
                { "type": "submenu", "key": "a", "label": "Apps", "items": [] },
                { "type": "workspace", "key": "1", "label": "Work", "profileId": "work" },
                { "type": "submenu", "key": ";", "label": "Tools", "items": [] },
                { "type": "submenu", "key": "F12", "label": "More", "items": [] }
            ]
        }))
        .unwrap();
        let config = LeaderConfig {
            leaders: vec![group],
        };
        assert!(config.validate().is_ok());
        let bindings = config.bindings(true);
        assert_eq!(
            bindings
                .iter()
                .map(|binding| binding.key.as_str())
                .collect::<Vec<_>>(),
            ["Hyper+KeyA", "Hyper+Digit1", "Hyper+Semicolon", "Hyper+F12"]
        );
        assert_eq!(bindings[0].path, ["hyper", "a"]);
        assert_eq!(bindings[1].path, ["hyper", "1"]);
        assert!(
            bindings
                .iter()
                .all(|binding| binding.mode == TriggerMode::Shortcut)
        );
        assert_eq!(config.bindings(false)[0].key, "Control+Alt+Super+KeyA");
        assert_eq!(
            serde_json::from_value::<LeaderConfig>(serde_json::to_value(&config).unwrap()).unwrap(),
            config
        );
    }

    #[test]
    fn hyper_shortcuts_share_conflict_and_key_validation_with_leaders() {
        let hyper = |keys: &[&str]| Leader {
            items: keys.iter().map(|key| action(key)).collect(),
            ..leader("hyper", "", TriggerMode::Hyper, DEFAULT_HOLD_MS)
        };
        for chord in ["Hyper+KeyK", "Control+Alt+Super+KeyK"] {
            assert!(
                config(vec![
                    hyper(&["k"]),
                    leader("other", chord, TriggerMode::Shortcut, DEFAULT_HOLD_MS)
                ])
                .validate_bindings()
                .is_err()
            );
        }
        assert!(
            config(vec![hyper(&["k", "K"])])
                .validate_bindings()
                .is_err()
        );
        assert!(
            config(vec![hyper(&["Escape"])])
                .validate_bindings()
                .is_err()
        );
        assert!(config(vec![hyper(&["é"])]).validate_bindings().is_err());
        assert!(config(vec![hyper(&[])]).bindings(true).is_empty());
        for key in [
            "a", "A", "0", ";", "=", ",", "-", ".", "/", "`", "[", "\\", "]", "'", "Space",
            "Numpad5",
        ] {
            assert!(
                super::super::shortcut::parse(&format!("Hyper+{}", shortcut_key(key))).is_ok(),
                "{key}"
            );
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
    fn named_and_numpad_keys_are_menu_keys() {
        let keys = [
            "F5",
            "F12",
            "Tab",
            "Space",
            "Enter",
            "Insert",
            "Delete",
            "Home",
            "End",
            "PageUp",
            "PageDown",
            "ArrowUp",
            "ArrowLeft",
            "Numpad5",
            "NumpadAdd",
            "NumpadEnter",
        ];
        assert!(validate(&keys.map(action)).is_ok());
        // A numpad digit is not the digit above the letters, and shifted
        // punctuation is its own key, apart from its unshifted twin.
        assert!(validate(&[action("5"), action("Numpad5"), action("/"), action("!")]).is_ok());
        assert!(validate(&[action("1"), action("!"), action("a"), action("A")]).is_ok());
        assert!(validate(&[action("Numpad5"), action("Numpad5")]).is_err());
        assert!(validate(&[action("="), action("NumpadEqual"), action("F19")]).is_ok());
        assert!(validate(&[action("F5"), action("F5")]).is_err());
    }

    #[test]
    fn reserved_and_unknown_named_keys_are_refused() {
        for key in ["Escape", "Backspace", "?"] {
            assert_eq!(
                validate(&[action(key)]).unwrap_err(),
                format!("{key} is kept for help, cancel and going up.")
            );
        }
        for key in ["CapsLock", "Shift", "F25", "Numpad", " ", "", "tab"] {
            assert!(
                validate(&[action(key)]).is_err(),
                "{key:?} should be refused"
            );
        }
        let nested = MenuItem::Submenu {
            auto_label: None,
            key: "o".into(),
            label: "Open".into(),
            items: vec![action("F5"), action("F5")],
        };
        assert_eq!(
            validate(&[nested]).unwrap_err(),
            "Two items in one menu use F5."
        );
    }

    #[test]
    fn nested_keys_find_their_action() {
        let items = vec![MenuItem::Submenu {
            key: "o".into(),
            label: "Open".into(),
            auto_label: None,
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
            auto_label: None,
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
    fn menu_item_label_ownership_round_trips_without_migrating_old_labels() {
        for item in [
            action("a"),
            workspace("w", "desk"),
            submenu("m", "New menu", vec![]),
        ] {
            let original = serde_json::to_value(item).unwrap();
            assert!(original.get("autoLabel").is_none());
            for marker in [None, Some(true), Some(false)] {
                let mut value = original.clone();
                if let Some(automatic) = marker {
                    value["autoLabel"] = serde_json::json!(automatic);
                }
                let loaded: MenuItem = serde_json::from_value(value.clone()).unwrap();
                assert_eq!(serde_json::to_value(loaded).unwrap(), value);
            }
        }
    }

    #[test]
    fn workspace_items_need_a_label_and_a_profile() {
        assert!(validate(&[workspace("w", "p")]).is_ok());
        assert!(
            validate(&[workspace("w", " ")])
                .unwrap_err()
                .contains("choose a bench")
        );
        let unlabelled = MenuItem::Workspace {
            auto_label: None,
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
            auto_label: None,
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

    fn submenu(key: &str, label: &str, items: Vec<MenuItem>) -> MenuItem {
        MenuItem::Submenu {
            auto_label: None,
            key: key.into(),
            label: label.into(),
            items,
        }
    }

    fn mac_default() -> Option<LeaderTrigger> {
        Some(LeaderTrigger {
            key: "MetaRight".into(),
            mode: TriggerMode::Tap,
            path: Vec::new(),
            hold_ms: DEFAULT_HOLD_MS,
        })
    }

    fn read(value: Value, default: Option<LeaderTrigger>) -> LeaderConfig {
        LeaderConfig::from_namespace(Some(&value), default).unwrap()
    }

    fn leader(id: &str, key: &str, mode: TriggerMode, hold_ms: u64) -> Leader {
        Leader {
            id: id.into(),
            name: format!("Leader {id}"),
            description: None,
            trigger: Trigger {
                key: key.into(),
                mode,
                hold_ms,
            },
            help_mode: HelpMode::Delayed,
            help_delay_ms: 2000,
            items: vec![action("a")],
        }
    }

    fn config(leaders: Vec<Leader>) -> LeaderConfig {
        LeaderConfig { leaders }
    }

    #[test]
    fn nothing_saved_gives_the_platform_default_leader() {
        let main = Leader {
            id: "leader-1".into(),
            name: "Main".into(),
            description: None,
            trigger: Trigger {
                key: "MetaRight".into(),
                mode: TriggerMode::Tap,
                hold_ms: 300,
            },
            help_mode: HelpMode::Delayed,
            help_delay_ms: 2000,
            items: Vec::new(),
        };
        for namespace in [None, Some(json!({}))] {
            let mac = LeaderConfig::from_namespace(namespace.as_ref(), mac_default()).unwrap();
            assert_eq!(mac, config(vec![main.clone()]));
            let other = LeaderConfig::from_namespace(namespace.as_ref(), None).unwrap();
            assert_eq!(other, LeaderConfig::default());
            assert!(other.leaders.is_empty());
        }
        assert_eq!(
            LeaderConfig::from_namespace(None, default_trigger()).unwrap(),
            read(json!({}), default_trigger())
        );
    }

    #[test]
    fn a_root_shortcut_becomes_the_main_leader_with_the_whole_tree() {
        let tree = vec![action("a"), submenu("w", "Work", vec![action("b")])];
        let migrated = read(
            json!({
                "rootShortcut": "Control+Alt+Space",
                "helpMode": "always",
                "helpDelayMs": 500,
                "items": tree,
            }),
            mac_default(),
        );
        assert_eq!(
            migrated,
            config(vec![Leader {
                id: "leader-1".into(),
                name: "Main".into(),
                description: None,
                trigger: Trigger {
                    key: "Control+Alt+Space".into(),
                    mode: TriggerMode::Shortcut,
                    hold_ms: DEFAULT_HOLD_MS,
                },
                help_mode: HelpMode::Always,
                help_delay_ms: 500,
                items: tree,
            }])
        );
    }

    #[test]
    fn each_old_trigger_becomes_a_leader_with_a_copy_of_its_menu() {
        let nested = submenu("n", "Notes", vec![action("c")]);
        let work = submenu("w", "Work", vec![action("b"), nested]);
        let tree = vec![action("a"), work.clone(), submenu("x", "Work", vec![])];
        let value = json!({
            "rootShortcut": "Control+Alt+KeyK",
            "triggers": [
                { "key": "Control+Alt+Space", "mode": "shortcut", "path": [] },
                { "key": "Tab", "mode": "hold", "path": ["w"], "holdMs": 450 },
                { "key": "F5", "mode": "tap", "path": ["w", "n"] },
                { "key": "F6", "mode": "tap", "path": ["missing"] },
                { "key": "F7", "mode": "tap", "path": ["a"] },
                { "key": "F8", "mode": "tap", "path": ["x"] },
                { "key": "Alt+Shift+Space", "mode": "shortcut" },
            ],
            "helpMode": "never",
            "helpDelayMs": 1500,
            "items": tree,
        });
        let migrated = read(value.clone(), None);
        let summary: Vec<_> = migrated
            .leaders
            .iter()
            .map(|l| {
                (
                    l.id.as_str(),
                    l.name.as_str(),
                    l.trigger.key.as_str(),
                    l.trigger.mode,
                    l.trigger.hold_ms,
                )
            })
            .collect();
        assert_eq!(
            summary,
            vec![
                (
                    "leader-1",
                    "Main",
                    "Control+Alt+Space",
                    TriggerMode::Shortcut,
                    300
                ),
                ("leader-2", "Work", "Tab", TriggerMode::Hold, 450),
                ("leader-3", "Notes", "F5", TriggerMode::Tap, 300),
                ("leader-4", "Leader 4", "F6", TriggerMode::Tap, 300),
                ("leader-5", "Leader 5", "F7", TriggerMode::Tap, 300),
                ("leader-6", "Work 2", "F8", TriggerMode::Tap, 300),
                (
                    "leader-7",
                    "Main 2",
                    "Alt+Shift+Space",
                    TriggerMode::Shortcut,
                    300
                ),
            ]
        );
        assert_eq!(migrated.leaders[0].items, tree);
        let MenuItem::Submenu {
            items: work_items, ..
        } = &work
        else {
            unreachable!()
        };
        assert_eq!(&migrated.leaders[1].items, work_items);
        assert_eq!(migrated.leaders[2].items, vec![action("c")]);
        for unresolved in &migrated.leaders[3..5] {
            assert!(unresolved.items.is_empty());
        }
        assert!(
            migrated
                .leaders
                .iter()
                .all(|l| { l.help_mode == HelpMode::Never && l.help_delay_ms == 1500 })
        );
        // The same file always migrates to the same leaders and IDs.
        assert_eq!(read(value, mac_default()), migrated);
    }

    #[test]
    fn a_tree_without_triggers_becomes_one_unbound_leader() {
        let tree = vec![action("a")];
        let migrated = read(
            json!({ "triggers": [], "helpMode": "always", "items": tree }),
            mac_default(),
        );
        assert_eq!(
            migrated,
            config(vec![Leader {
                id: "leader-1".into(),
                name: "Main".into(),
                description: None,
                trigger: Trigger {
                    key: String::new(),
                    mode: TriggerMode::Shortcut,
                    hold_ms: DEFAULT_HOLD_MS,
                },
                help_mode: HelpMode::Always,
                help_delay_ms: 2000,
                items: tree.clone(),
            }])
        );
        assert!(migrated.bindings(true).is_empty());
        // No default trigger elsewhere: the tree is kept the same way.
        assert_eq!(
            read(json!({ "items": tree }), None),
            migrated_default(&tree)
        );
        // Cleared triggers and no tree leave nothing.
        assert!(
            read(json!({ "triggers": [] }), mac_default())
                .leaders
                .is_empty()
        );
    }

    #[test]
    fn submenu_triggers_keep_the_root_menu_as_an_unbound_main() {
        let tree = vec![
            action("t"),
            MenuItem::Submenu {
                auto_label: None,
                key: "w".into(),
                label: "Work".into(),
                items: vec![action("b")],
            },
        ];
        let migrated = read(
            json!({ "triggers": [{ "key": "Tab", "mode": "hold", "path": ["w"] }], "items": tree }),
            None,
        );
        let names: Vec<_> = migrated
            .leaders
            .iter()
            .map(|leader| {
                (
                    leader.id.as_str(),
                    leader.name.as_str(),
                    leader.trigger.key.as_str(),
                )
            })
            .collect();
        assert_eq!(
            names,
            vec![("leader-2", "Main", ""), ("leader-1", "Work", "Tab")]
        );
        assert_eq!(migrated.leaders[0].items, tree);
        assert_eq!(migrated.bindings(true).len(), 1);
    }

    fn migrated_default(tree: &[MenuItem]) -> LeaderConfig {
        config(vec![Leader {
            id: "leader-1".into(),
            name: "Main".into(),
            description: None,
            trigger: Trigger::default(),
            help_mode: HelpMode::Delayed,
            help_delay_ms: 2000,
            items: tree.to_vec(),
        }])
    }

    #[test]
    fn saved_leaders_are_read_as_they_are() {
        let saved = config(vec![leader("a", "Tab", TriggerMode::Tap, 300)]);
        let mut value = serde_json::to_value(&saved).unwrap();
        value["rootShortcut"] = json!("Control+Alt+Space");
        value["items"] = json!([]);
        assert_eq!(read(value, mac_default()), saved);
        assert!(
            read(json!({ "leaders": [] }), mac_default())
                .leaders
                .is_empty()
        );
        assert!(LeaderConfig::from_namespace(Some(&json!({ "leaders": 3 })), None).is_err());
        assert!(LeaderConfig::from_namespace(Some(&json!({ "items": 3 })), None).is_err());
    }

    #[test]
    fn caps_lock_and_hyper_leaders_are_kept_and_checked_everywhere() {
        // An imported Caps Lock leader stays valid on any desktop, inactive
        // until this computer turns Caps Lock as Hyper on.
        let caps = config(vec![leader("a", "CapsLock", TriggerMode::Tap, 300)]);
        assert!(caps.validate_bindings().is_ok());
        assert_eq!(native_code("CapsLock"), Some(Code::CapsLock));
        assert!(
            config(vec![leader("a", "CapsLock", TriggerMode::Hold, 300)])
                .validate_bindings()
                .unwrap_err()
                .contains("Tap")
        );
        // Hyper clashes with its four-modifier spelling.
        let clash = config(vec![
            leader("a", "Hyper+KeyK", TriggerMode::Shortcut, 300),
            leader(
                "b",
                "Control+Alt+Shift+Super+KeyK",
                TriggerMode::Shortcut,
                300,
            ),
        ]);
        assert!(
            clash
                .validate_bindings()
                .unwrap_err()
                .contains("Two leaders")
        );
    }

    #[test]
    fn a_config_saves_only_its_leaders() {
        let value = serde_json::to_value(config(vec![Leader {
            items: vec![],
            ..leader("leader-1", "Control+Alt+Space", TriggerMode::Shortcut, 300)
        }]))
        .unwrap();
        assert_eq!(
            value,
            json!({
                "leaders": [{
                    "id": "leader-1",
                    "name": "Leader leader-1",
                    "trigger": { "key": "Control+Alt+Space", "mode": "shortcut", "holdMs": 300 },
                    "helpMode": "delayed",
                    "helpDelayMs": 2000,
                    "items": [],
                }]
            })
        );
        // Saves from the page need the list.
        assert!(serde_json::from_value::<LeaderConfig>(json!({})).is_err());
    }

    #[test]
    fn leader_descriptions_round_trip_and_old_configs_omit_them() {
        let described = Leader {
            description: Some("Daily apps and links".into()),
            ..leader("leader-1", "MetaRight", TriggerMode::Tap, 300)
        };
        let saved = config(vec![described.clone()]);
        assert!(saved.validate().is_ok());
        let value = serde_json::to_value(&saved).unwrap();
        assert_eq!(
            value["leaders"][0]["description"],
            json!("Daily apps and links")
        );
        assert_eq!(read(value, None), saved);

        // Old configs without description or with null load with None and never write the key.
        let legacy_shape = json!({
            "leaders": [{
                "id": "leader-1",
                "name": "Main",
                "trigger": { "key": "Tab", "mode": "tap", "holdMs": 300 },
                "helpMode": "delayed",
                "helpDelayMs": 2000,
                "items": [],
            }]
        });
        let loaded = read(legacy_shape, None);
        assert_eq!(loaded.leaders[0].description, None);
        assert!(
            serde_json::to_value(&loaded).unwrap()["leaders"][0]
                .get("description")
                .is_none()
        );

        let null_desc = json!({
            "leaders": [{
                "id": "leader-1",
                "name": "Main",
                "description": null,
                "trigger": { "key": "Tab", "mode": "tap", "holdMs": 300 },
                "helpMode": "delayed",
                "helpDelayMs": 2000,
                "items": [],
            }]
        });
        assert_eq!(read(null_desc, None).leaders[0].description, None);
    }

    #[test]
    fn each_leader_with_a_key_binds_its_own_root() {
        let leaders = config(vec![
            leader("a", "Control+Alt+Space", TriggerMode::Shortcut, 300),
            leader("b", "", TriggerMode::Tap, 300),
            leader("c", "Tab", TriggerMode::Hold, 450),
        ]);
        assert_eq!(
            leaders.bindings(true),
            vec![
                LeaderTrigger {
                    key: "Control+Alt+Space".into(),
                    mode: TriggerMode::Shortcut,
                    path: vec!["a".into()],
                    hold_ms: 300,
                },
                LeaderTrigger {
                    key: "Tab".into(),
                    mode: TriggerMode::Hold,
                    path: vec!["c".into()],
                    hold_ms: 450,
                },
            ]
        );
        assert_eq!(leaders.leader("b").unwrap().trigger.key, "");
        assert!(leaders.leader("missing").is_none());
    }

    #[test]
    fn leaders_need_unique_ids_and_names() {
        assert!(LeaderConfig::default().validate().is_ok());
        let mut unnamed = leader("a", "Tab", TriggerMode::Tap, 300);
        unnamed.name = "  ".into();
        assert_eq!(
            config(vec![unnamed]).validate().unwrap_err(),
            "Name each leader."
        );
        let mut no_id = leader("a", "", TriggerMode::Tap, 300);
        no_id.id = " ".into();
        assert!(config(vec![no_id]).validate().unwrap_err().contains("ID"));
        let twins = config(vec![
            leader("a", "", TriggerMode::Tap, 300),
            leader("a", "", TriggerMode::Tap, 300),
        ]);
        assert!(twins.validate().unwrap_err().contains("share an ID"));
        // Every leader's menu is checked.
        let mut bad_menu = leader("b", "", TriggerMode::Tap, 300);
        bad_menu.items = vec![action("a"), action("a")];
        assert!(
            config(vec![leader("a", "", TriggerMode::Tap, 300), bad_menu])
                .validate()
                .unwrap_err()
                .contains("Two items in one menu")
        );
    }

    #[test]
    fn keys_are_checked_across_all_leaders() {
        let check = |leaders: Vec<Leader>| config(leaders).validate();
        assert!(
            check(vec![
                leader("a", "Control+Alt+KeyK", TriggerMode::Shortcut, 300),
                leader("b", "Tab", TriggerMode::Hold, 300),
                leader("c", "F5", TriggerMode::Tap, 300),
            ])
            .is_ok()
        );

        // Unbound leaders never conflict.
        assert!(
            check(vec![
                leader("a", "", TriggerMode::Shortcut, 300),
                leader("b", "", TriggerMode::Hold, 0),
                leader("c", "", TriggerMode::Tap, 300),
            ])
            .is_ok()
        );

        // Different spellings of one shortcut, and one key in two modes.
        for (first, second) in [
            (
                ("Control+Alt+KeyK", TriggerMode::Shortcut),
                ("Option+Ctrl+K", TriggerMode::Shortcut),
            ),
            (("Tab", TriggerMode::Shortcut), ("Tab", TriggerMode::Hold)),
        ] {
            assert_eq!(
                check(vec![
                    leader("a", first.0, first.1, 300),
                    leader("b", second.0, second.1, 300),
                ])
                .unwrap_err(),
                format!("Two leaders use {}.", second.0)
            );
        }

        for reserved in ["Escape", "Backspace"] {
            assert!(
                check(vec![leader("a", reserved, TriggerMode::Shortcut, 300)])
                    .unwrap_err()
                    .contains("reserved"),
                "{reserved}"
            );
        }
        assert!(check(vec![leader("a", "Control+?", TriggerMode::Shortcut, 300)]).is_err());

        for bad in ["KeyA", "Shift+Tab"] {
            for mode in [TriggerMode::Tap, TriggerMode::Hold] {
                assert!(
                    check(vec![leader("a", bad, mode, 300)])
                        .unwrap_err()
                        .contains("not supported")
                );
            }
        }
        assert!(
            check(vec![leader("a", "Banana+", TriggerMode::Shortcut, 300)])
                .unwrap_err()
                .contains("Banana+")
        );

        for (ms, ok) in [
            (0, false),
            (1, true),
            (300, true),
            (5000, true),
            (5001, false),
        ] {
            assert_eq!(
                check(vec![leader("a", "Tab", TriggerMode::Hold, ms)]).is_ok(),
                ok,
                "hold_ms={ms}"
            );
        }
        // The threshold matters only for hold.
        assert!(check(vec![leader("a", "Tab", TriggerMode::Tap, 0)]).is_ok());
    }

    #[test]
    fn native_codes_accept_only_unmodified_supported_keys() {
        for &code in NATIVE_CODES {
            let key = code.to_string();
            assert_eq!(native_code(&key), Some(code), "{key}");
        }
        for key in ["Control+Tab", "KeyA", "Escape", ""] {
            assert!(native_code(key).is_none(), "{key}");
        }
    }

    #[test]
    fn raycast_deeplinks_must_include_a_command_target() {
        let with_url = |url: &str| MenuItem::Action {
            auto_label: None,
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
        let in_a_list = MenuItem::Action {
            auto_label: None,
            key: "r".into(),
            action: Box::new(Action {
                id: "r".into(),
                label: "Links".into(),
                targets: PlatformTargets {
                    macos: Target::Urls {
                        urls: vec!["https://example.com".into(), "raycast://".into()],
                    },
                    ..PlatformTargets::default()
                },
            }),
        };
        assert!(
            validate(&[in_a_list])
                .unwrap_err()
                .contains("full Raycast deeplink")
        );
    }

    #[test]
    fn bench_items_and_switch_mode_validate_and_reject_profile_id() {
        let switch_item: MenuItem = serde_json::from_value(json!({
            "type": "workspace",
            "key": "s",
            "label": "Switch to Work",
            "profileId": "work",
            "mode": "switch",
        }))
        .unwrap();
        assert!(matches!(
            switch_item,
            MenuItem::Workspace {
                mode: WorkspaceMode::Switch,
                ..
            }
        ));
        assert!(validate(&[switch_item]).is_ok());

        for run in ["back", "reapply"] {
            let bench: MenuItem = serde_json::from_value(json!({
                "type": "bench",
                "key": "b",
                "label": "Bench action",
                "run": run,
            }))
            .unwrap();
            assert!(validate(std::slice::from_ref(&bench)).is_ok());
            assert_eq!(serde_json::to_value(&bench).unwrap()["run"], run);
        }

        let unlabelled = MenuItem::Bench(BenchItem {
            key: "b".into(),
            auto_label: None,
            label: "  ".into(),
            run: BenchRun::Back,
        });
        assert!(validate(&[unlabelled]).is_err());

        let with_profile_id: Result<MenuItem, _> = serde_json::from_value(json!({
            "type": "bench",
            "key": "b",
            "label": "Previous bench",
            "run": "back",
            "profileId": "work",
        }));
        assert!(with_profile_id.is_err());
    }
}
