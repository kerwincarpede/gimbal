//! Lists macOS app bundles and resolves bundle IDs through Launch Services.

use std::{env, path::PathBuf};

use objc2::rc::autoreleasepool;
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSBundle, NSString};

use crate::runtime::action::AppId;

use super::{InstalledApp, app_bundles, bundle_name, is_helper};

/// The folders apps are installed in, searched one folder deep so
/// `Utilities` and vendor folders are included.
fn search_folders() -> Vec<PathBuf> {
    let mut folders = vec![
        PathBuf::from("/Applications"),
        PathBuf::from("/System/Applications"),
    ];
    if let Some(home) = env::var_os("HOME") {
        folders.push(PathBuf::from(home).join("Applications"));
    }
    folders
}

/// The app bundles in the usual folders that have a bundle ID, which
/// `open -b` launches.
pub(super) fn installed() -> Vec<InstalledApp> {
    app_bundles(&search_folders())
        .into_iter()
        .filter_map(|path| {
            let name = bundle_name(&path)?;
            if is_helper(&name) {
                return None;
            }
            let id = autoreleasepool(|_| {
                NSBundle::bundleWithPath(&NSString::from_str(path.to_str()?))?
                    .bundleIdentifier()
                    .map(|id| id.to_string())
            })?;
            Some(InstalledApp {
                name,
                app: AppId::BundleId { id },
            })
        })
        .collect()
}

/// Whether Launch Services knows an app for each bundle ID.
pub(super) fn check(apps: &[AppId]) -> Vec<bool> {
    autoreleasepool(|_| {
        let workspace = NSWorkspace::sharedWorkspace();
        apps.iter()
            .map(|app| match app {
                AppId::BundleId { id } if !id.trim().is_empty() => workspace
                    .URLForApplicationWithBundleIdentifier(&NSString::from_str(id))
                    .is_some(),
                _ => false,
            })
            .collect()
    })
}

/// The bundle names Launch Services can resolve, in request order.
pub(super) fn bundle_names(bundle_ids: &[String]) -> Vec<Option<String>> {
    autoreleasepool(|_| {
        let workspace = NSWorkspace::sharedWorkspace();
        bundle_ids
            .iter()
            .map(|id| {
                let id = id.trim();
                if id.is_empty() || id.contains('\0') {
                    return None;
                }
                let url =
                    workspace.URLForApplicationWithBundleIdentifier(&NSString::from_str(id))?;
                let path = url.path()?.to_string();
                bundle_name(std::path::Path::new(&path))
            })
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::bundle_names;

    #[test]
    fn resolves_finder_and_preserves_unknown_bundle_ids_as_misses() {
        let names = bundle_names(&[
            "com.apple.finder".to_owned(),
            "com.nimble.test.nonexistent-app-7ab10d5".to_owned(),
        ]);
        assert_eq!(names, [Some("Finder".to_owned()), None]);
    }
}
