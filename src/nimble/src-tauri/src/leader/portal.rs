//! The Wayland GlobalShortcuts portal: the way to open the root menu from
//! anywhere on a Wayland desktop, where neither native interception nor
//! the global-shortcut plugin can see keys. The desktop asks the user to
//! confirm the shortcut and lets them change it in its own settings.
//!
//! Where the portal is missing, a desktop shortcut that launches
//! `nimble --leader` opens the menu through the single-instance plugin.

use std::sync::Mutex;

use serde::Serialize;
use tauri::{AppHandle, Runtime};

use super::model::LeaderTrigger;

/// What happened when Nimble asked the portal for the root shortcut.
///
/// Mirrored by `PortalStatus` in `src/leader/types.ts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum PortalStatus {
    /// Not a Wayland session, or no shortcut chosen yet.
    NotUsed,
    /// The desktop bound the shortcuts; each opens its assigned menu.
    Bound,
    /// The desktop is waiting for the user to approve its shortcuts.
    Pending,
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
fn set_status<R: Runtime>(app: &AppHandle<R>, status: PortalStatus) {
    use tauri::Emitter;
    *STATUS.lock().unwrap_or_else(|p| p.into_inner()) = Some(status);
    let _ = app.emit(super::TRIGGER_STATUS_EVENT, ());
}

/// Turns a shortcut as the editor records it (`Control+Alt+Space`) into the
/// XDG shortcuts form the portal expects (`CTRL+ALT+space`).
pub fn xdg_trigger(shortcut: &str) -> String {
    super::shortcut::expand_hyper(shortcut)
        .split('+')
        .map(|part| match part.to_ascii_lowercase().as_str() {
            "control" | "ctrl" => "CTRL".to_string(),
            "alt" | "option" => "ALT".to_string(),
            "shift" => "SHIFT".to_string(),
            "super" | "meta" | "command" | "cmd" => "LOGO".to_string(),
            key if key.len() == 4 && key.starts_with("key") => key[3..].to_string(),
            key if key.len() == 6 && key.starts_with("digit") => key[5..].to_string(),
            "arrowup" => "Up".into(),
            "arrowdown" => "Down".into(),
            "arrowleft" => "Left".into(),
            "arrowright" => "Right".into(),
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

/// The last requested shortcuts. Destination changes do not need the
/// desktop's permission again.
type Binding = (u32, String);
static WANTED: Mutex<Vec<Binding>> = Mutex::new(Vec::new());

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

/// Records `wanted` and says whether the desktop must be asked again.
fn note_wanted(wanted: &[Binding]) -> bool {
    let mut current = super::lock(&WANTED);
    if *current == wanted {
        return false;
    }
    *current = wanted.to_vec();
    true
}

/// Binds all fallback shortcuts in one Wayland GlobalShortcuts session.
pub fn start<R: Runtime>(app: &AppHandle<R>, triggers: &[LeaderTrigger]) {
    if super::input::session() != super::input::Session::Wayland {
        return;
    }
    let mut wanted: Vec<_> = super::shortcut::bindings(triggers)
        .unwrap_or_default()
        .into_iter()
        .map(|(shortcut, trigger)| (shortcut.id(), xdg_trigger(&trigger.key)))
        .collect();
    wanted.sort();
    if !note_wanted(&wanted) {
        return;
    }
    #[cfg(target_os = "linux")]
    {
        let mut task = super::lock(&TASK);
        if let Some(old) = task.take() {
            old.abort();
        }
        set_status(
            app,
            if wanted.is_empty() {
                PortalStatus::NotUsed
            } else {
                PortalStatus::Pending
            },
        );
        let app = app.clone();
        *task = Some(tauri::async_runtime::spawn(async move {
            let old = super::lock(&SESSION).take();
            if let Some(old) = old {
                let _ = old.close().await;
            }
            if wanted.is_empty() {
                return;
            }
            if let Err(error) = bind(&app, &wanted).await {
                set_status(&app, PortalStatus::Unavailable { reason: error });
            }
        }));
    }
    #[cfg(not(target_os = "linux"))]
    let _ = app;
}

#[cfg(target_os = "linux")]
async fn bind<R: Runtime>(app: &AppHandle<R>, wanted: &[Binding]) -> Result<(), String> {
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
    *super::lock(&SESSION) = Some(session.clone());
    let path = serde_json::to_value(&*session)
        .ok()
        .and_then(|v| v.as_str().map(String::from));
    let new: Vec<_> = wanted
        .iter()
        .map(|(id, trigger)| {
            NewShortcut::new(
                id.to_string(),
                format!("Open a Nimble leader menu ({trigger})"),
            )
            .preferred_trigger(trigger.as_str())
        })
        .collect();
    let mut activated = portal.receive_activated().await.map_err(text)?;
    let bound = portal
        .bind_shortcuts(&session, &new, None, BindShortcutsOptions::default())
        .await
        .map_err(text)?
        .response()
        .map_err(text)?;
    let all_bound = wanted.iter().all(|(id, _)| {
        bound
            .shortcuts()
            .iter()
            .any(|item| item.id() == id.to_string())
    });
    set_status(
        app,
        if all_bound {
            PortalStatus::Bound
        } else {
            PortalStatus::Unavailable {
                reason: "The desktop did not approve every shortcut.".into(),
            }
        },
    );
    while let Some(event) = activated.next().await {
        if is_current(event.session_handle().as_str(), path.as_deref())
            && let Ok(id) = event.shortcut_id().parse()
        {
            super::activate_shortcut(app, id);
        }
    }
    Err("The desktop shortcut session ended.".into())
}

/// Whether `handle` names the current session. An unreadable session path
/// cannot establish that the event belongs to this binding.
pub fn is_current(handle: &str, session: Option<&str>) -> bool {
    session.is_some_and(|path| path == handle)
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
        let current = "/org/freedesktop/portal/desktop/session/1_2/nimble2";
        assert!(is_current(current, Some(current)));
        assert!(!is_current(
            "/org/freedesktop/portal/desktop/session/1_2/nimble1",
            Some(current)
        ));
        assert!(!is_current(current, None));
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
        assert_eq!(xdg_trigger("Hyper+KeyK"), "CTRL+ALT+SHIFT+LOGO+k");
        assert_eq!(xdg_trigger("Control+Alt+Super+KeyK"), "CTRL+ALT+LOGO+k");
    }

    #[test]
    fn only_a_changed_shortcut_is_bound_again() {
        let first = [(1, "CTRL+ALT+space".into())];
        assert!(note_wanted(&first));
        assert!(!note_wanted(&first));
        assert!(note_wanted(&[(2, "ALT+SHIFT+space".into())]));
        assert!(note_wanted(&[]));
        assert!(!note_wanted(&[]));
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
