//! AI usage in the Workspace bar: one reading of `ai-usage.json` shared by
//! every display. Nimble only reads the file your own script writes, and
//! Refresh runs the command you configured; Nimble makes no network request
//! of its own.
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

mod file;
mod state;
mod view;
#[cfg(target_os = "macos")]
mod worker;

use serde::{Deserialize, Serialize};
#[cfg(target_os = "macos")]
use tauri::Manager;

#[cfg(target_os = "macos")]
pub(super) use state::Changes;
pub(crate) use state::Usage;
#[cfg(target_os = "macos")]
pub(super) use worker::{
    catch_up_panel, needs_catch_up, send_current, set_visible, shows_widget, start,
};

/// Persisted under `aiUsage` in `settings.toml`.
#[derive(Debug, Default, Clone, PartialEq, Eq, Deserialize, Serialize, schemars::JsonSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct AiUsageSettings {
    /// The shell command the AI usage panel's Refresh runs. Your own script
    /// writes `ai-usage.json`; Nimble never fetches quotas itself.
    pub refresh_command: Option<String>,
    /// What the bar's AI usage widget shows. Lowest balance when unset.
    pub display: Option<AiUsageDisplay>,
}

/// What the bar's AI usage widget shows. Mirrors `AiDisplay` in `src/bar/ai-usage/api.ts`.
#[derive(
    Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, schemars::JsonSchema,
)]
#[serde(rename_all = "camelCase")]
pub enum AiUsageDisplay {
    /// One ring with the lowest balance across providers.
    #[default]
    Lowest,
    /// Each provider's mark and its own lowest balance.
    ByProvider,
}

/// The widget's id in a display's widget list.
#[cfg(target_os = "macos")]
const WIDGET: &str = "ai";

/// Gives a newly mounted bar the last state without reading anything.
#[tauri::command]
pub(crate) fn ai_usage(window: tauri::WebviewWindow) -> Result<Usage, String> {
    #[cfg(target_os = "macos")]
    {
        if !window.label().starts_with("bar-") {
            return Err("This window has no Workspace bar.".into());
        }
        Ok(worker::current(window.app_handle(), window.label()))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = window;
        Err("The Workspace bar is only available on macOS.".into())
    }
}

/// Runs the configured Refresh command from an open AI usage panel. Opening
/// the panel never calls this.
#[tauri::command]
pub(crate) async fn ai_usage_refresh(window: tauri::WebviewWindow) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let app = window.app_handle().clone();
        if !super::macos::has_detail(&app, window.label(), super::panels::PanelId::AiUsage) {
            return Err("Open the AI usage panel to refresh it.".into());
        }
        tauri::async_runtime::spawn_blocking(move || worker::refresh(&app))
            .await
            .map_err(|error| error.to_string())?
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = window;
        Err("The Workspace bar is only available on macOS.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::settings;
    use serde_json::json;

    #[test]
    fn the_refresh_command_is_a_checked_setting() {
        assert!(
            settings::check_settings(&json!({"aiUsage": {"refreshCommand": "my-script"}})).is_ok()
        );
        assert!(settings::check_settings(&json!({"aiUsage": {}})).is_ok());
        assert!(settings::check_settings(&json!({"aiUsage": {"refreshCommand": 4}})).is_err());
        let parsed: AiUsageSettings =
            serde_json::from_value(json!({"refreshCommand": "x"})).unwrap();
        assert_eq!(parsed.refresh_command.as_deref(), Some("x"));
        assert_eq!(parsed.display, None);
        let parsed: AiUsageSettings =
            serde_json::from_value(json!({"display": "byProvider"})).unwrap();
        assert_eq!(parsed.display, Some(AiUsageDisplay::ByProvider));
        assert!(settings::check_settings(&json!({"aiUsage": {"display": "lowest"}})).is_ok());
        assert!(settings::check_settings(&json!({"aiUsage": {"display": "each"}})).is_err());
    }
}
