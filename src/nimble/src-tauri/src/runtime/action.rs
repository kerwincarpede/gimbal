//! Portable actions: one logical action with a target for each platform.
//!
//! Leader menus and workspace profiles both store `Action`s, so the shapes
//! here are a shared contract. Change them together with their TypeScript
//! mirrors in `src/runtime/types.ts`.

use serde::{Deserialize, Serialize};

/// The platforms an action can target.
///
/// Mirrored by `Platform` in `src/runtime/types.ts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Windows,
    Macos,
    Linux,
}

impl Platform {
    /// The platform this binary was built for. Other Unixes use Linux targets.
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

/// How an application is identified on each platform: a macOS bundle ID,
/// a Windows executable path or AUMID, or a Linux desktop-entry ID.
///
/// Mirrored by `AppId` in `src/runtime/types.ts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum AppId {
    BundleId { id: String },
    Exe { path: String },
    Aumid { id: String },
    DesktopId { id: String },
}

impl AppId {
    /// Whether this kind of ID can launch an app on `platform`.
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

/// Whether a command runs as an argument list or through the system shell.
///
/// Mirrored by `CommandMode` in `src/runtime/types.ts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "mode", rename_all = "camelCase")]
pub enum CommandMode {
    /// Runs `program` directly with `args`; nothing is interpreted by a shell.
    Argv { program: String, args: Vec<String> },
    /// Runs `script` with `sh -c` or `cmd /C`.
    Shell { script: String },
}

/// One environment variable a command sets.
///
/// Mirrored by `EnvVar` in `src/runtime/types.ts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct EnvVar {
    pub name: String,
    pub value: String,
}

/// The longest a command may run, and the most output kept from it.
pub const MAX_TIMEOUT_MS: u64 = 60 * 60 * 1000;
/// The most output a command may keep, per stream.
pub const MAX_OUTPUT_BYTES: usize = 1024 * 1024;

/// A shell or argv command with its working folder, environment and bounds.
///
/// Mirrored by `CommandSpec` in `src/runtime/types.ts`.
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

/// What an action does on one platform.
///
/// Mirrored by `Target` in `src/runtime/types.ts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Target {
    /// The action does nothing on this platform, and says so.
    Unavailable,
    App {
        app: AppId,
    },
    Folder {
        path: String,
    },
    /// Kept byte for byte, including `raycast://` deeplinks and their
    /// encoded arguments.
    Url {
        url: String,
    },
    /// Several links opened one after another, in this order, each kept
    /// byte for byte like [`Target::Url`].
    Urls {
        urls: Vec<String>,
    },
    Command {
        command: CommandSpec,
    },
}

/// One target for each platform.
///
/// Mirrored by `PlatformTargets` in `src/runtime/types.ts`.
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
    /// The target for `platform`.
    pub fn for_platform(&self, platform: Platform) -> &Target {
        match platform {
            Platform::Windows => &self.windows,
            Platform::Macos => &self.macos,
            Platform::Linux => &self.linux,
        }
    }
}

/// A logical action with a stable ID, a label and a target per platform.
///
/// Mirrored by `Action` in `src/runtime/types.ts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Action {
    pub id: String,
    pub label: String,
    pub targets: PlatformTargets,
}

/// Why an action or target was refused.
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

/// The most links one action may open.
pub const MAX_URLS: usize = 50;

/// Checks a URL is absolute with a scheme, without changing it.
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
    /// Checks the target makes sense on `platform`.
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
    /// Checks the command has something to run and sane bounds.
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

/// FNV-1a: stable across Rust versions, unlike `DefaultHasher`.
pub fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

impl Action {
    /// Checks the action and every platform's target.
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
