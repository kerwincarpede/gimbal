//! Workspace profiles use the shared configuration and action runtime.

mod activation;
mod activity;
mod apps;
mod layout;
mod profiles;

use std::sync::LazyLock;

use serde::Deserialize;
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager};

use crate::runtime::{
    RuntimeState,
    action::{AppId, Platform},
    announce_change,
    config::ConfigStore,
    executor::SystemLauncher,
};

use activation::{
    ActivationMode, Activations, ItemResult, check_restore, execute_action, finalize_layout,
    plan_layout, restore_existing_item, restore_item_placements, restore_items,
};
use layout::Desktop;
use profiles::{Profile, WorkspaceConfig, WorkspaceSnapshot};

const MOVED: &str =
    "The configuration folder changed. Reload workspace profiles before continuing.";
const CANCELLED: &str = "Activation was cancelled.";
const REMOVED: &str = "The workspace profile this item opens was removed. Choose another profile for it in the leader menu.";

/// Announced whenever an activation or layout restore starts or ends, so
/// the workspace page follows runs started from a leader menu.
pub const ACTIVATION_EVENT: &str = "workspace://activation";

static ACTIVATIONS: LazyLock<Activations> = LazyLock::new(Activations::default);

/// One request to the workspace feature.
///
/// Mirrored by `WorkspaceRequest` in `src/workspace/api.ts`.
#[derive(Debug, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum WorkspaceRequest {
    /// Whether workspace profiles are available in this build.
    Status,
    /// Reads profiles from the current configuration.
    Load,
    /// Reads connected displays and native placement capability for this session.
    Displays,
    /// Starts the selected saved profile, if the page still shows the current configuration.
    Activate {
        profile_id: String,
        folder: String,
        based_on: String,
    },
    /// Restores saved window placements for existing windows without launching apps or commands.
    Restore {
        profile_id: String,
        folder: String,
        based_on: String,
    },
    /// Reads activation progress, including the last result.
    Activation,
    /// Stops after the current item and skips the remaining items.
    Cancel { id: u32 },
    /// Saves workspace profiles against the configuration they were edited from.
    Save {
        config: WorkspaceConfig,
        folder: String,
        based_on: String,
    },
    /// Lists the apps installed on this computer, by the ID this platform
    /// launches them with.
    Apps,
    /// Whether each app ID resolves to an installed app on this computer.
    CheckApps { apps: Vec<AppId> },
    /// Reads the windows open now, so a new profile can start from them.
    OpenWindows,
    /// The last runs of a profile, newest first.
    Activity { profile_id: String },
}

