use serde::Serialize;

mod update;

/// The app's name and version, for the window footer.
///
/// Mirrored by `AppInfo` in `src/app/api.ts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AppInfo {
    pub name: String,
    pub version: String,
}

/// Gimbal's name and the version this binary was built as, so the page shows
/// the version that is actually running. Not `pub`: a public command at the
/// crate root clashes with the macros `#[tauri::command]` exports (E0255).
#[tauri::command]
fn app_info(app: tauri::AppHandle) -> AppInfo {
    AppInfo {
        name: "Gimbal".into(),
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
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .manage(update::PendingUpdate::default())
        .invoke_handler(tauri::generate_handler![
            app_info,
            update::fake_update,
            update::check_update,
            update::install_update,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Gimbal");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn package(version: &str) -> tauri::PackageInfo {
        tauri::PackageInfo {
            name: "Gimbal".into(),
            version: version.parse().unwrap(),
            authors: "",
            description: "",
            crate_name: "gimbal",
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
            name: "Gimbal".into(),
            version: app_version(&package("0.7.3")),
        };
        assert_eq!(
            serde_json::to_value(info).unwrap(),
            serde_json::json!({ "name": "Gimbal", "version": "0.7.3" })
        );
    }
}
