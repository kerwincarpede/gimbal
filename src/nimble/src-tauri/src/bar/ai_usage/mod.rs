//! AI usage in the Workspace bar: one set of opt-in provider checks shared by every display.
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

mod model;
#[cfg(any(target_os = "macos", test))]
mod providers;
#[cfg(any(target_os = "macos", test))]
mod schedule;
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
    catch_up_panel, configured, needs_catch_up, send_current, set_visible, shows_widget, start,
};

/// Persisted under `aiUsage` in `settings.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, schemars::JsonSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct AiUsageSettings {
    /// Only these explicitly selected providers are checked.
    pub providers: Vec<ProviderId>,
    /// Minutes between checks: 1, 2, 5, 10, 15 or 30 (default 5).
    #[serde(deserialize_with = "check_interval")]
    #[schemars(extend("enum" = [1, 2, 5, 10, 15, 30]))]
    pub interval_minutes: u8,
    /// What the bar's AI usage widget shows. Each provider when unset.
    pub display: AiUsageDisplay,
}

impl Default for AiUsageSettings {
    fn default() -> Self {
        Self {
            providers: Vec::new(),
            interval_minutes: 5,
            display: AiUsageDisplay::ByProvider,
        }
    }
}

fn check_interval<'de, D: serde::Deserializer<'de>>(input: D) -> Result<u8, D::Error> {
    let minutes = u8::deserialize(input)?;
    if [1, 2, 5, 10, 15, 30].contains(&minutes) {
        Ok(minutes)
    } else {
        Err(serde::de::Error::custom(
            "AI usage interval must be 1, 2, 5, 10, 15 or 30 minutes",
        ))
    }
}

/// A built-in account integration. Mirrors `AiProviderId` in `src/bar/ai-usage/api.ts`.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize, schemars::JsonSchema,
)]
#[serde(rename_all = "camelCase")]
pub enum ProviderId {
    /// Claude Code.
    Claude,
    /// Codex app-server.
    Codex,
    /// GitHub Copilot.
    Copilot,
    /// Antigravity CLI.
    Antigravity,
}

impl ProviderId {
    fn id(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Copilot => "copilot",
            Self::Antigravity => "antigravity",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Claude => "Claude",
            Self::Codex => "Codex",
            Self::Copilot => "GitHub Copilot",
            Self::Antigravity => "Antigravity",
        }
    }
}

/// What the bar's AI usage widget shows. Mirrors `AiDisplay` in `src/bar/ai-usage/api.ts`.
#[derive(
    Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, schemars::JsonSchema,
)]
#[serde(rename_all = "camelCase")]
pub enum AiUsageDisplay {
    /// One ring with the lowest balance across providers.
    Lowest,
    /// Each provider's mark and its own lowest balance.
    #[default]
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
        // A new page gets the cached providers too, so its first panel opens
        // on the last readings rather than growing as they arrive.
        Ok(worker::current_with_providers(window.app_handle()))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = window;
        Err("The Workspace bar is only available on macOS.".into())
    }
}

/// Checks configured providers now, from an open AI usage panel.
#[tauri::command]
pub(crate) fn ai_usage_refresh(window: tauri::WebviewWindow) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let app = window.app_handle().clone();
        if !super::macos::has_detail(&app, window.label(), super::panels::PanelId::AiUsage) {
            return Err("Open the AI usage panel to refresh it.".into());
        }
        worker::refresh(&app)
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
    fn checks_the_provider_settings_and_ignores_old_commands() {
        let defaults: AiUsageSettings =
            serde_json::from_value(json!({"refreshCommand": "old-script"})).unwrap();
        assert!(defaults.providers.is_empty());
        assert_eq!(defaults.interval_minutes, 5);
        assert_eq!(defaults.display, AiUsageDisplay::ByProvider);
        let saved: AiUsageSettings = serde_json::from_value(json!({"display": "lowest"})).unwrap();
        assert_eq!(saved.display, AiUsageDisplay::Lowest);
        let configured: AiUsageSettings = serde_json::from_value(json!({
            "providers": ["claude", "codex", "copilot", "antigravity"],
            "intervalMinutes": 2, "display": "byProvider"
        }))
        .unwrap();
        assert_eq!(configured.providers.len(), 4);
        assert_eq!(configured.interval_minutes, 2);
        assert_eq!(configured.display, AiUsageDisplay::ByProvider);
        for invalid in [
            json!({"intervalMinutes": 0}),
            json!({"intervalMinutes": 3}),
            json!({"providers": ["script"]}),
            json!({"display": "each"}),
        ] {
            assert!(settings::check_settings(&json!({"aiUsage": invalid})).is_err());
        }
    }
}
