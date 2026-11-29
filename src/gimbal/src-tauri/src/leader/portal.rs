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

/// The portal's error as the page shows it: a missing portal said plainly,
/// and otherwise the D-Bus message without its code quotes.
pub fn reason(error: &str) -> String {
    // ashpd quotes names in backticks; strip them before matching.
    let error = error.replace('`', "");
    let missing = [
        "No such interface",
        "UnknownMethod",
        "ServiceUnknown",
        "not provided by any .service",
        // xdg-desktop-portal is running, but no backend offers shortcuts.
        "portal frontend implementing org.freedesktop.portal.GlobalShortcuts was not found",
    ];
    if missing.iter().any(|m| error.contains(m)) {
        return "your desktop has no shortcuts portal".into();
    }
    error
}

/// The shortcut the portal was last asked for, so an unchanged one is not
/// bound again.
static WANTED: Mutex<Option<String>> = Mutex::new(None);

/// The open portal session, closed before another is bound.
#[cfg(target_os = "linux")]
static SESSION: Mutex<
    Option<
        std::sync::Arc<ashpd::desktop::Session<ashpd::desktop::global_shortcuts::GlobalShortcuts>>,
    >,
> = Mutex::new(None);

/// The running binding, stopped when the shortcut changes.
#[cfg(target_os = "linux")]
static TASK: Mutex<Option<tauri::async_runtime::JoinHandle<()>>> = Mutex::new(None);

/// Records `wanted` and says whether the portal must be asked again.
pub fn note_wanted(wanted: Option<&str>) -> bool {
    let mut current = WANTED.lock().unwrap_or_else(|p| p.into_inner());
    if current.as_deref() == wanted {
        return false;
    }
    *current = wanted.map(String::from);
    true
}

/// Binds `shortcut` through the portal on Wayland, in the background, in a
/// new session; the binding for any earlier shortcut stops. Called whenever
/// the root shortcut changes: at startup, from Setup, and after an import,
/// a new folder or an outside edit.
pub fn start<R: Runtime>(app: &AppHandle<R>, shortcut: Option<String>) {
    if super::input::session() != super::input::Session::Wayland {
        return;
    }
    if !note_wanted(shortcut.as_deref()) {
        return;
    }
    #[cfg(target_os = "linux")]
    {
        let mut task = TASK.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(old) = task.take() {
            old.abort();
        }
        set_status(PortalStatus::NotUsed);
        let app = app.clone();
        *task = Some(tauri::async_runtime::spawn(async move {
            // Dropping a session does not end it, so the old binding is
            // closed first; otherwise its shortcut stays taken until exit.
            let old = SESSION.lock().unwrap_or_else(|p| p.into_inner()).take();
            if let Some(old) = old {
                let _ = old.close().await;
            }
            let Some(shortcut) = shortcut else { return };
            if let Err(error) = bind(&app, &shortcut).await {
                set_status(PortalStatus::Unavailable { reason: error });
            }
        }));
    }
    #[cfg(not(target_os = "linux"))]
    let _ = (app, shortcut);
}

#[cfg(target_os = "linux")]
async fn bind<R: Runtime>(app: &AppHandle<R>, shortcut: &str) -> Result<(), String> {
    use ashpd::desktop::CreateSessionOptions;
    use ashpd::desktop::global_shortcuts::{BindShortcutsOptions, GlobalShortcuts, NewShortcut};
    use futures_util::StreamExt;

    let text = |e: ashpd::Error| reason(&e.to_string());
    let portal = GlobalShortcuts::new().await.map_err(text)?;
    let session = std::sync::Arc::new(
        portal
            .create_session(CreateSessionOptions::default())
            .await
            .map_err(text)?,
    );
    // Kept at once, so a rebind can close it even while binding.
    *SESSION.lock().unwrap_or_else(|p| p.into_inner()) = Some(session.clone());
    // The session's object path; activations from any other session on
    // ashpd's shared connection are ignored.
    let path = serde_json::to_value(&*session)
        .ok()
        .and_then(|v| v.as_str().map(String::from));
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
        if accepts(&event, path.as_deref()) {
            super::activate(app);
        }
    }
    Ok(())
}

/// Whether an activation is the root shortcut of the current session.
#[cfg(target_os = "linux")]
fn accepts(event: &ashpd::desktop::global_shortcuts::Activated, session: Option<&str>) -> bool {
    event.shortcut_id() == "leader-root" && is_current(event.session_handle().as_str(), session)
}

/// Whether `handle` names the current session. Unknown when the session's
/// path could not be read; the old session is closed either way.
pub fn is_current(handle: &str, session: Option<&str>) -> bool {
    session.is_none_or(|path| path == handle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_shortcuts_backend_reads_as_a_missing_portal() {
        let raw = "Portal request failed: A portal frontend implementing `org.freedesktop.portal.GlobalShortcuts` was not found";
        assert_eq!(reason(raw), "your desktop has no shortcuts portal");
        assert_eq!(
            reason("ServiceUnknown: x"),
            "your desktop has no shortcuts portal"
        );
        assert_eq!(reason("denied by `user`"), "denied by user");
    }

    #[test]
    fn only_the_current_session_s_activations_count() {
        let current = "/org/freedesktop/portal/desktop/session/1_2/gimbal2";
        assert!(is_current(current, Some(current)));
        assert!(!is_current(
            "/org/freedesktop/portal/desktop/session/1_2/gimbal1",
            Some(current)
        ));
        assert!(is_current(current, None));
    }

    #[test]
    fn portal_errors_read_as_plain_text() {
        assert_eq!(
            reason(
                "org.freedesktop.DBus.Error.UnknownMethod: No such interface \
                 `org.freedesktop.portal.GlobalShortcuts` on object at path /org/freedesktop/portal/desktop"
            ),
            "your desktop has no shortcuts portal"
        );
        assert_eq!(
            reason("Portal request `BindShortcuts` was cancelled"),
            "Portal request BindShortcuts was cancelled"
        );
    }

    #[test]
    fn shortcuts_become_xdg_triggers() {
        assert_eq!(xdg_trigger("Control+Alt+Space"), "CTRL+ALT+space");
        assert_eq!(xdg_trigger("Super+Shift+Space"), "LOGO+SHIFT+space");
    }

    #[test]
    fn only_a_changed_shortcut_is_bound_again() {
        assert!(note_wanted(Some("Control+Alt+Space")));
        assert!(!note_wanted(Some("Control+Alt+Space")));
        assert!(note_wanted(Some("Alt+Shift+Space")));
        assert!(note_wanted(None));
        assert!(!note_wanted(None));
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
