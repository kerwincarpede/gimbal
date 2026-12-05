use serde::Serialize;
use tauri::Manager;

pub mod appearance;
pub mod background;
mod bar;
pub mod dropzone;
pub mod highlight;
pub mod leader;
pub mod main_window;
pub mod manager;
pub mod runtime;
pub mod tiling;
mod update;
pub mod workspace;

/// The app's name and version, for the window footer.
///
/// Mirrored by `AppInfo` in `src/app/api.ts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AppInfo {
    pub name: String,
    pub version: String,
}

/// Nimble's name and the version this binary was built as, so the page shows
/// the version that is actually running. Not `pub`: a public command at the
/// crate root clashes with the macros `#[tauri::command]` exports (E0255).
#[tauri::command]
fn app_info(app: tauri::AppHandle) -> AppInfo {
    AppInfo {
        name: "Nimble".into(),
        version: app_version(app.package_info()),
    }
}

/// The version this build is: `tauri.conf.json`'s, which a release stamps
/// and the updater compares. `Cargo.toml`'s stays at its placeholder.
pub fn app_version(package: &tauri::PackageInfo) -> String {
    package.version.to_string()
}

/// Starts the app. Kept thin: each feature lives in its own module and only
/// its commands are registered here.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // First, so a second launch reopens the running copy and exits.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            background::on_second_launch(app, &args);
        }))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(background::autostart_plugin())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(leader::shortcut::on_shortcut)
                .build(),
        )
        .manage(update::PendingUpdate::default())
        .manage(leader::LeaderState::default())
        .manage(background::BackgroundState::default())
        .setup(|app| {
            let paths = app.path();
            app.manage(runtime::RuntimeState::open(
                paths.app_config_dir()?,
                paths.app_data_dir()?,
                paths.app_local_data_dir()?,
            ));
            appearance::start(app.handle());
            runtime::start_watch(app.handle());
            let args: Vec<String> = std::env::args().collect();
            bar::start(app.handle());
            manager::start(app.handle().clone(), &args);
            background::start(app.handle());
            leader::start(app.handle());
            highlight::start(app.handle());
            background::on_first_launch(app.handle(), &args);
            Ok(())
        })
        .on_window_event(|window, event| {
            background::on_window_event(window, event);
            bar::on_window_event(window, event);
        })
        .invoke_handler(tauri::generate_handler![
            app_info,
            bar::settings::bar_settings,
            bar::bar_state,
            bar::bar_wing_update,
            bar::glass::bar_glass_update,
            bar::system::system_reading,
            bar::system::open_activity_monitor,
            bar::ai_usage::ai_usage,
            bar::ai_usage::ai_usage_refresh,
            bar::device::device_reading,
            bar::device::set_display_awake,
            bar::device::set_volume,
            bar::device::set_muted,
            bar::device::audio_outputs,
            bar::device::set_audio_output,
            bar::device::battery_health,
            bar::device::battery_history,
            bar::panels::bar_panel_open,
            bar::panels::bar_panel_close,
            bar::panels::bar_panel_fit,
            bar::bar_close,
            bar::bar_release,
            bar::bar_focus_pass,
            bar::bar_open_workspaces,
            bar::bar_open_page,
            appearance::text_scale,
            appearance::set_text_scale,
            appearance::step_text_scale,
            appearance::theme,
            appearance::set_theme,
            update::fake_update,
            update::check_update,
            update::install_update,
            update::update_channel,
            update::set_update_channel,
            runtime::runtime_request,
            leader::leader_request,
            workspace::workspace_request,
            manager::editor::live_workspace_request,
            highlight::highlight_request,
            dropzone::dropzone_state,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Nimble")
        .run(|app, event| {
            // Clicking the Dock icon reopens the main window on macOS.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = event {
                background::reopen(app);
            }
            match event {
                tauri::RunEvent::ExitRequested { code, api, .. } => {
                    manager::recover_before_exit(app, code, &api);
                }
                tauri::RunEvent::Exit => {
                    bar::device::shutdown(app);
                    // Give Caps Lock back before Nimble goes.
                    leader::hyper::restore(app);
                    // Give windows their own borders back.
                    highlight::stop();
                }
                _ => {}
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn package(version: &str) -> tauri::PackageInfo {
        tauri::PackageInfo {
            name: "Nimble".into(),
            version: version.parse().unwrap(),
            authors: "",
            description: "",
            crate_name: "nimble",
        }
    }

    #[test]
    fn the_version_is_the_one_a_release_stamps_not_the_crate_s() {
        assert_eq!(app_version(&package("0.7.3")), "0.7.3");
        assert_eq!(app_version(&package("1.0.0-rc.1")), "1.0.0-rc.1");
    }

    #[test]
    fn app_info_serialises_as_the_page_expects() {
        let info = AppInfo {
            name: "Nimble".into(),
            version: app_version(&package("0.7.3")),
        };
        assert_eq!(
            serde_json::to_value(info).unwrap(),
            serde_json::json!({ "name": "Nimble", "version": "0.7.3" })
        );
    }
}