/// Handles one workspace request, with configuration and desktop I/O on a blocking worker.
#[tauri::command]
pub async fn workspace_request(app: AppHandle, request: WorkspaceRequest) -> Result<Value, String> {
    match request {
        WorkspaceRequest::Status => Ok(json!({ "profiles": true })),
        WorkspaceRequest::Load => {
            let handle = app.clone();
            let snapshot =
                blocking(move || profiles::load(&handle.state::<RuntimeState>().store())).await?;
            ensure_folder(&app.state::<RuntimeState>().store(), &snapshot.folder)?;
            Ok(json!(snapshot))
        }
        WorkspaceRequest::Displays => {
            let handle = app.clone();
            let displays = blocking(move || Ok(layout::inspect(&handle))).await?;
            Ok(json!(displays))
        }
        WorkspaceRequest::Activate {
            profile_id,
            folder,
            based_on,
        } => {
            let profile = load_profile(&app, profile_id, folder.clone(), based_on).await?;
            Ok(json!(begin_activate(app, profile, folder, Hooks::none())?))
        }
        WorkspaceRequest::Restore {
            profile_id,
            folder,
            based_on,
        } => {
            let profile = load_profile(&app, profile_id, folder.clone(), based_on).await?;
            Ok(json!(
                begin_restore(app, profile, folder, Hooks::none()).await?
            ))
        }
        WorkspaceRequest::Activation => Ok(json!(ACTIVATIONS.current())),
        WorkspaceRequest::Cancel { id } => Ok(json!(ACTIVATIONS.cancel(id))),
        WorkspaceRequest::Save {
            config,
            folder,
            based_on,
        } => {
            let handle = app.clone();
            let snapshot = blocking(move || {
                in_current_folder(
                    || handle.state::<RuntimeState>().store(),
                    &folder,
                    |store| profiles::save(store, config, folder.clone(), &based_on),
                )
            })
            .await?;
            ensure_folder(&app.state::<RuntimeState>().store(), &snapshot.folder)?;
            announce_change(&app, &snapshot.revision);
            Ok(json!(snapshot))
        }
        WorkspaceRequest::Apps => Ok(json!(blocking(|| Ok(apps::installed())).await?)),
        WorkspaceRequest::CheckApps { apps } => {
            if apps.len() > apps::MAX_CHECKS {
                return Err(format!(
                    "Check at most {} apps at a time.",
                    apps::MAX_CHECKS
                ));
            }
            Ok(json!(blocking(move || Ok(apps::check(&apps))).await?))
        }
        WorkspaceRequest::OpenWindows => {
            let handle = app.clone();
            Ok(json!(
                blocking(move || Ok(layout::open_windows(&handle))).await?
            ))
        }
        WorkspaceRequest::Activity { profile_id } => {
            check_profile_id(&profile_id)?;
            let folder = app.state::<RuntimeState>().data_folder().to_path_buf();
            Ok(json!(
                blocking(move || Ok(activity::read(&folder, &profile_id))).await?
            ))
        }
    }
}

/// Refuses a profile ID no saved profile could have.
fn check_profile_id(profile_id: &str) -> Result<(), String> {
    if profile_id.trim().is_empty() || profile_id.len() > activity::MAX_PROFILE_ID {
        Err("Choose a saved workspace profile.".into())
    } else {
        Ok(())
    }
}

/// What a caller outside the workspace page hears about a run it started.
struct Hooks {
    /// Once the run is reserved, before its first item starts.
    started: Box<dyn FnOnce() + Send>,
    /// Once the run ends, with [`activation::Activation::shortfall`].
    finished: Box<dyn FnOnce(Option<String>) + Send>,
}

impl Hooks {
    fn none() -> Self {
        Self {
            started: Box::new(|| {}),
            finished: Box::new(|_| {}),
        }
    }
}

/// Announces that the activation changed, so an open workspace page follows
/// a run it did not start, such as one from a leader menu.
fn announce(app: &AppHandle) {
    let _ = app.emit(ACTIVATION_EVENT, ());
}

/// Ends a run: records it in the profile's activity, then tells the page
/// and the caller. Runs on the run's worker, so the file write never blocks
/// the main thread.
fn finish(app: &AppHandle, profile_id: &str, finished: Box<dyn FnOnce(Option<String>) + Send>) {
    let ended = ACTIVATIONS.current();
    if let Some(entry) = ended.as_ref().and_then(|run| run.activity(activity::now())) {
        let folder = app.state::<RuntimeState>().data_folder().to_path_buf();
        if let Err(error) = activity::record(&folder, profile_id, entry) {
            eprintln!("Nimble could not record workspace activity: {error}");
        }
    }
    announce(app);
    finished(ended.and_then(|done| done.shortfall()));
}

