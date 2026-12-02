//! The `desks` table of tiling.toml as plain data: compiled on every
//! system, so its schema and its check are the same everywhere, although
//! only macOS and Linux run desks.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Maximum number of `enter` or `leave` actions on one Workspace.
pub(crate) const MAX_ACTIONS: usize = 50;

/// Whether a Workspace action runs on entering or leaving the Workspace.
///
/// Mirrors `ActionTrigger` in `src/live-workspaces/api.ts`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum ActionTrigger {
    Enter,
    Leave,
}

impl ActionTrigger {
    pub(crate) const fn field(self) -> &'static str {
        match self {
            Self::Enter => "enter",
            Self::Leave => "leave",
        }
    }
}

/// Checks a URL action uses an allowed scheme (`http`, `https`, or `mailto`).
pub(crate) fn valid_workspace_url(url: &str) -> bool {
    let url = url.trim();
    if !crate::runtime::action::valid_url(url) {
        return false;
    }
    let Some((scheme, rest)) = url.split_once(':') else {
        return false;
    };
    if scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https") {
        rest.strip_prefix("//")
            .is_some_and(|after| !after.is_empty() && !after.starts_with('/'))
    } else if scheme.eq_ignore_ascii_case("mailto") {
        !rest.is_empty()
    } else {
        false
    }
}

/// One action a Workspace runs when you switch to it or leave it on macOS.
///
/// Mirrors `WorkspaceAction` in `src/live-workspaces/api.ts`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize, schemars::JsonSchema)]
#[serde(untagged, deny_unknown_fields)]
pub(crate) enum WorkspaceAction {
    /// Run a shell command with `sh -c`.
    Command { command: String },
    /// Warm-switch to a saved Bench by name.
    Bench { bench: String },
    /// Open an app by macOS bundle ID or name.
    App {
        app: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
    },
    /// Open an `http:`, `https:` or `mailto:` URL with the system handler.
    Url { url: String },
}

impl WorkspaceAction {
    /// Returns a trimmed copy suitable for saving.
    pub(crate) fn normalised(&self) -> Self {
        match self {
            Self::Command { command } => Self::Command {
                command: command.trim().to_owned(),
            },
            Self::Bench { bench } => Self::Bench {
                bench: bench.trim().to_owned(),
            },
            Self::App { app, label } => Self::App {
                app: app.trim().to_owned(),
                label: label
                    .as_deref()
                    .map(str::trim)
                    .filter(|text| !text.is_empty())
                    .map(str::to_owned),
            },
            Self::Url { url } => Self::Url {
                url: url.trim().to_owned(),
            },
        }
    }

    /// Checks this action has a non-empty target (and a valid URL for URL actions).
    pub(crate) fn validate(&self) -> Result<(), String> {
        match self {
            Self::Command { command } if command.trim().is_empty() => {
                Err("Enter a command to run.".into())
            }
            Self::Bench { bench } if bench.trim().is_empty() => {
                Err("Choose a Bench to switch to.".into())
            }
            Self::App { app, .. } if app.trim().is_empty() => Err("Choose an app to open.".into()),
            Self::Url { url } if !valid_workspace_url(url) => {
                Err("Enter an http://, https:// or mailto: URL.".into())
            }
            _ => Ok(()),
        }
    }

    /// The command text if this action runs a shell command.
    pub(crate) fn command_script(&self) -> Option<&str> {
        match self {
            Self::Command { command } => Some(command.as_str()),
            _ => None,
        }
    }
}

// Only macOS and Linux read the fields and run desks.
#[cfg_attr(not(unix), allow(dead_code))]
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize, schemars::JsonSchema)]
pub(crate) struct Named {
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) display: String,
    /// The desk's colour for the focus highlight, as `#rrggbb`. Without
    /// one, desks cycle the plate colours by position.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) color: Option<String>,
    /// Actions run in order after settling on this Workspace.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) enter: Vec<WorkspaceAction>,
    /// Actions run in order after leaving this Workspace.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) leave: Vec<WorkspaceAction>,
}

/// The plate colours desks without their own colour cycle through.
// Only macOS and Linux run desks.
#[cfg_attr(not(unix), allow(dead_code))]
pub(crate) const PLATE_COLORS: usize = 6;

/// The colour the focus highlight uses for the desk at `position` in
/// `[[desks.named]]`: its own `#rrggbb`, else the plate colour its position
/// cycles to, as a CSS variable.
#[cfg_attr(not(unix), allow(dead_code))]
pub(crate) fn desk_color(named: &[Named], position: usize) -> Option<String> {
    let desk = named.get(position)?;
    Some(match &desk.color {
        Some(color) => color.to_ascii_lowercase(),
        None => format!("var(--c{})", position % PLATE_COLORS + 1),
    })
}

/// Whether `color` is `#rrggbb`.
pub(crate) fn is_hex_color(color: &str) -> bool {
    color.len() == 7 && color.starts_with('#') && color[1..].chars().all(|c| c.is_ascii_hexdigit())
}

