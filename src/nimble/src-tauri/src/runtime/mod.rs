//! Shared runtime services: portable actions, the configuration store and
//! the executor. Leader menus and workspace profiles
//! both build on these; their contracts change only together with their
//! TypeScript mirrors in `src/runtime/`.
//!
//! The page reaches them through the one `runtime_request` command, whose
//! [`RuntimeRequest`] enum grows a variant per operation, so adding one
//! never touches `lib.rs`.

pub mod action;
pub mod config;
pub mod executor;
pub mod leaders_file;
pub mod permissions;
pub mod schemas;
pub mod settings;
pub mod watch;
mod workspace_names;

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use serde::Deserialize;
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager, Runtime};
use tauri_plugin_dialog::DialogExt;

use action::{Action, Platform, Target};
use config::{ConfigSnapshot, ConfigStore};
use executor::{Launcher, RunOutcome, SystemLauncher};
use permissions::Permission;

/// Announced, with `{ revision }`, whenever the configuration is replaced
/// by an import, a new folder or an edit made outside Nimble; an outside
/// edit also names the `file` that changed (such as `leaders`). The page and
/// leader-owned Rust listen for it.
pub const CONFIG_CHANGED_EVENT: &str = "runtime://config-changed";

/// The trusted-command list earlier versions kept in the app data folder.
const RETIRED_TRUST_FILE: &str = "trusted-commands.json";

/// The open configuration store and the folder watch.
pub struct RuntimeState {
    app_config: PathBuf,
    app_data: PathBuf,
    workspace_data: PathBuf,
    inner: Mutex<ConfigStore>,
    watch: Mutex<Option<watch::ConfigWatch>>,
}

/// Whether a change to `file` (or to every file, for `None`) can change
/// Nimble's own settings.
pub fn touches_settings(file: Option<&str>) -> bool {
    file.is_none_or(|f| f == settings::SETTINGS || f == settings::COMPUTERS)
}

/// Applies Nimble's own settings again after `settings.toml` or
/// `computers.toml` changed: the text size, menu look, Start at login and
/// Hyper key. Each one changes only what differs.
pub fn reapply_settings<R: Runtime>(app: &AppHandle<R>) {
    crate::appearance::reapply(app);
    crate::leader::menu::reapply(app);
    crate::background::apply_start_at_login(app);
    crate::leader::hyper::reapply(app);
}

/// Announces a change that may have replaced Nimble's own settings (an
/// import, a new folder, a file saved as code, a renamed computer), after
/// applying them again.
fn settings_changed<R: Runtime>(app: &AppHandle<R>, file: Option<&str>, revision: &str) {
    if touches_settings(file) {
        reapply_settings(app);
    }
    announce_change(app, revision);
}

/// Announces a replaced configuration.
pub fn announce_change<R: Runtime>(app: &AppHandle<R>, revision: &str) {
    let _ = app.emit(CONFIG_CHANGED_EVENT, json!({ "revision": revision }));
}

/// Writes the schemas into the current configuration folder and watches it,
/// replacing any earlier watch.
/// A watcher that cannot start leaves the page's focus check as the only
/// way outside edits are noticed.
pub fn start_watch<R: Runtime>(app: &AppHandle<R>) {
    let state = app.state::<RuntimeState>();
    let folder = state.store().folder().to_path_buf();
    // Best effort: a folder that cannot take the schemas still loads.
    if let Err(error) = schemas::write_schemas(&folder) {
        eprintln!("Nimble could not write the configuration schemas: {error}");
    }
    let handle = app.clone();
    let started = watch::start(folder, move |file, revision| {
        if touches_settings(Some(file)) {
            reapply_settings(&handle);
        }
        let _ = handle.emit(
            CONFIG_CHANGED_EVENT,
            json!({ "revision": revision, "file": file }),
        );
    });
    let mut slot = state.watch.lock().unwrap_or_else(|p| p.into_inner());
    match started {
        Ok(watch) => *slot = Some(watch),
        Err(error) => {
            *slot = None;
            eprintln!("Nimble is not watching the configuration folder: {error}");
        }
    }
}

impl RuntimeState {
    /// Opens the configuration in the folder the user chose, or
    /// `~/.config/nimble` (the app's config folder when there is no home).
    pub fn open(app_config: PathBuf, app_data: PathBuf, workspace_data: PathBuf) -> Self {
        let default = config::home_folder()
            .map_or_else(|| app_config.clone(), |home| config::default_folder(&home));
        Self::open_in(app_config, app_data, workspace_data, &default)
    }

