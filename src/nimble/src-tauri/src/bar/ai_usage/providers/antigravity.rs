use serde_json::Value;

use super::{Error, FIVE_HOURS, Reading, WEEK, limit};

#[cfg(target_os = "macos")]
pub(super) fn check() -> Result<Reading, Error> {
    use super::transport;
    use std::time::Duration;

    let bytes = transport::capture(
        transport::command("agy").args([
            "-p",
            "/usage",
            "--output-format",
            "json",
            "--print-timeout",
            "12s",
            "--settings",
            r#"{"disableSlashCommands":false}"#,
        ]),
        Duration::from_secs(16),
    )?;
    let usage = serde_json::from_slice(&bytes).map_err(|_| Error::InvalidResponse)?;
    parse(&usage)
}

fn parse(usage: &Value) -> Result<Reading, Error> {
    let command = &usage["command"];
    if command["name"].as_str() != Some("usage") {
        return Err(Error::InvalidResponse);
    }
    let mut limits = Vec::new();
    if let Some(groups) = command["data"]["groups"].as_array() {
        for group in groups {
            let Some(buckets) = group["buckets"].as_array() else {
                continue;
            };
            let mut group_limits: Vec<_> = buckets
                .iter()
                .filter_map(|bucket| {
                    let (name, duration) = match bucket["window"].as_str() {
                        Some("5h") => ("5-hour", Some(FIVE_HOURS)),
                        Some("weekly") => ("Weekly", Some(WEEK)),
                        _ => (bucket["name"].as_str().unwrap_or("Limit"), None),
                    };
                    let mut window = limit(
                        name.into(),
                        100.0 * bucket["remaining_fraction"].as_f64()?,
                        &bucket["reset_time"],
                        duration,
                    )?;
                    window.group = group["name"]
                        .as_str()
                        .filter(|name| !name.is_empty())
                        .map(str::to_owned);
                    Some(window)
                })
                .collect();
            group_limits.sort_by_key(|window| window.window_seconds != Some(FIVE_HOURS));
            limits.extend(group_limits);
        }
    }
    Reading::new(limits, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_the_slash_command_and_keeps_model_groups() {
        let mut usage = json!({"command": {"name": "usage", "data": {"groups": [
            {"name": "Gemini", "buckets": [
                {"window": "weekly", "remaining_fraction": 0.25},
                {"window": "5h", "remaining_fraction": 0.55, "reset_time": "2024-02-29T00:00:00Z"},
                {"window": "5h", "remaining_fraction": 1.2}
            ]},
            {"name": "Other models", "buckets": [{"window": "5h", "remaining_fraction": 1}]}
        ]}}});
        let result = parse(&usage).unwrap();
        assert_eq!(result.limits.len(), 3);
        assert_eq!(result.limits[0].resets_at, Some(1_709_164_800));
        assert!((result.limits[0].remaining - 55.0).abs() < 0.0001);
        assert_eq!(result.limits[1].group.as_deref(), Some("Gemini"));
        assert_eq!(result.limits[1].window_seconds, Some(WEEK));
        assert_eq!(result.limits[2].group.as_deref(), Some("Other models"));
        usage["command"]["name"] = json!("help");
        assert!(matches!(parse(&usage), Err(Error::InvalidResponse)));
    }
}