/// Reserves an activation of `profile` and runs it on a worker: the one path
/// for the workspace page and leader menus alike.
fn begin_activate(
    app: AppHandle,
    profile: Profile,
    folder: String,
    hooks: Hooks,
) -> Result<activation::Activation, String> {
    let progress = ACTIVATIONS.start(&profile)?;
    announce(&app);
    (hooks.started)();
    // Keep the job alive if the page reloads, and check the folder before
    // handing off each item or placement.
    drop(tauri::async_runtime::spawn_blocking(move || {
        let platform = Platform::current();
        let wayland = layout::wayland();
        let plan = plan_layout(&profile, platform, wayland, || {
            let desktop = Desktop::open(&app)?;
            desktop.check_access()?;
            let displays = desktop.displays()?;
            Ok((desktop, displays))
        });
        let _placement = crate::manager::reserve_recipe();
        let mut requested_apps = Vec::new();
        let check = || {
            if ACTIVATIONS.cancelling() {
                return Err(CANCELLED.into());
            }
            ensure_folder(&app.state::<RuntimeState>().store(), &folder)
        };
        ACTIVATIONS.execute_with_layout(
            &profile.items,
            |item| {
                let state = app.state::<RuntimeState>();
                if let Err(reason) = ensure_folder(&state.store(), &folder) {
                    return (ItemResult::Failed { reason }, Vec::new());
                }
                let result = execute_action(
                    item,
                    platform,
                    &SystemLauncher,
                    apps::is_running,
                    || ensure_folder(&state.store(), &folder),
                    &mut requested_apps,
                );
                let placements =
                    restore_item_placements(&plan, item, platform, &result, true, check);
                (result, placements)
            },
            |cancelled, collected| {
                let state = app.state::<RuntimeState>();
                finalize_layout(
                    &plan,
                    collected,
                    cancelled,
                    ActivationMode::Activate,
                    || ensure_folder(&state.store(), &folder),
                )
            },
        );
        finish(&app, &profile.id, hooks.finished);
    }));
    Ok(progress)
}

/// Reserves a layout restore of `profile`'s existing windows and runs it on
/// a worker, launching nothing.
async fn begin_restore(
    app: AppHandle,
    profile: Profile,
    folder: String,
    hooks: Hooks,
) -> Result<activation::Activation, String> {
    let platform = Platform::current();
    let wayland = layout::wayland();
    check_restore(&profile, platform, wayland)?;
    // The restore lists only items placed in the selected display
    // setup, which is known once the worker has read the displays.
    let (reserved, mut started) = tauri::async_runtime::channel(1);
    drop(tauri::async_runtime::spawn_blocking(move || {
        let plan = plan_layout(&profile, platform, wayland, || {
            let desktop = Desktop::open(&app)?;
            desktop.check_access()?;
            let displays = desktop.displays()?;
            Ok((desktop, displays))
        });
        let items = restore_items(&profile, platform, &plan);
        let progress = ACTIVATIONS.start_restore(&profile, &items);
        let ready = progress.is_ok();
        // Run a reserved restore even if the page stopped waiting, so
        // it finishes and releases the reservation.
        let _ = reserved.blocking_send(progress);
        if !ready {
            return;
        }
        let _placement = crate::manager::reserve_recipe();
        announce(&app);
        (hooks.started)();
        let check = || {
            if ACTIVATIONS.cancelling() {
                return Err(CANCELLED.into());
            }
            ensure_folder(&app.state::<RuntimeState>().store(), &folder)
        };
        ACTIVATIONS.execute_with_layout(
            &items,
            |item| {
                let state = app.state::<RuntimeState>();
                if let Err(reason) = ensure_folder(&state.store(), &folder) {
                    return (ItemResult::Failed { reason }, Vec::new());
                }
                restore_existing_item(&plan, item, platform, check)
            },
            |cancelled, collected| {
                let state = app.state::<RuntimeState>();
                finalize_layout(&plan, collected, cancelled, ActivationMode::Restore, || {
                    ensure_folder(&state.store(), &folder)
                })
            },
        );
        finish(&app, &profile.id, hooks.finished);
    }));
    started
        .recv()
        .await
        .ok_or("The layout restore stopped before it started.")?
}

