//! The menus the bar draws in its panels: the front app's windows and actions.

#[cfg(any(test, target_os = "macos"))]
mod front_app;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
mod windows;

use serde::Deserialize;
use serde_json::Value;
use tauri::WebviewWindow;

#[cfg(target_os = "macos")]
pub(crate) use front_app::{FrontApp, shown_after};
#[cfg(target_os = "macos")]
pub(super) use macos::{current_front_app, is_running};

/// Mirrors `MenusRequest` in `src/bar/menus/api.ts`. Later menus add variants.
#[derive(Debug, Deserialize)]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub(crate) enum MenusRequest {
    /// The front app's windows with their Workspaces, and the other apps in
    /// `workspace`, read while the panel is open.
    FrontApp { pid: i32, workspace: Option<String> },
    /// Hides the app, as the app's Hide item does.
    HideApp { pid: i32 },
    /// Asks the app to quit, as the app's Quit item does.
    QuitApp { pid: i32 },
    /// Brings another app forward.
    ActivateApp { bundle_id: String },
    /// Focuses a window of the app `pid`, switching to its Workspace first
    /// when it has one, and restoring it first when it is minimised.
    FocusWindow {
        pid: i32,
        window: u64,
        workspace: Option<String>,
    },
}

/// Runs a menu request for the caller's bar, off the UI thread. Off macOS it
/// returns nothing.
#[tauri::command]
pub(crate) async fn menus(window: WebviewWindow, request: MenusRequest) -> Result<Value, String> {
    #[cfg(target_os = "macos")]
    {
        use tauri::Manager;
        let app = window.app_handle().clone();
        if super::macos::snapshot(&app, window.label()).is_none() {
            return Err("This window has no Workspace bar.".into());
        }
        tauri::async_runtime::spawn_blocking(move || macos::handle(request))
            .await
            .map_err(|error| error.to_string())?
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (window, request);
        Ok(Value::Null)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_arrive_as_tagged_camel_case() {
        assert!(serde_json::from_str::<MenusRequest>(r#"{"kind":"appleHeader"}"#).is_err());
        assert!(serde_json::from_str::<MenusRequest>(r#"{"kind":"frontApp"}"#).is_err());
        assert!(matches!(
            serde_json::from_str::<MenusRequest>(r#"{"kind":"frontApp","pid":7,"workspace":null}"#),
            Ok(MenusRequest::FrontApp {
                pid: 7,
                workspace: None
            })
        ));
        assert!(matches!(
            serde_json::from_str::<MenusRequest>(r#"{"kind":"activateApp","bundleId":"com.x"}"#),
            Ok(MenusRequest::ActivateApp { bundle_id }) if bundle_id == "com.x"
        ));
        assert!(matches!(
            serde_json::from_str::<MenusRequest>(
                r#"{"kind":"focusWindow","pid":7,"window":3,"workspace":"Code"}"#
            ),
            Ok(MenusRequest::FocusWindow { pid: 7, window: 3, workspace: Some(workspace) }) if workspace == "Code"
        ));
        assert!(matches!(
            serde_json::from_str::<MenusRequest>(r#"{"kind":"hideApp","pid":9}"#),
            Ok(MenusRequest::HideApp { pid: 9 })
        ));
        assert!(matches!(
            serde_json::from_str::<MenusRequest>(r#"{"kind":"quitApp","pid":9}"#),
            Ok(MenusRequest::QuitApp { pid: 9 })
        ));
    }
}
