use serde_json::Value;

use super::{Error, FIVE_HOURS, Reading, WEEK, label, limit};

#[cfg(target_os = "macos")]
pub(super) fn check() -> Result<Reading, Error> {
    use super::transport;
    use std::time::Duration;

    let saved = crate::runtime::config::home_folder()
        .and_then(|home| std::fs::read(home.join(".claude/.credentials.json")).ok())
        .and_then(|file| serde_json::from_slice::<Value>(&file).ok());
    let credentials = match saved.filter(|value| token(value).is_some()) {
        Some(saved) => saved,
        None => {
            let bytes = transport::capture(
                transport::command("/usr/bin/security").args([
                    "find-generic-password",
                    "-s",
                    "Claude Code-credentials",
                    "-w",
                ]),
                Duration::from_secs(5),
            )?;
            serde_json::from_slice(&bytes).map_err(|_| Error::SignIn)?
        }
    };
    let usage = transport::get(
        "https://api.anthropic.com/api/oauth/usage",
        token(&credentials).ok_or(Error::SignIn)?,
        &[("anthropic-beta", "oauth-2025-04-20")],
    )?;
    parse(
        &usage,
        credentials["claudeAiOauth"]["subscriptionType"]
            .as_str()
            .map(label),
    )
}

fn token(credentials: &Value) -> Option<&str> {
    credentials["claudeAiOauth"]["accessToken"]
        .as_str()
        .map(str::trim)
        .filter(|token| !token.is_empty())
}

fn parse(usage: &Value, detail: Option<String>) -> Result<Reading, Error> {
    let windows = usage.as_object().ok_or(Error::InvalidResponse)?;
    let mut limits = Vec::new();
    for (key, window) in windows {
        let (name, duration) = match key.as_str() {
            "five_hour" => ("5-hour".into(), FIVE_HOURS),
            "seven_day" => ("Weekly".into(), WEEK),
            "seven_day_oauth_apps" => ("Weekly · OAuth apps".into(), WEEK),
            other => match other.strip_prefix("seven_day_") {
                Some(scope) => (format!("Weekly · {}", label(scope)), WEEK),
                None => continue,
            },
        };
        if let Some(used) = window["utilization"].as_f64()
            && let Some(window) = limit(name, 100.0 - used, &window["resets_at"], Some(duration))
        {
            limits.push(window);
        }
    }
    if let Some(scoped) = usage["limits"].as_array() {
        for entry in scoped {
            if entry["kind"].as_str() != Some("weekly_scoped") {
                continue;
            }
            let scope = &entry["scope"];
            let name = scope["model"]["display_name"]
                .as_str()
                .or_else(|| scope["surface"]["display_name"].as_str());
            if let Some(name) = name
                && let Some(used) = entry["percent"].as_f64()
                && let Some(window) = limit(
                    format!("Weekly · {name}"),
                    100.0 - used,
                    &entry["resets_at"],
                    Some(WEEK),
                )
                && !limits
                    .iter()
                    .any(|previous| previous.name.eq_ignore_ascii_case(&window.name))
            {
                limits.push(window);
            }
        }
    }
    Reading::new(limits, detail)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_base_and_model_windows_and_ignores_invalid_entries() {
        let usage = json!({
            "five_hour": {"utilization": 12.5, "resets_at": "2024-02-29T00:00:00Z"},
            "seven_day": {"utilization": 43},
            "seven_day_sonnet": {"utilization": 101},
            "limits": [
                {"kind": "weekly_scoped", "scope": {"model": {"display_name": "Sonnet"}}, "percent": 30},
                {"kind": "weekly_scoped", "scope": {"surface": {"display_name": "OAuth apps"}}, "percent": 2},
                {"kind": "other", "percent": 60}
            ],
        });
        let result = parse(&usage, Some("Max".into())).unwrap();
        assert_eq!(result.detail.as_deref(), Some("Max"));
        assert_eq!(result.limits.len(), 4);
        let session = &result.limits[0];
        assert_eq!(session.remaining, 87.5);
        assert_eq!(session.resets_at, Some(1_709_164_800));
        assert_eq!(session.window_seconds, Some(FIVE_HOURS));
        assert_eq!(result.limits[2].name, "Weekly · Sonnet");
        assert_eq!(result.limits[2].window_seconds, Some(WEEK));
        assert_eq!(result.limits[3].name, "Weekly · OAuth apps");
    }

    #[test]
    fn only_the_oauth_login_is_used() {
        assert_eq!(token(&json!({"token": "wrong"})), None);
        assert_eq!(
            token(&json!({"claudeAiOauth": {"accessToken": " fixture "}})),
            Some("fixture")
        );
    }
}
