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
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(any(test, target_os = "macos"), derive(Serialize))]
#[serde(rename_all = "camelCase")]
pub(crate) enum PanelId {
    Overview,
    Cpu,
    Memory,
    AiUsage,
    Battery,
    Volume,
    Clock,
}

impl PanelId {
    /// The CPU and Memory panels share the System sampler's detail.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub(crate) fn is_system(self) -> bool {
        matches!(self, Self::Cpu | Self::Memory)
    }

    /// The Battery, Volume and Clock panels share the device reading.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub(crate) fn is_device(self) -> bool {
        matches!(self, Self::Battery | Self::Volume | Self::Clock)
    }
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

    /// The open panel, only when it is still the one from `session`.
    pub fn get_session(&self, label: &str, session: u64) -> Option<&OpenPanel> {
        self.get(label).filter(|panel| panel.session == session)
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

    /// Whether any bar shows a panel that needs the System sampler's detail.
    pub fn any_system(&self) -> bool {
        self.0.values().any(|panel| panel.id.is_system())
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

/// Opens a detail in the caller's bar and waits for the new snapshot. A
/// detail opened by hovering leaves the keyboard with the app in front.
#[tauri::command]
pub(crate) async fn bar_panel_open(
    window: WebviewWindow,
    id: PanelId,
    hover: Option<bool>,
) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        use tauri::Manager;
        super::macos::open_detail(
            window.app_handle(),
            window.label(),
            id,
            hover.unwrap_or(false),
        )
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (window, id, hover);
        Err("The Workspace bar is only available on macOS.".into())
    }
}

/// Sizes the caller's open detail to its content's height, in points. The
/// request names the panel's session, so one from a panel that has since been
/// replaced cannot resize its successor.
#[tauri::command]
pub(crate) async fn bar_panel_fit(
    window: WebviewWindow,
    session: u64,
    height: f64,
) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        use tauri::Manager;
        super::macos::fit_detail(window.app_handle(), window.label(), session, height)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (window, session, height);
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

    #[test]
    fn a_fit_from_an_old_session_finds_no_open_panel() {
        let mut panels = Panels::default();
        panels.open("local", panel(1));
        assert!(panels.get_session("local", 1).is_some());
        // The panel was replaced; a late fit from session 1 must not resize it.
        panels.open("local", panel(2));
        assert!(panels.get_session("local", 1).is_none());
        assert!(panels.get_session("local", 2).is_some());
        assert!(panels.get_session("other", 2).is_none());
    }

    #[test]
    fn readings_each_have_a_panel_and_share_their_samplers() {
        let ids: Vec<PanelId> = ["cpu", "memory", "battery", "volume", "clock"]
            .iter()
            .map(|id| serde_json::from_str(&format!("\"{id}\"")).unwrap())
            .collect();
        assert_eq!(
            ids,
            [
                PanelId::Cpu,
                PanelId::Memory,
                PanelId::Battery,
                PanelId::Volume,
                PanelId::Clock
            ]
        );
        assert!(ids[..2].iter().all(|id| id.is_system() && !id.is_device()));
        assert!(ids[2..].iter().all(|id| id.is_device() && !id.is_system()));
        assert!(!PanelId::Overview.is_system() && !PanelId::AiUsage.is_device());
        assert!(serde_json::from_str::<PanelId>("\"system\"").is_err());

        let mut panels = Panels::default();
        assert!(!panels.any_system());
        panels.open(
            "local",
            OpenPanel {
                id: PanelId::Memory,
                ..panel(1)
            },
        );
        assert!(panels.any_system());
        assert!(!panels.is_open(PanelId::Cpu));
    }
}
