//! Local, platform-specific checks for an exact configured app identity,
//! and the list of apps a user can launch on this computer.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::runtime::action::AppId;

#[cfg(target_os = "linux")]
pub(in crate::workspace) mod linux;
#[cfg(target_os = "macos")]
pub(in crate::workspace) mod macos;
#[cfg(target_os = "windows")]
pub(in crate::workspace) mod windows;

/// The most app IDs one lookup request may ask about.
pub(super) const MAX_CHECKS: usize = 1000;

/// An app a user can launch, with the ID this platform launches it by.
///
/// Mirrors `InstalledApp` in `src/workspace/api.ts`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(in crate::workspace) struct InstalledApp {
    pub(in crate::workspace) name: String,
    pub(in crate::workspace) app: AppId,
}

/// The apps installed on this computer, sorted by name. Reading them never
/// fails: whatever could not be read is left out.
pub(super) fn installed() -> Vec<InstalledApp> {
    #[cfg(target_os = "linux")]
    let found = linux::installed();
    #[cfg(target_os = "macos")]
    let found = macos::installed();
    #[cfg(target_os = "windows")]
    let found = windows::installed();
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    let found = Vec::new();
    sorted(found)
}

/// Whether each app ID resolves to an installed app here, in the same order.
/// An ID of a kind this platform does not launch is never installed.
pub(super) fn check(apps: &[AppId]) -> Vec<bool> {
    #[cfg(target_os = "linux")]
    let found = linux::check(apps);
    #[cfg(target_os = "macos")]
    let found = macos::check(apps);
    #[cfg(target_os = "windows")]
    let found = windows::check(apps);
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    let found = vec![false; apps.len()];
    found
}

/// The names of registered macOS bundles, with a miss for each unknown ID.
pub(super) fn bundle_names(bundle_ids: &[String]) -> Vec<Option<String>> {
    #[cfg(target_os = "macos")]
    let found = macos::bundle_names(bundle_ids);
    #[cfg(not(target_os = "macos"))]
    let found = vec![None; bundle_ids.len()];
    found
}

/// Sorts apps by name, ignoring case, and keeps the first of each identity,
/// so one app reached by several shortcuts or entries is listed once.
pub(super) fn sorted(mut apps: Vec<InstalledApp>) -> Vec<InstalledApp> {
    apps.retain(|app| !app.name.trim().is_empty());
    for app in &mut apps {
        app.name = app.name.trim().to_owned();
    }
    apps.sort_by(|left, right| {
        left.name
            .to_lowercase()
            .cmp(&right.name.to_lowercase())
            .then_with(|| left.name.cmp(&right.name))
    });
    let mut seen = HashSet::new();
    apps.retain(|app| seen.insert(identity_key(&app.app)));
    apps
}

/// A key equal for two IDs exactly when [`same_identity`] holds for them.
pub(super) fn identity_key(app: &AppId) -> String {
    match app {
        AppId::DesktopId { id } => format!("desktop:{}", desktop_id(id)),
        AppId::Exe { path } => format!("exe:{}", path.replace('/', "\\").to_lowercase()),
        AppId::Aumid { id } => format!("aumid:{id}"),
        AppId::BundleId { id } => format!("bundle:{id}"),
    }
}

/// Whether an app's name says it is an uninstaller, readme or other helper
/// rather than an app a user would start a workspace with.
#[cfg_attr(target_os = "linux", allow(dead_code))]
pub(super) fn is_helper(name: &str) -> bool {
    let name = name.to_lowercase();
    [
        "uninstall",
        "readme",
        "release notes",
        "help",
        "documentation",
    ]
    .iter()
    .any(|word| name.contains(word))
}

pub(super) fn is_running(app: &AppId) -> bool {
    match app {
        #[cfg(target_os = "macos")]
        AppId::BundleId { id } => {
            use objc2::rc::autoreleasepool;
            use objc2_app_kit::NSRunningApplication;
            use objc2_foundation::NSString;

            autoreleasepool(|_| {
                !NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str(
                    id,
                ))
                .is_empty()
            })
        }
        #[cfg(target_os = "windows")]
        AppId::Exe { .. } | AppId::Aumid { .. } => windows::is_running(app),
        #[cfg(target_os = "linux")]
        AppId::DesktopId { id } => linux::is_running(desktop_id(id)),
        _ => false,
    }
}

