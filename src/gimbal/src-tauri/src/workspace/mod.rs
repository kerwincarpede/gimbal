//! Workspace profiles. This module owns the `workspace` configuration
//! namespace and the `workspace_request` command; profile features add
//! [`WorkspaceRequest`] variants here without touching `lib.rs`.

use serde::Deserialize;
use serde_json::{Value, json};
use tauri::AppHandle;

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
}

/// Handles one [`WorkspaceRequest`].
#[tauri::command]
pub async fn workspace_request(
    _app: AppHandle,
    request: WorkspaceRequest,
) -> Result<Value, String> {
    Ok(handle(request))
}

fn handle(request: WorkspaceRequest) -> Value {
    match request {
        WorkspaceRequest::Status => json!({ "profiles": false }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_reports_profiles_are_not_here_yet() {
        let request: WorkspaceRequest =
            serde_json::from_value(json!({ "kind": "status" })).unwrap();
        assert_eq!(handle(request), json!({ "profiles": false }));
    }
}