    /// Opens the configuration in the folder the user chose, or `default`.
    pub(crate) fn open_in(
        app_config: PathBuf,
        app_data: PathBuf,
        workspace_data: PathBuf,
        default: &Path,
    ) -> Self {
        let folder = config::read_location(&app_config, default);
        // Commands no longer need trusting; drop the list earlier versions kept.
        let _ = std::fs::remove_file(app_data.join(RETIRED_TRUST_FILE));
        let store = ConfigStore::new(folder).with_local(&workspace_data);
        if let Err(error) = crate::manager::editor::initialise(&store, &workspace_data) {
            eprintln!("Nimble could not initialise Workspaces: {error}");
        }
        Self {
            inner: Mutex::new(store),
            workspace_data,
            watch: Mutex::new(None),
            app_config,
            app_data,
        }
    }

    /// This computer's name, for its overrides in `computers.toml`.
    pub fn computer(&self) -> String {
        settings::computer_name(&self.app_config)
    }

    /// The setting `key` as this computer sees it; `None` is the default.
    pub fn setting(&self, key: &str) -> Option<Value> {
        settings::resolve(&self.store(), &self.computer(), key)
    }

    /// This computer's own override for `key`, ignoring settings.toml.
    pub fn own_setting(&self, key: &str) -> Option<Value> {
        settings::own(&self.store(), &self.computer(), key)
    }

    /// Saves the setting `key` where this computer reads it from.
    pub fn set_setting(&self, key: &str, value: Value) -> Result<String, String> {
        settings::save(&self.store(), &self.computer(), key, value).map_err(|e| e.to_string())
    }

    /// Saves `key` as this computer's own override.
    pub fn set_override(&self, key: &str, value: Value) -> Result<String, String> {
        settings::save_override(&self.store(), &self.computer(), key, value)
            .map_err(|e| e.to_string())
    }

    /// The app's own data folder, for state that belongs to this computer
    /// rather than to the configuration, such as recent activity.
    pub fn data_folder(&self) -> &Path {
        &self.app_data
    }

    /// Local storage for Workspace migration, unfinished Workspace edits and
    /// parked windows.
    pub(crate) fn workspace_data(&self) -> &Path {
        &self.workspace_data
    }

    /// The fixed app-local folder for diagnostic files.
    pub(crate) fn logs_folder(&self) -> PathBuf {
        self.workspace_data.join("logs")
    }

    /// The `desks` namespace as Nimble uses it, including the Workspaces an
    /// earlier release implied until they are saved.
    pub(crate) fn desks(&self, store: &ConfigStore, desks: Option<Value>) -> Option<Value> {
        crate::manager::editor::with_implied(store, &self.workspace_data, desks)
    }

    pub(crate) fn lock(&self) -> MutexGuard<'_, ConfigStore> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// A copy of the configuration store, for reading off the lock.
    pub fn store(&self) -> ConfigStore {
        self.lock().clone()
    }

    fn relocate(&self, to: &std::path::Path) -> Result<ConfigSnapshot, String> {
        let mut inner = self.lock();
        let copied_tiling = std::fs::symlink_metadata(inner.file("tiling")).is_ok()
            && std::fs::symlink_metadata(ConfigStore::new(to).file("tiling")).is_err();
        let moved = inner.relocate(to).map_err(|e| e.to_string())?;
        config::write_location(&self.app_config, to).map_err(|e| e.to_string())?;
        crate::manager::editor::relocated(&inner, &moved, &self.workspace_data, copied_tiling);
        // A folder an earlier release used gets its implied Workspaces written.
        if let Err(error) = crate::manager::editor::seed(&moved, &self.workspace_data) {
            eprintln!("Nimble could not save the earlier Workspaces: {error}");
        }
        *inner = moved;
        inner.load().map_err(|e| e.to_string())
    }
}

