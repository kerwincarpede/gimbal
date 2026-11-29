//! Leader menus: a shortcut opens an overlay, and keys walk a menu tree to
//! an action.
//!
//! The menu tree lives in the `leader` configuration namespace. The overlay
//! only sends the keys pressed; the backend finds the stored action itself,
//! so the page can never run a command it made up. Requests arrive through
//! the one `leader_request` command; add a [`LeaderRequest`] variant for a
//! new operation instead of a new command.

pub mod input;
pub mod model;
pub mod portal;
pub mod shortcut;

use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Listener, Manager, Runtime, WebviewWindow};

use crate::runtime::action::Platform;
use crate::runtime::{self, RuntimeState};
use input::InputGate;
use model::{LeaderConfig, MenuItem};

/// The overlay window's label, which `capabilities/overlay.json` names.
pub const OVERLAY: &str = "overlay";
/// The event the overlay listens for to show the root menu.
pub const ACTIVATE_EVENT: &str = "leader://activate";
/// The event that shows an action's failure in the overlay.
pub const ERROR_EVENT: &str = "leader://error";
/// The argument that opens the root menu when Gimbal is launched again,
/// for a desktop shortcut where no global shortcut can be registered.
pub const ACTIVATE_ARG: &str = "--leader";

/// The leader's live state: the input gate and the registered shortcut.
#[derive(Default)]
pub struct LeaderState {
    gate: Mutex<InputGate>,
    shortcut: Mutex<Option<String>>,
    shortcut_error: Mutex<Option<String>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

/// Reads the `leader` namespace; an absent one is the default config.
pub fn read_config(namespace: Option<&Value>) -> Result<LeaderConfig, String> {
    namespace.map_or_else(
        || Ok(LeaderConfig::default()),
        |v| serde_json::from_value(v.clone()).map_err(|e| e.to_string()),
    )
}

fn load_config<R: Runtime>(app: &AppHandle<R>) -> Result<LeaderConfig, String> {
    let snapshot = app
        .state::<RuntimeState>()
        .store()
        .load()
        .map_err(|e| e.to_string())?;
    read_config(snapshot.document.namespaces.get("leader"))
}

/// Opens the root menu: shows the overlay and routes keys to it.
pub fn activate<R: Runtime>(app: &AppHandle<R>) {
    lock(&app.state::<LeaderState>().gate).activate();
    if let Some(overlay) = app.get_webview_window(OVERLAY) {
        present(&overlay);
        let _ = overlay.emit(ACTIVATE_EVENT, ());
    }
}

/// Shows the overlay and gives it keyboard focus, the first time in a new
/// process as well as every later one.
fn present<R: Runtime>(overlay: &WebviewWindow<R>) {
    #[cfg(target_os = "linux")]
    {
        // The overlay is created unfocused so startup never takes focus,
        // which on GTK leaves it unable to take focus until it is first
        // drawn: the first activation would map it without focus.
        let _ = overlay.set_focusable(true);
        let _ = overlay.show();
        // Showing is queued on GTK, and focusing a window that is not yet
        // shown does nothing, so focus once it is.
        let window = overlay.clone();
        std::thread::spawn(move || {
            let shown = wait_for(
                || window.is_visible().unwrap_or(false),
                Duration::from_millis(500),
                Duration::from_millis(10),
            );
            if shown {
                let _ = window.set_focus();
            }
        });
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = overlay.show();
        let _ = overlay.set_focus();
    }
}

/// Checks `ready` every `every` until it holds or `limit` passes, and says
/// whether it held.
pub fn wait_for(ready: impl Fn() -> bool, limit: Duration, every: Duration) -> bool {
    let deadline = Instant::now() + limit;
    loop {
        if ready() {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(every);
    }
}

/// Closes the menu and gives focus back to the app the user was in.
pub fn dismiss<R: Runtime>(app: &AppHandle<R>) {
    // Releases are injected by native interception; the shortcut route
    // swallows nothing, so there is nothing to release here.
    let _released = lock(&app.state::<LeaderState>().gate).cancel();
    if let Some(overlay) = app.get_webview_window(OVERLAY) {
        let _ = overlay.hide();
    }
    #[cfg(target_os = "macos")]
    {
        // Hiding the app hands focus back to the previous one, unless the
        // main window is in use.
        let main_visible = app
            .get_webview_window("main")
            .and_then(|w| w.is_visible().ok())
            .unwrap_or(false);
        if !main_visible {
            let _ = app.hide();
        }
    }
}

/// Registers the saved root shortcut at startup, and again whenever the
/// configuration is replaced (import, a new folder, an outside edit). A
/// failure is kept for the page to explain, and never stops Gimbal starting.
pub fn start<R: Runtime>(app: &AppHandle<R>) {
    apply_saved_shortcut(app);
    let handle = app.clone();
    app.listen(runtime::CONFIG_CHANGED_EVENT, move |_| {
        apply_saved_shortcut(&handle)
    });
    input::start(app);
}

fn apply_saved_shortcut<R: Runtime>(app: &AppHandle<R>) {
    let saved = load_config(app).ok().and_then(|c| c.root_shortcut);
    // The portal follows the saved shortcut even when the plugin cannot
    // register it, since on Wayland the portal is the route that works.
    portal::start(app, saved.clone());
    let state = app.state::<LeaderState>();
    let old = lock(&state.shortcut).clone();
    if old == saved {
        return;
    }
    match shortcut::replace(app, old.as_deref(), saved.as_deref()) {
        Ok(()) => {
            *lock(&state.shortcut) = saved;
            *lock(&state.shortcut_error) = None;
        }
        Err(e) => *lock(&state.shortcut_error) = Some(e),
    }
}

/// Shows an action's failure where the user is looking: in the overlay.
fn show_error<R: Runtime>(app: &AppHandle<R>, message: &str) {
    if let Some(overlay) = app.get_webview_window(OVERLAY) {
        present(&overlay);
        let _ = overlay.emit(ERROR_EVENT, message);
    }
}

/// The root shortcut's state, for setup and settings.
///
/// Mirrored by `LeaderStatus` in `src/leader/types.ts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LeaderStatus {
    pub shortcut: Option<String>,
    pub error: Option<String>,
    pub suggestions: Vec<String>,
    /// Whether keys can be intercepted without a shortcut on this desktop.
    /// When false, menus open through the root shortcut.
    pub native_input: bool,
    /// The Wayland GlobalShortcuts portal's outcome.
    pub portal: portal::PortalStatus,
}

/// One request to the leader feature.
///
/// Mirrored by `LeaderRequest` in `src/leader/api.ts`.
#[derive(Debug, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum LeaderRequest {
    Status,
    /// Checks a menu tree before it is saved.
    Validate {
        items: Vec<MenuItem>,
    },
    /// Registers a new root shortcut, replacing the old one.
    SetShortcut {
        shortcut: Option<String>,
    },
    /// Runs the stored action the keys lead to.
    Run {
        keys: Vec<String>,
    },
    /// Closes the overlay.
    Dismiss,
    /// Opens the overlay, as the shortcut does.
    Activate,
}

