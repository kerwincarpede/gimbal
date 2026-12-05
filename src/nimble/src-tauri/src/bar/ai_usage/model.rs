//! Quota readings, normalised across providers. The last good readings are
//! also saved, so a restart shows them without checking again.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// The last successful reading and the latest attempt's error, if any.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct Provider {
    pub name: Option<String>,
    pub detail: Option<String>,
    /// Unix seconds of the last successful check.
    pub checked_at: Option<i64>,
    /// Never saved: a restart reports a fresh attempt's error.
    #[serde(skip)]
    pub error: Option<String>,
    /// Unix seconds when a provider that is limiting checks is next checked.
    #[serde(skip)]
    pub retry_at: Option<i64>,
    pub limits: Vec<Limit>,
    /// How many limit resets the provider reports, when its check fills it.
    /// The panel shows a resets chip only then; Codex reports them.
    pub resets: Option<u32>,
}

/// One quota window of a provider.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Limit {
    pub name: String,
    pub group: Option<String>,
    /// How much is left, from 0 to 100.
    pub remaining: f64,
    /// Unix seconds.
    pub resets_at: Option<i64>,
    pub window_seconds: Option<i64>,
}

/// Configured providers, by id.
pub(super) type Readings = BTreeMap<String, Provider>;
