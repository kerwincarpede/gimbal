use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Windows,
    Macos,
    Linux,
}

impl Platform {
    pub fn current() -> Self {
        if cfg!(target_os = "windows") {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::Macos
        } else {
            Self::Linux
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum AppId {
    BundleId { id: String },
    Exe { path: String },
    Aumid { id: String },
    DesktopId { id: String },
}

impl AppId {
    pub fn fits(&self, platform: Platform) -> bool {
        matches!(
            (self, platform),
            (Self::BundleId { .. }, Platform::Macos)
                | (Self::Exe { .. } | Self::Aumid { .. }, Platform::Windows)
                | (Self::DesktopId { .. }, Platform::Linux)
        )
    }

    fn value(&self) -> &str {
        match self {
            Self::BundleId { id } | Self::Aumid { id } | Self::DesktopId { id } => id,
            Self::Exe { path } => path,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "mode", rename_all = "camelCase")]
pub enum CommandMode {
    Argv { program: String, args: Vec<String> },
    Shell { script: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct EnvVar {
    pub name: String,
    pub value: String,
}

pub const MAX_TIMEOUT_MS: u64 = 60 * 60 * 1000;
pub const MAX_OUTPUT_BYTES: usize = 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CommandSpec {
    #[serde(flatten)]
    pub mode: CommandMode,
    #[serde(default)]
    pub cwd: Option<String>,
    #[serde(default)]
    pub env: Vec<EnvVar>,
    pub timeout_ms: u64,
    pub max_output_bytes: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Target {
    Unavailable,
    App { app: AppId },
    Folder { path: String },
    Url { url: String },
    Urls { urls: Vec<String> },
    Command { command: CommandSpec },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct PlatformTargets {
    pub windows: Target,
    pub macos: Target,
    pub linux: Target,
}

impl Default for PlatformTargets {
    fn default() -> Self {
        Self {
            windows: Target::Unavailable,
            macos: Target::Unavailable,
            linux: Target::Unavailable,
        }
    }
}

impl PlatformTargets {
    pub fn for_platform(&self, platform: Platform) -> &Target {
        match platform {
            Platform::Windows => &self.windows,
            Platform::Macos => &self.macos,
            Platform::Linux => &self.linux,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Action {
    pub id: String,
    pub label: String,
    pub targets: PlatformTargets,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActionError {
    EmptyId,
    EmptyLabel,
    Invalid { platform: Platform, reason: String },
}

impl std::fmt::Display for ActionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmptyId => write!(f, "The action has no ID."),
            Self::EmptyLabel => write!(f, "Give the action a label."),
            Self::Invalid { platform, reason } => write!(f, "{platform:?}: {reason}"),
        }
    }
}

fn invalid(platform: Platform, reason: &str) -> ActionError {
    ActionError::Invalid {
        platform,
        reason: reason.into(),
    }
}

pub const MAX_URLS: usize = 50;

pub fn valid_url(url: &str) -> bool {
    let Some((scheme, rest)) = url.split_once(':') else {
        return false;
    };
    let scheme_ok = scheme
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic())
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    scheme_ok && !rest.is_empty() && !url.chars().any(char::is_whitespace)
}

impl Target {
    pub fn validate(&self, platform: Platform) -> Result<(), ActionError> {
        match self {
            Self::Unavailable => Ok(()),
            Self::App { app } if !app.fits(platform) => {
                Err(invalid(platform, "That kind of app ID does not work here."))
            }
            Self::App { app } if app.value().trim().is_empty() => {
                Err(invalid(platform, "Enter the app's ID."))
            }
            Self::App { .. } => Ok(()),
            Self::Folder { path } if path.trim().is_empty() => {
                Err(invalid(platform, "Choose a folder."))
            }
            Self::Folder { .. } => Ok(()),
            Self::Url { url } if !valid_url(url) => Err(invalid(
                platform,
                "Enter a full URL, such as https://example.com.",
            )),
            Self::Url { .. } => Ok(()),
            Self::Urls { urls } if urls.len() < 2 => {
                Err(invalid(platform, "Add at least two websites."))
            }
            Self::Urls { urls } if urls.len() > MAX_URLS => Err(invalid(
                platform,
                "Open at most 50 websites with one action.",
            )),
            Self::Urls { urls } if !urls.iter().all(|url| valid_url(url)) => Err(invalid(
                platform,
                "Enter a full URL for every website, such as https://example.com.",
            )),
            Self::Urls { .. } => Ok(()),
            Self::Command { command } => command.validate(platform),
        }
    }
}

impl CommandSpec {
    pub fn validate(&self, platform: Platform) -> Result<(), ActionError> {
        let empty = match &self.mode {
            CommandMode::Argv { program, .. } => program.trim().is_empty(),
            CommandMode::Shell { script } => script.trim().is_empty(),
        };
        if empty {
            return Err(invalid(platform, "Enter a command to run."));
        }
        if self.timeout_ms == 0 || self.timeout_ms > MAX_TIMEOUT_MS {
            return Err(invalid(platform, "Set a timeout between 1 ms and 1 hour."));
        }
        if self.max_output_bytes > MAX_OUTPUT_BYTES {
            return Err(invalid(platform, "Keep at most 1 MiB of output."));
        }
        if self
            .env
            .iter()
            .any(|var| var.name.is_empty() || var.name.contains('=') || var.name.contains('\0'))
        {
            return Err(invalid(
                platform,
                "Environment names cannot be empty or contain =.",
            ));
        }
        Ok(())
    }
}

pub fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

impl Action {
    pub fn validate(&self) -> Result<(), ActionError> {
        if self.id.trim().is_empty() {
            return Err(ActionError::EmptyId);
        }
        if self.label.trim().is_empty() {
            return Err(ActionError::EmptyLabel);
        }
        for platform in [Platform::Windows, Platform::Macos, Platform::Linux] {
            self.targets.for_platform(platform).validate(platform)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(script: &str) -> CommandSpec {
        CommandSpec {
            mode: CommandMode::Shell {
                script: script.into(),
            },
            cwd: None,
            env: vec![],
            timeout_ms: 1000,
            max_output_bytes: 1024,
        }
    }

    #[test]
    fn urls_round_trip_byte_for_byte() {
        let url =
            "raycast://extensions/raycast/clipboard-history?arguments=%7B%22q%22%3A%22a%20b%22%7D";
        let target = Target::Url { url: url.into() };
        let json = serde_json::to_string(&target).unwrap();
        let back: Target = serde_json::from_str(&json).unwrap();
        assert_eq!(back, target);
        assert!(target.validate(Platform::Macos).is_ok());
    }

    #[test]
    fn link_lists_keep_their_order_and_need_two_good_links() {
        let urls = vec!["https://b.example".to_string(), "https://a.example".into()];
        let target = Target::Urls { urls: urls.clone() };
        let json = serde_json::to_value(&target).unwrap();
        assert_eq!(
            json,
            serde_json::json!({ "type": "urls", "urls": ["https://b.example", "https://a.example"] })
        );
        assert_eq!(serde_json::from_value::<Target>(json).unwrap(), target);
        assert!(target.validate(Platform::Linux).is_ok());
        let check = |urls: Vec<String>| Target::Urls { urls }.validate(Platform::Macos);
        assert!(check(vec![urls[0].clone()]).is_err());
        assert!(check(vec![urls[0].clone(), "example.com".into()]).is_err());
        assert!(check(vec![urls[0].clone(); MAX_URLS + 1]).is_err());
        assert!(check(vec![urls[0].clone(); MAX_URLS]).is_ok());
    }

    #[test]
    fn bad_urls_are_refused() {
        for url in ["", "example.com", "https://a b", "1http://x"] {
            assert!(!valid_url(url), "{url}");
        }
    }

    #[test]
    fn app_ids_must_fit_their_platform() {
        let app = Target::App {
            app: AppId::BundleId {
                id: "com.apple.Safari".into(),
            },
        };
        assert!(app.validate(Platform::Macos).is_ok());
        assert!(app.validate(Platform::Windows).is_err());
        let aumid = AppId::Aumid { id: "x!App".into() };
        assert!(aumid.fits(Platform::Windows));
        assert!(!AppId::DesktopId { id: "a".into() }.fits(Platform::Macos));
    }

    #[test]
    fn unavailable_targets_are_valid_everywhere() {
        let action = Action {
            id: "a".into(),
            label: "Nothing".into(),
            targets: PlatformTargets::default(),
        };
        assert!(action.validate().is_ok());
    }

    #[test]
    fn commands_need_something_to_run_and_sane_bounds() {
        assert!(command("").validate(Platform::Linux).is_err());
        let mut long = command("ls");
        long.timeout_ms = MAX_TIMEOUT_MS + 1;
        assert!(long.validate(Platform::Linux).is_err());
        let mut env = command("ls");
        env.env.push(EnvVar {
            name: "A=B".into(),
            value: "x".into(),
        });
        assert!(env.validate(Platform::Linux).is_err());
        assert!(command("ls").validate(Platform::Linux).is_ok());
    }

    #[test]
    fn command_targets_serialise_flat() {
        let target = Target::Command {
            command: CommandSpec {
                mode: CommandMode::Argv {
                    program: "git".into(),
                    args: vec!["status".into()],
                },
                ..command("x")
            },
        };
        let value = serde_json::to_value(&target).unwrap();
        assert_eq!(value["type"], "command");
        assert_eq!(value["command"]["mode"], "argv");
        assert_eq!(value["command"]["program"], "git");
        assert_eq!(value["command"]["timeoutMs"], 1000);
    }
}
