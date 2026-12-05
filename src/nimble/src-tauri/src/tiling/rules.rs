use serde::{Deserialize, Serialize};

use crate::runtime::action::{AppId, Platform};

use super::animation::AnimationConfig;
use super::tree::{InnerGaps, Mode, Rect};

const DEFAULT_INNER: i32 = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(untagged, deny_unknown_fields)]
pub enum InnerGapInput {
    All(i32),
    Axes {
        horizontal: Option<i32>,
        vertical: Option<i32>,
    },
}

impl InnerGapInput {
    fn resolve(self, fallback: InnerGaps) -> InnerGaps {
        match self {
            Self::All(gap) => InnerGaps::all(gap.max(0)),
            Self::Axes {
                horizontal,
                vertical,
            } => InnerGaps {
                horizontal: horizontal.unwrap_or(fallback.horizontal).max(0),
                vertical: vertical.unwrap_or(fallback.vertical).max(0),
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(from = "EdgesInput")]
pub struct Edges {
    pub top: i32,
    pub bottom: i32,
    pub left: i32,
    pub right: i32,
}

impl Edges {
    const fn all(value: i32) -> Self {
        Self {
            top: value,
            bottom: value,
            left: value,
            right: value,
        }
    }
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(untagged)]
enum EdgesInput {
    All(i32),
    Each {
        #[serde(default)]
        top: i32,
        #[serde(default)]
        bottom: i32,
        #[serde(default)]
        left: i32,
        #[serde(default)]
        right: i32,
    },
}

impl From<EdgesInput> for Edges {
    fn from(input: EdgesInput) -> Self {
        match input {
            EdgesInput::All(value) => Self::all(value),
            EdgesInput::Each {
                top,
                bottom,
                left,
                right,
            } => Self {
                top,
                bottom,
                left,
                right,
            },
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct EdgeOverrides {
    pub top: Option<i32>,
    pub bottom: Option<i32>,
    pub left: Option<i32>,
    pub right: Option<i32>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct DisplayRule {
    pub id: Option<String>,
    pub name: Option<String>,
    pub inner: Option<InnerGapInput>,
    pub outer: EdgeOverrides,
    /// This display's own layout; `None` uses the top-level `layout`. Zones join later as a third value.
    pub layout: Option<Mode>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct AppRule {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub platform: Option<Platform>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bundle_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exe: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aumid: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub desktop_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wm_class: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

pub type FloatRule = AppRule;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum AppPlacementRule {
    UseWorkspaceLayout,
    FloatOnWorkspace,
    ExcludeFromManagement,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ReleaseState {
    Releasing,
    Blocked,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingExclusionRelease {
    pub bundle_id: String,
    pub app_name: String,
    pub workspace: String,
    pub state: ReleaseState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

fn non_empty(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|value| !value.is_empty())
}

fn strip_desktop(value: &str) -> &str {
    let trimmed = value.trim();
    trimmed.strip_suffix(".desktop").unwrap_or(trimmed)
}

fn same_windows_exe(rule: &str, target: &str) -> bool {
    let rule = rule.trim().replace('/', "\\");
    let target = target.trim().replace('/', "\\");
    if rule.is_empty() || target.is_empty() {
        return false;
    }
    if rule.contains('\\') {
        rule.eq_ignore_ascii_case(&target)
    } else {
        let target_name = target.rsplit('\\').next().unwrap_or(&target);
        rule.eq_ignore_ascii_case(&target) || rule.eq_ignore_ascii_case(target_name)
    }
}

impl AppRule {
    pub fn effective_platform(&self) -> Option<Platform> {
        if let Some(platform) = self.platform {
            return Some(platform);
        }
        let macos = self.bundle_id.is_some() || self.app_name.is_some();
        let windows = self.exe.is_some() || self.aumid.is_some();
        let linux = self.desktop_id.is_some() || self.wm_class.is_some();
        match (macos, windows, linux) {
            (true, false, false) => Some(Platform::Macos),
            (false, true, false) => Some(Platform::Windows),
            (false, false, true) => Some(Platform::Linux),
            _ => None,
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        for value in [
            self.bundle_id.as_deref(),
            self.app_name.as_deref(),
            self.exe.as_deref(),
            self.aumid.as_deref(),
            self.desktop_id.as_deref(),
            self.wm_class.as_deref(),
        ]
        .into_iter()
        .flatten()
        {
            if value.trim().is_empty() {
                return Err("An app rule identity cannot be empty.".into());
            }
        }
        let macos = self.bundle_id.is_some() || self.app_name.is_some();
        let windows = self.exe.is_some() || self.aumid.is_some();
        let linux = self.desktop_id.is_some() || self.wm_class.is_some();
        let groups = usize::from(macos) + usize::from(windows) + usize::from(linux);
        if groups == 0 {
            return Err("Each app rule needs an app identity.".into());
        }
        if groups > 1 {
            return Err("Each app rule must match a single platform.".into());
        }
        if let Some(platform) = self.platform {
            let matches = match platform {
                Platform::Macos => macos,
                Platform::Windows => windows,
                Platform::Linux => linux,
            };
            if !matches {
                return Err(
                    "An app rule can only use identity fields for its declared platform.".into(),
                );
            }
        }
        Ok(())
    }

    pub fn matches_macos(&self, bundle_id: Option<&str>, app_name: &str) -> bool {
        if self.effective_platform() != Some(Platform::Macos) || self.validate().is_err() {
            return false;
        }
        let app_name = app_name.trim();
        non_empty(self.bundle_id.as_deref())
            .is_some_and(|id| bundle_id.is_some_and(|candidate| candidate == id))
            || non_empty(self.app_name.as_deref())
                .is_some_and(|name| !app_name.is_empty() && name.eq_ignore_ascii_case(app_name))
    }

    pub fn matches_windows(&self, exe: Option<&str>, aumid: Option<&str>) -> bool {
        if self.effective_platform() != Some(Platform::Windows) || self.validate().is_err() {
            return false;
        }
        non_empty(self.exe.as_deref())
            .is_some_and(|rule| exe.is_some_and(|candidate| same_windows_exe(rule, candidate)))
            || non_empty(self.aumid.as_deref())
                .is_some_and(|rule| aumid.is_some_and(|candidate| candidate.trim() == rule))
    }

    pub fn matches_linux(&self, desktop_id: Option<&str>, wm_class: Option<&str>) -> bool {
        if self.effective_platform() != Some(Platform::Linux) || self.validate().is_err() {
            return false;
        }
        non_empty(self.desktop_id.as_deref()).is_some_and(|rule| {
            desktop_id.is_some_and(|candidate| strip_desktop(candidate) == strip_desktop(rule))
        }) || non_empty(self.wm_class.as_deref())
            .is_some_and(|rule| wm_class.is_some_and(|candidate| candidate.trim() == rule))
    }

    pub fn matches_app(
        &self,
        platform: Platform,
        app: &AppId,
        app_name: Option<&str>,
        wm_class: Option<&str>,
    ) -> bool {
        if self.effective_platform() != Some(platform) {
            return false;
        }
        match (platform, app) {
            (Platform::Macos, AppId::BundleId { id }) => {
                self.matches_macos(Some(id.as_str()), app_name.unwrap_or(""))
            }
            (Platform::Windows, AppId::Exe { path }) => {
                self.matches_windows(Some(path.as_str()), None)
            }
            (Platform::Windows, AppId::Aumid { id }) => {
                self.matches_windows(None, Some(id.as_str()))
            }
            (Platform::Linux, AppId::DesktopId { id }) => {
                self.matches_linux(Some(id.as_str()), wm_class)
            }
            _ => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(untagged)]
pub enum ShortcutValue {
    Command(String),
    Run(RunCommand),
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunCommand {
    pub run: String,
}

impl From<&str> for ShortcutValue {
    fn from(command: &str) -> Self {
        Self::Command(command.to_owned())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ShortcutConfig {
    pub direct: std::collections::BTreeMap<String, ShortcutValue>,
    pub service: std::collections::BTreeMap<String, String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct HookConfig {
    #[serde(rename = "workspaceChanged", alias = "deskChanged")]
    pub desk_changed: Option<String>,
    pub focus_changed: Option<String>,
}

use crate::runtime::known_displays::display_label;

pub fn named_display<'a, T>(
    wanted: &str,
    displays: &'a [T],
    name: impl Fn(&T) -> &str,
) -> Option<&'a T> {
    let wanted = display_label(wanted);
    if wanted.is_empty() {
        return None;
    }
    let mut exact = displays.iter().filter(|d| display_label(name(d)) == wanted);
    if let Some(first) = exact.next() {
        return exact.next().is_none().then_some(first);
    }
    let mut partial = displays
        .iter()
        .filter(|d| display_label(name(d)).contains(&wanted));
    match (partial.next(), partial.next()) {
        (Some(only), None) => Some(only),
        _ => None,
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct TilingConfig {
    pub inner: InnerGapInput,
    pub outer: Edges,
    pub layout: Mode,
    pub accordion_padding: i32,
    pub animation: AnimationConfig,
    pub displays: Vec<DisplayRule>,
    pub float: Vec<AppRule>,
    pub exclude: Vec<AppRule>,
    pub shortcuts: ShortcutConfig,
    pub hooks: HookConfig,
    #[serde(skip)]
    #[schemars(skip)]
    pub problems: Vec<String>,
}

impl Default for TilingConfig {
    fn default() -> Self {
        Self {
            inner: InnerGapInput::All(DEFAULT_INNER),
            outer: Edges::all(10),
            layout: Mode::Tiles,
            accordion_padding: 30,
            animation: AnimationConfig::default(),
            displays: Vec::new(),
            float: Vec::new(),
            exclude: Vec::new(),
            shortcuts: ShortcutConfig::default(),
            hooks: HookConfig::default(),
            problems: Vec::new(),
        }
    }
}

impl TilingConfig {
    pub fn from_namespace(value: Option<&serde_json::Value>) -> Result<Self, String> {
        let Some(value) = value else {
            return Ok(Self::default());
        };
        let mut value = value.clone();
        let mut problems = Vec::new();
        let mut tables = Vec::new();
        for table in ["float", "exclude"] {
            let mut rules = Vec::new();
            let raw = value
                .as_object_mut()
                .and_then(|object| object.remove(table));
            match raw {
                None => {}
                Some(serde_json::Value::Array(entries)) => {
                    for (index, entry) in entries.into_iter().enumerate() {
                        let number = index + 1;
                        match serde_json::from_value::<AppRule>(entry) {
                            Ok(rule) => {
                                if let Err(error) = rule.validate() {
                                    problems.push(format!("[[{table}]] rule {number}: {error}"));
                                }
                                rules.push(rule);
                            }
                            Err(error) => {
                                problems.push(format!("[[{table}]] rule {number}: {error}"));
                            }
                        }
                    }
                }
                Some(_) => problems.push(format!("`{table}` must be a list of [[{table}]] rules.")),
            }
            tables.push(rules);
        }
        let mut config: Self = serde_json::from_value(value)
            .map_err(|error| format!("The tiling settings are not valid: {error}"))?;
        config.exclude = tables.pop().unwrap_or_default();
        config.float = tables.pop().unwrap_or_default();
        config.problems = problems;
        Ok(config)
    }

    pub fn rule_problems(&self) -> Vec<String> {
        self.problems.clone()
    }

    pub fn excludes_macos(&self, bundle_id: Option<&str>, app_name: &str) -> bool {
        self.exclude
            .iter()
            .any(|rule| rule.matches_macos(bundle_id, app_name))
    }

    pub fn excludes_windows(&self, exe: Option<&str>, aumid: Option<&str>) -> bool {
        self.exclude
            .iter()
            .any(|rule| rule.matches_windows(exe, aumid))
    }

    pub fn excludes_linux(&self, desktop_id: Option<&str>, wm_class: Option<&str>) -> bool {
        self.exclude
            .iter()
            .any(|rule| rule.matches_linux(desktop_id, wm_class))
    }

    pub fn excludes_app(
        &self,
        platform: Platform,
        app: &AppId,
        app_name: Option<&str>,
        wm_class: Option<&str>,
    ) -> bool {
        self.exclude
            .iter()
            .any(|rule| rule.matches_app(platform, app, app_name, wm_class))
    }

    pub fn floats(&self, bundle_id: Option<&str>, app_name: &str) -> bool {
        !self.excludes_macos(bundle_id, app_name)
            && self
                .float
                .iter()
                .any(|rule| rule.matches_macos(bundle_id, app_name))
    }

    pub fn placement_rule_macos(
        &self,
        bundle_id: Option<&str>,
        app_name: &str,
    ) -> AppPlacementRule {
        if self.excludes_macos(bundle_id, app_name) {
            AppPlacementRule::ExcludeFromManagement
        } else if self.floats(bundle_id, app_name) {
            AppPlacementRule::FloatOnWorkspace
        } else {
            AppPlacementRule::UseWorkspaceLayout
        }
    }

    pub fn with_display_names(mut self, names: &[&str]) -> Self {
        let exact: Vec<String> = self
            .displays
            .iter()
            .filter(|rule| rule.id.is_none())
            .filter_map(|rule| rule.name.as_deref().map(display_label))
            .filter(|wanted| names.iter().any(|n| display_label(n) == *wanted))
            .collect();
        self.displays.retain_mut(|rule| {
            if rule.id.is_some() {
                return true;
            }
            let Some(wanted) = &rule.name else {
                return false;
            };
            let Some(found) = named_display(wanted, names, |n| n) else {
                return false;
            };
            let label = display_label(found);
            if label != display_label(wanted) && exact.contains(&label) {
                return false;
            }
            rule.name = Some(label);
            true
        });
        self
    }

    fn rule(&self, id: &str, name: &str) -> Option<&DisplayRule> {
        self.displays
            .iter()
            .find(|rule| rule.id.as_deref() == Some(id))
            .or_else(|| {
                let name = display_label(name);
                if name.is_empty() {
                    return None;
                }
                self.displays.iter().find(|rule| {
                    rule.id.is_none()
                        && rule
                            .name
                            .as_deref()
                            .is_some_and(|n| display_label(n) == name)
                })
            })
    }

    pub fn layout_for(&self, id: &str, name: &str) -> Mode {
        self.rule(id, name)
            .and_then(|rule| rule.layout)
            .unwrap_or(self.layout)
    }

    /// The display rules that set a layout, so adding or editing a gap-only rule never retiles.
    pub fn display_layouts(&self) -> Vec<(Option<&str>, Option<&str>, Mode)> {
        self.displays
            .iter()
            .filter_map(|rule| Some((rule.id.as_deref(), rule.name.as_deref(), rule.layout?)))
            .collect()
    }

    pub fn inner_for(&self, id: &str, name: &str) -> InnerGaps {
        let global = self.inner.resolve(InnerGaps::all(DEFAULT_INNER));
        self.rule(id, name)
            .and_then(|rule| rule.inner)
            .map_or(global, |inner| inner.resolve(global))
    }

    pub fn tiling_area(&self, id: &str, name: &str, visible: Rect) -> Rect {
        let visible = crate::bar::available_area(id, visible);
        let overrides = self.rule(id, name).map(|rule| &rule.outer);
        let pick = |side: Option<i32>, default: i32| side.unwrap_or(default).max(0);
        let top = pick(overrides.and_then(|o| o.top), self.outer.top);
        let bottom = pick(overrides.and_then(|o| o.bottom), self.outer.bottom);
        let left = pick(overrides.and_then(|o| o.left), self.outer.left);
        let right = pick(overrides.and_then(|o| o.right), self.outer.right);
        let (top, bottom) = bounded(top, bottom, visible.height);
        let (left, right) = bounded(left, right, visible.width);
        Rect {
            x: visible.x + left,
            y: visible.y + top,
            width: (visible.width - left - right).max(0),
            height: (visible.height - top - bottom).max(0),
        }
    }
}

fn bounded(first: i32, second: i32, length: i32) -> (i32, i32) {
    let limit = (length / 2).max(0);
    let total = first + second;
    if total <= limit {
        return (first, second);
    }
    let first = (i64::from(first) * i64::from(limit) / i64::from(total)) as i32;
    (first, limit - first)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn reference() -> TilingConfig {
        TilingConfig::from_namespace(Some(&json!({
            "inner": 8,
            "outer": 10,
            "displays": [
                {"name": "HISENSE", "outer": {"top": 50}},
                {"name": "SAMSUNG", "outer": {"top": 680, "bottom": 120}},
                {"id": "UUID-2", "name": "SAMSUNG", "inner": 4}
            ],
            "float": [{"bundleId": "com.apple.systempreferences"}, {"appName": "Calculator"}]
        })))
        .unwrap()
    }

    fn visible(width: i32, height: i32) -> Rect {
        Rect {
            x: 0,
            y: 25,
            width,
            height,
        }
    }

    #[test]
    fn missing_settings_use_the_reference_gaps() {
        let config = TilingConfig::from_namespace(None).unwrap();
        assert_eq!(config.inner, InnerGapInput::All(8));
        assert_eq!(config.outer, Edges::all(10));
        assert!(TilingConfig::from_namespace(Some(&json!({"inner": "wide"}))).is_err());
        let sides: TilingConfig = serde_json::from_value(json!({"outer": {"left": 3}})).unwrap();
        assert_eq!(
            sides.outer,
            Edges {
                top: 0,
                bottom: 0,
                left: 3,
                right: 0
            }
        );
    }

    #[test]
    fn split_inner_gaps_inherit_each_axis_from_the_global_setting() {
        let config = TilingConfig::from_namespace(Some(&json!({
            "inner": {"horizontal": 8, "vertical": 12},
            "displays": [
                {"name": "HISENSE", "inner": {"vertical": 25}},
                {"name": "SAMSUNG", "inner": {"horizontal": 5}},
                {"id": "UUID-2", "inner": {"horizontal": -3}},
                {"name": "Built-in", "inner": 4}
            ]
        })))
        .unwrap();
        for (id, name, horizontal, vertical) in [
            ("", "", 8, 12),
            ("UUID-1", "HISENSE", 8, 25),
            ("UUID-3", "SAMSUNG", 5, 12),
            ("UUID-2", "HISENSE", 0, 12),
            ("UUID-4", "Built-in", 4, 4),
        ] {
            assert_eq!(
                config.inner_for(id, name),
                InnerGaps {
                    horizontal,
                    vertical
                }
            );
        }

        let config =
            TilingConfig::from_namespace(Some(&json!({"inner": {"vertical": 12}}))).unwrap();
        assert_eq!(
            config.inner_for("", ""),
            InnerGaps {
                horizontal: 8,
                vertical: 12
            }
        );
        for invalid in [
            json!({"inner": {"left": 8}}),
            json!({"displays": [{"name": "HISENSE", "inner": {"vertical": "wide"}}]}),
        ] {
            assert!(
                TilingConfig::from_namespace(Some(&invalid)).is_err(),
                "{invalid}"
            );
        }
    }

    #[test]
    fn a_display_can_have_its_own_layout() {
        let config = TilingConfig::from_namespace(Some(&json!({
            "layout": "tiles",
            "displays": [
                {"id": "UUID-1", "layout": "accordion"},
                {"name": "DELL", "inner": 4}
            ]
        })))
        .unwrap();
        assert_eq!(config.layout_for("UUID-1", "HISENSE"), Mode::Accordion);
        assert_eq!(config.layout_for("UUID-2", "DELL"), Mode::Tiles);
        assert_eq!(config.layout_for("UUID-3", "LG"), Mode::Tiles);
        assert_eq!(
            config.display_layouts(),
            [(Some("UUID-1"), None, Mode::Accordion)]
        );
    }

    #[test]
    fn display_gaps_match_the_stable_id_before_the_name() {
        let config = reference();
        assert_eq!(
            config.tiling_area("UUID-1", "HISENSE", visible(3840, 2135)),
            Rect {
                x: 10,
                y: 75,
                width: 3820,
                height: 2075
            }
        );
        assert_eq!(
            config.tiling_area("UUID-3", "Samsung", visible(2560, 2160)),
            Rect {
                x: 10,
                y: 705,
                width: 2540,
                height: 1360
            }
        );
        assert_eq!(config.inner_for("UUID-3", "SAMSUNG"), InnerGaps::all(8));
        assert_eq!(config.inner_for("UUID-2", "SAMSUNG"), InnerGaps::all(4));
        assert_eq!(
            config.tiling_area("UUID-2", "SAMSUNG", visible(1000, 1000)),
            Rect {
                x: 10,
                y: 35,
                width: 980,
                height: 980
            }
        );
        assert_eq!(
            config.inner_for("Built-in", "Built-in Retina Display"),
            InnerGaps::all(8)
        );
    }

    #[test]
    fn display_rules_match_a_unique_part_of_a_name_after_an_exact_name() {
        let config = TilingConfig::from_namespace(Some(&json!({
            "displays": [
                {"name": "hisense", "inner": 1},
                {"name": "sams", "inner": 2},
                {"name": "DELL", "inner": 3},
                {"name": "Retina", "inner": 4},
                {"id": "UUID-1", "name": "LG", "inner": 5}
            ]
        })))
        .unwrap();
        let names = [
            "HISENSE",
            "HISENSE 2",
            "SAMSUNG Odyssey",
            "DELL U2720Q",
            "DELL P2419H",
            "Built-in Retina Display",
            "LG UltraFine",
        ];
        let resolved = config.with_display_names(&names);
        assert_eq!(resolved.inner_for("a", "HISENSE"), InnerGaps::all(1));
        assert_eq!(resolved.inner_for("b", "HISENSE 2"), InnerGaps::all(8));
        assert_eq!(
            resolved.inner_for("c", "Samsung Odyssey"),
            InnerGaps::all(2)
        );
        assert_eq!(resolved.inner_for("d", "DELL U2720Q"), InnerGaps::all(8));
        assert_eq!(
            resolved.inner_for("e", "Built-in Retina Display"),
            InnerGaps::all(4)
        );
        assert_eq!(resolved.inner_for("f", "LG UltraFine"), InnerGaps::all(8));
        assert_eq!(
            resolved.inner_for("UUID-1", "LG UltraFine"),
            InnerGaps::all(5)
        );
        assert_eq!(named_display("", &names, |n| n), None);
    }

    #[test]
    fn duplicate_labels_only_apply_the_rule_for_the_selected_id() {
        let config = TilingConfig::from_namespace(Some(&json!({
            "displays": [{"name": "DELL", "inner": 2}, {"id": "second", "inner": 4}]
        })))
        .unwrap();
        let both = config.clone().with_display_names(&["DELL", "dell"]);
        assert_eq!(both.inner_for("first", "DELL"), InnerGaps::all(8));
        assert_eq!(both.inner_for("second", "dell"), InnerGaps::all(4));
        assert_eq!(
            config
                .with_display_names(&["dell"])
                .inner_for("new", "dell"),
            InnerGaps::all(2)
        );
    }

    #[test]
    fn an_exact_display_rule_wins_over_an_earlier_partial_one() {
        let config = TilingConfig::from_namespace(Some(&json!({
            "displays": [
                {"name": "U2720", "inner": 5},
                {"name": "dell u2720q", "inner": 10},
                {"name": "P2419", "inner": 6}
            ]
        })))
        .unwrap()
        .with_display_names(&["DELL U2720Q", "DELL P2419H"]);
        assert_eq!(config.inner_for("a", "DELL U2720Q"), InnerGaps::all(10));
        assert_eq!(config.inner_for("b", "DELL P2419H"), InnerGaps::all(6));
    }

    #[test]
    fn shortcut_values_and_hooks_read_from_the_namespace() {
        let config = TilingConfig::from_namespace(Some(&json!({
            "shortcuts": {"direct": {"Alt+1": "desk-switch 1", "Alt+C": {"run": "open -a Calendar"}}},
            "hooks": {"deskChanged": "bar --desk", "focusChanged": "bar --app"}
        })))
        .unwrap();
        assert_eq!(config.shortcuts.direct["Alt+1"], "desk-switch 1".into());
        assert_eq!(
            config.shortcuts.direct["Alt+C"],
            ShortcutValue::Run(RunCommand {
                run: "open -a Calendar".into()
            })
        );
        assert_eq!(config.hooks.desk_changed.as_deref(), Some("bar --desk"));
        assert_eq!(config.hooks.focus_changed.as_deref(), Some("bar --app"));
        for bad in [
            json!({"shortcuts": {"direct": {"Alt+C": {"run": "x", "cwd": "/"}}}}),
            json!({"hooks": {"onFocus": "x"}}),
        ] {
            assert!(TilingConfig::from_namespace(Some(&bad)).is_err(), "{bad}");
        }
    }

    #[test]
    fn small_displays_keep_half_their_visible_area() {
        let config = reference();
        let area = config.tiling_area("UUID-9", "SAMSUNG", visible(1280, 800));
        assert_eq!(area.height, 400);
        assert_eq!(area.y, 25 + 340);
        assert!(area.y + area.height <= 25 + 800);
    }

    #[test]
    fn float_rules_match_bundle_ids_exactly_and_names_without_case() {
        let config = reference();
        assert!(config.floats(Some("com.apple.systempreferences"), "System Settings"));
        assert!(config.floats(None, "calculator"));
        assert!(!config.floats(Some("com.apple.Safari"), "Safari"));
        assert!(!config.floats(Some("com.apple.systempreferences.extra"), "System Settings"));
        assert!(!config.floats(None, "Calculator Plus"));
    }

    #[test]
    fn exclude_rules_qualify_by_platform_and_win_over_float() {
        let config = TilingConfig::from_namespace(Some(&json!({
            "float": [
                {"bundleId": "com.grabit.app"},
                {"platform": "macos", "appName": "Calculator"}
            ],
            "exclude": [
                {"platform": "macos", "bundleId": "com.grabit.app"},
                {"platform": "macos", "bundleId": "com.grabit.app"},
                {"appName": "BentoBox"},
                {"platform": "windows", "exe": "C:\\Program Files\\GrabIt\\GrabIt.exe"},
                {"platform": "windows", "exe": "Tool.exe"},
                {"platform": "windows", "aumid": "Contoso.GrabIt_8wekyb3d8bbwe!App"},
                {"platform": "linux", "desktopId": "org.grabit.App.desktop"},
                {"platform": "linux", "wmClass": "GrabIt"}
            ]
        })))
        .unwrap();

        assert!(config.excludes_macos(Some("com.grabit.app"), "Grab-it"));
        assert!(!config.floats(Some("com.grabit.app"), "Grab-it"));
        assert_eq!(
            config.placement_rule_macos(Some("com.grabit.app"), "Grab-it"),
            AppPlacementRule::ExcludeFromManagement
        );
        assert_eq!(
            config.placement_rule_macos(None, "Calculator"),
            AppPlacementRule::FloatOnWorkspace
        );
        assert_eq!(
            config.placement_rule_macos(Some("com.apple.Safari"), "Safari"),
            AppPlacementRule::UseWorkspaceLayout
        );
        assert!(config.excludes_macos(None, "bentobox"));
        assert!(!config.excludes_macos(None, "BentoBox Helper"));

        assert!(config.excludes_windows(Some("c:/program files/grabit/grabit.exe"), None));
        assert!(!config.excludes_windows(Some("D:\\Other\\GrabIt.exe"), None));
        assert!(config.excludes_windows(Some("D:\\Tools\\tool.EXE"), None));
        assert!(!config.excludes_windows(Some("D:\\Tools\\OtherTool.exe"), None));
        assert!(config.excludes_windows(None, Some("Contoso.GrabIt_8wekyb3d8bbwe!App")));
        assert!(!config.excludes_windows(None, Some("Contoso.GrabIt_8wekyb3d8bbwe!Other")));

        assert!(config.excludes_linux(Some("org.grabit.App"), None));
        assert!(config.excludes_linux(Some("org.grabit.App.desktop"), None));
        assert!(!config.excludes_linux(Some("org.grabit.Other"), None));
        assert!(config.excludes_linux(None, Some("GrabIt")));
        assert!(!config.excludes_linux(None, Some("grabit")));

        assert!(!config.excludes_app(
            Platform::Windows,
            &AppId::BundleId {
                id: "com.grabit.app".into()
            },
            Some("BentoBox"),
            None,
        ));
        assert!(!config.excludes_app(
            Platform::Linux,
            &AppId::DesktopId {
                id: "com.grabit.app".into()
            },
            Some("BentoBox"),
            Some("BentoBox"),
        ));
        assert!(config.excludes_app(
            Platform::Macos,
            &AppId::BundleId {
                id: "com.grabit.app".into()
            },
            None,
            None,
        ));
        assert!(config.excludes_app(
            Platform::Windows,
            &AppId::Exe {
                path: "C:\\Program Files\\GrabIt\\GrabIt.exe".into()
            },
            None,
            None,
        ));
        assert!(config.excludes_app(
            Platform::Linux,
            &AppId::DesktopId {
                id: "org.other.App".into()
            },
            None,
            Some("GrabIt"),
        ));

        for invalid in [
            json!({}),
            json!({"bundleId": "   "}),
            json!({"bundleId": "com.a.b", "exe": "a.exe"}),
            json!({"platform": "macos", "bundleId": "com.a.b", "exe": "a.exe"}),
            json!({"platform": "windows", "bundleId": "com.a.b"}),
            json!({"platform": "linux", "exe": "a.exe"}),
            json!({"platform": "macos", "desktopId": "org.a.b"}),
        ] {
            let config = TilingConfig::from_namespace(Some(&json!({
                "float": [{"appName": "Calculator"}],
                "exclude": [invalid.clone(), {"bundleId": "com.grabit.app"}]
            })))
            .unwrap();
            assert_eq!(config.rule_problems().len(), 1, "{invalid}");
            assert!(config.rule_problems()[0].starts_with("[[exclude]] rule 1: "));
            assert!(config.excludes_macos(Some("com.grabit.app"), "Grab-it"));
            assert!(!config.excludes_macos(Some("com.a.b"), ""));
            assert!(!config.excludes_windows(Some("a.exe"), None));
            assert!(!config.excludes_linux(Some("org.a.b"), None));
        }
        assert!(config.rule_problems().is_empty());

        let config = TilingConfig::from_namespace(Some(&json!({
            "inner": 4,
            "float": [{"appName": "Calculator"}, {"bundleId": 5}],
            "exclude": [
                {"platform": "amiga", "bundleId": "com.a.b"},
                {"bundleId": "com.grabit.app"}
            ]
        })))
        .unwrap();
        assert_eq!(config.float.len(), 1);
        assert_eq!(config.exclude.len(), 1);
        assert!(config.excludes_macos(Some("com.grabit.app"), "Grab-it"));
        assert!(config.floats(None, "Calculator"));
        let problems = config.rule_problems();
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert!(problems[0].starts_with("[[float]] rule 2: "));
        assert!(problems[1].starts_with("[[exclude]] rule 1: "));
        let not_a_list =
            TilingConfig::from_namespace(Some(&json!({"exclude": "com.grabit.app"}))).unwrap();
        assert!(not_a_list.exclude.is_empty());
        assert_eq!(not_a_list.rule_problems().len(), 1);
        assert!(TilingConfig::from_namespace(Some(&json!({"inner": "wide"}))).is_err());
    }
}
