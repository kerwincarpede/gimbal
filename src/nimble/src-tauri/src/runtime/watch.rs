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

use super::config::{self, ConfigStore, FILES};

/// How long changes settle before one announcement.
pub const DEBOUNCE: Duration = Duration::from_millis(250);

/// A running watch; dropping it stops watching.
pub struct ConfigWatch {
    _debouncer: Debouncer<RecommendedWatcher>,
}

/// The configuration files a batch touched in `folder`, by name (such as
/// `leaders`). inotify reports paths as watched (through a symlinked
/// folder); FSEvents reports resolved ones, so either form counts. A batch
/// the watcher could not describe touches every file.
pub fn touched_files(batch: &DebouncedEventBatch, folder: &Path) -> Vec<&'static str> {
    let resolved = std::fs::canonicalize(folder).ok();
    FILES
        .iter()
        .map(|(name, _)| *name)
        .filter(|name| match batch {
            DebouncedEventBatch::Events(events) => {
                let file = config::file_name(name);
                let given = folder.join(&file);
                let resolved = resolved.as_ref().map(|f| f.join(&file));
                events
                    .iter()
                    .any(|e| e.path == given || resolved.as_ref() == Some(&e.path))
            }
            _ => true,
        })
        .collect()
}

/// Whether a batch touched any configuration file in `folder`.
pub fn touches_config(batch: &DebouncedEventBatch, folder: &Path) -> bool {
    !touched_files(batch, folder).is_empty()
}

/// The revision to announce, unless it is the one Nimble just wrote.
pub fn outside_revision(on_disk: String, written: Option<&str>) -> Option<String> {
    (written != Some(on_disk.as_str())).then_some(on_disk)
}

/// The configuration's revision to announce when the file `name` changed
/// since Nimble last wrote or saw it, remembering what it saw.
pub fn outside_change(store: &ConfigStore, name: &str) -> Option<String> {
    let file = store.file(name);
    let on_disk = store.file_revision(name).ok()?;
    let seen = outside_revision(on_disk, config::last_written(&file).as_deref())?;
    config::note_seen(&file, &seen);
    store.current_revision().ok()
}

/// Starts watching `folder`. `changed` gets the name of each file edited
/// outside Nimble and the configuration's revision after it.
pub fn start(
    folder: PathBuf,
    changed: impl Fn(&str, String) + Send + 'static,
) -> Result<ConfigWatch, String> {
    let store = ConfigStore::new(&folder);
    let watched = folder.clone();
    let mut debouncer = new_debouncer(DEBOUNCE, move |result: DebounceEventResult| {
        let Ok(batch) = result else { return };
        for name in touched_files(&batch, &watched) {
            if let Some(revision) = outside_change(&store, name) {
                changed(name, revision);
            }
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
    fn only_the_configuration_files_count() {
        let folder = Path::new("/c");
        assert_eq!(
            touched_files(&batch(folder.join("tiling.toml")), folder),
            ["tiling"]
        );
        assert!(!touches_config(
            &batch(folder.join("tiling.last-good.toml")),
            folder
        ));
        assert!(!touches_config(&batch(folder.join("nimble.json")), folder));
    }

    #[test]
    fn watches_both_bench_filenames() {
        let folder = Path::new("/c");
        for (file, stem) in [
            ("benches.toml", "benches"),
            ("workspaces.toml", "workspaces"),
        ] {
            assert_eq!(touched_files(&batch(folder.join(file)), folder), [stem]);
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_symlinked_folder_matches_as_given_or_resolved_paths() {
        let real = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let linked = home.path().join("nimble");
        std::os::unix::fs::symlink(real.path(), &linked).unwrap();
        let resolved = std::fs::canonicalize(real.path()).unwrap();
        assert!(touches_config(&batch(linked.join("leaders.toml")), &linked));
        assert!(touches_config(
            &batch(resolved.join("leaders.toml")),
            &linked
        ));
        assert!(!touches_config(
            &batch(resolved.join("other.json")),
            &linked
        ));
    }

    #[test]
    fn a_broken_file_repaired_to_what_nimble_wrote_is_announced() {
        let dir = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(dir.path());
        store
            .save_namespace("leader", json!({"a": 1}), "none")
            .unwrap();
        let file = store.file("leaders");
        let good = std::fs::read(&file).unwrap();
        assert_eq!(outside_change(&store, "leaders"), None);
        let mut broken = good.clone();
        broken.extend_from_slice(b"broken = = \n");
        std::fs::write(&file, &broken).unwrap();
        let first = outside_change(&store, "leaders");
        assert!(first.is_some());
        // Seen once, not announced again.
        assert_eq!(outside_change(&store, "leaders"), None);
        std::fs::write(&file, &good).unwrap();
        let repaired = outside_change(&store, "leaders");
        assert!(repaired.is_some());
        assert_ne!(repaired, first);
        assert!(store.load().unwrap().recovered_from.is_none());
    }

    #[test]
    fn a_store_save_is_filtered_but_an_outside_write_is_not() {
        let dir = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(dir.path());
        store
            .save_namespace("leader", json!({"a": 1}), "none")
            .unwrap();
        let file = store.file("leaders");
        let rev = store.file_revision("leaders").unwrap();
        assert_eq!(config::last_written(&file), Some(rev.clone()));
        let seen = |store: &ConfigStore| {
            outside_revision(
                store.file_revision("leaders").unwrap(),
                config::last_written(&file).as_deref(),
            )
        };
        assert_eq!(seen(&store), None);
        std::fs::write(&file, "version = 1\n").unwrap();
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
