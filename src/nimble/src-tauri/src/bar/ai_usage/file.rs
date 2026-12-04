//! Reads `ai-usage.json`, the file your own script writes.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::Value;

/// The only format version Nimble reads.
const VERSION: u64 = 1;

/// One provider's last reading, as the file holds it.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Provider {
    pub name: Option<String>,
    pub detail: Option<String>,
    /// Unix seconds. A provider without one counts as stale.
    pub checked_at: Option<i64>,
    pub error: Option<String>,
    pub limits: Vec<Limit>,
}

/// One quota window of a provider.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Limit {
    pub name: String,
    pub group: Option<String>,
    /// How much is left, from 0 to 100.
    pub remaining: f64,
    /// Unix seconds.
    pub resets_at: Option<i64>,
    pub window_seconds: Option<i64>,
}

/// The providers in the file, by id.
pub(super) type File = BTreeMap<String, Provider>;

#[derive(Deserialize)]
struct RawFile {
    version: Option<u64>,
    providers: Option<serde_json::Map<String, Value>>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct RawProvider {
    name: Option<String>,
    detail: Option<String>,
    checked_at: Option<f64>,
    error: Option<String>,
    limits: Vec<Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawLimit {
    name: String,
    group: Option<String>,
    remaining: f64,
    resets_at: Option<f64>,
    window_seconds: Option<f64>,
}

fn seconds(value: f64) -> Option<i64> {
    value.is_finite().then_some(value as i64)
}

fn text(value: Option<String>) -> Option<String> {
    value
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
}

/// Reads the file's bytes. Bad JSON, another version or no providers is no
/// reading. A provider or limit with the wrong shape is skipped, so one bad
/// entry never hides the rest.
pub(super) fn parse(bytes: &[u8]) -> Option<File> {
    let raw: RawFile = serde_json::from_slice(bytes).ok()?;
    if raw.version != Some(VERSION) {
        return None;
    }
    let providers = raw.providers?;
    let file: File = providers
        .into_iter()
        .filter_map(|(id, value)| {
            let provider: RawProvider = serde_json::from_value(value).ok()?;
            let limits = provider
                .limits
                .into_iter()
                .filter_map(|limit| serde_json::from_value::<RawLimit>(limit).ok())
                .filter(|limit| limit.remaining.is_finite())
                .map(|limit| Limit {
                    name: limit.name,
                    group: text(limit.group),
                    remaining: limit.remaining.clamp(0.0, 100.0),
                    resets_at: limit.resets_at.and_then(seconds),
                    window_seconds: limit
                        .window_seconds
                        .and_then(seconds)
                        .filter(|window| *window > 0),
                })
                .collect();
            Some((
                id,
                Provider {
                    name: text(provider.name),
                    detail: text(provider.detail),
                    checked_at: provider.checked_at.and_then(seconds),
                    error: text(provider.error),
                    limits,
                },
            ))
        })
        .collect();
    Some(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_version_one_file() {
        let file = parse(
            br#"{"version":1,"updatedAt":1,"providers":{"claude":{"name":"Claude","detail":"Max","checkedAt":1000,
            "limits":[{"name":"Weekly","group":"week","remaining":42.5,"resetsAt":5000,"windowSeconds":604800}]}}}"#,
        )
        .unwrap();
        let claude = &file["claude"];
        assert_eq!(claude.name.as_deref(), Some("Claude"));
        assert_eq!(claude.detail.as_deref(), Some("Max"));
        assert_eq!(claude.checked_at, Some(1000));
        assert_eq!(
            claude.limits,
            vec![Limit {
                name: "Weekly".into(),
                group: Some("week".into()),
                remaining: 42.5,
                resets_at: Some(5000),
                window_seconds: Some(604_800),
            }]
        );
    }

    #[test]
    fn another_version_or_bad_json_is_no_reading() {
        assert!(parse(b"").is_none());
        assert!(parse(b"{not json").is_none());
        assert!(parse(br#"{"providers":{}}"#).is_none());
        assert!(parse(br#"{"version":2,"providers":{}}"#).is_none());
        assert!(parse(br#"{"version":1}"#).is_none());
        assert_eq!(parse(br#"{"version":1,"providers":{}}"#), Some(File::new()));
    }

    #[test]
    fn a_bad_entry_does_not_hide_the_rest() {
        let file = parse(
            br#"{"version":1,"providers":{
            "a":"nope",
            "b":{"checkedAt":3,"limits":[{"name":"x"},{"name":"Daily","remaining":250,"windowSeconds":0},
                {"name":"Neg","remaining":-4}]},
            "c":{"error":" Signed out ","limits":[]}}}"#,
        )
        .unwrap();
        assert!(!file.contains_key("a"));
        let limits = &file["b"].limits;
        assert_eq!(limits.len(), 2);
        assert_eq!(limits[0].remaining, 100.0);
        assert_eq!(limits[0].window_seconds, None);
        assert_eq!(limits[1].remaining, 0.0);
        assert_eq!(file["c"].error.as_deref(), Some("Signed out"));
        assert_eq!(file["c"].checked_at, None);
    }
}
