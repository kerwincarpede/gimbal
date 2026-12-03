//! AppKit supplies visible display frames; Accessibility places app windows.

use std::{
    ffi::c_void,
    ptr,
    sync::mpsc,
    time::{Duration, Instant},
};

use core_foundation::{
    array::CFArray,
    base::{CFType, CFTypeID, CFTypeRef, TCFType},
    boolean::CFBoolean,
    string::{CFString, CFStringRef},
    uuid::{CFUUID, CFUUIDCreateString, CFUUIDRef},
};
use core_graphics::geometry::{CGPoint, CGSize};
use objc2::{MainThreadMarker, rc::autoreleasepool};
use objc2_app_kit::{
    NSApplicationActivationOptions, NSApplicationActivationPolicy, NSRunningApplication, NSScreen,
    NSWorkspace,
};
use objc2_foundation::{NSNumber, NSString};
use tauri::AppHandle;

use crate::runtime::action::AppId;

use super::{Display, Rect, RunningApp, Window, WindowAccess};

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn AXUIElementCreateApplication(pid: i32) -> CFTypeRef;
    fn AXUIElementGetTypeID() -> CFTypeID;
    fn AXUIElementSetMessagingTimeout(element: CFTypeRef, seconds: f32) -> i32;
    fn AXUIElementCopyAttributeValue(
        element: CFTypeRef,
        attribute: CFStringRef,
        value: *mut CFTypeRef,
    ) -> i32;
    fn AXUIElementSetAttributeValue(
        element: CFTypeRef,
        attribute: CFStringRef,
        value: CFTypeRef,
    ) -> i32;
    fn AXUIElementPerformAction(element: CFTypeRef, action: CFStringRef) -> i32;
    fn AXUIElementIsAttributeSettable(
        element: CFTypeRef,
        attribute: CFStringRef,
        settable: *mut u8,
    ) -> i32;
    fn AXValueCreate(kind: u32, value: *const c_void) -> CFTypeRef;
    fn AXValueGetTypeID() -> CFTypeID;
    fn AXValueGetValue(value: CFTypeRef, kind: u32, data: *mut c_void) -> bool;
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGDisplayCreateUUIDFromDisplayID(id: u32) -> CFUUIDRef;
}

const POSITION: u32 = 1;
const SIZE: u32 = 2;
const UNSUPPORTED_ATTRIBUTE: i32 = -25205;
const NO_VALUE: i32 = -25212;
const INVALID_ELEMENT: i32 = -25202;
const NO_GEOMETRY: &str = "This window does not expose its geometry through Accessibility.";
const UNSUPPORTED_GEOMETRY: &str = "macOS returned unsupported window geometry.";

const ACCESSIBILITY: &str =
    "Allow Nimble in System Settings → Privacy & Security → Accessibility, then try again.";

pub(in crate::workspace) struct Desktop(AppHandle);

impl Desktop {
    pub(in crate::workspace) fn open(app: &AppHandle) -> Result<Self, String> {
        Ok(Self(app.clone()))
    }

    pub(in crate::workspace) fn check_access(&self) -> Result<(), String> {
        // SAFETY: Reads this process's permission without prompting.
        if unsafe { AXIsProcessTrusted() } {
            Ok(())
        } else {
            Err(ACCESSIBILITY.into())
        }
    }

    /// The regular apps running now: those with a Dock icon and a bundle ID.
    pub(in crate::workspace) fn running_apps(&self) -> Vec<RunningApp> {
        autoreleasepool(|_| {
            NSWorkspace::sharedWorkspace()
                .runningApplications()
                .iter()
                .filter(|app| {
                    app.activationPolicy() == NSApplicationActivationPolicy::Regular
                        && !app.isTerminated()
                        && app.processIdentifier() > 0
                        && app.processIdentifier() as u32 != std::process::id()
                })
                .filter_map(|app| {
                    let id = app.bundleIdentifier()?.to_string();
                    let name = app
                        .localizedName()
                        .map(|name| name.to_string())
                        .unwrap_or_else(|| id.clone());
                    Some(RunningApp {
                        app: AppId::BundleId { id },
                        name,
                    })
                })
                .collect()
        })
    }

