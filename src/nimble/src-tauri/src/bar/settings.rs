//! The opt-in, each display's choices and the state of macOS's menu bar preference.
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::layout::Layout;

/// Persisted under `bar` in `settings.toml`.
#[derive(Debug, Default, Clone, PartialEq, Eq, Deserialize, Serialize, schemars::JsonSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct BarSettings {
    /// Whether Nimble shows a Workspace bar.
    pub enabled: bool,
    /// Each display's choices, by macOS display UUID.
    pub displays: BTreeMap<String, DisplaySettings>,
}

/// One display's layout and widgets. They stay while the display is unplugged.
#[derive(Debug, Default, Clone, PartialEq, Eq, Deserialize, Serialize, schemars::JsonSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct DisplaySettings {
    /// `wings`, `centre-wing`, `full`, `rail-left` or `rail-right`. Anything else,
    /// including `auto`, uses three wings on a notched display and a full bar elsewhere.
    pub layout: String,
    /// The widgets in the order they appear. Widgets not listed keep their default.
    pub widgets: Vec<WidgetSetting>,
}

/// A widget's place in a display's order and whether it shows.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WidgetSetting {
    pub id: String,
    #[serde(default = "shown")]
    pub enabled: bool,
}

fn shown() -> bool {
    true
}

/// A connected display and its saved choices. Mirrors `BarDisplayStatus` in `src/bar/api.ts`.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DisplayStatus {
    pub id: String,
    pub name: String,
    pub notched: bool,
    pub layout: String,
    pub widgets: Vec<WidgetSetting>,
}

/// Mirrors `BarSettingsStatus` in `src/bar/api.ts`.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    enabled: bool,
    menu_bar_auto_hide: bool,
    displays: Vec<DisplayStatus>,
}

/// One display's change from the settings page.
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DisplayChange {
    id: String,
    layout: Option<String>,
    widgets: Option<Vec<WidgetSetting>>,
}

/// The layout the settings page shows: a known name, or `auto` for the default.
fn stored_layout(stored: &str) -> &'static str {
    Layout::parse(stored).map_or("auto", Layout::name)
}

impl BarSettings {
    fn change(&mut self, change: DisplayChange) {
        let entry = self.displays.entry(change.id).or_default();
        if let Some(layout) = change.layout {
            entry.layout = layout;
        }
        if let Some(widgets) = change.widgets {
            entry.widgets = widgets;
        }
    }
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
pub(super) fn menu_bar_auto_hide() -> bool {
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
    display: Option<serde_json::Value>,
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
            if enabled.is_some() || display.is_some() {
                let runtime = app.state::<crate::runtime::RuntimeState>();
                let mut settings = load(&app);
                if let Some(enabled) = enabled {
                    settings.enabled = enabled;
                }
                if let Some(display) = display {
                    let change: DisplayChange =
                        serde_json::from_value(display).map_err(|e| e.to_string())?;
                    settings.change(change);
                }
                let revision = runtime.set_setting(
                    "bar",
                    serde_json::to_value(settings).map_err(|e| e.to_string())?,
                )?;
                crate::runtime::announce_change(&app, &revision);
            }
            let saved = load(&app);
            let displays = super::connected_displays(&app)
                .into_iter()
                .map(|(id, name, notched)| {
                    let choice = saved.displays.get(&id).cloned().unwrap_or_default();
                    DisplayStatus {
                        id,
                        name,
                        notched,
                        layout: stored_layout(&choice.layout).into(),
                        widgets: choice.widgets,
                    }
                })
                .collect();
            Ok(Status {
                enabled: saved.enabled,
                menu_bar_auto_hide: menu_bar_auto_hide(),
                displays,
            })
        })
        .await
        .map_err(|error| error.to_string())?
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (enabled, open_menu_bar_settings, display);
        Ok(Status {
            enabled: false,
            menu_bar_auto_hide: false,
            displays: Vec::new(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{BarSettings, DisplayChange, WidgetSetting, stored_layout};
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

    #[test]
    fn each_display_keeps_its_own_layout_and_widgets() {
        let folder = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(folder.path());
        let mut bar = BarSettings::default();
        bar.change(DisplayChange {
            id: "external".into(),
            layout: Some("rail-left".into()),
            widgets: Some(vec![
                WidgetSetting {
                    id: "clock".into(),
                    enabled: false,
                },
                WidgetSetting {
                    id: "workspaces".into(),
                    enabled: true,
                },
            ]),
        });
        bar.change(DisplayChange {
            id: "external".into(),
            layout: Some("centre-wing".into()),
            widgets: None,
        });
        bar.change(DisplayChange {
            id: "built-in".into(),
            ..DisplayChange::default()
        });
        settings::save(&store, "bar", serde_json::to_value(&bar).unwrap()).unwrap();
        let loaded: BarSettings =
            serde_json::from_value(settings::resolve(&store, "bar").unwrap()).unwrap();
        assert_eq!(loaded, bar);
        assert_eq!(loaded.displays["external"].layout, "centre-wing");
        assert_eq!(
            stored_layout(&loaded.displays["external"].layout),
            "centre-wing"
        );
        assert_eq!(loaded.displays["external"].widgets.len(), 2);
        assert_eq!(loaded.displays["built-in"].layout, "");
        assert!(
            settings::check_settings(&json!({"bar": {"displays": {"x": {"layout": 3}}}})).is_err()
        );
    }

    #[test]
    fn an_unknown_stored_layout_reports_auto() {
        assert_eq!(stored_layout("rail-right"), "rail-right");
        for stored in ["", "auto", "sideways"] {
            assert_eq!(stored_layout(stored), "auto");
        }
    }

    #[test]
    fn a_widget_without_a_choice_shows() {
        let parsed: WidgetSetting = serde_json::from_value(json!({"id": "clock"})).unwrap();
        assert!(parsed.enabled);
    }
}
