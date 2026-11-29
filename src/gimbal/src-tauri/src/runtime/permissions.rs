//! The system permissions Gimbal needs on macOS, where window placement
//! needs Accessibility and native leader keys need Input Monitoring. Other
//! platforms need neither.

use serde::{Deserialize, Serialize};

/// Whether a permission is granted.
///
/// Mirrors `PermissionState` in `src/runtime/types.ts`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PermissionState {
    Allowed,
    Needed,
    /// This platform does not ask for it.
    NotNeeded,
}

/// The permissions Settings shows.
///
/// Mirrors `Permissions` in `src/runtime/types.ts`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Permissions {
    pub accessibility: PermissionState,
    pub input_monitoring: PermissionState,
}

/// A permission the page can ask the system to grant.
///
/// Mirrored by `PermissionName` in `src/runtime/types.ts`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Permission {
    Accessibility,
    InputMonitoring,
}

/// Refused where the platform has no permission to grant.
pub const NOTHING_TO_ALLOW: &str = "Nothing to allow here.";

/// The System Settings pane that grants `which`.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn settings_url(which: Permission) -> &'static str {
    match which {
        Permission::Accessibility => {
            "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility"
        }
        Permission::InputMonitoring => {
            "x-apple.systempreferences:com.apple.preference.security?Privacy_ListenEvent"
        }
    }
}

fn state(granted: bool) -> PermissionState {
    if granted {
        PermissionState::Allowed
    } else {
        PermissionState::Needed
    }
}

/// Reads both permissions without prompting.
pub fn current() -> Permissions {
    #[cfg(target_os = "macos")]
    {
        Permissions {
            accessibility: state(macos::accessibility()),
            input_monitoring: macos::input_monitoring().map_or(PermissionState::NotNeeded, state),
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = state;
        Permissions {
            accessibility: PermissionState::NotNeeded,
            input_monitoring: PermissionState::NotNeeded,
        }
    }
}

/// Asks macOS for `which` where its API can prompt, then opens the System
/// Settings pane that grants it. Both are local: the pane's URL is handed
/// to `open`, not to the network.
pub fn request(which: Permission) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        use super::action::{Platform, Target};
        use super::executor::{Launcher, SystemLauncher, opener};

        match which {
            Permission::Accessibility => macos::prompt_accessibility(),
            Permission::InputMonitoring => macos::prompt_input_monitoring(),
        }
        let target = Target::Url {
            url: settings_url(which).into(),
        };
        let (program, args) =
            opener(Platform::Macos, &target).ok_or("System Settings could not be opened.")?;
        SystemLauncher.spawn_detached(&program, &args)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = which;
        Err(NOTHING_TO_ALLOW.into())
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use std::ffi::{CStr, c_char, c_void};

    use core_foundation::{
        base::TCFType,
        boolean::CFBoolean,
        dictionary::{CFDictionary, CFDictionaryRef},
        string::{CFString, CFStringRef},
    };

    #[link(name = "ApplicationServices", kind = "framework")]
    unsafe extern "C" {
        fn AXIsProcessTrusted() -> bool;
        fn AXIsProcessTrustedWithOptions(options: CFDictionaryRef) -> bool;
        static kAXTrustedCheckOptionPrompt: CFStringRef;
    }

    unsafe extern "C" {
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    }

    /// `RTLD_DEFAULT`: search every image already loaded.
    const DEFAULT: *mut c_void = -2isize as *mut c_void;

    pub(super) fn accessibility() -> bool {
        // SAFETY: Reads this process's permission without prompting.
        unsafe { AXIsProcessTrusted() }
    }

    pub(super) fn prompt_accessibility() {
        // SAFETY: The key is Apple's constant and the dictionary lives for
        // the call. The result is read again by `accessibility` later.
        unsafe {
            let key = CFString::wrap_under_get_rule(kAXTrustedCheckOptionPrompt);
            let options = CFDictionary::from_CFType_pairs(&[(key, CFBoolean::true_value())]);
            AXIsProcessTrustedWithOptions(options.as_concrete_TypeRef());
        }
    }

    /// Looks up a CoreGraphics `() -> bool` function added in macOS 10.15,
    /// so older systems, which have no Input Monitoring, still start.
    fn listen_function(name: &CStr) -> Option<unsafe extern "C" fn() -> bool> {
        // SAFETY: dlsym only reads the nul-terminated name.
        let symbol = unsafe { dlsym(DEFAULT, name.as_ptr()) };
        if symbol.is_null() {
            return None;
        }
        // SAFETY: Both functions are declared `bool f(void)` by CoreGraphics.
        Some(unsafe { std::mem::transmute::<*mut c_void, unsafe extern "C" fn() -> bool>(symbol) })
    }

    /// Whether Input Monitoring is granted, or `None` before macOS 10.15.
    pub(super) fn input_monitoring() -> Option<bool> {
        let preflight = listen_function(c"CGPreflightListenEventAccess")?;
        // SAFETY: Reads this process's permission without prompting.
        Some(unsafe { preflight() })
    }

    pub(super) fn prompt_input_monitoring() {
        if let Some(request) = listen_function(c"CGRequestListenEventAccess") {
            // SAFETY: Asks once for access; macOS shows its own prompt.
            unsafe { request() };
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn permissions_use_the_page_s_names() {
        let permissions = Permissions {
            accessibility: PermissionState::Allowed,
            input_monitoring: PermissionState::NotNeeded,
        };
        assert_eq!(
            serde_json::to_value(permissions).unwrap(),
            json!({ "accessibility": "allowed", "inputMonitoring": "notNeeded" })
        );
        assert_eq!(
            serde_json::from_value::<Permission>(json!("inputMonitoring")).unwrap(),
            Permission::InputMonitoring
        );
        assert!(serde_json::from_value::<Permission>(json!("camera")).is_err());
        assert!(settings_url(Permission::Accessibility).ends_with("Privacy_Accessibility"));
        assert!(settings_url(Permission::InputMonitoring).ends_with("Privacy_ListenEvent"));
        assert_eq!(state(false), PermissionState::Needed);
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn other_platforms_need_nothing() {
        assert_eq!(
            current(),
            Permissions {
                accessibility: PermissionState::NotNeeded,
                input_monitoring: PermissionState::NotNeeded,
            }
        );
        assert_eq!(
            request(Permission::Accessibility),
            Err(NOTHING_TO_ALLOW.into())
        );
    }
}
