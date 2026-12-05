use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct Provider {
    pub name: Option<String>,
    pub detail: Option<String>,
    pub checked_at: Option<i64>,
    #[serde(skip)]
    pub error: Option<String>,
    #[serde(skip)]
    pub retry_at: Option<i64>,
    pub limits: Vec<Limit>,
    pub resets: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Limit {
    pub name: String,
    pub group: Option<String>,
    pub remaining: f64,
    pub resets_at: Option<i64>,
    pub window_seconds: Option<i64>,
}

pub(super) type Readings = BTreeMap<String, Provider>;