    /// Names a window a capture lists: a standard window that is not
    /// minimised. Sheets, panels and other subroles are left out.
    pub(in crate::workspace) fn window_key(
        &self,
        (window, _, _): &(CFType, i32, String),
    ) -> Option<String> {
        let subrole = string(window, "AXSubrole").ok()?;
        if subrole.is_some_and(|subrole| subrole != "AXStandardWindow") {
            return None;
        }
        let minimized = attribute(window, "AXMinimized")
            .ok()?
            .and_then(|value| value.downcast::<CFBoolean>());
        if minimized.is_some_and(bool::from) {
            return None;
        }
        Some(format!("{:p}", window.as_CFTypeRef()))
    }

    pub(in crate::workspace) fn displays(&self) -> Result<Vec<Display>, String> {
        let (send, receive) = mpsc::sync_channel(1);
        self.0
            .run_on_main_thread(move || {
                let _ = send.send(displays_on_main());
            })
            .map_err(|error| format!("Could not ask AppKit for display work areas. {error}"))?;
        receive
            .recv_timeout(Duration::from_secs(2))
            .map_err(|_| "AppKit did not return the display work areas.".to_owned())?
    }
}

/// The window server's number for an AppKit display on this connection.
pub(crate) fn screen_number(screen: &NSScreen) -> Option<u32> {
    Some(
        screen
            .deviceDescription()
            .objectForKey(&NSString::from_str("NSScreenNumber"))?
            .downcast::<NSNumber>()
            .ok()?
            .unsignedIntValue(),
    )
}

/// The stable identifier the window manager uses for this display.
pub(crate) fn display_uuid(raw_id: u32) -> Option<String> {
    // SAFETY: Both CF functions return owned references when successful.
    unsafe {
        let uuid = CGDisplayCreateUUIDFromDisplayID(raw_id);
        if uuid.is_null() {
            return None;
        }
        let uuid = CFUUID::wrap_under_create_rule(uuid);
        let id = CFUUIDCreateString(ptr::null(), uuid.as_concrete_TypeRef());
        if id.is_null() {
            return None;
        }
        Some(CFString::wrap_under_create_rule(id).to_string())
    }
}

fn displays_on_main() -> Result<Vec<Display>, String> {
    let marker = MainThreadMarker::new().ok_or("Display work areas need the macOS main thread.")?;
    let screens = NSScreen::screens(marker);
    let primary = screens
        .firstObject()
        .ok_or("No macOS displays are available.")?;
    let desktop_top = primary.frame().size.height;
    let displays: Vec<Display> = screens
        .iter()
        .enumerate()
        .filter_map(|(index, screen)| {
            let raw_id = screen_number(&screen)?;
            let id = display_uuid(raw_id)?;
            let frame = screen.visibleFrame();
            // AppKit gives screen coordinates in points from the lower left.
            // AX uses points from the upper left of the primary display.
            let work_area = Rect::from_edges(
                frame.origin.x.ceil() as i32,
                (desktop_top - frame.origin.y - frame.size.height).ceil() as i32,
                (frame.origin.x + frame.size.width).floor() as i32,
                (desktop_top - frame.origin.y).floor() as i32,
            );
            Some(Display {
                id,
                name: screen.localizedName().to_string(),
                work_area,
                primary: index == 0,
                app_kit: Some((
                    index,
                    core_graphics::display::CGDisplay::new(raw_id).is_builtin(),
                )),
            })
        })
        .collect();
    if displays.is_empty() {
        return Err("No macOS display work areas could be read.".into());
    }
    Ok(displays)
}

fn ax_error(code: i32) -> String {
    if code == -25211 {
        return ACCESSIBILITY.into();
    }
    format!(
        "macOS Accessibility could not read or place the window (error {code}). Check the app's window controls."
    )
}

