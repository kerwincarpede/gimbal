//! The whole configuration, in one versioned file with a namespace per
//! feature (`leader`, `workspace`, ...).
//!
//! Saves are atomic (write a temporary file, then rename), the previous good
//! file is kept as `nimble.last-good.json`, and every save names the version
//! of the file it was based on, so an edit made outside Nimble is reported as
//! a conflict instead of being overwritten. Moving the folder, importing and
//! exporting always cover every namespace.

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::action::fnv1a;

/// The file format version this build writes and reads.
pub const CONFIG_VERSION: u32 = 1;
/// The configuration file's name inside the chosen folder.
pub const CONFIG_FILE: &str = "nimble.json";
/// The copy of the last file that loaded cleanly.
pub const LAST_GOOD_FILE: &str = "nimble.last-good.json";

/// The configuration file as stored.
///
/// Mirrored by `ConfigDocument` in `src/runtime/types.ts`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConfigDocument {
    pub version: u32,
    #[serde(default)]
    pub namespaces: BTreeMap<String, Value>,
}

impl Default for ConfigDocument {
    fn default() -> Self {
        Self {
            version: CONFIG_VERSION,
            namespaces: BTreeMap::new(),
        }
    }
}

/// What a load found, with the revision a later save must name.
///
/// Mirrored by `ConfigSnapshot` in `src/runtime/types.ts`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigSnapshot {
    pub folder: String,
    pub revision: String,
    pub document: ConfigDocument,
    /// Set when the file was unreadable and the last good copy was used.
    pub recovered_from: Option<String>,
}

/// Why the configuration could not be read or written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    Io(String),
    Invalid(String),
    /// The file changed on disk since the revision the save was based on.
    Conflict {
        on_disk: String,
    },
    UnknownNamespace(String),
    NewerVersion(u32),
}

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => write!(f, "Could not read or write the configuration: {e}"),
            Self::Invalid(e) => write!(f, "The configuration is not valid: {e}"),
            Self::Conflict { .. } => write!(
                f,
                "The configuration changed outside Nimble. Reload it before saving."
            ),
            Self::UnknownNamespace(n) => write!(f, "There is no \"{n}\" configuration."),
            Self::NewerVersion(v) => write!(
                f,
                "The configuration was written by a newer Nimble (version {v}). Update Nimble to open it."
            ),
        }
    }
}

fn io(error: std::io::Error) -> ConfigError {
    ConfigError::Io(error.to_string())
}

/// The revision of a file's bytes; `"none"` when there is no file.
pub fn revision(bytes: Option<&[u8]>) -> String {
    bytes.map_or_else(|| "none".into(), |b| format!("{:016x}", fnv1a(b)))
}

/// The namespaces features may store. A feature adds its name here.
pub const NAMESPACES: &[&str] = &["leader", "workspace", "settings", "tiling", "desks"];

fn check_namespace(name: &str) -> Result<(), ConfigError> {
    if NAMESPACES.contains(&name) {
        Ok(())
    } else {
        Err(ConfigError::UnknownNamespace(name.into()))
    }
}

fn parse(bytes: &[u8]) -> Result<ConfigDocument, ConfigError> {
    let document: ConfigDocument =
        serde_json::from_slice(bytes).map_err(|e| ConfigError::Invalid(e.to_string()))?;
    if document.version > CONFIG_VERSION {
        return Err(ConfigError::NewerVersion(document.version));
    }
    Ok(document)
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Held across every check-then-write, so two saves based on one revision
/// give one success and one conflict, never a silent overwrite.
static WRITE_LOCK: Mutex<()> = Mutex::new(());

/// The revision of the last configuration file Nimble wrote in each folder,
/// so the watcher can tell Nimble's own saves from outside edits.
static LAST_WRITTEN: Mutex<BTreeMap<PathBuf, String>> = Mutex::new(BTreeMap::new());

fn write_guard() -> MutexGuard<'static, ()> {
    WRITE_LOCK.lock().unwrap_or_else(|p| p.into_inner())
}

/// The revision of the last file Nimble itself wrote in `folder`, if any.
pub fn last_written(folder: &Path) -> Option<String> {
    LAST_WRITTEN
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .get(folder)
        .cloned()
}

