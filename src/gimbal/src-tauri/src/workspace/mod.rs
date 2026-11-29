//! Workspace profiles use the shared configuration and action runtime.

mod activation;
mod apps;
mod profiles;

use std::sync::LazyLock;

use serde::Deserialize;
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

use crate::runtime::{
    RuntimeState, action::Platform, announce_change, config::ConfigStore, executor::SystemLauncher,
};

use activation::{Activations, ItemResult, execute_action};
use profiles::WorkspaceConfig;

const MOVED: &str =
    "The configuration folder changed. Reload workspace profiles before continuing.";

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
    /// Starts the selected saved profile, if the page still shows the current configuration.
    Activate {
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
}

/// Handles one workspace request, with configuration I/O on a blocking worker.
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
        WorkspaceRequest::Activate {
            profile_id,
            folder,
            based_on,
        } => {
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
                                "The configuration changed. Reload the profiles before activating."
                                    .into(),
                            );
                        }
                        if let Some(error) = snapshot.profile_errors.get(&profile_id) {
                            return Err(error.clone());
                        }
                        snapshot
                            .config
                            .profiles
                            .into_iter()
                            .find(|profile| profile.id == profile_id)
                            .ok_or_else(|| "This workspace profile could not be found.".into())
                    },
                )
            })
            .await?;
            ensure_folder(&app.state::<RuntimeState>().store(), &requested_folder)?;
            let progress = ACTIVATIONS.start(&profile)?;
            // Keep the job alive if the page reloads, and check the folder and
            // command trust before handing off each item.
            drop(tauri::async_runtime::spawn_blocking(move || {
                let mut requested_apps = Vec::new();
                ACTIVATIONS.execute(profile, |item| {
                    let state = app.state::<RuntimeState>();
                    let trust = state.trust();
                    if let Err(reason) = ensure_folder(&state.store(), &requested_folder) {
                        return ItemResult::Failed { reason };
                    }
                    execute_action(
                        item,
                        Platform::current(),
                        &trust,
                        &SystemLauncher,
                        apps::is_running,
                        || ensure_folder(&state.store(), &requested_folder),
                        &mut requested_apps,
                    )
                });
            }));
            Ok(json!(progress))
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
    }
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
}