/// Whether a window read failed because that window alone cannot be listed.
fn skips_window(error: &str) -> bool {
    error == ax_error(INVALID_ELEMENT) || error == NO_GEOMETRY || error == UNSUPPORTED_GEOMETRY
}

fn attribute(element: &CFType, name: &str) -> Result<Option<CFType>, String> {
    let name = CFString::new(name);
    let mut value = ptr::null();
    // SAFETY: element is an Accessibility object; the API populates a live out pointer.
    let result = unsafe {
        AXUIElementCopyAttributeValue(
            element.as_CFTypeRef(),
            name.as_concrete_TypeRef(),
            &raw mut value,
        )
    };
    match result {
        0 if !value.is_null() => {
            // SAFETY: The non-null copy result is owned.
            Ok(Some(unsafe { CFType::wrap_under_create_rule(value) }))
        }
        0 | UNSUPPORTED_ATTRIBUTE | NO_VALUE => Ok(None),
        code => Err(ax_error(code)),
    }
}

fn string(element: &CFType, name: &str) -> Result<Option<String>, String> {
    Ok(attribute(element, name)?
        .and_then(|value| value.downcast::<CFString>())
        .map(|value| value.to_string()))
}

fn ax_geometry<T: Default>(element: &CFType, name: &str, kind: u32) -> Result<T, String> {
    let value = attribute(element, name)?.ok_or(NO_GEOMETRY)?;
    let mut data = T::default();
    // SAFETY: Calls pair the geometry kind with its corresponding CGPoint
    // or CGSize output. Only an AXValue may be passed to AXValueGetValue.
    if unsafe {
        value.type_of() == AXValueGetTypeID()
            && AXValueGetValue(value.as_CFTypeRef(), kind, (&raw mut data).cast())
    } {
        Ok(data)
    } else {
        Err(UNSUPPORTED_GEOMETRY.into())
    }
}

fn frame(element: &CFType) -> Result<Rect, String> {
    let position = ax_geometry::<CGPoint>(element, "AXPosition", POSITION)?;
    let size = ax_geometry::<CGSize>(element, "AXSize", SIZE)?;
    Ok(Rect {
        x: position.x.round() as i32,
        y: position.y.round() as i32,
        width: size.width.round() as i32,
        height: size.height.round() as i32,
    })
}

fn settable(element: &CFType, name: &str) -> Result<bool, String> {
    let attribute = CFString::new(name);
    let mut settable = 0u8;
    // SAFETY: The out pointer is a live byte, the Darwin Boolean representation.
    let result = unsafe {
        AXUIElementIsAttributeSettable(
            element.as_CFTypeRef(),
            attribute.as_concrete_TypeRef(),
            &raw mut settable,
        )
    };
    match result {
        0 => Ok(settable != 0),
        UNSUPPORTED_ATTRIBUTE => Ok(false),
        code => Err(ax_error(code)),
    }
}

fn set_geometry<T>(element: &CFType, name: &str, kind: u32, data: &T) -> Result<(), String> {
    let attribute = CFString::new(name);
    // SAFETY: Calls pair each kind with its matching live CGPoint or CGSize.
    let value = unsafe { AXValueCreate(kind, (data as *const T).cast()) };
    if value.is_null() {
        return Err("The requested window geometry could not be prepared.".into());
    }
    // SAFETY: AXValueCreate returned an owned value. The call borrows it.
    let result = unsafe {
        let value = CFType::wrap_under_create_rule(value);
        AXUIElementSetAttributeValue(
            element.as_CFTypeRef(),
            attribute.as_concrete_TypeRef(),
            value.as_CFTypeRef(),
        )
    };
    if result == 0 {
        Ok(())
    } else {
        Err(ax_error(result))
    }
}

