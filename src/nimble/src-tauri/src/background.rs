use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager, Runtime, WindowEvent};
use tauri_plugin_autostart::ManagerExt;

mod login_preference;

#[cfg(target_os = "macos")]
mod login_item;

#[cfg(target_os = "macos")]
static LOGIN_ITEM_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub(crate) fn autostart_plugin<R: Runtime>() -> tauri::plugin::TauriPlugin<R> {
    #[cfg(target_os = "macos")]
    let args = Some(vec![login_item::ARG]);
    #[cfg(not(target_os = "macos"))]
    let args = None;
    tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, args)
}

pub const MAIN: &str = "main";

#[derive(Default)]
pub struct BackgroundState {
    tray: AtomicBool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackgroundStatus {
    pub tray: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayCommand {
    Open,
    Recover,
    Quit,
}

pub const MENU_BAR_ICON: &[u8] = include_bytes!("../icons/tray-icon.png");

fn with_tray_icon<R: Runtime>(app: &AppHandle<R>, tray: TrayIconBuilder<R>) -> TrayIconBuilder<R> {
    if cfg!(target_os = "macos")
        && let Ok(icon) = tauri::image::Image::from_bytes(MENU_BAR_ICON)
    {
        return tray.icon_templated(icon);
    }
    match app.default_window_icon() {
        Some(icon) => tray.icon(icon.clone()),
        None => tray,
    }
}

pub fn tray_command(id: &str) -> Option<TrayCommand> {
    match id {
        "open" => Some(TrayCommand::Open),
        "bring-all-back" => Some(TrayCommand::Recover),
        "quit" => Some(TrayCommand::Quit),
        _ => None,
    }
}

pub fn reopen<R: Runtime>(app: &AppHandle<R>) {
    crate::main_window::show(app);
}

pub fn quit<R: Runtime>(app: &AppHandle<R>) {
    crate::leader::dismiss(app);
    app.exit(0);
}

pub fn hides_on_close(label: &str) -> bool {
    label == MAIN || label == crate::leader::OVERLAY
}

pub fn on_window_event<R: Runtime>(window: &tauri::Window<R>, event: &WindowEvent) {
    match event {
        WindowEvent::CloseRequested { api, .. } if hides_on_close(window.label()) => {
            api.prevent_close();
            let _ = window.hide();
        }
        WindowEvent::Focused(false) if dismisses_on_blur(window.label()) => {
            crate::leader::on_blur(window.app_handle());
        }
        WindowEvent::Moved(_) | WindowEvent::Resized(_) if window.label() == MAIN => {
            crate::main_window::settle(window.app_handle());
        }
        _ => {}
    }
}

pub fn dismisses_on_blur(label: &str) -> bool {
    label == crate::leader::OVERLAY
}

pub fn on_first_launch<R: Runtime>(app: &AppHandle<R>, args: &[String]) {
    if opens_leader(args) {
        if let Some(window) = app.get_webview_window(MAIN) {
            let _ = window.hide();
        }
        crate::leader::activate(app);
    }
}

pub fn opens_leader(args: &[String]) -> bool {
    args.iter().any(|a| a == crate::leader::ACTIVATE_ARG)
}

pub fn on_second_launch<R: Runtime>(app: &AppHandle<R>, args: &[String]) {
    if opens_leader(args) {
        crate::leader::activate(app);
    } else {
        reopen(app);
    }
}

pub fn start<R: Runtime>(app: &AppHandle<R>) {
    #[cfg(not(target_os = "macos"))]
    apply_start_at_login(app);
    let created = (|| -> tauri::Result<()> {
        let menu = Menu::with_items(
            app,
            &[
                &MenuItem::with_id(app, "open", "Open Nimble", true, None::<&str>)?,
                &MenuItem::with_id(
                    app,
                    "bring-all-back",
                    "Bring all windows back",
                    cfg!(target_os = "macos"),
                    None::<&str>,
                )?,
                &MenuItem::with_id(app, "quit", "Quit Nimble", true, None::<&str>)?,
            ],
        )?;
        let mut tray = TrayIconBuilder::with_id("nimble")
            .tooltip("Nimble")
            .menu(&menu)
            .on_menu_event(|app, event| match tray_command(event.id.as_ref()) {
                Some(TrayCommand::Open) => reopen(app),
                Some(TrayCommand::Recover) => {
                    let app = app.clone();
                    std::thread::spawn(move || {
                        use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
                        if let Err(error) = crate::manager::recover() {
                            app.dialog()
                                .message(error)
                                .title("Bring all windows back")
                                .kind(MessageDialogKind::Error)
                                .show(|_| {});
                        }
                    });
                }
                Some(TrayCommand::Quit) => quit(app),
                None => {}
            });
        tray = with_tray_icon(app, tray);
        tray.build(app)?;
        Ok(())
    })()
    .is_ok();
    app.state::<BackgroundState>()
        .tray
        .store(created, Ordering::Relaxed);
}

pub async fn status<R: Runtime>(app: &AppHandle<R>) -> BackgroundStatus {
    let created = app.state::<BackgroundState>().tray.load(Ordering::Relaxed);
    BackgroundStatus {
        tray: tray_shown(created, tray_host().await),
    }
}

pub fn tray_shown(created: bool, host: Option<bool>) -> bool {
    created && host.unwrap_or(true)
}

#[cfg(target_os = "linux")]
async fn tray_host() -> Option<bool> {
    let xembed = tauri::async_runtime::spawn_blocking(xembed_tray)
        .await
        .unwrap_or(false);
    Some(xembed || status_notifier_watcher().await)
}

#[cfg(not(target_os = "linux"))]
async fn tray_host() -> Option<bool> {
    None
}

#[cfg(target_os = "linux")]
async fn status_notifier_watcher() -> bool {
    use ashpd::zbus;
    let Ok(connection) = zbus::Connection::session().await else {
        return false;
    };
    let Ok(bus) = zbus::fdo::DBusProxy::new(&connection).await else {
        return false;
    };
    let Ok(name) = zbus::names::BusName::try_from("org.kde.StatusNotifierWatcher") else {
        return false;
    };
    bus.name_has_owner(name).await.unwrap_or(false)
}

#[cfg(target_os = "linux")]
fn xembed_tray() -> bool {
    use x11rb::protocol::xproto::ConnectionExt;
    if std::env::var_os("DISPLAY").is_none() {
        return false;
    }
    let Ok((connection, screen)) = x11rb::connect(None) else {
        return false;
    };
    let name = format!("_NET_SYSTEM_TRAY_S{screen}");
    let atom = connection
        .intern_atom(true, name.as_bytes())
        .ok()
        .and_then(|cookie| cookie.reply().ok())
        .map(|reply| reply.atom)
        .filter(|atom| *atom != x11rb::NONE);
    let Some(atom) = atom else { return false };
    connection
        .get_selection_owner(atom)
        .ok()
        .and_then(|cookie| cookie.reply().ok())
        .is_some_and(|reply| reply.owner != x11rb::NONE)
}

pub fn start_at_login<R: Runtime>(app: &AppHandle<R>) -> Result<bool, String> {
    app.autolaunch().is_enabled().map_err(|e| e.to_string())
}

pub fn set_start_at_login<R: Runtime>(app: &AppHandle<R>, enabled: bool) -> Result<bool, String> {
    #[cfg(target_os = "macos")]
    let _item_lock = LOGIN_ITEM_LOCK.lock().unwrap();

    let manager = app.autolaunch();
    let result = if enabled {
        manager.enable()
    } else {
        manager.disable()
    };
    result.map_err(|e| format!("Could not change Start at login: {e}"))?;
    let now = start_at_login(app)?;
    if let Some(runtime) = app.try_state::<crate::runtime::RuntimeState>() {
        runtime.set_setting(START_AT_LOGIN, serde_json::Value::Bool(now))?;
    }
    Ok(now)
}

pub const START_AT_LOGIN: &str = "startAtLogin";

pub fn resume_window_management_at_login(data_folder: &std::path::Path) -> bool {
    cfg!(target_os = "macos") && login_preference::read(data_folder)
}

pub fn set_resume_window_management_at_login(
    data_folder: &std::path::Path,
    enabled: bool,
) -> Result<bool, String> {
    if !cfg!(target_os = "macos") {
        return Err("Resuming window management at login is only available on macOS.".into());
    }
    login_preference::save(data_folder, enabled)
}

pub fn apply_start_at_login<R: Runtime>(app: &AppHandle<R>) {
    #[cfg(target_os = "macos")]
    let _item_lock = LOGIN_ITEM_LOCK.lock().unwrap();

    if let Err(error) = sync_start_at_login(app) {
        eprintln!("Nimble could not change Start at login: {error}");
    }
}

fn sync_start_at_login<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    let Some(wanted) = app
        .try_state::<crate::runtime::RuntimeState>()
        .and_then(|runtime| runtime.setting(START_AT_LOGIN))
        .and_then(|value| value.as_bool())
    else {
        return Ok(());
    };
    if start_at_login(app).ok() == Some(wanted) {
        return Ok(());
    }
    let manager = app.autolaunch();
    let result = if wanted {
        manager.enable()
    } else {
        manager.disable()
    };
    result.map_err(|error| error.to_string())
}

#[cfg(target_os = "macos")]
pub(crate) fn prepare_login_item<R: Runtime>(app: &AppHandle<R>) -> Result<bool, String> {
    let _item_lock = LOGIN_ITEM_LOCK.lock().unwrap();
    sync_start_at_login(app)?;
    let enabled = start_at_login(app)?;
    if enabled {
        let label = &app.package_info().name;
        let path = app
            .path()
            .home_dir()
            .map_err(|e| e.to_string())?
            .join("Library/LaunchAgents")
            .join(format!("{label}.plist"));
        login_item::mark_existing(&path, label)?;
    }
    Ok(enabled)
}

#[cfg(target_os = "macos")]
pub(crate) fn has_login_item_marker(args: &[String]) -> bool {
    args.iter().skip(1).any(|arg| arg == login_item::ARG)
}

#[cfg(target_os = "macos")]
pub(crate) fn is_login_item_process(app: &tauri::AppHandle) -> bool {
    login_item::is_job_process(&app.package_info().name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_bar_icon_decodes() {
        let icon = tauri::image::Image::from_bytes(MENU_BAR_ICON).expect("a PNG");
        assert_eq!((icon.width(), icon.height()), (44, 44));
    }

    #[test]
    fn tray_items_map_to_commands() {
        assert_eq!(tray_command("open"), Some(TrayCommand::Open));
        assert_eq!(tray_command("bring-all-back"), Some(TrayCommand::Recover));
        assert_eq!(tray_command("quit"), Some(TrayCommand::Quit));
        assert_eq!(tray_command("other"), None);
    }

    #[test]
    fn the_tray_is_shown_only_where_a_host_shows_it() {
        assert!(tray_shown(true, None));
        assert!(tray_shown(true, Some(true)));
        assert!(!tray_shown(true, Some(false)));
        assert!(!tray_shown(false, None));
    }

    #[test]
    fn only_the_leader_argument_opens_the_menu() {
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(opens_leader(&args(&["nimble", "--leader"])));
        assert!(!opens_leader(&args(&["nimble"])));
        assert!(!opens_leader(&args(&["nimble", "--leaders"])));
    }

    #[test]
    fn only_the_overlay_closes_on_blur() {
        assert!(dismisses_on_blur("overlay"));
        assert!(!dismisses_on_blur("main"));
    }

    #[test]
    fn closing_hides_nimble_s_windows() {
        assert!(hides_on_close("main"));
        assert!(hides_on_close("overlay"));
        assert!(!hides_on_close("settings"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_login_marker_is_for_manager_startup_and_is_not_a_second_launch_action() {
        let marked = ["nimble".into(), login_item::ARG.into()];
        assert!(has_login_item_marker(&marked));
        assert!(!opens_leader(&marked));
        assert!(!has_login_item_marker(&["nimble".into()]));
        assert!(!has_login_item_marker(&[login_item::ARG.into()]));
    }

    #[test]
    fn start_at_login_is_never_turned_on_at_startup() {
        let source = include_str!("lib.rs");
        assert!(!source.contains(".enable()"));
    }
}
