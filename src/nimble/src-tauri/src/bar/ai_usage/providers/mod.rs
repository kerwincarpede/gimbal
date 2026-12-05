//! Built-in quota integrations. No provider runs until it is selected.

mod antigravity;
mod claude;
mod codex;
mod copilot;
mod reset;
#[cfg(target_os = "macos")]
mod transport;

use serde_json::Value;

use super::{ProviderId, model::Limit};

const FIVE_HOURS: i64 = 5 * 60 * 60;
const WEEK: i64 = 7 * 24 * 60 * 60;

pub(super) struct Reading {
    pub detail: Option<String>,
    pub limits: Vec<Limit>,
    /// Limit resets the provider says you can use now, when it reports them.
    pub resets: Option<u32>,
}

impl Reading {
    fn new(limits: Vec<Limit>, detail: Option<String>) -> Result<Self, Error> {
        if limits.is_empty() {
            Err(Error::NoLimits)
        } else {
            Ok(Self {
                detail,
                limits,
                resets: None,
            })
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Error {
    Missing,
    SignIn,
    RateLimited,
    Http(u16),
    TimedOut,
    Unavailable,
    NoLimits,
    InvalidResponse,
}

impl Error {
    pub(super) fn message(&self, provider: ProviderId) -> String {
        let tool = match provider {
            ProviderId::Claude => "Claude Code",
            ProviderId::Codex => "the Codex CLI",
            ProviderId::Copilot => "the GitHub CLI",
            ProviderId::Antigravity => "the Antigravity CLI",
        };
        let name = provider.name();
        match self {
            Self::Missing => format!("Install {tool} to check limits."),
            Self::SignIn => format!("Sign in with {tool} to check limits."),
            Self::RateLimited => format!("{name} is limiting usage checks, so Nimble is waiting."),
            Self::Http(code) => format!("{name} returned HTTP {code}."),
            Self::TimedOut => format!("The {name} check timed out."),
            Self::Unavailable => format!("Could not check {name} limits."),
            Self::NoLimits => format!("{name} returned no limits for this account."),
            Self::InvalidResponse => format!("Could not read the {name} usage response."),
        }
    }
}

#[cfg(target_os = "macos")]
pub(super) fn check(provider: ProviderId) -> Result<Reading, Error> {
    match provider {
        ProviderId::Claude => claude::check(),
        ProviderId::Codex => codex::check(),
        ProviderId::Copilot => copilot::check(),
        ProviderId::Antigravity => antigravity::check(),
    }
}

fn limit(name: String, remaining: f64, at: &Value, seconds: Option<i64>) -> Option<Limit> {
    (0.0..=100.0).contains(&remaining).then(|| Limit {
        name,
        group: None,
        remaining,
        resets_at: reset::timestamp(at),
        window_seconds: seconds.filter(|seconds| *seconds > 0),
    })
}

fn label(key: &str) -> String {
    key.split('_')
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut chars = word.chars();
            chars.next().unwrap().to_uppercase().collect::<String>() + chars.as_str()
        })
        .collect::<Vec<_>>()
        .join(" ")
}