impl WindowAccess for Desktop {
    fn capture_assignment(
        &self,
        (element, _, _): &Self::Handle,
    ) -> (super::CapturedAssignment, Option<Rect>) {
        let (assignment, logical) = crate::manager::capture_bench_window(element);
        let assignment = match assignment {
            Ok((desk, order)) => super::CapturedAssignment::Managed { desk, order },
            Err(reason) => super::CapturedAssignment::Skipped { reason },
        };
        let logical = logical.map(|frame| Rect {
            x: frame.x,
            y: frame.y,
            width: frame.width,
            height: frame.height,
        });
        (assignment, logical)
    }

    fn routes_desks(&self) -> bool {
        true
    }

    fn app_identity(&self, app: &AppId) -> super::WindowIdentity {
        app_identity(app)
    }

    fn window_identity(&self, (_, pid, _): &Self::Handle, _app: &AppId) -> super::WindowIdentity {
        autoreleasepool(|_| {
            let Some(running) = NSRunningApplication::runningApplicationWithProcessIdentifier(*pid)
            else {
                return super::WindowIdentity::default();
            };
            super::WindowIdentity {
                app: running
                    .bundleIdentifier()
                    .map(|id| AppId::BundleId { id: id.to_string() }),
                app_name: running.localizedName().map(|name| name.to_string()),
                wm_class: None,
            }
        })
    }

    fn desk_note(&self, desk: Option<&str>) -> Option<String> {
        desk.map(|desk| {
            format!("Workspace target '{desk}' is only used by Switch and Reapply bench.")
        })
    }

    fn send_to_desk(&self, (element, pid, _): &Self::Handle, desk: &str) -> Result<(), String> {
        crate::manager::send_bench_window(*pid, element.clone(), desk)
    }

    fn select_desk(&self, desk: &str) -> Result<(), String> {
        crate::manager::select_bench_desk(desk)
    }

    fn place_bench_frame(
        &self,
        window: &Self::Handle,
        app: &AppId,
        rect: Rect,
    ) -> Result<(), String> {
        crate::manager::place_bench_frame(window.1, window.0.clone(), || {
            self.place(window, app, rect)
        })
    }

    type Handle = (CFType, i32, String);

    fn windows(&self, app: &AppId) -> Result<Vec<Window<Self::Handle>>, String> {
        let AppId::BundleId { id } = app else {
            return Err("A macOS window needs a bundle ID.".into());
        };
        autoreleasepool(|_| {
            let apps = NSRunningApplication::runningApplicationsWithBundleIdentifier(
                &NSString::from_str(id),
            );
            let mut result = Vec::new();
            let deadline = Instant::now() + Duration::from_millis(750);
            for app in apps.iter() {
                let pid = app.processIdentifier();
                if pid <= 0 || pid as u32 == std::process::id() {
                    continue;
                }
                // SAFETY: The PID comes from NSRunningApplication. The create
                // returns an owned reference. Set a timeout for requests to it.
                let element = unsafe {
                    let element = AXUIElementCreateApplication(pid);
                    if element.is_null() {
                        continue;
                    }
                    let element = CFType::wrap_under_create_rule(element);
                    let status = AXUIElementSetMessagingTimeout(element.as_CFTypeRef(), 0.25);
                    if status != 0 {
                        return Err(ax_error(status));
                    }
                    element
                };
                let Some(windows) =
                    attribute(&element, "AXWindows")?.and_then(|value| value.downcast::<CFArray>())
                else {
                    continue;
                };
                for window in windows.get_all_values() {
                    if Instant::now() >= deadline {
                        return Err(
                            "macOS did not finish reading the application's windows in time."
                                .into(),
                        );
                    }
                    // SAFETY: The array keeps each non-null element alive.
                    let window = unsafe {
                        if window.is_null() {
                            continue;
                        }
                        let value = CFType::wrap_under_get_rule(window);
                        if value.type_of() != AXUIElementGetTypeID() {
                            continue;
                        }
                        value
                    };
                    // A window closing mid-listing fails its own reads
                    // (-25202), and one without geometry cannot be placed;
                    // skip those. Any other error, such as a busy app
                    // (-25204), fails the listing so an ambiguous match is
                    // never narrowed to one window.
                    let read = || -> Result<Option<(Rect, String)>, String> {
                        if string(&window, "AXRole")?
                            .as_deref()
                            .is_some_and(|role| role != "AXWindow")
                        {
                            return Ok(None);
                        }
                        let bounds = frame(&window)?;
                        let title = string(&window, "AXTitle")?.unwrap_or_default();
                        Ok(Some((bounds, title)))
                    };
                    let (bounds, title) = match read() {
                        Ok(Some(entry)) => entry,
                        Ok(None) => continue,
                        Err(error) if skips_window(&error) => continue,
                        Err(error) => return Err(error),
                    };
                    result.push(Window {
                        frame: bounds,
                        handle: (window, pid, title.clone()),
                        title,
                    });
                }
            }
            Ok(result)
        })
    }