/// Writes `bytes` to `path` so a crash leaves either the old or the new file.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), ConfigError> {
    let folder = path.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(folder).map_err(io)?;
    // Unique per write, so two writers never share a temporary file.
    let unique = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let temporary = folder.join(format!(
        ".{}.{}.{unique}.tmp",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("nimble"),
        std::process::id()
    ));
    {
        let mut file = fs::File::create(&temporary).map_err(io)?;
        file.write_all(bytes).map_err(io)?;
        file.sync_all().map_err(io)?;
    }
    fs::rename(&temporary, path).map_err(io)
}

/// The configuration in one folder.
#[derive(Debug, Clone)]
pub struct ConfigStore {
    folder: PathBuf,
}

impl ConfigStore {
    /// A store over `folder`. Nothing is read until [`Self::load`].
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self {
            folder: folder.into(),
        }
    }

    /// The folder holding the configuration.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    fn file(&self) -> PathBuf {
        self.folder.join(CONFIG_FILE)
    }

    /// Whether nothing was ever saved here: no configuration file and no
    /// last good copy, as on the first run.
    pub fn is_new(&self) -> bool {
        !self.file().exists() && !self.last_good().exists()
    }

    fn last_good(&self) -> PathBuf {
        self.folder.join(LAST_GOOD_FILE)
    }

    fn read(&self) -> Result<Option<Vec<u8>>, ConfigError> {
        match fs::read(self.file()) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(io(e)),
        }
    }

    /// The revision of the file on disk now.
    pub fn current_revision(&self) -> Result<String, ConfigError> {
        Ok(revision(self.read()?.as_deref()))
    }

    /// Reads the configuration. An unreadable file falls back to the last
    /// good copy, which is reported; a missing file is an empty document.
    pub fn load(&self) -> Result<ConfigSnapshot, ConfigError> {
        let bytes = self.read()?;
        let rev = revision(bytes.as_deref());
        let folder = self.folder.display().to_string();
        let Some(bytes) = bytes else {
            return Ok(ConfigSnapshot {
                folder,
                revision: rev,
                document: ConfigDocument::default(),
                recovered_from: None,
            });
        };
        match parse(&bytes) {
            Ok(document) => {
                // Best effort: losing the backup must not stop a good load.
                let _ = write_atomic(&self.last_good(), &bytes);
                Ok(ConfigSnapshot {
                    folder,
                    revision: rev,
                    document,
                    recovered_from: None,
                })
            }
            Err(ConfigError::NewerVersion(v)) => Err(ConfigError::NewerVersion(v)),
            Err(error) => {
                let backup = fs::read(self.last_good()).map_err(|_| error.clone())?;
                let document = parse(&backup).map_err(|_| error.clone())?;
                Ok(ConfigSnapshot {
                    folder,
                    revision: rev,
                    document,
                    recovered_from: Some(error.to_string()),
                })
            }
        }
    }

    /// Reads the document without refreshing the last good copy, for callers
    /// that poll often. A missing file is an empty document.
    pub fn peek(&self) -> Result<ConfigDocument, ConfigError> {
        match self.read()? {
            None => Ok(ConfigDocument::default()),
            Some(bytes) => parse(&bytes),
        }
    }

    /// Writes the whole document if the file is still at `based_on`.
    pub fn save(&self, document: &ConfigDocument, based_on: &str) -> Result<String, ConfigError> {
        self.save_with(based_on, false, |current| {
            *current = document.clone();
            Ok(())
        })
    }

    /// Reads, changes and writes the document under the write lock, if the
    /// file is still at `based_on`.
    fn save_with(
        &self,
        based_on: &str,
        keep_current: bool,
        change: impl FnOnce(&mut ConfigDocument) -> Result<(), ConfigError>,
    ) -> Result<String, ConfigError> {
        let _guard = write_guard();
        let on_disk = self.current_revision()?;
        if on_disk != based_on {
            return Err(ConfigError::Conflict { on_disk });
        }
        let mut document = if on_disk == "none" || !keep_current {
            ConfigDocument::default()
        } else {
            self.load()?.document
        };
        change(&mut document)?;
        document.version = CONFIG_VERSION;
        for name in document.namespaces.keys() {
            check_namespace(name)?;
        }
        let bytes = serde_json::to_vec_pretty(&document)
            .map_err(|e| ConfigError::Invalid(e.to_string()))?;
        let written = revision(Some(bytes.as_slice()));
        LAST_WRITTEN
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(self.folder.clone(), written.clone());
        write_atomic(&self.file(), &bytes)?;
        write_atomic(&self.last_good(), &bytes)?;
        Ok(written)
    }

    /// Replaces one namespace, keeping the others as they are on disk.
    pub fn save_namespace(
        &self,
        name: &str,
        value: Value,
        based_on: &str,
    ) -> Result<String, ConfigError> {
        check_namespace(name)?;
        self.save_with(based_on, true, |document| {
            document.namespaces.insert(name.into(), value);
            Ok(())
        })
    }

    /// Writes every namespace to `path`.
    pub fn export(&self, path: &Path) -> Result<(), ConfigError> {
        let document = self.load()?.document;
        let bytes = serde_json::to_vec_pretty(&document)
            .map_err(|e| ConfigError::Invalid(e.to_string()))?;
        write_atomic(path, &bytes)
    }

    /// Replaces every namespace with the file at `path`. Nothing is run.
    pub fn import(&self, path: &Path, based_on: &str) -> Result<String, ConfigError> {
        let bytes = fs::read(path).map_err(io)?;
        let document = parse(&bytes)?;
        self.save(&document, based_on)
    }

    /// Moves to `to`. When `to` already holds a configuration it is used as
    /// it is; otherwise the current one is copied there.
    pub fn relocate(&self, to: &Path) -> Result<ConfigStore, ConfigError> {
        let target = ConfigStore::new(to);
        if target.read()?.is_some() {
            target.load()?;
            return Ok(target);
        }
        let document = self.load()?.document;
        target.save(&document, "none")?;
        Ok(target)
    }
}