/// Starts the saved profile `profile_id` from the configuration as it is
/// now, through the same path as the workspace page, and returns the
/// reserved progress. A leader menu stores only the ID, so a removed,
/// damaged or re-imported profile is refused here rather than replaced by
/// a guess, and an activation already running is never doubled.
///
/// `started` runs once the run is reserved and before anything launches;
/// `finished` gets a summary of anything that did not fully succeed.
pub async fn run_saved(
    app: &AppHandle,
    profile_id: &str,
    restore: bool,
    started: impl FnOnce() + Send + 'static,
    finished: impl FnOnce(Option<String>) + Send + 'static,
) -> Result<Value, String> {
    let handle = app.clone();
    let id = profile_id.to_owned();
    let (profile, folder) = blocking(move || {
        let snapshot = profiles::load(&handle.state::<RuntimeState>().store())?;
        let folder = snapshot.folder.clone();
        Ok((resolve(snapshot, &id, REMOVED)?, folder))
    })
    .await?;
    ensure_folder(&app.state::<RuntimeState>().store(), &folder)?;
    let hooks = Hooks {
        started: Box::new(started),
        finished: Box::new(finished),
    };
    let progress = if restore {
        begin_restore(app.clone(), profile, folder, hooks).await?
    } else {
        begin_activate(app.clone(), profile, folder, hooks)?
    };
    Ok(json!(progress))
}

/// The stored profile `profile_id`, unless it is missing or damaged.
fn resolve(
    snapshot: WorkspaceSnapshot,
    profile_id: &str,
    missing: &str,
) -> Result<Profile, String> {
    if let Some(error) = snapshot.profile_errors.get(profile_id) {
        return Err(error.clone());
    }
    snapshot
        .config
        .profiles
        .into_iter()
        .find(|profile| profile.id == profile_id)
        .ok_or_else(|| missing.into())
}

async fn load_profile(
    app: &AppHandle,
    profile_id: String,
    folder: String,
    based_on: String,
) -> Result<Profile, String> {
    let handle = app.clone();
    let requested_folder = folder.clone();
    let profile = blocking(move || {
        in_current_folder(
            || handle.state::<RuntimeState>().store(),
            &folder,
            |store| {
                let snapshot = profiles::load(store)?;
                if snapshot.revision != based_on {
                    return Err(
                        "The configuration changed. Reload the profiles before activating.".into(),
                    );
                }
                resolve(
                    snapshot,
                    &profile_id,
                    "This workspace profile could not be found.",
                )
            },
        )
    })
    .await?;
    ensure_folder(&app.state::<RuntimeState>().store(), &requested_folder)?;
    Ok(profile)
}

fn ensure_folder(store: &ConfigStore, folder: &str) -> Result<(), String> {
    if store.folder().to_string_lossy() == folder {
        Ok(())
    } else {
        Err(MOVED.into())
    }
}

fn in_current_folder<T>(
    current_store: impl Fn() -> ConfigStore,
    folder: &str,
    work: impl FnOnce(&ConfigStore) -> Result<T, String>,
) -> Result<T, String> {
    let store = current_store();
    ensure_folder(&store, folder)?;
    let result = work(&store);
    ensure_folder(&current_store(), folder)?;
    result
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|error| error.to_string())?
}

#[cfg(unix)]
/// The JSON Schema of the `workspace` namespace.
pub fn namespace_schema() -> schemars::Schema {
    schemars::schema_for!(profiles::WorkspaceConfig)
}

/// Whether `value` is a readable `workspace` namespace, for Edit as code.
pub fn check_namespace(value: &serde_json::Value) -> Result<(), String> {
    profiles::check_namespace(value)
}