    fn place(
        &self,
        (window, _, title): &Self::Handle,
        _: &AppId,
        rect: Rect,
    ) -> Result<(), String> {
        if string(window, "AXTitle")?.unwrap_or_default() != *title {
            return Err("The window changed before it could be moved.".into());
        }
        let minimized =
            attribute(window, "AXMinimized")?.and_then(|value| value.downcast::<CFBoolean>());
        let fullscreen =
            attribute(window, "AXFullScreen")?.and_then(|value| value.downcast::<CFBoolean>());
        if minimized.is_some_and(bool::from) || fullscreen.is_some_and(bool::from) {
            return Err(
                "Leave full screen or restore the minimised window, then activate the bench again."
                    .into(),
            );
        }
        if !settable(window, "AXPosition")? || !settable(window, "AXSize")? {
            return Err(
                "This app does not allow its window to be moved and resized through Accessibility."
                    .into(),
            );
        }
        let position = CGPoint::new(f64::from(rect.x), f64::from(rect.y));
        let size = CGSize::new(f64::from(rect.width), f64::from(rect.height));
        // Moving first puts the window under the target monitor's size limits.
        set_geometry(window, "AXPosition", POSITION, &position)?;
        set_geometry(window, "AXSize", SIZE, &size)?;
        set_geometry(window, "AXPosition", POSITION, &position)?;
        if frame(window)?.near(rect, 2) {
            Ok(())
        } else {
            Err(
                "The window did not accept the requested position or size. Check its minimum size."
                    .into(),
            )
        }
    }

    fn focus(&self, (window, pid, title): &Self::Handle, _: &AppId) -> Result<(), String> {
        if string(window, "AXTitle")?.unwrap_or_default() != *title {
            return Err("The window changed before it could be focused.".into());
        }
        autoreleasepool(|_| {
            let app = NSRunningApplication::runningApplicationWithProcessIdentifier(*pid)
                .ok_or("The application has closed.")?;
            // SAFETY: The AX element and CF arguments are alive throughout these calls.
            let raised = unsafe {
                AXUIElementSetAttributeValue(
                    window.as_CFTypeRef(),
                    CFString::new("AXMain").as_concrete_TypeRef(),
                    CFBoolean::true_value().as_CFTypeRef(),
                );
                AXUIElementPerformAction(
                    window.as_CFTypeRef(),
                    CFString::new("AXRaise").as_concrete_TypeRef(),
                )
            };
            if raised != 0 {
                return Err(ax_error(raised));
            }
            if !app.activateWithOptions(NSApplicationActivationOptions::empty()) {
                return Err("The application declined to focus this window.".into());
            }
            Ok(())
        })
    }
}

/// Read the frontmost bundle and the competing managers for this login.
pub(in crate::workspace) fn manager_apps() -> (Option<String>, Option<String>) {
    autoreleasepool(|_| {
        let workspace = NSWorkspace::sharedWorkspace();
        let focused = workspace
            .frontmostApplication()
            .and_then(|app| app.bundleIdentifier())
            .map(|id| id.to_string());
        let aerospace = workspace.runningApplications().iter().any(|app| {
            app.bundleIdentifier()
                .is_some_and(|id| id.to_string() == "bobko.aerospace")
        });
        let conflict = if aerospace {
            Some("AeroSpace".into())
        } else {
            let uid = unsafe { libc::geteuid() }.to_string();
            match std::process::Command::new("/usr/bin/pgrep")
                .args(["-u", &uid, "-x", "yabai"])
                .output()
            {
                Ok(result) if result.status.success() => Some("yabai".into()),
                Ok(result) if result.status.code() == Some(1) => None,
                _ => Some("Cannot determine whether yabai is running".into()),
            }
        };
        (focused, conflict)
    })
}

