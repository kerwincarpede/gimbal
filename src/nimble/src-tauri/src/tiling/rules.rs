//! The `tiling` namespace, at the top of `tiling.toml`: gaps, per-display overrides,
//! float rules and the root layout.

use serde::Deserialize;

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

/// Leaves an app's windows where they are. Either field matches.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct FloatRule {
    pub bundle_id: Option<String>,
    pub app_name: Option<String>,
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
    pub displays: Vec<DisplayRule>,
    pub float: Vec<FloatRule>,
    pub shortcuts: ShortcutConfig,
    pub hooks: HookConfig,
}

impl Default for TilingConfig {
    fn default() -> Self {
        Self {
            inner: InnerGapInput::All(DEFAULT_INNER),
            outer: Edges::all(10),
            layout: Mode::Tiles,
            accordion_padding: 30,
            displays: Vec::new(),
            float: Vec::new(),
            shortcuts: ShortcutConfig::default(),
            hooks: HookConfig::default(),
        }
    }
}

impl TilingConfig {
    /// Reads the namespace; a missing one gives the defaults.
    pub fn from_namespace(value: Option<&serde_json::Value>) -> Result<Self, String> {
        match value {
            None => Ok(Self::default()),
            Some(value) => serde_json::from_value(value.clone())
                .map_err(|error| format!("The tiling settings are not valid: {error}")),
        }
    }

    /// Whether an app's windows float instead of tiling.
    pub fn floats(&self, bundle_id: Option<&str>, app_name: &str) -> bool {
        self.float.iter().any(|rule| {
            rule.bundle_id
                .as_deref()
                .is_some_and(|id| Some(id) == bundle_id)
                || rule
                    .app_name
                    .as_deref()
                    .is_some_and(|name| name.eq_ignore_ascii_case(app_name))
        })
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

    /// The area windows tile into: the visible area less the outer gaps.
    /// Gaps on one axis never take more than half of it, so a small display
    /// still gets usable tiles inside its visible area.
    pub fn tiling_area(&self, id: &str, name: &str, visible: Rect) -> Rect {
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
    }
}
