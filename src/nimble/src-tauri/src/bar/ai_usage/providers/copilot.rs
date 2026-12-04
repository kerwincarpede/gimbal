use serde_json::Value;

use super::{Error, Reading, label, limit};

#[cfg(target_os = "macos")]
pub(super) fn check() -> Result<Reading, Error> {
    use super::transport;
    use std::time::Duration;

    let bytes = transport::capture(
        transport::command("gh").args(["auth", "token", "--hostname", "github.com"]),
        Duration::from_secs(5),
    )?;
    let token = std::str::from_utf8(&bytes)
        .map_err(|_| Error::SignIn)?
        .trim();
    if token.is_empty() {
        return Err(Error::SignIn);
    }
    let usage = transport::get(
        "https://api.github.com/copilot_internal/user",
        token,
        &[("Accept", "application/json")],
    )?;
    parse(&usage)
}

fn parse(usage: &Value) -> Result<Reading, Error> {
    let quotas = usage["quota_snapshots"]
        .as_object()
        .ok_or(Error::NoLimits)?;
    let reset = usage
        .get("quota_reset_date_utc")
        .filter(|value| !value.is_null())
        .unwrap_or(&usage["quota_reset_date"]);
    let limits = quotas
        .iter()
        .filter_map(|(id, quota)| {
            let name = label(id);
            if quota["unlimited"].as_bool() == Some(true) {
                limit(format!("{name} · Unlimited"), 100.0, &Value::Null, None)
            } else {
                limit(name, quota["percent_remaining"].as_f64()?, reset, None)
            }
        })
        .collect();
    Reading::new(limits, usage["copilot_plan"].as_str().map(label))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_copilot_quota_snapshots_and_represents_unlimited_separately() {
        let usage = json!({
            "copilot_plan": "individual_pro",
            "quota_reset_date_utc": "2024-02-29T00:00:00Z",
            "quota_snapshots": {
                "premium_interactions": {"percent_remaining": 51.4, "unlimited": false},
                "completions": {"percent_remaining": 0, "unlimited": true},
                "bad": {"percent_remaining": "100"}
            }
        });
        let reading = parse(&usage).unwrap();
        assert_eq!(reading.detail.as_deref(), Some("Individual Pro"));
        let [completions, premium] = reading.limits.as_slice() else {
            panic!("expected two quotas")
        };
        assert_eq!(
            (
                completions.name.as_str(),
                completions.remaining,
                completions.resets_at
            ),
            ("Completions · Unlimited", 100.0, None)
        );
        assert_eq!(
            (premium.name.as_str(), premium.remaining, premium.resets_at),
            ("Premium Interactions", 51.4, Some(1_709_164_800))
        );
        assert!(matches!(
            parse(&json!({"quota_snapshots": {}})),
            Err(Error::NoLimits)
        ));
    }
}
