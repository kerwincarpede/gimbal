//! Local, platform-specific checks for an exact configured app identity.

use crate::runtime::action::AppId;

#[cfg(target_os = "linux")]
pub(in crate::workspace) mod linux;
#[cfg(target_os = "windows")]
pub(in crate::workspace) mod windows;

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
