#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::layout::Layout;
use super::preset::{self, Preset};
use crate::runtime::known_displays::display_label;

#[derive(Debug, Default, Clone, PartialEq, Eq, Deserialize, Serialize, schemars::JsonSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct BarSettings {
    pub enabled: bool,
    pub displays: BTreeMap<String, DisplaySettings>,
    pub preset: String,
    pub presets: BTreeMap<String, Preset>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Deserialize, Serialize, schemars::JsonSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct DisplaySettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub layout: String,
    pub widgets: Vec<WidgetSetting>,
}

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

pub(super) fn with_ai_default(
    mut widgets: Vec<WidgetSetting>,
    ai_configured: bool,
) -> Vec<WidgetSetting> {
    if ai_configured && !widgets.iter().any(|widget| widget.id == "ai") {
        widgets.push(WidgetSetting {
            id: "ai".into(),
            enabled: true,
        });
    }
    widgets
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DisplayStatus {
    pub id: String,
    pub name: String,
    pub notched: bool,
    pub layout: String,
    pub widgets: Vec<WidgetSetting>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    enabled: bool,
    menu_bar_auto_hide: bool,
    displays: Vec<DisplayStatus>,
    /// Displays that aren't connected but still have saved bar settings.
    kept: Vec<String>,
    preset: String,
    presets: Vec<preset::Entry>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DisplayChange {
    id: String,
    layout: Option<String>,
    widgets: Option<Vec<WidgetSetting>>,
}

fn stored_layout(stored: &str) -> &'static str {
    Layout::parse(stored).map_or("auto", Layout::name)
}

impl BarSettings {
    pub(super) fn saved_key<'a>(
        &'a self,
        id: &str,
        connected: &[(String, String, bool)],
    ) -> Option<&'a str> {
        if let Some((key, _)) = self.displays.get_key_value(id) {
            return Some(key);
        }
        let (_, name, _) = connected.iter().find(|(screen, _, _)| screen == id)?;
        let wanted = display_label(name);
        if wanted.is_empty()
            || connected
                .iter()
                .filter(|(_, label, _)| display_label(label) == wanted)
                .count()
                != 1
        {
            return None;
        }
        let mut matches = self.displays.iter().filter(|(key, choice)| {
            choice
                .name
                .as_ref()
                .is_some_and(|label| display_label(label) == wanted)
                && !connected.iter().any(|(screen, _, _)| screen == *key)
        });
        let (key, _) = matches.next()?;
        matches.next().is_none().then_some(key)
    }

    pub(super) fn choice(&self, id: &str, connected: &[(String, String, bool)]) -> DisplaySettings {
        self.saved_key(id, connected)
            .and_then(|key| self.displays.get(key))
            .cloned()
            .unwrap_or_default()
    }

    fn change_connected(
        &mut self,
        change: DisplayChange,
        connected: &[(String, String, bool)],
    ) -> Result<(), String> {
        let (_, name, _) = connected
            .iter()
            .find(|(id, _, _)| id == &change.id)
            .ok_or("This display is no longer connected.")?;
        let previous = self.saved_key(&change.id, connected).map(str::to_owned);
        let mut choice = previous
            .and_then(|id| self.displays.remove(&id))
            .unwrap_or_default();
        choice.name = Some(name.clone());
        self.displays.insert(change.id.clone(), choice);
        self.change(change);
        Ok(())
    }

    fn change(&mut self, change: DisplayChange) {
        let entry = self.displays.entry(change.id).or_default();
        if let Some(layout) = change.layout {
            entry.layout = layout;
        }
        if let Some(widgets) = change.widgets {
            entry.widgets = widgets;
        }
    }

    /// Deletes what the bar kept for one display: its layout and readings.
    fn forget(&mut self, id: &str) {
        self.displays.remove(id);
    }

    /// Saved displays missing from `connected`.
    fn kept(&self, connected: &[&str]) -> Vec<String> {
        self.displays
            .iter()
            .filter(|(id, choice)| {
                !connected.contains(&id.as_str())
                    && (!choice.layout.is_empty() || !choice.widgets.is_empty())
            })
            .map(|(id, _)| id.clone())
            .collect()
    }

    pub fn active_preset(&self) -> Preset {
        preset::active(&self.preset, &self.presets)
    }

    fn change_preset(&mut self, change: preset::Change) -> Result<(), String> {
        preset::apply(change, &mut self.preset, &mut self.presets)
    }
}

