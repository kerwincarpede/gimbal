//! The opt-in and the state of macOS's menu bar preference.

use serde::{Deserialize, Serialize};

/// Persisted under `bar` in `settings.toml`.
#[derive(
    Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, schemars::JsonSchema,
)]
#[serde(default, rename_all = "camelCase")]
pub struct BarSettings {
    /// Whether Nimble shows a Workspace bar.
    pub enabled: bool,
}

/// Mirrors `BarSettingsStatus` in `src/bar/api.ts`.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    enabled: bool,
    menu_bar_auto_hide: bool,
}

#[cfg(target_os = "macos")]
pub(super) fn load(app: &tauri::AppHandle) -> BarSettings {
    use tauri::Manager;
    app.state::<crate::runtime::RuntimeState>()
        .setting("bar")
        .and_then(|value| serde_json::from_value(value).ok())
        .unwrap_or_default()
}

#[cfg(target_os = "macos")]
fn menu_bar_auto_hide() -> bool {
    use core_foundation::base::TCFType;
    use core_foundation::string::{CFString, CFStringRef};

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        static kCFPreferencesAnyApplication: CFStringRef;
        fn CFPreferencesAppSynchronize(application: CFStringRef) -> u8;
        fn CFPreferencesGetAppBooleanValue(
            key: CFStringRef,
            application: CFStringRef,
            valid: *mut u8,
        ) -> u8;
    }

    let desktop = CFString::new("_HIHideMenuBar");
    let full_screen = CFString::new("AppleMenuBarVisibleInFullscreen");
    // SAFETY: The keys and global preferences domain are live CFStrings.
    // No validity out parameter is needed: an unset key reads as false,
    // the system default for each of these keys.
    unsafe {
        let domain = kCFPreferencesAnyApplication;
        CFPreferencesAppSynchronize(domain);
        CFPreferencesGetAppBooleanValue(desktop.as_concrete_TypeRef(), domain, std::ptr::null_mut())
            != 0
            && CFPreferencesGetAppBooleanValue(
                full_screen.as_concrete_TypeRef(),
                domain,
                std::ptr::null_mut(),
            ) == 0
    }
}

/// Reads the settings, saves the opt-in, or opens the native menu bar preferences.
#[tauri::command]
pub(crate) async fn bar_settings(
    window: tauri::WebviewWindow,
    enabled: Option<bool>,
    open_menu_bar_settings: Option<bool>,
) -> Result<Status, String> {
    if window.label() != crate::background::MAIN {
        return Err("Open Nimble Settings to change the Workspace bar.".into());
    }
    #[cfg(target_os = "macos")]
    {
        use tauri::Manager;
        let app = window.app_handle().clone();
        tauri::async_runtime::spawn_blocking(move || {
            if open_menu_bar_settings == Some(true) {
                use crate::runtime::executor::{Launcher, SystemLauncher};
                let pane = if objc2::available!(macos = 13.0) {
                    "x-apple.systempreferences:com.apple.ControlCenter-Settings.extension"
                } else {
                    "x-apple.systempreferences:com.apple.preference.dock"
                };
                SystemLauncher.spawn_detached("open", &[pane.into()])?;
            }
            if let Some(enabled) = enabled {
                let runtime = app.state::<crate::runtime::RuntimeState>();
                let settings = BarSettings { enabled };
                let revision = runtime.set_setting(
                    "bar",
                    serde_json::to_value(settings).map_err(|e| e.to_string())?,
                )?;
                crate::runtime::announce_change(&app, &revision);
            }
            Ok(Status {
                enabled: load(&app).enabled,
                menu_bar_auto_hide: menu_bar_auto_hide(),
            })
        })
        .await
        .map_err(|error| error.to_string())?
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (enabled, open_menu_bar_settings);
        Ok(Status {
            enabled: false,
            menu_bar_auto_hide: false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::BarSettings;
    use crate::runtime::{config::ConfigStore, settings};
    use serde_json::json;

    #[test]
    fn the_bar_is_opt_in_and_uses_shared_settings() {
        let folder = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(folder.path());
        let load = || {
            settings::resolve(&store, "bar")
                .and_then(|value| serde_json::from_value::<BarSettings>(value).ok())
                .unwrap_or_default()
        };
        assert!(!load().enabled);
        settings::save(&store, "bar", json!({"enabled": true})).unwrap();
        assert!(load().enabled);
        assert!(settings::check_settings(&json!({"bar": {"enabled": "on"}})).is_err());
    }
}
