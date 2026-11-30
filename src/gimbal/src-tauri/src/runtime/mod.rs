//! Shared runtime services: portable actions, the configuration store, the
//! command-trust store and the executor. Leader menus and workspace profiles
//! both build on these; their contracts change only together with their
//! TypeScript mirrors in `src/runtime/`.
//!
//! The page reaches them through the one `runtime_request` command, whose
//! [`RuntimeRequest`] enum grows a variant per operation, so adding one
//! never touches `lib.rs`.

pub mod action;
pub mod config;
pub mod executor;
pub mod permissions;
pub mod trust;
pub mod watch;

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use serde::Deserialize;
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager, Runtime};
use tauri_plugin_dialog::DialogExt;

use action::{Action, CommandSpec, Platform, Target};
use config::{ConfigSnapshot, ConfigStore};
use executor::{Launcher, RunOutcome, SystemLauncher};
use permissions::Permission;
use trust::TrustStore;

/// Announced, with `{ revision }`, whenever the configuration is replaced
/// by an import, a new folder or an edit made outside Gimbal. The page and
/// leader-owned Rust listen for it.
pub const CONFIG_CHANGED_EVENT: &str = "runtime://config-changed";

/// The open configuration store, the trust store and the folder watch.
pub struct RuntimeState {
    app_config: PathBuf,
    app_data: PathBuf,
    inner: Mutex<(ConfigStore, TrustStore)>,
    watch: Mutex<Option<watch::ConfigWatch>>,
}

/// Announces a replaced configuration.
pub fn announce_change<R: Runtime>(app: &AppHandle<R>, revision: &str) {
    let _ = app.emit(CONFIG_CHANGED_EVENT, json!({ "revision": revision }));
}

/// Watches the current configuration folder, replacing any earlier watch.
/// A watcher that cannot start leaves the page's focus check as the only
/// way outside edits are noticed.
pub fn start_watch<R: Runtime>(app: &AppHandle<R>) {
    let state = app.state::<RuntimeState>();
    let folder = state.store().folder().to_path_buf();
    let handle = app.clone();
    let started = watch::start(folder, move |revision| announce_change(&handle, &revision));
    let mut slot = state.watch.lock().unwrap_or_else(|p| p.into_inner());
    match started {
        Ok(watch) => *slot = Some(watch),
        Err(error) => {
            *slot = None;
            eprintln!("Gimbal is not watching the configuration folder: {error}");
        }
    }
}

impl RuntimeState {
    /// Opens the stores: the configuration in the folder the user chose (the
    /// app's config folder by default), trust in the app's data folder.
    pub fn open(app_config: PathBuf, app_data: PathBuf) -> Self {
        let folder = config::read_location(&app_config, &app_config);
        Self {
            inner: Mutex::new((ConfigStore::new(folder), TrustStore::load(&app_data))),
            watch: Mutex::new(None),
            app_config,
            app_data,
        }
    }

    /// The app's own data folder, for state that belongs to this computer
    /// rather than to the configuration, such as trust and recent activity.
    pub fn data_folder(&self) -> &Path {
        &self.app_data
    }

    fn lock(&self) -> MutexGuard<'_, (ConfigStore, TrustStore)> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// A copy of the configuration store, for reading off the lock.
    pub fn store(&self) -> ConfigStore {
        self.lock().0.clone()
    }

    /// A copy of the trust store, as the executor checks it.
    pub fn trust(&self) -> TrustStore {
        self.lock().1.clone()
    }

    fn relocate(&self, to: &std::path::Path) -> Result<ConfigSnapshot, String> {
        let mut inner = self.lock();
        let moved = inner.0.relocate(to).map_err(|e| e.to_string())?;
        config::write_location(&self.app_config, to).map_err(|e| e.to_string())?;
        inner.0 = moved;
        inner.0.load().map_err(|e| e.to_string())
    }

    fn set_trust(&self, command: &CommandSpec, trusted: bool) -> Result<(), String> {
        self.lock()
            .1
            .set(command, trusted)
            .map_err(|e| e.to_string())
    }
}