/// Where the chosen folder is remembered, in the app's own config folder.
pub const LOCATION_FILE: &str = "config-location.json";

#[derive(Debug, Serialize, Deserialize)]
struct Location {
    folder: PathBuf,
}

/// The chosen configuration folder, or `default` when none was chosen.
pub fn read_location(app_config: &Path, default: &Path) -> PathBuf {
    fs::read(app_config.join(LOCATION_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice::<Location>(&b).ok())
        .map_or_else(|| default.to_path_buf(), |l| l.folder)
}

/// Remembers the chosen configuration folder.
pub fn write_location(app_config: &Path, folder: &Path) -> Result<(), ConfigError> {
    let bytes = serde_json::to_vec(&Location {
        folder: folder.to_path_buf(),
    })
    .map_err(|e| ConfigError::Invalid(e.to_string()))?;
    write_atomic(&app_config.join(LOCATION_FILE), &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn store() -> (tempfile::TempDir, ConfigStore) {
        let dir = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(dir.path());
        (dir, store)
    }

    #[test]
    fn peeking_reads_the_file_without_writing_a_backup() {
        let (dir, store) = store();
        assert_eq!(store.peek().unwrap(), ConfigDocument::default());
        fs::write(
            dir.path().join(CONFIG_FILE),
            br#"{"version":1,"namespaces":{"tiling":{"inner":4}}}"#,
        )
        .unwrap();
        assert_eq!(
            store.peek().unwrap().namespaces["tiling"],
            json!({"inner": 4})
        );
        assert!(!dir.path().join(LAST_GOOD_FILE).exists());
        fs::write(dir.path().join(CONFIG_FILE), b"{").unwrap();
        assert!(store.peek().is_err());
    }

    #[test]
    fn saving_another_namespace_keeps_the_desk_configuration() {
        let (dir, store) = store();
        fs::write(
            dir.path().join(CONFIG_FILE),
            br#"{"version":1,"namespaces":{"desks":{"named":[{"name":"1"}]}}}"#,
        )
        .unwrap();
        let based_on = store.load().unwrap().revision;
        store
            .save_namespace("leader", json!({}), &based_on)
            .unwrap();
        let document = store.peek().unwrap();
        assert_eq!(
            document.namespaces["desks"],
            json!({"named":[{"name":"1"}]})
        );
        assert_eq!(document.namespaces["leader"], json!({}));
    }

    #[test]
    fn a_folder_is_new_until_something_is_saved_or_recovered() {
        let (dir, store) = store();
        assert!(store.is_new());
        store.save_namespace("leader", json!({}), "none").unwrap();
        assert!(!store.is_new());
        fs::rename(
            dir.path().join(CONFIG_FILE),
            dir.path().join(LAST_GOOD_FILE),
        )
        .unwrap();
        assert!(!store.is_new());
        fs::remove_file(dir.path().join(LAST_GOOD_FILE)).unwrap();
        assert!(store.is_new());
    }

    #[test]
    fn a_missing_file_is_an_empty_document() {
        let (_dir, store) = store();
        let snapshot = store.load().unwrap();
        assert_eq!(snapshot.revision, "none");
        assert!(snapshot.document.namespaces.is_empty());
    }

    #[test]
    fn saving_one_namespace_keeps_the_others() {
        let (_dir, store) = store();
        let rev = store
            .save_namespace("leader", json!({"a": 1}), "none")
            .unwrap();
        let rev = store.save_namespace("workspace", json!([1]), &rev).unwrap();
        let doc = store.load().unwrap();
        assert_eq!(doc.revision, rev);
        assert_eq!(doc.document.namespaces["leader"], json!({"a": 1}));
        assert_eq!(doc.document.namespaces["workspace"], json!([1]));
    }

    #[test]
    fn an_external_edit_is_a_conflict_not_an_overwrite() {
        let (dir, store) = store();
        let rev = store.save_namespace("leader", json!(1), "none").unwrap();
        fs::write(
            dir.path().join(CONFIG_FILE),
            br#"{"version":1,"namespaces":{"leader":2}}"#,
        )
        .unwrap();
        let error = store.save_namespace("leader", json!(3), &rev).unwrap_err();
        assert!(matches!(error, ConfigError::Conflict { .. }));
        assert_eq!(
            store.load().unwrap().document.namespaces["leader"],
            json!(2)
        );
    }

    #[test]
    fn two_saves_on_one_revision_give_one_success_and_one_conflict() {
        let (_dir, store) = store();
        let rev = store.save_namespace("leader", json!(0), "none").unwrap();
        let results: Vec<_> = (0..8)
            .map(|i| {
                let store = store.clone();
                let rev = rev.clone();
                std::thread::spawn(move || store.save_namespace("leader", json!(i + 1), &rev))
            })
            .collect::<Vec<_>>()
            .into_iter()
            .map(|t| t.join().unwrap())
            .collect();
        assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
        assert!(
            results
                .iter()
                .filter_map(|r| r.as_ref().err())
                .all(|e| matches!(e, ConfigError::Conflict { .. }))
        );
    }

    #[test]
    fn a_broken_file_recovers_the_last_good_copy() {
        let (dir, store) = store();
        store
            .save_namespace("leader", json!("good"), "none")
            .unwrap();
        fs::write(dir.path().join(CONFIG_FILE), b"{ not json").unwrap();
        let snapshot = store.load().unwrap();
        assert!(snapshot.recovered_from.is_some());
        assert_eq!(snapshot.document.namespaces["leader"], json!("good"));
    }

    #[test]
    fn unknown_namespaces_and_newer_versions_are_refused() {
        let (dir, store) = store();
        assert!(matches!(
            store.save_namespace("other", json!(1), "none"),
            Err(ConfigError::UnknownNamespace(_))
        ));
        fs::write(dir.path().join(CONFIG_FILE), br#"{"version":99}"#).unwrap();
        assert_eq!(store.load().unwrap_err(), ConfigError::NewerVersion(99));
    }

    #[test]
    fn relocating_copies_every_namespace_or_adopts_an_existing_one() {
        let (_dir, store) = store();
        let rev = store.save_namespace("leader", json!(1), "none").unwrap();
        store.save_namespace("workspace", json!(2), &rev).unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        let moved = store.relocate(elsewhere.path()).unwrap();
        let doc = moved.load().unwrap().document;
        assert_eq!(doc.namespaces.len(), 2);

        let (_other_dir, other) = self::store();
        other
            .save_namespace("leader", json!("mine"), "none")
            .unwrap();
        let adopted = other.relocate(elsewhere.path()).unwrap();
        assert_eq!(
            adopted.load().unwrap().document.namespaces["leader"],
            json!(1)
        );
    }

    #[test]
    fn export_then_import_round_trips_every_namespace() {
        let (dir, store) = store();
        let rev = store.save_namespace("leader", json!(1), "none").unwrap();
        store.save_namespace("workspace", json!(2), &rev).unwrap();
        let file = dir.path().join("export.json");
        store.export(&file).unwrap();
        let (_d, fresh) = self::store();
        fresh.import(&file, "none").unwrap();
        assert_eq!(
            fresh.load().unwrap().document,
            store.load().unwrap().document
        );
    }

    #[test]
    fn the_chosen_folder_is_remembered() {
        let dir = tempfile::tempdir().unwrap();
        let default = dir.path().join("default");
        assert_eq!(read_location(dir.path(), &default), default);
        write_location(dir.path(), Path::new("/somewhere")).unwrap();
        assert_eq!(
            read_location(dir.path(), &default),
            PathBuf::from("/somewhere")
        );
    }
}
