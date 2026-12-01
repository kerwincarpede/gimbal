//! Watches the configuration folder for edits made outside Nimble.
//!
//! The folder is watched, not the file, because atomic saves and most
//! editors replace the file by renaming. Nimble's own saves are told apart
//! by their revision. Each outside change is announced once as
//! [`super::CONFIG_CHANGED_EVENT`]; the page's focus-time revision check
//! stays as a backstop where notifications are missed (network or synced
//! folders). A watcher that cannot start never stops Nimble.

use std::path::{Path, PathBuf};
use std::time::Duration;

use notify_debouncer_mini::notify::{RecommendedWatcher, RecursiveMode};
use notify_debouncer_mini::{DebounceEventResult, DebouncedEventBatch, Debouncer, new_debouncer};

use super::config::{self, CONFIG_FILE, ConfigStore};

/// How long changes settle before one announcement.
pub const DEBOUNCE: Duration = Duration::from_millis(250);

/// A running watch; dropping it stops watching.
pub struct ConfigWatch {
    _debouncer: Debouncer<RecommendedWatcher>,
}

/// Whether a batch touched the configuration file in `folder`.
pub fn touches_config(batch: &DebouncedEventBatch, folder: &Path) -> bool {
    let file = folder.join(CONFIG_FILE);
    match batch {
        DebouncedEventBatch::Events(events) => events.iter().any(|e| e.path == file),
        _ => true,
    }
}

/// The revision to announce, unless it is the one Nimble just wrote.
pub fn outside_revision(on_disk: String, written: Option<&str>) -> Option<String> {
    (written != Some(on_disk.as_str())).then_some(on_disk)
}

/// Starts watching `folder`. `changed` gets each outside revision.
pub fn start(
    folder: PathBuf,
    changed: impl Fn(String) + Send + 'static,
) -> Result<ConfigWatch, String> {
    let store = ConfigStore::new(&folder);
    let watched = folder.clone();
    let mut debouncer = new_debouncer(DEBOUNCE, move |result: DebounceEventResult| {
        let Ok(batch) = result else { return };
        if !touches_config(&batch, &watched) {
            return;
        }
        let Ok(on_disk) = store.current_revision() else {
            return;
        };
        if let Some(revision) = outside_revision(on_disk, config::last_written(&watched).as_deref())
        {
            changed(revision);
        }
    })
    .map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    debouncer
        .watcher()
        .watch(&folder, RecursiveMode::NonRecursive)
        .map_err(|e| e.to_string())?;
    Ok(ConfigWatch {
        _debouncer: debouncer,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use notify_debouncer_mini::{DebouncedEvent, DebouncedEventKind};
    use serde_json::json;

    fn batch(path: PathBuf) -> DebouncedEventBatch {
        DebouncedEventBatch::Events(vec![DebouncedEvent::new(path, DebouncedEventKind::Any)])
    }

    #[test]
    fn only_the_configuration_file_counts() {
        let folder = Path::new("/c");
        assert!(touches_config(&batch(folder.join(CONFIG_FILE)), folder));
        assert!(!touches_config(
            &batch(folder.join("nimble.last-good.json")),
            folder
        ));
    }

    #[test]
    fn a_store_save_is_filtered_but_an_outside_write_is_not() {
        let dir = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(dir.path());
        let rev = store.save_namespace("leader", json!(1), "none").unwrap();
        assert_eq!(config::last_written(dir.path()), Some(rev.clone()));
        let seen = |store: &ConfigStore| {
            outside_revision(
                store.current_revision().unwrap(),
                config::last_written(dir.path()).as_deref(),
            )
        };
        assert_eq!(seen(&store), None);
        std::fs::write(
            dir.path().join(CONFIG_FILE),
            br#"{"version":1,"namespaces":{}}"#,
        )
        .unwrap();
        let outside = seen(&store);
        assert!(outside.is_some());
        assert_ne!(outside, Some(rev));
    }

    #[test]
    fn nimble_s_own_saves_are_not_announced() {
        assert_eq!(outside_revision("abc".into(), Some("abc")), None);
        assert_eq!(
            outside_revision("abc".into(), Some("xyz")),
            Some("abc".into())
        );
        assert_eq!(outside_revision("abc".into(), None), Some("abc".into()));
    }
}
