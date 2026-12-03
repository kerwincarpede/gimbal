//! The `tiling` namespace, at the top of `tiling.toml`: gaps, per-display overrides,
//! app placement rules (`[[float]]`, `[[exclude]]`) and the root layout.

use serde::{Deserialize, Serialize};

use crate::runtime::action::{AppId, Platform};

use super::animation::AnimationConfig;
use super::tree::{InnerGaps, Mode, Rect};

const DEFAULT_INNER: i32 = 8;

/// A gap in points for both axes, or separate side-by-side and stacked gaps.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(untagged, deny_unknown_fields)]
pub enum InnerGapInput {
    /// One gap for both axes.
    All(i32),
    /// Gaps by axis. An omitted axis keeps the default for that axis.
    Axes {
        /// Gap between side-by-side tiles.
        horizontal: Option<i32>,
        /// Gap between stacked tiles.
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

/// Gaps on each side of a display's visible area, in points.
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

/// One number for every side, or each side named.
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

/// Sides a display rule changes; the others keep the default outer gap.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct EdgeOverrides {
    pub top: Option<i32>,
    pub bottom: Option<i32>,
    pub left: Option<i32>,
    pub right: Option<i32>,
}

/// Gaps for one display, matched by its stable ID first and then by name.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct DisplayRule {
    pub id: Option<String>,
    pub name: Option<String>,
    pub inner: Option<InnerGapInput>,
    pub outer: EdgeOverrides,
}

/// Identifies an app on one platform for `[[float]]` and `[[exclude]]` rules.
///
/// Mirrors `AppRule` in `src/workspace/api.ts`.
///
/// Each rule applies only to one platform: its explicit `platform`, or the
/// platform implied by its identity fields (`bundleId`/`appName` on macOS,
/// `exe`/`aumid` on Windows, `desktopId`/`wmClass` on Linux).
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
    /// The name App rules shows for the app, which also groups an app's
    /// several IDs into one row. Never used to match a window.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// Alias for app rules in `[[float]]`.
pub type FloatRule = AppRule;

/// Effective placement rule for an app. Removing a rule restores
/// `UseWorkspaceLayout` rather than storing a default rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum AppPlacementRule {
    UseWorkspaceLayout,
    FloatOnWorkspace,
    ExcludeFromManagement,
}

/// Where returning an excluded app's parked window stands.
///
/// Mirrors `ReleaseState` in `src/workspace/api.ts`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ReleaseState {
    /// Nimble is bringing the window back into view and still manages it.
    Releasing,
    /// The window could not come back yet; `reason` says why.
    Blocked,
}

/// A parked window belonging to an excluded app that still needs to return to
/// view before Nimble releases ownership of it.
///
/// Mirrors `PendingExclusionRelease` in `src/workspace/api.ts`.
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
    /// The single platform this rule applies to, from `platform` or its
    /// platform-specific identity fields.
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

    /// Rejects empty identity strings, missing identities and cross-platform
    /// field combinations so rules never match on the wrong host.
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

    /// Whether this rule matches a macOS app by exact bundle ID or app name.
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

    /// Whether this rule matches a Windows app by executable path/name or AUMID.
    pub fn matches_windows(&self, exe: Option<&str>, aumid: Option<&str>) -> bool {
        if self.effective_platform() != Some(Platform::Windows) || self.validate().is_err() {
            return false;
        }
        non_empty(self.exe.as_deref())
            .is_some_and(|rule| exe.is_some_and(|candidate| same_windows_exe(rule, candidate)))
            || non_empty(self.aumid.as_deref())
                .is_some_and(|rule| aumid.is_some_and(|candidate| candidate.trim() == rule))
    }

    /// Whether this rule matches an X11 app by desktop entry ID or WM_CLASS.
    pub fn matches_linux(&self, desktop_id: Option<&str>, wm_class: Option<&str>) -> bool {
        if self.effective_platform() != Some(Platform::Linux) || self.validate().is_err() {
            return false;
        }
        non_empty(self.desktop_id.as_deref()).is_some_and(|rule| {
            desktop_id.is_some_and(|candidate| strip_desktop(candidate) == strip_desktop(rule))
        }) || non_empty(self.wm_class.as_deref())
            .is_some_and(|rule| wm_class.is_some_and(|candidate| candidate.trim() == rule))
    }

    /// Whether this rule matches a Bench app identity on `platform`.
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

