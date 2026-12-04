//! Detail panels in the existing bar webview, keyed by bar window label.

#[cfg(any(test, target_os = "macos"))]
use std::collections::BTreeMap;

use serde::Deserialize;
#[cfg(any(test, target_os = "macos"))]
use serde::Serialize;
use tauri::WebviewWindow;

/// Whether any visible bar has this detail open, for sampling on demand.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn is_open(app: &tauri::AppHandle, id: PanelId) -> bool {
    #[cfg(target_os = "macos")]
    return super::macos::is_detail_open(app, id);
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (app, id);
        false
    }
}

/// Mirrors `BarPanelId` in `src/bar/api.ts`.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[cfg_attr(any(test, target_os = "macos"), derive(Serialize))]
#[serde(rename_all = "camelCase")]
pub(crate) enum PanelId {
    Overview,
    System,
    AiUsage,
    Device,
    FrontApp,
}

/// Mirrors `BarPanel` in `src/bar/api.ts`. The detail lives only as long as the panel.
#[cfg(any(test, target_os = "macos"))]
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct OpenPanel {
    pub id: PanelId,
    pub session: u64,
    pub width: f64,
    pub height: f64,
    pub inset: f64,
    pub last_start: f64,
    pub overview: Option<super::overview::Overview>,
}

#[cfg(any(test, target_os = "macos"))]
#[derive(Default)]
pub(super) struct Panels(BTreeMap<String, OpenPanel>);

#[cfg(any(test, target_os = "macos"))]
impl Panels {
    pub fn get(&self, label: &str) -> Option<&OpenPanel> {
        self.0.get(label)
    }

    pub fn open(&mut self, label: &str, panel: OpenPanel) {
        self.0.insert(label.to_owned(), panel);
    }

    pub fn close(&mut self, label: &str) -> bool {
        self.0.remove(label).is_some()
    }

    pub fn is_open(&self, id: PanelId) -> bool {
        self.0.values().any(|panel| panel.id == id)
    }

    pub fn sessions(&self, id: PanelId) -> Vec<(String, u64)> {
        self.0
            .iter()
            .filter(|(_, panel)| panel.id == id)
            .map(|(label, panel)| (label.clone(), panel.session))
            .collect()
    }

    /// Applies an overview to the same open session, only when it changed.
    pub fn update(
        &mut self,
        label: &str,
        session: u64,
        overview: &super::overview::Overview,
    ) -> bool {
        let Some(panel) = self.0.get_mut(label) else {
            return false;
        };
        if panel.session != session || panel.overview.as_ref() == Some(overview) {
            return false;
        }
        panel.overview = Some(overview.clone());
        true
    }
}

/// Opens a detail in the caller's bar and waits for the new snapshot.
#[tauri::command]
pub(crate) async fn bar_panel_open(window: WebviewWindow, id: PanelId) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        use tauri::Manager;
        super::macos::open_detail(window.app_handle(), window.label(), id)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (window, id);
        Err("The Workspace bar is only available on macOS.".into())
    }
}

/// Closes the detail in the caller's bar.
#[tauri::command]
pub(crate) async fn bar_panel_close(window: WebviewWindow) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        use tauri::Manager;
        super::macos::close_detail_command(window.app_handle(), window.label())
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

    fn panel(session: u64) -> OpenPanel {
        OpenPanel {
            id: PanelId::Overview,
            session,
            width: 400.0,
            height: 300.0,
            inset: 0.0,
            last_start: 100.0,
            overview: None,
        }
    }

    #[test]
    fn closes_by_display_and_ignores_unchanged_or_stale_payloads() {
        let mut panels = Panels::default();
        let overview = super::super::overview::Overview::default();
        assert!(!panels.is_open(PanelId::Overview));
        panels.open("local", panel(1));
        assert!(panels.is_open(PanelId::Overview));
        panels.open("external", panel(2));
        assert!(panels.update("local", 1, &overview));
        assert!(!panels.update("local", 1, &overview));
        assert_eq!(
            panels.get("local").unwrap().overview.as_ref(),
            Some(&overview)
        );
        assert!(panels.close("local"));
        assert!(!panels.update("local", 1, &overview));
        assert_eq!(
            panels.sessions(PanelId::Overview),
            vec![("external".into(), 2)]
        );
        panels.open("local", panel(3));
        assert!(!panels.update("local", 1, &overview));
        assert!(panels.update("local", 3, &overview));
    }
}
