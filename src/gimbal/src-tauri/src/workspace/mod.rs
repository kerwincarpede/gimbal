//! Workspace profiles use the shared configuration and action runtime.

mod activation;
mod apps;
mod profiles;

use std::sync::LazyLock;

use serde::Deserialize;
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

use crate::runtime::{RuntimeState, action::Platform, announce_change, executor::SystemLauncher};

use activation::{Activations, execute_action};
use profiles::WorkspaceConfig;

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
            let store = app.state::<RuntimeState>().store();
            let snapshot = blocking(move || profiles::load(&store)).await?;
            Ok(json!(snapshot))
        }
        WorkspaceRequest::Activate {
            profile_id,
            folder,
            based_on,
        } => {
            let store = app.state::<RuntimeState>().store();
            let snapshot = blocking(move || profiles::load(&store)).await?;
            if snapshot.folder != folder || snapshot.revision != based_on {
                return Err(
                    "The configuration changed. Reload the profiles before activating.".into(),
                );
            }
            let profile = snapshot
                .config
                .profiles
                .into_iter()
                .find(|profile| profile.id == profile_id)
                .ok_or("This workspace profile could not be found.")?;
            let progress = ACTIVATIONS.start(&profile)?;
            // Keep the job alive if the page reloads, and fetch command trust
            // just before each item runs, since it can change during activation.
            drop(tauri::async_runtime::spawn_blocking(move || {
                let mut requested_apps = Vec::new();
                ACTIVATIONS.execute(profile, |item| {
                    execute_action(
                        item,
                        Platform::current(),
                        &app.state::<RuntimeState>().trust(),
                        &SystemLauncher,
                        apps::is_running,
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
            let store = app.state::<RuntimeState>().store();
            let snapshot =
                blocking(move || profiles::save(&store, config, folder, &based_on)).await?;
            announce_change(&app, &snapshot.revision);
            Ok(json!(snapshot))
        }
    }
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|error| error.to_string())?
}
