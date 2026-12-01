//! The `tiling` namespace, at the top of `tiling.toml`: gaps, per-display overrides,
//! float rules and the root layout.

use serde::Deserialize;

use super::tree::{Mode, Rect};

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
    pub inner: Option<i32>,
    pub outer: EdgeOverrides,
}

/// Leaves an app's windows where they are. Either field matches.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct FloatRule {
    pub bundle_id: Option<String>,
    pub app_name: Option<String>,
}

/// Direct chords and the temporary bindings active in one-shot service mode.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ShortcutConfig {
    pub direct: std::collections::BTreeMap<String, String>,
    pub service: std::collections::BTreeMap<String, String>,
}

/// The whole `tiling` namespace.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct TilingConfig {
    pub inner: i32,
    pub outer: Edges,
    pub layout: Mode,
    pub accordion_padding: i32,
    pub displays: Vec<DisplayRule>,
    pub float: Vec<FloatRule>,
    pub shortcuts: ShortcutConfig,
}

impl Default for TilingConfig {
    fn default() -> Self {
        Self {
            inner: 8,
            outer: Edges::all(10),
            layout: Mode::Tiles,
            accordion_padding: 30,
            displays: Vec::new(),
            float: Vec::new(),
            shortcuts: ShortcutConfig::default(),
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

    /// The inner gap on a display.
    pub fn inner_for(&self, id: &str, name: &str) -> i32 {
        self.rule(id, name)
            .and_then(|rule| rule.inner)
            .unwrap_or(self.inner)
            .max(0)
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
        assert_eq!(config.inner, 8);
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
        assert_eq!(config.inner_for("UUID-3", "SAMSUNG"), 8);
        // The ID rule wins for that display and keeps the default outer gaps.
        assert_eq!(config.inner_for("UUID-2", "SAMSUNG"), 4);
        assert_eq!(
            config.tiling_area("UUID-2", "SAMSUNG", visible(1000, 1000)),
            Rect {
                x: 10,
                y: 35,
                width: 980,
                height: 980
            }
        );
        assert_eq!(config.inner_for("Built-in", "Built-in Retina Display"), 8);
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
