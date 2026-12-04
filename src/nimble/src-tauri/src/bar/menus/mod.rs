//! The menus the bar draws in its panels: the Apple menu's actions, and the
//! way to show the native menu bar that the bar hides.

#[cfg(any(test, target_os = "macos"))]
mod apple;
#[cfg(target_os = "macos")]
mod macos;

use serde::Deserialize;
use serde_json::Value;
use tauri::WebviewWindow;

#[cfg(target_os = "macos")]
pub(super) use macos::warp_pointer;

/// Sent to Nimble's main window to open Settings after a bar asks for it.
#[cfg(target_os = "macos")]
const OPEN_SETTINGS_EVENT: &str = "bar://open-settings";

/// An Apple menu item. Mirrors `AppleAction` in `src/bar/menus/api.ts`.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) enum AppleAction {
    AboutThisMac,
    SystemSettings,
    AppStore,
    ForceQuit,
    Sleep,
    Restart,
    ShutDown,
    LockScreen,
    LogOut,
    NimbleSettings,
    RecoverWindows,
}

/// Mirrors `MenusRequest` in `src/bar/menus/api.ts`. Later menus add variants.
#[derive(Debug, Deserialize)]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub(crate) enum MenusRequest {
    /// The Mac model and macOS version for the Apple menu's header.
    AppleHeader,
    /// Runs one Apple menu item.
    Apple { action: AppleAction },
    /// Steps this display's bar aside and moves the pointer to the top edge,
    /// so macOS reveals its menu bar. The bar returns when the menu bar hides.
    ShowMenuBar,
}

/// Runs a menu request for the caller's bar, off the UI thread. Off macOS it
/// returns nothing.
#[tauri::command]
pub(crate) async fn menus(window: WebviewWindow, request: MenusRequest) -> Result<Value, String> {
    #[cfg(target_os = "macos")]
    {
        use tauri::Manager;
        let app = window.app_handle().clone();
        let label = window.label().to_owned();
        if super::macos::snapshot(&app, &label).is_none() {
            return Err("This window has no Workspace bar.".into());
        }
        tauri::async_runtime::spawn_blocking(move || macos::handle(&app, &label, request))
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
        let request: MenusRequest =
            serde_json::from_str(r#"{"kind":"apple","action":"shutDown"}"#).unwrap();
        assert!(matches!(
            request,
            MenusRequest::Apple {
                action: AppleAction::ShutDown
            }
        ));
        assert!(matches!(
            serde_json::from_str::<MenusRequest>(r#"{"kind":"appleHeader"}"#),
            Ok(MenusRequest::AppleHeader)
        ));
        assert!(matches!(
            serde_json::from_str::<MenusRequest>(r#"{"kind":"showMenuBar"}"#),
            Ok(MenusRequest::ShowMenuBar)
        ));
        assert!(
            serde_json::from_str::<MenusRequest>(r#"{"kind":"apple","action":"nap"}"#).is_err()
        );
        assert!(serde_json::from_str::<MenusRequest>(r#"{"kind":"frontApp"}"#).is_err());
    }
}
