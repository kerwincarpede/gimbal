//! Pressing an app's key while that app is already in front hides it, so
//! the app used before it comes back, as launchers such as Raycast do.

use crate::runtime::action::{Action, AppId, Platform, Target};

/// The app `action` opens on `platform`, when it opens an app.
pub fn app_of(action: &Action, platform: Platform) -> Option<&AppId> {
    match action.targets.for_platform(platform) {
        Target::App { app } => Some(app),
        _ => None,
    }
}

/// Hides the app `action` opens when that app is the frontmost one, and
/// says whether it did. Anything else, such as another app in front or a
/// platform that cannot hide apps, leaves the action to open as usual.
pub fn hide_if_frontmost(action: &Action, platform: Platform) -> bool {
    app_of(action, platform).is_some_and(hide_frontmost)
}

/// Whether two bundle IDs name the same app. Launch Services matches them
/// without regard to case.
pub fn same_bundle(left: &str, right: &str) -> bool {
    let (left, right) = (left.trim(), right.trim());
    !left.is_empty() && left.eq_ignore_ascii_case(right)
}

#[cfg(target_os = "macos")]
fn hide_frontmost(app: &AppId) -> bool {
    use objc2::rc::autoreleasepool;
    use objc2_app_kit::NSWorkspace;

    let AppId::BundleId { id } = app else {
        return false;
    };
    autoreleasepool(|_| {
        let Some(front) = NSWorkspace::sharedWorkspace().frontmostApplication() else {
            return false;
        };
        let Some(bundle) = front.bundleIdentifier() else {
            return false;
        };
        // Hiding the frontmost app hands focus to the app behind it.
        same_bundle(&bundle.to_string(), id) && front.hide()
    })
}

#[cfg(not(target_os = "macos"))]
fn hide_frontmost(_: &AppId) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::action::PlatformTargets;

    fn action(macos: Target) -> Action {
        Action {
            id: "a".into(),
            label: "A".into(),
            targets: PlatformTargets {
                windows: Target::Unavailable,
                macos,
                linux: Target::Unavailable,
            },
        }
    }

    #[test]
    fn finds_the_app_an_action_opens() {
        let app = AppId::BundleId {
            id: "com.example.App".into(),
        };
        let opens = action(Target::App { app: app.clone() });
        assert_eq!(app_of(&opens, Platform::Macos), Some(&app));
        assert_eq!(app_of(&opens, Platform::Linux), None);
        let folder = action(Target::Folder {
            path: "/tmp".into(),
        });
        assert_eq!(app_of(&folder, Platform::Macos), None);
        assert!(!hide_if_frontmost(&folder, Platform::Macos));
    }

    #[test]
    fn matches_bundle_ids_without_case() {
        assert!(same_bundle(
            "com.mitchellh.ghostty",
            "com.mitchellh.Ghostty"
        ));
        assert!(same_bundle(" com.a.b ", "com.a.b"));
        assert!(!same_bundle("com.a.b", "com.a.c"));
        assert!(!same_bundle("", ""));
    }
}