pub(crate) fn manager_observation(app: &AppHandle) -> crate::manager::Observation {
    let info = layout::inspect(app);
    #[cfg(target_os = "macos")]
    let (focused, conflict) = layout::manager_apps();
    #[cfg(not(target_os = "macos"))]
    let (focused, conflict) = (None, None);
    let displays = info
        .displays
        .iter()
        .map(|display| {
            let value = serde_json::to_value(display).unwrap_or_default();
            #[cfg(target_os = "macos")]
            let value = {
                let mut value = value;
                if let Some((index, builtin)) = display.app_kit {
                    value["appKitScreenIndex"] = serde_json::json!(index);
                    value["builtIn"] = serde_json::json!(builtin);
                }
                value
            };
            value
        })
        .collect();
    crate::manager::Observation {
        supported: cfg!(target_os = "macos"),
        permission: info.unavailable.is_none(),
        focused,
        conflict,
        displays,
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    #[test]
    fn a_folder_switch_during_work_invalidates_the_result() {
        let current = Cell::new("original");
        let result = in_current_folder(
            || ConfigStore::new(current.get()),
            "original",
            |store| {
                assert_eq!(store.folder().to_str(), Some("original"));
                current.set("moved");
                Ok(())
            },
        );
        assert_eq!(result, Err(MOVED.into()));
        let result = in_current_folder(
            || ConfigStore::new(current.get()),
            "original",
            |_| panic!("work in an abandoned folder must not start"),
        );
        assert_eq!(result, Err::<(), _>(MOVED.into()));
    }

    fn snapshot(profiles: Vec<Profile>, errors: &[(&str, &str)]) -> WorkspaceSnapshot {
        WorkspaceSnapshot {
            folder: "/config".into(),
            revision: "r1".into(),
            recovered_from: None,
            config: WorkspaceConfig { profiles },
            profile_errors: errors
                .iter()
                .map(|(id, error)| ((*id).to_string(), (*error).to_string()))
                .collect(),
        }
    }

    fn profile(id: &str, name: &str) -> Profile {
        Profile {
            id: id.into(),
            name: name.into(),
            items: Vec::new(),
            layouts: Vec::new(),
            wayland_command: None,
            color: None,
            glyph: None,
        }
    }

    #[test]
    fn new_requests_parse_with_camel_case_fields() {
        let request: WorkspaceRequest = serde_json::from_value(json!({
            "kind": "checkApps",
            "apps": [{ "kind": "desktopId", "id": "org.example.App" }],
        }))
        .unwrap();
        assert!(matches!(request, WorkspaceRequest::CheckApps { apps } if apps.len() == 1));
        let request: WorkspaceRequest =
            serde_json::from_value(json!({ "kind": "activity", "profileId": "work" })).unwrap();
        assert!(
            matches!(request, WorkspaceRequest::Activity { profile_id } if profile_id == "work")
        );
        for kind in ["apps", "openWindows"] {
            assert!(serde_json::from_value::<WorkspaceRequest>(json!({ "kind": kind })).is_ok());
        }
        assert!(check_profile_id("work").is_ok());
        assert!(check_profile_id(" ").is_err());
        assert!(check_profile_id(&"x".repeat(activity::MAX_PROFILE_ID + 1)).is_err());
    }

    #[test]
    fn stored_profile_ids_resolve_by_id_not_by_name() {
        let found = resolve(
            snapshot(vec![profile("a", "Work"), profile("b", "Home")], &[]),
            "b",
            REMOVED,
        )
        .unwrap();
        assert_eq!(found.name, "Home");
        // A renamed profile keeps its ID, so the leader item still finds it.
        let renamed = resolve(snapshot(vec![profile("b", "Evening")], &[]), "b", REMOVED);
        assert_eq!(renamed.unwrap().name, "Evening");
    }

    #[test]
    fn removed_and_damaged_profiles_are_refused_without_a_fallback() {
        // An import that replaced the profiles leaves an ID nothing matches;
        // no other profile is started in its place.
        let removed = resolve(snapshot(vec![profile("other", "Work")], &[]), "a", REMOVED);
        assert_eq!(removed.unwrap_err(), REMOVED);
        let damaged = resolve(
            snapshot(
                vec![profile("a", "Work")],
                &[("a", "Each item in Work needs a unique ID.")],
            ),
            "a",
            REMOVED,
        );
        assert_eq!(damaged.unwrap_err(), "Each item in Work needs a unique ID.");
    }
}