pub(super) fn same_identity(left: &AppId, right: &AppId) -> bool {
    match (left, right) {
        (AppId::DesktopId { id: left }, AppId::DesktopId { id: right }) => {
            desktop_id(left) == desktop_id(right)
        }
        #[cfg(target_os = "windows")]
        (AppId::Exe { path: left }, AppId::Exe { path: right }) => windows::same_path(left, right),
        _ => left == right,
    }
}

fn desktop_id(value: &str) -> &str {
    value.strip_suffix(".desktop").unwrap_or(value)
}

/// The `.app` bundles directly in each folder or one folder further down,
/// such as `/Applications/Utilities`. Bundles are not searched inside.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(super) fn app_bundles(folders: &[PathBuf]) -> Vec<PathBuf> {
    fn scan(folder: &Path, nested: bool, found: &mut Vec<PathBuf>) {
        let Ok(entries) = fs::read_dir(folder) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let hidden = entry.file_name().to_string_lossy().starts_with('.');
            if hidden || !path.is_dir() {
                continue;
            }
            if path.extension().is_some_and(|extension| extension == "app") {
                found.push(path);
            } else if !nested {
                scan(&path, true, found);
            }
        }
    }
    let mut found = Vec::new();
    for folder in folders {
        scan(folder, false, &mut found);
    }
    found
}

/// The name Finder shows for a bundle: its file name without `.app`.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(super) fn bundle_name(path: &Path) -> Option<String> {
    path.file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .filter(|name| !name.trim().is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str, app: AppId) -> InstalledApp {
        InstalledApp {
            name: name.into(),
            app,
        }
    }

    fn desktop(id: &str) -> AppId {
        AppId::DesktopId { id: id.into() }
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn bundle_name_lookup_returns_a_miss_for_each_id_on_other_platforms() {
        assert_eq!(
            bundle_names(&["com.apple.finder".to_owned(), "com.test.unknown".to_owned()]),
            [None, None]
        );
    }

    #[test]
    fn installed_apps_sort_by_name_and_list_each_identity_once() {
        let apps = sorted(vec![
            app("zoom", desktop("us.zoom.Zoom")),
            app(" Files ", desktop("org.gnome.Nautilus")),
            app("Firefox", desktop("firefox.desktop")),
            app("Firefox Web Browser", desktop("firefox")),
            app("", desktop("blank")),
            app("editor", desktop("org.example.Editor")),
        ]);
        let names: Vec<&str> = apps.iter().map(|app| app.name.as_str()).collect();
        assert_eq!(names, ["editor", "Files", "Firefox", "zoom"]);
    }

    #[test]
    fn identity_keys_follow_same_identity() {
        assert_eq!(
            identity_key(&desktop("a.desktop")),
            identity_key(&desktop("a"))
        );
        assert_eq!(
            identity_key(&AppId::Exe {
                path: "C:/Apps/Tool.EXE".into()
            }),
            identity_key(&AppId::Exe {
                path: "c:\\apps\\tool.exe".into()
            })
        );
        assert_ne!(
            identity_key(&AppId::Aumid { id: "a".into() }),
            identity_key(&AppId::BundleId { id: "a".into() })
        );
    }

    #[test]
    fn app_bundles_are_found_one_folder_deep_and_not_inside_bundles() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path();
        for path in [
            "Safari.app/Contents/MacOS",
            "Utilities/Terminal.app/Contents",
            "Vendor/Suite/Deep.app",
            "Outer.app/Contents/Helpers/Inner.app",
            ".Hidden.app",
        ] {
            fs::create_dir_all(folder.join(path)).unwrap();
        }
        fs::write(folder.join("Notes.app"), "not a bundle").unwrap();
        let mut names: Vec<String> = app_bundles(&[folder.to_path_buf(), folder.join("missing")])
            .iter()
            .filter_map(|path| bundle_name(path))
            .collect();
        names.sort();
        assert_eq!(names, ["Outer", "Safari", "Terminal"]);
    }

    #[test]
    fn helpers_are_recognised_by_name() {
        assert!(is_helper("Uninstall Zoom"));
        assert!(is_helper("Python 3.12 Documentation"));
        assert!(is_helper("Readme"));
        assert!(!is_helper("Visual Studio Code"));
        assert!(!is_helper("Slack"));
    }
}