fn status<R: Runtime>(app: &AppHandle<R>) -> LeaderStatus {
    let state = app.state::<LeaderState>();
    LeaderStatus {
        shortcut: lock(&state.shortcut).clone(),
        error: lock(&state.shortcut_error).clone(),
        suggestions: shortcut::suggestions()
            .into_iter()
            .map(String::from)
            .collect(),
        native_input: input::native_available(),
        portal: portal::status(),
    }
}

/// Handles one [`LeaderRequest`].
#[tauri::command]
pub async fn leader_request(app: AppHandle, request: LeaderRequest) -> Result<Value, String> {
    match request {
        LeaderRequest::Status => serde_json::to_value(status(&app)).map_err(|e| e.to_string()),
        LeaderRequest::Validate { items } => model::validate(&items).map(|()| Value::Null),
        LeaderRequest::SetShortcut { shortcut } => {
            let state = app.state::<LeaderState>();
            let old = lock(&state.shortcut).clone();
            // On failure `replace` registers the old shortcut again, so the
            // one that works is still the one the page shows.
            let result = shortcut::replace(&app, old.as_deref(), shortcut.as_deref());
            if result.is_ok() {
                portal::start(&app, shortcut.clone());
                *lock(&state.shortcut) = shortcut;
            }
            *lock(&state.shortcut_error) = result.clone().err();
            result.map(|()| Value::Null)
        }
        LeaderRequest::Run { keys } => {
            let config = load_config(&app)?;
            let action = model::find_action(&config.items, &keys)
                .cloned()
                .ok_or("That key does not lead to an action.")?;
            // Refusals are shown while the overlay is still open.
            let trust = app.state::<RuntimeState>().trust();
            runtime::executor::preflight(&action, Platform::current(), &trust)
                .map_err(|e| e.to_string())?;
            dismiss(&app);
            match runtime::run_stored(&app, action).await {
                Ok(outcome) => Ok(json!(outcome)),
                Err(error) => {
                    show_error(&app, &error);
                    Err(error)
                }
            }
        }
        LeaderRequest::Dismiss => {
            dismiss(&app);
            Ok(Value::Null)
        }
        LeaderRequest::Activate => {
            activate(&app);
            Ok(Value::Null)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_parse_from_the_page() {
        let request: LeaderRequest =
            serde_json::from_value(json!({ "kind": "run", "keys": ["o", "b"] })).unwrap();
        assert!(matches!(request, LeaderRequest::Run { keys } if keys == ["o", "b"]));
        assert!(
            serde_json::from_value::<LeaderRequest>(json!({ "kind": "exec", "cmd": "rm" }))
                .is_err()
        );
    }

    #[test]
    fn focus_waits_until_the_overlay_is_shown() {
        let checks = std::cell::Cell::new(0);
        let shown = wait_for(
            || {
                checks.set(checks.get() + 1);
                checks.get() >= 3
            },
            Duration::from_secs(2),
            Duration::from_millis(1),
        );
        assert!(shown);
        assert_eq!(checks.get(), 3);
        assert!(!wait_for(
            || false,
            Duration::from_millis(20),
            Duration::from_millis(5)
        ));
    }

    #[test]
    fn a_missing_namespace_is_the_default_config() {
        assert_eq!(read_config(None).unwrap(), LeaderConfig::default());
        assert!(read_config(Some(&json!({ "items": 3 }))).is_err());
    }
}
