//! In-memory quota readings, normalised across providers.

use std::collections::BTreeMap;

/// The last successful reading and the latest attempt's error, if any.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Provider {
    pub name: Option<String>,
    pub detail: Option<String>,
    /// Unix seconds of the last successful check.
    pub checked_at: Option<i64>,
    pub error: Option<String>,
    pub limits: Vec<Limit>,
    /// How many limit resets the provider reports, when its check fills it.
    /// The panel shows a resets chip only then; no check reports it yet.
    pub resets: Option<u32>,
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

/// Configured providers, by id.
pub(super) type Readings = BTreeMap<String, Provider>;