#[cfg(target_os = "macos")]
pub(super) fn load(app: &tauri::AppHandle) -> BarSettings {
    use tauri::Manager;
    let runtime = app.state::<crate::runtime::RuntimeState>();
    let mut settings: BarSettings = runtime
        .setting("bar")
        .and_then(|value| serde_json::from_value(value).ok())
        .unwrap_or_default();
    if settings
        .displays
        .values()
        .any(|choice| choice.name.is_none())
    {
        for known in runtime.known_displays() {
            if let Some(choice) = settings.displays.get_mut(&known.id) {
                choice.name.get_or_insert(known.name);
            }
        }
    }
    settings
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

#[tauri::command]
pub(crate) async fn bar_settings(
    window: tauri::WebviewWindow,
    enabled: Option<bool>,
    open_menu_bar_settings: Option<bool>,
    display: Option<serde_json::Value>,
    preset: Option<serde_json::Value>,
    forget: Option<String>,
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
            let connected = super::connected_displays(&app);
            if enabled.is_some() || display.is_some() || preset.is_some() || forget.is_some() {
                let runtime = app.state::<crate::runtime::RuntimeState>();
                let mut settings = load(&app);
                if let Some(enabled) = enabled {
                    settings.enabled = enabled;
                }
                if let Some(display) = display {
                    let change: DisplayChange =
                        serde_json::from_value(display).map_err(|e| e.to_string())?;
                    settings.change_connected(change, &connected)?;
                }
                if let Some(id) = &forget {
                    settings.forget(id);
                }
                if let Some(preset) = preset {
                    let change: preset::Change =
                        serde_json::from_value(preset).map_err(|e| e.to_string())?;
                    settings.change_preset(change)?;
                }
                let revision = runtime.set_setting(
                    "bar",
                    serde_json::to_value(settings).map_err(|e| e.to_string())?,
                )?;
                crate::runtime::announce_change(&app, &revision);
            }
            let saved = load(&app);
            let ai_configured = super::ai_usage::configured(&app);
            let ids: Vec<&str> = connected
                .iter()
                .filter_map(|(id, _, _)| saved.saved_key(id, &connected))
                .collect();
            let kept = saved.kept(&ids);
            let displays = connected
                .iter()
                .map(|(id, name, notched)| {
                    let choice = saved.choice(id, &connected);
                    DisplayStatus {
                        id: id.clone(),
                        name: name.clone(),
                        notched: *notched,
                        layout: stored_layout(&choice.layout).into(),
                        widgets: with_ai_default(choice.widgets, ai_configured),
                    }
                })
                .collect();
            Ok(Status {
                enabled: saved.enabled,
                menu_bar_auto_hide: menu_bar_auto_hide(),
                displays,
                kept,
                preset: preset::active_name(&saved.preset, &saved.presets).into(),
                presets: preset::entries(&saved.presets),
            })
        })
        .await
        .map_err(|error| error.to_string())?
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (enabled, open_menu_bar_settings, display, preset, forget);
        Ok(Status {
            enabled: false,
            menu_bar_auto_hide: false,
            displays: Vec::new(),
            kept: Vec::new(),
            preset: preset::DEFAULT_NAME.into(),
            presets: preset::entries(&BTreeMap::new()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{BarSettings, DisplayChange, WidgetSetting, stored_layout, with_ai_default};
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
    fn the_ai_widget_shows_once_providers_are_added_unless_the_display_chose() {
        let ai = |widgets: &[WidgetSetting]| {
            widgets
                .iter()
                .find(|widget| widget.id == "ai")
                .map(|widget| widget.enabled)
        };
        assert_eq!(ai(&with_ai_default(Vec::new(), false)), None);
        assert_eq!(ai(&with_ai_default(Vec::new(), true)), Some(true));
        let chosen = vec![WidgetSetting {
            id: "ai".into(),
            enabled: false,
        }];
        assert_eq!(ai(&with_ai_default(chosen, true)), Some(false));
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
    fn a_unique_name_recovers_bar_settings_after_the_display_id_changes() {
        let mut bar = BarSettings::default();
        let change = |id: &str, layout: &str| DisplayChange {
            id: id.into(),
            layout: Some(layout.into()),
            widgets: None,
        };
        bar.change_connected(
            change("old", "rail-left"),
            &[("old".into(), "Studio".into(), false)],
        )
        .unwrap();
        let screens = [
            ("new".into(), "Studio".into(), false),
            ("other".into(), "Studio".into(), false),
        ];
        assert!(bar.saved_key("new", &screens).is_none());
        assert_eq!(bar.choice("new", &screens[..1]).layout, "rail-left");
        bar.change_connected(change("new", "rail-right"), &screens[..1])
            .unwrap();
        assert!(!bar.displays.contains_key("old"));
        assert_eq!(bar.choice("new", &screens).layout, "rail-right");
        assert!(
            bar.change_connected(change("old", "rail-left"), &screens)
                .is_err()
        );
    }

    #[test]
    fn forgetting_a_display_deletes_its_bar_settings() {
        let mut bar = BarSettings::default();
        for id in ["external", "built-in", "plain"] {
            bar.change(DisplayChange {
                id: id.into(),
                layout: (id != "plain").then(|| "rail-left".into()),
                widgets: None,
            });
        }
        assert_eq!(bar.kept(&["built-in"]), ["external"]);
        bar.forget("external");
        assert!(!bar.displays.contains_key("external"));
        assert!(bar.kept(&["built-in"]).is_empty());
        assert!(bar.displays.contains_key("built-in"));
    }

    #[test]
    fn an_unknown_stored_layout_reports_auto() {
        assert_eq!(stored_layout("rail-right"), "rail-right");
        assert_eq!(stored_layout("wings"), "capsules");
        for stored in ["", "auto", "sideways"] {
            assert_eq!(stored_layout(stored), "auto");
        }
    }

    #[test]
    fn presets_save_to_shared_settings_and_default_is_never_stored() {
        let folder = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(folder.path());
        let mut bar = BarSettings::default();
        assert_eq!(bar.active_preset(), crate::bar::preset::Preset::default());
        bar.change_preset(
            serde_json::from_value(json!({
                "save": {"name": "Night", "values": {"theme": "black"}},
                "select": "Night",
            }))
            .unwrap(),
        )
        .unwrap();
        settings::save(&store, "bar", serde_json::to_value(&bar).unwrap()).unwrap();
        let loaded: BarSettings =
            serde_json::from_value(settings::resolve(&store, "bar").unwrap()).unwrap();
        assert_eq!(loaded, bar);
        assert_eq!(loaded.active_preset().theme, "black");
        assert!(!loaded.presets.contains_key("Default"));
        assert!(
            settings::check_settings(&json!({"bar": {"presets": {"x": {"capH": "tall"}}}}))
                .is_err()
        );
    }

    #[test]
    fn a_widget_without_a_choice_shows() {
        let parsed: WidgetSetting = serde_json::from_value(json!({"id": "clock"})).unwrap();
        assert!(parsed.enabled);
    }
}