/// What a direct shortcut does: a window or desk command, or a shell
/// command it runs on each press.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(untagged)]
pub enum ShortcutValue {
    /// A window command such as `focus left`, or a desk command such as
    /// `desk-switch 1`.
    Command(String),
    /// A shell command, such as `{ run = "open -a Terminal" }`.
    Run(RunCommand),
}

/// A shell command run with `sh -c` when its key is pressed.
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

/// Direct chords and the temporary bindings active in one-shot service mode.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ShortcutConfig {
    pub direct: std::collections::BTreeMap<String, ShortcutValue>,
    pub service: std::collections::BTreeMap<String, String>,
}

/// Shell commands Nimble runs when the focused desk or window changes, for a
/// status bar such as SketchyBar. Each runs with the focused desk and app in
/// its environment.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct HookConfig {
    /// Runs when another desk becomes the focused desk.
    #[serde(rename = "workspaceChanged", alias = "deskChanged")]
    pub desk_changed: Option<String>,
    /// Runs when another window or app takes focus.
    pub focus_changed: Option<String>,
}

/// The display a configured name means: one named exactly, ignoring case,
/// else the only display whose name contains it, ignoring case. A part that
/// matches several displays matches none, so a rule never lands by chance.
pub fn named_display<'a, T>(
    wanted: &str,
    displays: &'a [T],
    name: impl Fn(&T) -> &str,
) -> Option<&'a T> {
    if wanted.is_empty() {
        return None;
    }
    if let Some(exact) = displays
        .iter()
        .find(|d| name(d).eq_ignore_ascii_case(wanted))
    {
        return Some(exact);
    }
    let wanted = wanted.to_lowercase();
    let mut partial = displays
        .iter()
        .filter(|d| name(d).to_lowercase().contains(&wanted));
    match (partial.next(), partial.next()) {
        (Some(only), None) => Some(only),
        _ => None,
    }
}

/// The whole `tiling` namespace.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct TilingConfig {
    pub inner: InnerGapInput,
    pub outer: Edges,
    pub layout: Mode,
    pub accordion_padding: i32,
    /// Whether retiling glides windows to their tiles.
    pub animation: AnimationConfig,
    pub displays: Vec<DisplayRule>,
    pub float: Vec<AppRule>,
    pub exclude: Vec<AppRule>,
    pub shortcuts: ShortcutConfig,
    pub hooks: HookConfig,
    /// Why each unusable `[[float]]` or `[[exclude]]` entry matches nothing,
    /// found while reading the namespace.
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
    /// Reads the namespace; a missing one gives the defaults.
    ///
    /// Each `[[float]]` and `[[exclude]]` entry is read on its own. An entry
    /// that can't be read, or that names no usable app, matches nothing and
    /// is listed in `problems`; it never invalidates the other rules or
    /// settings, so one typo can't switch off every exclusion.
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

    /// Why each unusable `[[float]]` or `[[exclude]]` entry matches nothing.
    pub fn rule_problems(&self) -> Vec<String> {
        self.problems.clone()
    }

    /// Whether a macOS app is excluded from window management and Bench placement.
    pub fn excludes_macos(&self, bundle_id: Option<&str>, app_name: &str) -> bool {
        self.exclude
            .iter()
            .any(|rule| rule.matches_macos(bundle_id, app_name))
    }

    /// Whether a Windows app is excluded from Bench placement.
    pub fn excludes_windows(&self, exe: Option<&str>, aumid: Option<&str>) -> bool {
        self.exclude
            .iter()
            .any(|rule| rule.matches_windows(exe, aumid))
    }

    /// Whether an X11 app is excluded from Bench placement.
    pub fn excludes_linux(&self, desktop_id: Option<&str>, wm_class: Option<&str>) -> bool {
        self.exclude
            .iter()
            .any(|rule| rule.matches_linux(desktop_id, wm_class))
    }

    /// Whether a Bench app is excluded on `platform`.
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

    /// Whether an app's windows float on their Workspace instead of tiling.
    /// Exclusion always wins over float rules.
    pub fn floats(&self, bundle_id: Option<&str>, app_name: &str) -> bool {
        !self.excludes_macos(bundle_id, app_name)
            && self
                .float
                .iter()
                .any(|rule| rule.matches_macos(bundle_id, app_name))
    }

    /// The effective placement rule for a macOS app: Exclude wins over Float,
    /// and no matching rule means Use Workspace layout.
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

    /// Gives each display rule that names part of a connected display's
    /// name that display's full name, so the rule matches it. A rule whose
    /// name matches exactly, or matches no display or several, is unchanged,
    /// and so is one for a display another rule names exactly: the exact
    /// rule wins wherever it is listed.
    pub fn with_display_names(mut self, names: &[&str]) -> Self {
        let exact: Vec<String> = self
            .displays
            .iter()
            .filter(|rule| rule.id.is_none())
            .filter_map(|rule| rule.name.as_deref())
            .filter(|wanted| names.iter().any(|n| n.eq_ignore_ascii_case(wanted)))
            .map(str::to_owned)
            .collect();
        for rule in &mut self.displays {
            if rule.id.is_none()
                && let Some(wanted) = &rule.name
                && let Some(found) = named_display(wanted, names, |n| n)
                && !exact.iter().any(|e| e.eq_ignore_ascii_case(found))
            {
                rule.name = Some((*found).to_owned());
            }
        }
        self
    }

    fn rule(&self, id: &str, name: &str) -> Option<&DisplayRule> {
        self.displays
            .iter()
            .find(|rule| rule.id.as_deref() == Some(id))
            .or_else(|| {
                self.displays.iter().find(|rule| {
                    rule.id.is_none()
                        && rule
                            .name
                            .as_deref()
                            .is_some_and(|n| n.eq_ignore_ascii_case(name))
                })
            })
    }

    /// The inner gaps on a display, with each unset axis inherited globally.
    pub fn inner_for(&self, id: &str, name: &str) -> InnerGaps {
        let global = self.inner.resolve(InnerGaps::all(DEFAULT_INNER));
        self.rule(id, name)
            .and_then(|rule| rule.inner)
            .map_or(global, |inner| inner.resolve(global))
    }

    /// The area windows tile into after reserving the bar and outer gaps.
    /// Gaps on one axis never take more than half of it, so a small display
    /// still gets usable tiles inside its visible area.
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

