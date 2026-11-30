//! The last few runs of each profile, so the workspace page can show how a
//! profile went recently, whether it was started there or from a leader.
//!
//! Kept in the app's own data folder beside the trust file, never in the
//! configuration folder (which may be synced or shared), and never sent
//! anywhere.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::runtime::config::write_atomic;

use super::activation::ActivationMode;

/// The activity file's name in the app data folder.
pub const ACTIVITY_FILE: &str = "activity.json";

/// How many runs are kept for each profile.
pub(super) const KEPT: usize = 5;

/// The longest profile ID an activity request may name.
pub(super) const MAX_PROFILE_ID: usize = 512;

/// Serialises read-modify-write of the file across runs and requests.
static LOCK: Mutex<()> = Mutex::new(());

/// How a recorded run ended.
///
/// Mirrors `ActivityEntry["state"]` in `src/workspace/api.ts`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum ActivityState {
    Finished,
    Cancelled,
}

/// One ended run of a profile.
///
/// Mirrors `ActivityEntry` in `src/workspace/api.ts`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub(super) struct ActivityEntry {
    /// When the run ended, in Unix milliseconds.
    pub(super) at: u64,
    pub(super) mode: ActivationMode,
    pub(super) state: ActivityState,
    pub(super) total: usize,
    /// Items that opened, were reused, handed off, already requested or completed.
    pub(super) done: usize,
    pub(super) note: Option<String>,
}

/// The time now in Unix milliseconds.
pub(super) fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
        })
}

type Log = BTreeMap<String, Vec<ActivityEntry>>;

/// Reads the whole log. A missing or damaged file is an empty log, so a bad
/// file never stops a profile from running.
fn load(folder: &Path) -> Log {
    fs::read(folder.join(ACTIVITY_FILE))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// Keeps the newest [`KEPT`] entries, newest first.
fn trim(entries: &mut Vec<ActivityEntry>) {
    entries.sort_by_key(|entry| std::cmp::Reverse(entry.at));
    entries.truncate(KEPT);
}

/// Adds `entry` to `profile_id`'s runs and saves the log in `folder`.
pub(super) fn record(folder: &Path, profile_id: &str, entry: ActivityEntry) -> Result<(), String> {
    let _guard = LOCK.lock().unwrap_or_else(|error| error.into_inner());
    let mut log = load(folder);
    let entries = log.entry(profile_id.to_owned()).or_default();
    entries.push(entry);
    trim(entries);
    let bytes = serde_json::to_vec(&log).map_err(|error| error.to_string())?;
    write_atomic(&folder.join(ACTIVITY_FILE), &bytes).map_err(|error| error.to_string())
}

/// `profile_id`'s recorded runs, newest first.
pub(super) fn read(folder: &Path, profile_id: &str) -> Vec<ActivityEntry> {
    let _guard = LOCK.lock().unwrap_or_else(|error| error.into_inner());
    let mut entries = load(folder).remove(profile_id).unwrap_or_default();
    trim(&mut entries);
    entries
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn entry(at: u64) -> ActivityEntry {
        ActivityEntry {
            at,
            mode: ActivationMode::Activate,
            state: ActivityState::Finished,
            total: 3,
            done: 3,
            note: None,
        }
    }

    #[test]
    fn keeps_the_last_five_runs_of_each_profile_newest_first() {
        let folder = tempfile::tempdir().unwrap();
        assert!(read(folder.path(), "work").is_empty());
        for at in 1..=7 {
            record(folder.path(), "work", entry(at)).unwrap();
        }
        record(folder.path(), "home", entry(100)).unwrap();
        let work: Vec<u64> = read(folder.path(), "work")
            .iter()
            .map(|entry| entry.at)
            .collect();
        assert_eq!(work, [7, 6, 5, 4, 3]);
        assert_eq!(read(folder.path(), "home"), [entry(100)]);
        assert!(read(folder.path(), "other").is_empty());
    }

    #[test]
    fn a_damaged_file_starts_a_fresh_log() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join(ACTIVITY_FILE), "{ not json").unwrap();
        assert!(read(folder.path(), "work").is_empty());
        record(folder.path(), "work", entry(1)).unwrap();
        assert_eq!(read(folder.path(), "work"), [entry(1)]);
    }

    #[test]
    fn entries_use_the_page_s_shape() {
        let mut cancelled = entry(1_700_000_000_000);
        cancelled.mode = ActivationMode::Restore;
        cancelled.state = ActivityState::Cancelled;
        cancelled.done = 1;
        cancelled.note = Some("Work was not fully restored.".into());
        assert_eq!(
            serde_json::to_value(&cancelled).unwrap(),
            json!({
                "at": 1_700_000_000_000u64,
                "mode": "restore",
                "state": "cancelled",
                "total": 3,
                "done": 1,
                "note": "Work was not fully restored."
            })
        );
        assert_eq!(serde_json::to_value(entry(1)).unwrap()["note"], json!(null));
        assert!(now() > 1_700_000_000_000);
    }
}