/// How an explicit desk switch presents the selected desk.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize, schemars::JsonSchema,
)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Mode {
    #[default]
    Focus,
    Isolated,
}

// Only macOS and Linux read the fields and run desks.
#[cfg_attr(not(unix), allow(dead_code))]
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize, schemars::JsonSchema)]
#[serde(default)]
pub(crate) struct Config {
    pub(crate) named: Vec<Named>,
    pub overlay: String,
    pub(crate) mode: Mode,
}

impl Config {
    /// Defaults used by releases before Workspaces became opt-in.
    pub(crate) fn legacy() -> Self {
        Self {
            named: (1..=7)
                .map(|i| Named {
                    name: i.to_string(),
                    display: if i < 6 { "HISENSE" } else { "built-in" }.into(),
                    color: None,
                    enter: Vec::new(),
                    leave: Vec::new(),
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
    #[cfg(any(unix, test))]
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
        // Names differing only in case stay readable, as in earlier releases.
        // The editor refuses them for new and renamed Workspaces.
        let mut names = BTreeSet::new();
        if config
            .named
            .iter()
            .any(|d| d.name.trim().is_empty() || !names.insert(&d.name))
        {
            return Err("Each workspace needs a unique, non-empty name.".into());
        }
        if let Some(desk) = config
            .named
            .iter()
            .find(|d| d.color.as_deref().is_some_and(|c| !is_hex_color(c)))
        {
            return Err(format!(
                "The workspace \"{}\" needs its color as #rrggbb.",
                desk.name
            ));
        }
        for desk in &config.named {
            for (kind, actions) in [("enter", &desk.enter), ("leave", &desk.leave)] {
                if actions.len() > MAX_ACTIONS {
                    return Err(format!(
                        "The workspace \"{}\" has more than {MAX_ACTIONS} {kind} actions.",
                        desk.name
                    ));
                }
                for action in actions {
                    action.validate().map_err(|problem| {
                        format!(
                            "The workspace \"{}\" has an invalid {kind} action: {problem}",
                            desk.name
                        )
                    })?;
                }
            }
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
            Vec::<String>::new()
        );
        assert!(
            super::super::desk_names(Some(&json!({"named": []})))
                .unwrap()
                .is_empty()
        );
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

    #[test]
    fn desks_use_their_own_colour_or_cycle_the_plate_colours() {
        let config = Config::parse(Some(&json!({"named": [
            {"name": "Code", "color": "#FF8800"},
            {"name": "Notes"},
            {"name": "3"}, {"name": "4"}, {"name": "5"}, {"name": "6"}, {"name": "7"}
        ]})))
        .unwrap();
        assert_eq!(desk_color(&config.named, 0).as_deref(), Some("#ff8800"));
        assert_eq!(desk_color(&config.named, 1).as_deref(), Some("var(--c2)"));
        assert_eq!(desk_color(&config.named, 6).as_deref(), Some("var(--c1)"));
        assert_eq!(desk_color(&config.named, 7), None);
    }

    #[test]
    fn a_desk_colour_must_be_hex() {
        for bad in ["red", "#fff", "#12345g", "#1234567"] {
            let parsed = Config::parse(Some(&json!({"named": [{"name": "Code", "color": bad}]})));
            assert!(parsed.is_err(), "{bad}");
        }
    }

    #[test]
    fn workspace_actions_parse_and_validate_every_kind() {
        let config = Config::parse(Some(&json!({
            "named": [{
                "name": "Mail",
                "enter": [
                    {"bench": "Inbox zero"},
                    {"command": "echo hi"},
                    {"app": "com.spotify.client", "label": "Spotify"},
                    {"url": "https://mail.example.com"},
                    {"url": "http://localhost:8080/inbox"},
                    {"url": "mailto:team@example.com"}
                ],
                "leave": [
                    {"command": "echo bye"}
                ]
            }]
        })))
        .unwrap();
        assert_eq!(config.named[0].enter.len(), 6);
        assert_eq!(config.named[0].leave.len(), 1);
        assert_eq!(
            config.named[0].enter[0],
            WorkspaceAction::Bench {
                bench: "Inbox zero".into()
            }
        );

        for bad in [
            json!({"command": "   "}),
            json!({"bench": ""}),
            json!({"app": ""}),
            json!({"url": "mail.example.com"}),
            json!({"url": "file:///etc/passwd"}),
            json!({"url": "smb://server/share"}),
            json!({"url": "javascript:alert(1)"}),
            json!({"url": "https://"}),
            json!({"command": "echo hi", "url": "https://example.com"}),
            json!({"unknown": "x"}),
        ] {
            let parsed = Config::parse(Some(&json!({
                "named": [{"name": "Mail", "enter": [bad]}]
            })));
            assert!(parsed.is_err(), "{bad}");
        }
    }
}