/// Runs a stored action on this platform, on a worker thread.
pub async fn run_stored(action: Action) -> Result<RunOutcome, String> {
    tauri::async_runtime::spawn_blocking(move || {
        executor::run(&action, Platform::current(), &SystemLauncher)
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
    /// The file's revision now, to notice edits made outside Nimble.
    Revision,
    /// Asks for a folder and moves the configuration there.
    ChooseFolder,
    /// Asks for a zip and replaces every configuration file with its files.
    Import {
        based_on: String,
    },
    /// Asks for a folder and replaces every configuration file with its files.
    ImportFolder {
        based_on: String,
    },
    /// Asks where to save, and writes every configuration file into a zip.
    Export,
    /// The configuration files, whether each exists yet.
    Files,
    /// Opens one configuration file (such as `leaders`) in the text editor.
    OpenFile {
        file: String,
    },
    /// This computer's name.
    Computer,
    /// Renames this computer, keeping its overrides.
    RenameComputer {
        name: String,
    },
    /// A setting as this computer sees it, or null for its default.
    Setting {
        key: String,
    },
    /// Saves a setting where this computer reads it from.
    SetSetting {
        key: String,
        value: Value,
    },
    /// Saves a setting as this computer's own override.
    SetOverride {
        key: String,
        value: Value,
    },
    /// One configuration file's text and its revision, for editing as code.
    ReadFile {
        file: String,
    },
    /// The problems in `text` as the configuration file `file`.
    CheckFile {
        file: String,
        text: String,
    },
    /// Saves `text` as the configuration file `file` if it has no problems
    /// and the file is still at `based_on`.
    SaveFile {
        file: String,
        text: String,
        based_on: String,
    },
    /// Renames a v1 Bench file on its existing revision.
    RenameBenchFile {
        based_on: String,
    },
    /// Whether Nimble starts at login.
    StartAtLogin,
    /// Turns starting at login on or off.
    SetStartAtLogin {
        enabled: bool,
    },
    /// Whether this Mac resumes window management at login.
    ResumeWindowManagementAtLogin,
    /// Saves this Mac’s choice without changing either login or ownership now.
    SetResumeWindowManagementAtLogin {
        enabled: bool,
    },
    /// Quits Nimble, rather than closing to the background.
    Quit,
    /// Whether the tray or menu-bar icon could be shown.
    Background,
    /// Asks for a folder and returns its path, changing nothing.
    PickFolder,
    /// Opens the configuration folder in the system file manager.
    RevealFolder,
    RevealLogsFolder,
    /// Whether nothing was ever saved in the configuration folder.
    FirstRun,
    /// Whether macOS has granted the permissions Nimble uses.
    Permissions,
    /// Asks the system for a permission and opens the pane that grants it.
    OpenPermission {
        which: Permission,
    },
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
            settings_changed(app, None, &snapshot.revision);
            to_value(snapshot)
        }
        RuntimeRequest::Import { based_on } => {
            let dialog = app.dialog().clone();
            let picked = blocking(move || {
                dialog
                    .file()
                    .add_filter("Nimble configuration", &["zip"])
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
            settings_changed(app, None, &snapshot.revision);
            to_value(snapshot)
        }
        RuntimeRequest::ImportFolder { based_on } => {
            let dialog = app.dialog().clone();
            let Some(picked) = blocking(move || dialog.file().blocking_pick_folder()).await? else {
                return Ok(Value::Null);
            };
            let path = picked.into_path().map_err(|e| e.to_string())?;
            let store = state.store();
            let snapshot = blocking(move || {
                store.import_folder(&path, &based_on)?;
                store.load()
            })
            .await?
            .map_err(|e| e.to_string())?;
            settings_changed(app, None, &snapshot.revision);
            to_value(snapshot)
        }
        RuntimeRequest::Export => {
            let dialog = app.dialog().clone();
            let picked = blocking(move || {
                dialog
                    .file()
                    .set_file_name("nimble-configuration.zip")
                    .add_filter("Nimble configuration", &["zip"])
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
        RuntimeRequest::Files => {
            let store = state.store();
            to_value(blocking(move || files(&store)).await?)
        }
        RuntimeRequest::Computer => Ok(Value::String(state.computer())),
        RuntimeRequest::RenameComputer { name } => {
            let store = state.store();
            let app_config = state.app_config.clone();
            let name = blocking(move || settings::rename_computer(&app_config, &store, &name))
                .await?
                .map_err(|e| e.to_string())?;
            // The new name's overrides may differ: apply them now.
            let revision = state
                .store()
                .current_revision()
                .map_err(|e| e.to_string())?;
            settings_changed(app, Some(settings::COMPUTERS), &revision);
            Ok(Value::String(name))
        }
        RuntimeRequest::Setting { key } => Ok(state.setting(&key).unwrap_or(Value::Null)),
        RuntimeRequest::SetSetting { key, value } => {
            let revision = state.set_setting(&key, value)?;
            settings_changed(app, Some(settings::SETTINGS), &revision);
            Ok(json!({ "revision": revision }))
        }
        RuntimeRequest::SetOverride { key, value } => {
            let revision = state.set_override(&key, value)?;
            settings_changed(app, Some(settings::COMPUTERS), &revision);
            Ok(json!({ "revision": revision }))
        }
        RuntimeRequest::ReadFile { file } => {
            let store = state.store();
            let (text, revision) = blocking(move || store.read_text(&file))
                .await?
                .map_err(|e| e.to_string())?;
            Ok(json!({ "text": text, "revision": revision }))
        }
        RuntimeRequest::CheckFile { file, text } => to_value(config::check_text(&file, &text)),
        RuntimeRequest::SaveFile {
            file,
            text,
            based_on,
        } => {
            let store = state.store();
            let name = file.clone();
            let saved = blocking(move || store.save_text(&file, &text, &based_on))
                .await?
                .map_err(|e| e.to_string())?;
            match saved {
                Ok(revision) => {
                    settings_changed(app, Some(&name), &revision);
                    Ok(json!({ "saved": true, "revision": revision, "errors": [] }))
                }
                Err(errors) => Ok(json!({ "saved": false, "errors": errors })),
            }
        }
        RuntimeRequest::OpenFile { file } => {
            let store = state.store();
            let created =
                blocking(move || open_file(&store, &file, Platform::current(), &SystemLauncher))
                    .await??;
            if let Some(revision) = created {
                announce_change(app, &revision);
            }
            Ok(Value::Null)
        }
        RuntimeRequest::RenameBenchFile { based_on } => {
            let store = state.store();
            let revision = blocking(move || {
                store.rename_bench_file(&based_on)?;
                store.current_revision()
            })
            .await?
            .map_err(|e| e.to_string())?;
            announce_change(app, &revision);
            Ok(json!({ "revision": revision }))
        }
        RuntimeRequest::StartAtLogin => to_value(crate::background::start_at_login(app)?),
        RuntimeRequest::SetStartAtLogin { enabled } => {
            to_value(crate::background::set_start_at_login(app, enabled)?)
        }
        RuntimeRequest::ResumeWindowManagementAtLogin => {
            let folder = state.data_folder().to_path_buf();
            to_value(
                blocking(move || crate::background::resume_window_management_at_login(&folder))
                    .await?,
            )
        }
        RuntimeRequest::SetResumeWindowManagementAtLogin { enabled } => {
            let folder = state.data_folder().to_path_buf();
            to_value(
                blocking(move || {
                    crate::background::set_resume_window_management_at_login(&folder, enabled)
                })
                .await??,
            )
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
        RuntimeRequest::RevealLogsFolder => {
            let folder = state.logs_folder();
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

/// One configuration file as Settings lists it.
///
/// Mirrored by `ConfigFile` in `src/runtime/types.ts`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigFileInfo {
    pub name: String,
    pub path: String,
    pub exists: bool,
    pub linked: bool,
    pub can_rename: bool,
}

fn files(store: &ConfigStore) -> Vec<ConfigFileInfo> {
    let benches = store.bench_file();
    config::FILES
        .iter()
        .filter(|(name, _)| {
            !matches!(*name, config::BENCHES | config::LEGACY_BENCHES)
                || benches.as_ref().map_or_else(
                    |_| store.file(name).exists() || store.is_link(name),
                    |active| name == active,
                )
        })
        .map(|(name, _)| {
            let path = store.file(name);
            let linked = store.is_link(name);
            ConfigFileInfo {
                name: config::file_name(name),
                path: path.to_string_lossy().into_owned(),
                exists: path.exists() || linked,
                linked,
                can_rename: benches
                    .as_ref()
                    .is_ok_and(|file| file == &config::LEGACY_BENCHES)
                    && *name == config::LEGACY_BENCHES
                    && !linked,
            }
        })
        .collect()
}

/// The program and arguments that open `path` in a text editor.
pub fn editor(platform: Platform, path: &str) -> (String, Vec<String>) {
    match platform {
        Platform::Macos => ("open".into(), vec!["-t".into(), path.into()]),
        Platform::Windows => ("notepad.exe".into(), vec![path.into()]),
        Platform::Linux => ("xdg-open".into(), vec![path.into()]),
    }
}

/// Opens the configuration file `name` (such as `leaders`) in the text
/// editor, creating it first so a file nothing was saved in can be edited.
/// Returns the configuration's new revision when it created the file.
fn open_file(
    store: &ConfigStore,
    name: &str,
    platform: Platform,
    launcher: &dyn Launcher,
) -> Result<Option<String>, String> {
    if !config::FILES.iter().any(|(file, _)| *file == name) {
        return Err(format!("There is no {name} configuration file."));
    }
    let path = store.file(name);
    let created = if path.exists() {
        None
    } else {
        let (text, based_on) = store.read_text(name).map_err(|e| e.to_string())?;
        Some(
            store
                .save_text(name, &text, &based_on)
                .map_err(|e| e.to_string())?
                .map_err(|errors| {
                    errors
                        .into_iter()
                        .map(|e| e.message)
                        .collect::<Vec<_>>()
                        .join(" ")
                })?,
        )
    };
    let (program, args) = editor(platform, &path.to_string_lossy());
    launcher
        .spawn_detached(&program, &args)
        .map_err(|e| format!("The file could not be opened. {e}"))?;
    Ok(created)
}

/// Opens `folder` in the file manager, creating it first so a folder
/// nothing was saved in yet can still be shown.
fn reveal(folder: &Path, platform: Platform, launcher: &dyn Launcher) -> Result<(), String> {
    std::fs::create_dir_all(folder).map_err(|e| format!("The folder could not be created. {e}"))?;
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
        for kind in [
            "pickFolder",
            "revealFolder",
            "revealLogsFolder",
            "firstRun",
            "permissions",
        ] {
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
    fn opening_a_file_creates_it_and_hands_it_to_the_editor() {
        let dir = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(dir.path());
        let launcher = Recorder(Mutex::new(Vec::new()));
        assert!(
            open_file(&store, "settings", Platform::Macos, &launcher)
                .unwrap()
                .is_some()
        );
        let path = store.file("settings");
        assert!(path.exists());
        assert_eq!(
            launcher.0.lock().unwrap().as_slice(),
            [(
                "open".to_string(),
                vec!["-t".to_string(), path.to_string_lossy().into_owned()]
            )]
        );
        assert!(open_file(&store, "nimble", Platform::Linux, &launcher).is_err());
        assert_eq!(editor(Platform::Windows, "f").0, "notepad.exe");
        assert_eq!(editor(Platform::Linux, "f").0, "xdg-open");
        let listed = files(&store);
        assert_eq!(listed.len(), config::FILES.len() - 1);
        assert!(listed.iter().any(|f| f.name == "settings.toml" && f.exists));
    }

    #[test]
    fn file_requests_parse() {
        let request: RuntimeRequest = serde_json::from_value(json!({
            "kind": "saveFile", "file": "leaders", "text": "version = 1", "basedOn": "none"
        }))
        .unwrap();
        assert!(matches!(request, RuntimeRequest::SaveFile { based_on, .. } if based_on == "none"));
        for request in [
            json!({ "kind": "readFile", "file": "leaders" }),
            json!({ "kind": "checkFile", "file": "leaders", "text": "" }),
            json!({ "kind": "importFolder", "basedOn": "none" }),
            json!({ "kind": "files" }),
            json!({ "kind": "openFile", "file": "settings" }),
        ] {
            assert!(serde_json::from_value::<RuntimeRequest>(request).is_ok());
        }
    }

    #[test]
    fn only_settings_and_computers_changes_reapply_settings() {
        assert!(touches_settings(None));
        assert!(touches_settings(Some("settings")));
        assert!(touches_settings(Some("computers")));
        assert!(!touches_settings(Some("leaders")));
        assert!(!touches_settings(Some("tiling")));
    }

    #[test]
    fn unknown_requests_are_refused() {
        assert!(serde_json::from_value::<RuntimeRequest>(json!({ "kind": "runShell" })).is_err());
    }

    #[test]
    fn the_stores_open_in_the_chosen_folder() {
        let config = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let retired = data.path().join(RETIRED_TRUST_FILE);
        std::fs::write(&retired, "[]").unwrap();
        let home = tempfile::tempdir().unwrap();
        let default = config::default_folder(home.path());
        let state = RuntimeState::open_in(
            config.path().into(),
            data.path().into(),
            data.path().into(),
            &default,
        );
        assert!(!retired.exists());
        assert_eq!(state.store().folder(), default);
        assert_eq!(state.data_folder(), data.path());
        let elsewhere = tempfile::tempdir().unwrap();
        state.relocate(elsewhere.path()).unwrap();
        let reopened = RuntimeState::open_in(
            config.path().into(),
            data.path().into(),
            data.path().into(),
            &default,
        );
        assert_eq!(reopened.store().folder(), elsewhere.path());
    }
}
