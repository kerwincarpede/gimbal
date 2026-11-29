//! The Wayland GlobalShortcuts portal: the way to open the root menu from
//! anywhere on a Wayland desktop, where neither native interception nor
//! the global-shortcut plugin can see keys. The desktop asks the user to
//! confirm the shortcut and lets them change it in its own settings.
//!
//! Where the portal is missing, a desktop shortcut that launches
//! `gimbal --leader` opens the menu through the single-instance plugin.

use std::sync::Mutex;

use serde::Serialize;
use tauri::{AppHandle, Runtime};

/// What happened when Gimbal asked the portal for the root shortcut.
///
/// Mirrored by `PortalStatus` in `src/leader/types.ts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum PortalStatus {
    /// Not a Wayland session, or no shortcut chosen yet.
    NotUsed,
    /// The desktop bound the shortcut; pressing it opens the menu.
    Bound,
    /// The portal is missing or refused; the reason is shown.
    Unavailable { reason: String },
}

static STATUS: Mutex<Option<PortalStatus>> = Mutex::new(None);

/// The portal's outcome so far.
pub fn status() -> PortalStatus {
    STATUS
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone()
        .unwrap_or(PortalStatus::NotUsed)
}

#[cfg(target_os = "linux")]
fn set_status(status: PortalStatus) {
    *STATUS.lock().unwrap_or_else(|p| p.into_inner()) = Some(status);
}

/// Turns a shortcut as the editor records it (`Control+Alt+Space`) into the
/// XDG shortcuts form the portal expects (`CTRL+ALT+space`).
pub fn xdg_trigger(shortcut: &str) -> String {
    shortcut
        .split('+')
        .map(|part| match part.to_ascii_lowercase().as_str() {
            "control" | "ctrl" => "CTRL".to_string(),
            "alt" | "option" => "ALT".to_string(),
            "shift" => "SHIFT".to_string(),
            "super" | "meta" | "command" | "cmd" => "LOGO".to_string(),
            key => key.to_string(),
        })
        .collect::<Vec<_>>()
        .join("+")
}

/// Asks the portal for the root shortcut on Wayland, in the background.
pub fn start<R: Runtime>(app: &AppHandle<R>, shortcut: Option<String>) {
    if super::input::session() != super::input::Session::Wayland {
        return;
    }
    let Some(shortcut) = shortcut else { return };
    #[cfg(target_os = "linux")]
    {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            if let Err(error) = bind(&app, &shortcut).await {
                set_status(PortalStatus::Unavailable { reason: error });
            }
        });
    }
    #[cfg(not(target_os = "linux"))]
    let _ = (app, shortcut);
}

#[cfg(target_os = "linux")]
async fn bind<R: Runtime>(app: &AppHandle<R>, shortcut: &str) -> Result<(), String> {
    use ashpd::desktop::CreateSessionOptions;
    use ashpd::desktop::global_shortcuts::{BindShortcutsOptions, GlobalShortcuts, NewShortcut};
    use futures_util::StreamExt;

    let text = |e: ashpd::Error| e.to_string();
    let portal = GlobalShortcuts::new().await.map_err(text)?;
    let session = portal
        .create_session(CreateSessionOptions::default())
        .await
        .map_err(text)?;
    let trigger = xdg_trigger(shortcut);
    let root = NewShortcut::new("leader-root", "Open the Gimbal leader menu")
        .preferred_trigger(trigger.as_str());
    portal
        .bind_shortcuts(&session, &[root], None, BindShortcutsOptions::default())
        .await
        .map_err(text)?
        .response()
        .map_err(text)?;
    set_status(PortalStatus::Bound);
    let mut activated = portal.receive_activated().await.map_err(text)?;
    while let Some(event) = activated.next().await {
        if event.shortcut_id() == "leader-root" {
            super::activate(app);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_become_xdg_triggers() {
        assert_eq!(xdg_trigger("Control+Alt+Space"), "CTRL+ALT+space");
        assert_eq!(xdg_trigger("Super+Shift+Space"), "LOGO+SHIFT+space");
    }

    #[test]
    fn the_portal_is_not_used_until_asked() {
        assert_eq!(status(), PortalStatus::NotUsed);
        assert_eq!(
            serde_json::to_value(PortalStatus::Unavailable { reason: "x".into() }).unwrap(),
            serde_json::json!({ "state": "unavailable", "reason": "x" })
        );
    }
}