/// Runs a stored action on this platform, on a worker thread.
pub async fn run_stored<R: Runtime>(
    app: &AppHandle<R>,
    action: Action,
) -> Result<RunOutcome, String> {
    let trust = app.state::<RuntimeState>().trust();
    tauri::async_runtime::spawn_blocking(move || {
        executor::run(&action, Platform::current(), &trust, &SystemLauncher)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

/// One request to the shared runtime.
///
/// Mirrored by `RuntimeRequest` in `src/runtime/api.ts`.
#[derive(Debug, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum RuntimeRequest {
    /// The platform this build runs on.
    Platform,
    /// Reads the whole configuration.
    Load,
    /// Replaces one namespace, if the file is still at `based_on`.
    SaveNamespace {
        namespace: String,
        value: Value,
        based_on: String,
    },
    /// The file's revision now, to notice edits made outside Gimbal.
    Revision,
    /// Asks for a folder and moves the configuration there.
    ChooseFolder,
    /// Asks for a file and replaces every namespace with it.
    Import { based_on: String },
    /// Asks where to save, and writes every namespace there.
    Export,
    /// Whether the command, exactly as given, is trusted.
    IsTrusted { command: CommandSpec },
    /// Trusts or stops trusting a command. Only the page's own editor sends
    /// this, after the user chooses to.
    SetTrust { command: CommandSpec, trusted: bool },
    /// Whether Gimbal starts at login.
    StartAtLogin,
    /// Turns starting at login on or off.
    SetStartAtLogin { enabled: bool },
    /// Quits Gimbal, rather than closing to the background.
    Quit,
    /// Whether the tray or menu-bar icon could be shown.
    Background,
    /// Asks for a folder and returns its path, changing nothing.
    PickFolder,
    /// Opens the configuration folder in the system file manager.
    RevealFolder,
    /// Whether nothing was ever saved in the configuration folder.
    FirstRun,
    /// Whether macOS has granted the permissions Gimbal uses.
    Permissions,
    /// Asks the system for a permission and opens the pane that grants it.
    OpenPermission { which: Permission },
}

fn to_value<T: serde::Serialize>(value: T) -> Result<Value, String> {
    serde_json::to_value(value).map_err(|e| e.to_string())
}

/// Handles one [`RuntimeRequest`]. Off the main thread: Tauri runs async
/// commands on its worker pool, and dialogs and I/O use blocking tasks.
#[tauri::command]
pub async fn runtime_request(app: AppHandle, request: RuntimeRequest) -> Result<Value, String> {
    handle(&app, request).await
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| e.to_string())
}

/// Handles one [`RuntimeRequest`] for any runtime, so tests can drive it.
pub async fn handle<R: Runtime>(
    app: &AppHandle<R>,
    request: RuntimeRequest,
) -> Result<Value, String> {
    let state = app.state::<RuntimeState>();
    match request {
        RuntimeRequest::Platform => to_value(Platform::current()),
        RuntimeRequest::Load => {
            let store = state.store();
            to_value(
                blocking(move || store.load())
                    .await?
                    .map_err(|e| e.to_string())?,
            )
        }
        RuntimeRequest::SaveNamespace {
            namespace,
            value,
            based_on,
        } => {
            let store = state.store();
            let revision = blocking(move || store.save_namespace(&namespace, value, &based_on))
                .await?
                .map_err(|e| e.to_string())?;
            Ok(json!({ "revision": revision }))
        }
        RuntimeRequest::Revision => {
            let store = state.store();
            to_value(
                blocking(move || store.current_revision())
                    .await?
                    .map_err(|e| e.to_string())?,
            )
        }
        RuntimeRequest::ChooseFolder => {
            let dialog = app.dialog().clone();
            let Some(picked) = blocking(move || dialog.file().blocking_pick_folder()).await? else {
                return Ok(Value::Null);
            };
            let folder = picked.into_path().map_err(|e| e.to_string())?;
            let handle = app.clone();
            let snapshot =
                blocking(move || handle.state::<RuntimeState>().relocate(&folder)).await??;
            start_watch(app);
            announce_change(app, &snapshot.revision);
            to_value(snapshot)
        }
        RuntimeRequest::Import { based_on } => {
            let dialog = app.dialog().clone();
            let picked = blocking(move || {
                dialog
                    .file()
                    .add_filter("Gimbal configuration", &["json"])
                    .blocking_pick_file()
            })
            .await?;
            let Some(picked) = picked else {
                return Ok(Value::Null);
            };
            let path = picked.into_path().map_err(|e| e.to_string())?;
            let store = state.store();
            let snapshot = blocking(move || {
                store.import(&path, &based_on)?;
                store.load()
            })
            .await?
            .map_err(|e| e.to_string())?;
            announce_change(app, &snapshot.revision);
            to_value(snapshot)
        }
        RuntimeRequest::Export => {
            let dialog = app.dialog().clone();
            let picked = blocking(move || {
                dialog
                    .file()
                    .set_file_name("gimbal.json")
                    .add_filter("Gimbal configuration", &["json"])
                    .blocking_save_file()
            })
            .await?;
            let Some(picked) = picked else {
                return Ok(Value::Bool(false));
            };
            let path = picked.into_path().map_err(|e| e.to_string())?;
            let store = state.store();
            blocking(move || store.export(&path))
                .await?
                .map_err(|e| e.to_string())?;
            Ok(Value::Bool(true))
        }
        RuntimeRequest::IsTrusted { command } => {
            Ok(Value::Bool(state.trust().is_trusted(&command)))
        }
        RuntimeRequest::SetTrust { command, trusted } => {
            command
                .validate(Platform::current())
                .map_err(|e| e.to_string())?;
            state.set_trust(&command, trusted)?;
            Ok(Value::Bool(trusted))
        }
        RuntimeRequest::StartAtLogin => to_value(crate::background::start_at_login(app)?),
        RuntimeRequest::SetStartAtLogin { enabled } => {
            to_value(crate::background::set_start_at_login(app, enabled)?)
        }
        RuntimeRequest::Quit => {
            crate::background::quit(app);
            Ok(Value::Null)
        }
        RuntimeRequest::Background => to_value(crate::background::status(app).await),
        RuntimeRequest::PickFolder => {
            let dialog = app.dialog().clone();
            let Some(picked) = blocking(move || dialog.file().blocking_pick_folder()).await? else {
                return Ok(Value::Null);
            };
            let folder = picked.into_path().map_err(|e| e.to_string())?;
            Ok(Value::String(folder.to_string_lossy().into_owned()))
        }
        RuntimeRequest::RevealFolder => {
            let folder = state.store().folder().to_path_buf();
            blocking(move || reveal(&folder, Platform::current(), &SystemLauncher)).await??;
            Ok(Value::Null)
        }
        RuntimeRequest::FirstRun => {
            let store = state.store();
            Ok(Value::Bool(blocking(move || store.is_new()).await?))
        }
        RuntimeRequest::Permissions => to_value(blocking(permissions::current).await?),
        RuntimeRequest::OpenPermission { which } => {
            blocking(move || permissions::request(which)).await??;
            Ok(Value::Null)
        }
    }
}

/// Opens `folder` in the file manager, creating it first so a folder
/// nothing was saved in yet can still be shown.
fn reveal(folder: &Path, platform: Platform, launcher: &dyn Launcher) -> Result<(), String> {
    std::fs::create_dir_all(folder)
        .map_err(|e| format!("The configuration folder could not be created. {e}"))?;
    let target = Target::Folder {
        path: folder.to_string_lossy().into_owned(),
    };
    let (program, args) =
        executor::opener(platform, &target).ok_or("The folder could not be opened here.")?;
    launcher
        .spawn_detached(&program, &args)
        .map_err(|e| format!("The folder could not be opened. {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_use_camel_case_kinds_and_fields() {
        let request: RuntimeRequest = serde_json::from_value(json!({
            "kind": "saveNamespace",
            "namespace": "leader",
            "value": {},
            "basedOn": "none",
        }))
        .unwrap();
        assert!(
            matches!(request, RuntimeRequest::SaveNamespace { based_on, .. } if based_on == "none")
        );
        let request: RuntimeRequest =
            serde_json::from_value(json!({ "kind": "setStartAtLogin", "enabled": true })).unwrap();
        assert!(matches!(
            request,
            RuntimeRequest::SetStartAtLogin { enabled: true }
        ));
    }

    #[test]
    fn new_requests_parse() {
        for kind in ["pickFolder", "revealFolder", "firstRun", "permissions"] {
            assert!(serde_json::from_value::<RuntimeRequest>(json!({ "kind": kind })).is_ok());
        }
        let request: RuntimeRequest =
            serde_json::from_value(json!({ "kind": "openPermission", "which": "accessibility" }))
                .unwrap();
        assert!(matches!(
            request,
            RuntimeRequest::OpenPermission {
                which: Permission::Accessibility
            }
        ));
        assert!(
            serde_json::from_value::<RuntimeRequest>(
                json!({ "kind": "openPermission", "which": "camera" })
            )
            .is_err()
        );
    }

    struct Recorder(Mutex<Vec<(String, Vec<String>)>>);

    impl Launcher for Recorder {
        fn spawn_detached(&self, program: &str, args: &[String]) -> Result<(), String> {
            self.0
                .lock()
                .unwrap()
                .push((program.to_owned(), args.to_vec()));
            Ok(())
        }
    }

    #[test]
    fn revealing_hands_the_folder_to_the_file_manager() {
        let home = tempfile::tempdir().unwrap();
        let folder = home.path().join("not yet saved");
        let launcher = Recorder(Mutex::new(Vec::new()));
        reveal(&folder, Platform::Linux, &launcher).unwrap();
        assert!(folder.is_dir());
        let path = folder.to_string_lossy().into_owned();
        assert_eq!(
            launcher.0.lock().unwrap().as_slice(),
            [("xdg-open".to_string(), vec![path])]
        );
    }

    #[test]
    fn unknown_requests_are_refused() {
        assert!(serde_json::from_value::<RuntimeRequest>(json!({ "kind": "runShell" })).is_err());
    }

    #[test]
    fn the_stores_open_in_the_chosen_folder() {
        let config = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let state = RuntimeState::open(config.path().into(), data.path().into());
        assert_eq!(state.store().folder(), config.path());
        assert_eq!(state.data_folder(), data.path());
        let elsewhere = tempfile::tempdir().unwrap();
        state.relocate(elsewhere.path()).unwrap();
        let reopened = RuntimeState::open(config.path().into(), data.path().into());
        assert_eq!(reopened.store().folder(), elsewhere.path());
    }
}