/// Scales two opposite gaps down so together they leave at least half of
/// `length`, keeping their proportion.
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
        // The ID rule wins for that display and keeps the default outer gaps.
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
        // The exact name wins over the display that only contains it.
        assert_eq!(resolved.inner_for("a", "HISENSE"), InnerGaps::all(1));
        assert_eq!(resolved.inner_for("b", "HISENSE 2"), InnerGaps::all(8));
        assert_eq!(
            resolved.inner_for("c", "Samsung Odyssey"),
            InnerGaps::all(2)
        );
        // A part two displays share matches neither.
        assert_eq!(resolved.inner_for("d", "DELL U2720Q"), InnerGaps::all(8));
        assert_eq!(
            resolved.inner_for("e", "Built-in Retina Display"),
            InnerGaps::all(4)
        );
        // A rule with an ID matches by its ID only.
        assert_eq!(resolved.inner_for("f", "LG UltraFine"), InnerGaps::all(8));
        assert_eq!(
            resolved.inner_for("UUID-1", "LG UltraFine"),
            InnerGaps::all(5)
        );
        assert_eq!(named_display("", &names, |n| n), None);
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
        // Partial app names or bundle IDs never match.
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

        // Exclude wins over float, and duplicate rules parse and match cleanly.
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

        // Windows exact exe path, bare exe filename and AUMID.
        assert!(config.excludes_windows(Some("c:/program files/grabit/grabit.exe"), None));
        assert!(!config.excludes_windows(Some("D:\\Other\\GrabIt.exe"), None));
        assert!(config.excludes_windows(Some("D:\\Tools\\tool.EXE"), None));
        assert!(!config.excludes_windows(Some("D:\\Tools\\OtherTool.exe"), None));
        assert!(config.excludes_windows(None, Some("Contoso.GrabIt_8wekyb3d8bbwe!App")));
        assert!(!config.excludes_windows(None, Some("Contoso.GrabIt_8wekyb3d8bbwe!Other")));

        // Linux X11 desktop ID (with or without .desktop) and exact WM_CLASS.
        assert!(config.excludes_linux(Some("org.grabit.App"), None));
        assert!(config.excludes_linux(Some("org.grabit.App.desktop"), None));
        assert!(!config.excludes_linux(Some("org.grabit.Other"), None));
        assert!(config.excludes_linux(None, Some("GrabIt")));
        assert!(!config.excludes_linux(None, Some("grabit")));

        // Cross-host rules never match another platform.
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

        // An unusable rule matches nothing and is reported, while the
        // settings and every other rule keep working.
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

        // A wrongly typed entry is reported and dropped; the rest still apply.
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
        // Any other mistake still makes the settings invalid.
        assert!(TilingConfig::from_namespace(Some(&json!({"inner": "wide"}))).is_err());
    }
}
