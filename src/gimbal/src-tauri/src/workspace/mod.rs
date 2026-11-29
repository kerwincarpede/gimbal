//! Workspace profiles use the shared configuration and action runtime.

mod activation;
mod apps;
mod layout;
mod profiles;

use std::sync::LazyLock;

use serde::Deserialize;
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

use crate::runtime::{
    RuntimeState,
    action::{Action, Platform},
    announce_change,
    config::ConfigStore,
    executor::SystemLauncher,
};

use activation::{
    ActivationMode, Activations, ItemResult, execute_action, finalize_layout, plan_layout,
    restore_item_placements,
};
use layout::Desktop;
use profiles::{Profile, WorkspaceConfig};

const MOVED: &str =
    "The configuration folder changed. Reload workspace profiles before continuing.";
const CANCELLED: &str = "Activation was cancelled.";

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
            let progress = ACTIVATIONS.start(&profile)?;
            // Keep the job alive if the page reloads, and check the folder and
            // command trust before handing off each item or placement.
            drop(tauri::async_runtime::spawn_blocking(move || {
                let platform = Platform::current();
                let wayland = layout::wayland();
                let plan = plan_layout(&profile, platform, wayland, || {
                    let desktop = Desktop::open(&app)?;
                    desktop.check_access()?;
                    let displays = desktop.displays()?;
                    Ok((desktop, displays))
                });
                let mut requested_apps = Vec::new();
                let mut collected = Vec::new();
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
                        let trust = state.trust();
                        if let Err(reason) = ensure_folder(&state.store(), &folder) {
                            return (ItemResult::Failed { reason }, Vec::new());
                        }
                        let result = execute_action(
                            item,
                            platform,
                            &trust,
                            &SystemLauncher,
                            apps::is_running,
                            || ensure_folder(&state.store(), &folder),
                            &mut requested_apps,
                        );
                        let placements = restore_item_placements(
                            &plan,
                            item,
                            platform,
                            &result,
                            true,
                            check,
                            &mut collected,
                        );
                        (result, placements)
                    },
                    |cancelled| {
                        let state = app.state::<RuntimeState>();
                        let trust = state.trust();
                        finalize_layout(
                            &plan,
                            &collected,
                            cancelled,
                            ActivationMode::Activate,
                            &trust,
                            || ensure_folder(&state.store(), &folder),
                        )
                    },
                );
            }));
            Ok(json!(progress))
        }
        WorkspaceRequest::Restore {
            profile_id,
            folder,
            based_on,
        } => {
            let profile = load_profile(&app, profile_id, folder.clone(), based_on).await?;
            let platform = Platform::current();
            let wayland = layout::wayland();
            let progress = ACTIVATIONS.start_restore(&profile, platform, wayland)?;
            let restore_items: Vec<Action> = if wayland {
                Vec::new()
            } else {
                profile
                    .items
                    .iter()
                    .filter(|item| {
                        profile.layouts.iter().any(|saved| {
                            saved.platform == platform
                                && saved
                                    .placements
                                    .iter()
                                    .any(|placement| placement.item_id == item.id)
                        })
                    })
                    .cloned()
                    .collect()
            };
            drop(tauri::async_runtime::spawn_blocking(move || {
                let plan = plan_layout(&profile, platform, wayland, || {
                    let desktop = Desktop::open(&app)?;
                    desktop.check_access()?;
                    let displays = desktop.displays()?;
                    Ok((desktop, displays))
                });
                let mut collected = Vec::new();
                let check = || {
                    if ACTIVATIONS.cancelling() {
                        return Err(CANCELLED.into());
                    }
                    ensure_folder(&app.state::<RuntimeState>().store(), &folder)
                };
                ACTIVATIONS.execute_with_layout(
                    &restore_items,
                    |item| {
                        let state = app.state::<RuntimeState>();
                        if let Err(reason) = ensure_folder(&state.store(), &folder) {
                            return (ItemResult::Failed { reason }, Vec::new());
                        }
                        let placements = restore_item_placements(
                            &plan,
                            item,
                            platform,
                            &ItemResult::Reused,
                            false,
                            check,
                            &mut collected,
                        );
                        (ItemResult::Reused, placements)
                    },
                    |cancelled| {
                        let state = app.state::<RuntimeState>();
                        let trust = state.trust();
                        finalize_layout(
                            &plan,
                            &collected,
                            cancelled,
                            ActivationMode::Restore,
                            &trust,
                            || ensure_folder(&state.store(), &folder),
                        )
                    },
                );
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