/// An app's name from its bundle ID, running or installed, for matching
/// `appName` exclusion rules. Needs no Accessibility permission.
pub(super) fn app_identity(app: &AppId) -> super::WindowIdentity {
    let AppId::BundleId { id } = app else {
        return super::WindowIdentity::default();
    };
    autoreleasepool(|_| {
        let query = NSString::from_str(id);
        let running_name = NSRunningApplication::runningApplicationsWithBundleIdentifier(&query)
            .iter()
            .find_map(|entry| entry.localizedName().map(|name| name.to_string()));
        let app_name = running_name.or_else(|| {
            let url =
                NSWorkspace::sharedWorkspace().URLForApplicationWithBundleIdentifier(&query)?;
            let path = url.path()?.to_string();
            crate::workspace::apps::bundle_name(std::path::Path::new(&path))
        });
        super::WindowIdentity {
            app: Some(app.clone()),
            app_name,
            wm_class: None,
        }
    })
}

/// The app whose window is frontmost among other apps' ordinary windows on
/// screen, from the window server's front-to-back list: the app used last
/// before Nimble, as its name and bundle ID. Nimble's own windows and apps
/// without a bundle ID give way to the next window.
pub(in crate::workspace) fn last_app() -> Option<(String, String)> {
    use core_foundation::{dictionary::CFDictionary, number::CFNumber};
    use core_graphics::window::{
        copy_window_info, kCGNullWindowID, kCGWindowLayer, kCGWindowListExcludeDesktopElements,
        kCGWindowListOptionOnScreenOnly, kCGWindowOwnerPID,
    };
    let own = i64::from(std::process::id());
    let list = copy_window_info(
        kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements,
        kCGNullWindowID,
    )?;
    // SAFETY: The window-list keys are constant CF strings.
    let (owner, layer) = unsafe {
        (
            CFString::wrap_under_get_rule(kCGWindowOwnerPID),
            CFString::wrap_under_get_rule(kCGWindowLayer),
        )
    };
    let mut seen = Vec::new();
    for item in list.get_all_values() {
        if item.is_null() {
            continue;
        }
        // SAFETY: Each item of the window list is a live CFDictionary.
        let info: CFDictionary<CFString, CFType> =
            unsafe { CFDictionary::wrap_under_get_rule(item.cast()) };
        let int = |key: &CFString| {
            info.find(key)
                .and_then(|value| value.downcast::<CFNumber>())
                .and_then(|value| value.to_i64())
        };
        let Some(pid) = int(&owner) else { continue };
        if int(&layer) != Some(0) || pid == own || seen.contains(&pid) {
            continue;
        }
        seen.push(pid);
        let Ok(pid) = i32::try_from(pid) else {
            continue;
        };
        let found = autoreleasepool(|_| {
            let app = NSRunningApplication::runningApplicationWithProcessIdentifier(pid)?;
            let id = app.bundleIdentifier()?.to_string();
            let name = app
                .localizedName()
                .map_or_else(|| id.clone(), |name| name.to_string());
            Some((name, id))
        });
        if found.is_some() {
            return found;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_only_closed_or_geometry_less_windows() {
        assert!(skips_window(&ax_error(INVALID_ELEMENT)));
        assert!(skips_window(NO_GEOMETRY));
        assert!(skips_window(UNSUPPORTED_GEOMETRY));
        assert!(!skips_window(&ax_error(-25204)));
        assert!(!skips_window(&ax_error(-25211)));
        assert!(!skips_window(
            "macOS did not finish reading the application's windows in time."
        ));
    }
}
