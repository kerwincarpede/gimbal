//! The `desks` table of tiling.toml as plain data: compiled on every
//! system, so its schema and its check are the same everywhere, although
//! only macOS and Linux run desks.

use std::collections::BTreeSet;

use serde::Deserialize;
use serde_json::Value;

// Only macOS and Linux read the fields and run desks.
#[cfg_attr(not(unix), allow(dead_code))]
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
pub(crate) struct Named {
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) display: String,
}

/// How an explicit desk switch presents the selected desk.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Mode {
    #[default]
    Focus,
    Isolated,
}

// Only macOS and Linux read the fields and run desks.
#[cfg_attr(not(unix), allow(dead_code))]
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub(crate) struct Config {
    pub(crate) named: Vec<Named>,
    pub overlay: String,
    pub(crate) mode: Mode,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            named: (1..=7)
                .map(|i| Named {
                    name: i.to_string(),
                    display: if i < 6 { "HISENSE" } else { "built-in" }.into(),
                })
                .collect(),
            overlay: "OpenWhispr".into(),
            mode: Mode::Focus,
        }
    }
}

impl Config {
    /// Uses this computer's displays for the desks it names, from its
    /// `deskDisplays` override in computers.toml (desk name to display).
    #[cfg_attr(not(unix), allow(dead_code))]
    pub fn with_displays(mut self, displays: Option<&Value>) -> Self {
        let Some(displays) = displays.and_then(Value::as_object) else {
            return self;
        };
        for desk in &mut self.named {
            if let Some(display) = displays.get(&desk.name).and_then(Value::as_str) {
                desk.display = display.to_owned();
            }
        }
        self
    }

    pub fn parse(value: Option<&Value>) -> Result<Self, String> {
        let Some(value) = value else {
            return Ok(Self::default());
        };
        let config: Self = serde_json::from_value(value.clone())
            .map_err(|e| format!("Invalid workspace settings: {e}"))?;
        let mut names = BTreeSet::new();
        if config.named.is_empty()
            || config
                .named
                .iter()
                .any(|d| d.name.trim().is_empty() || !names.insert(&d.name))
        {
            return Err("Each workspace needs a unique, non-empty name.".into());
        }
        Ok(config)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn lists_workspace_names_on_every_platform() {
        assert_eq!(
            super::super::desk_names(Some(
                &json!({"named": [{"name": "Mail"}, {"name": "Code"}]})
            ))
            .unwrap(),
            ["Mail", "Code"]
        );
        assert_eq!(
            super::super::desk_names(None).unwrap(),
            ["1", "2", "3", "4", "5", "6", "7"]
        );
        assert!(super::super::desk_names(Some(&json!({"named": []}))).is_err());
        assert!(
            super::super::desk_names(Some(
                &json!({"named": [{"name": "Code"}, {"name": "Code"}]})
            ))
            .is_err()
        );
    }

    #[test]
    fn this_computer_s_displays_win_for_the_desks_it_names() {
        let config = Config::parse(Some(&json!({"named": [
            {"name": "Code", "display": "HISENSE"},
            {"name": "Notes", "display": "built-in"}
        ]})))
        .unwrap()
        .with_displays(Some(&json!({"Code": "DELL"})));
        assert_eq!(config.named[0].display, "DELL");
        assert_eq!(config.named[1].display, "built-in");
        assert_eq!(Config::default().with_displays(None), Config::default());
    }
}
