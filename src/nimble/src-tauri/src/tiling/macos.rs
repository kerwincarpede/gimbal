//! Reads and moves visible windows through Accessibility.
//!
//! Each window gets a session-local ID by Accessibility element equality, so
//! windows that share a title stay distinct, and the ID survives while the
//! window is hidden or minimised. Every app and window element gets a short
//! messaging timeout and each read has an overall deadline, checked between
//! windows; an app that does not answer in time keeps its last known windows
//! instead of looking closed.
//! Only explicit commands change focus or press a close button.

use std::{
    collections::HashMap,
    ffi::c_void,
    ptr,
    time::{Duration, Instant},
};

use core_foundation::{
    array::CFArray,
    base::{CFType, CFTypeID, CFTypeRef, TCFType},
    boolean::CFBoolean,
    string::{CFString, CFStringRef},
};
use core_graphics::geometry::{CGPoint, CGSize};
use objc2::rc::autoreleasepool;
use objc2_app_kit::{NSApplicationActivationPolicy, NSWorkspace};

use super::{Desktop, Move, Observed, Rect, WindowId};

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXUIElementCreateSystemWide() -> CFTypeRef;
    fn AXUIElementPerformAction(element: CFTypeRef, action: CFStringRef) -> i32;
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
    fn AXUIElementIsAttributeSettable(
        element: CFTypeRef,
        attribute: CFStringRef,
        settable: *mut u8,
    ) -> i32;
    fn AXValueCreate(kind: u32, value: *const c_void) -> CFTypeRef;
    fn AXValueGetTypeID() -> CFTypeID;
    fn AXValueGetValue(value: CFTypeRef, kind: u32, data: *mut c_void) -> bool;
}

const POSITION: u32 = 1;
const SIZE: u32 = 2;
const API_DISABLED: i32 = -25211;
const INVALID_ELEMENT: i32 = -25202;
const CANNOT_COMPLETE: i32 = -25204;
/// The longest one app may take to answer one request.
const APP_TIMEOUT: f32 = 0.1;
/// The longest one full read may take.
const READ_TIME: Duration = Duration::from_millis(500);
const ACCESSIBILITY: &str = "Allow Nimble in System Settings → Privacy & Security → Accessibility.";

struct Known {
    pid: i32,
    element: CFType,
    id: WindowId,
}

/// The Accessibility desktop and its session-local window identities.
#[derive(Default)]
pub(super) struct AxDesktop {
    /// Every window seen while its app runs, including ones hidden or
    /// minimised now, so they keep their IDs.
    known: Vec<Known>,
    next: WindowId,
    /// Each app's windows at its last complete read.
    last: HashMap<i32, Vec<Observed>>,
}

// SAFETY: Accessibility elements are CF objects that may be used from any
// thread; the desktop is only used by the manager loop thread.
unsafe impl Send for AxDesktop {}

/// Bound each new element before its first IPC request.
fn set_timeout(element: &CFType) -> Result<(), String> {
    // SAFETY: Callers pass live AX elements obtained from AX create/copy APIs.
    let result = unsafe { AXUIElementSetMessagingTimeout(element.as_CFTypeRef(), APP_TIMEOUT) };
    (result == 0)
        .then_some(())
        .ok_or_else(|| format!("Could not set Accessibility timeout ({result})."))
}

fn attribute(element: &CFType, name: &str) -> Result<Option<CFType>, i32> {
    let name = CFString::new(name);
    let mut value = ptr::null();
    // SAFETY: element is an Accessibility object; the API fills a live out pointer.
    let result = unsafe {
        AXUIElementCopyAttributeValue(
            element.as_CFTypeRef(),
            name.as_concrete_TypeRef(),
            &raw mut value,
        )
    };
    match result {
        // SAFETY: A non-null copy result is owned.
        0 if !value.is_null() => Ok(Some(unsafe { CFType::wrap_under_create_rule(value) })),
        // Unsupported attribute or no value.
        0 | -25205 | -25212 => Ok(None),
        code => Err(code),
    }
}

fn string(element: &CFType, name: &str) -> Result<Option<String>, i32> {
    Ok(attribute(element, name)?
        .and_then(|value| value.downcast::<CFString>())
        .map(|value| value.to_string()))
}

fn flag(element: &CFType, name: &str) -> Result<bool, i32> {
    Ok(attribute(element, name)?
        .and_then(|value| value.downcast::<CFBoolean>())
        .is_some_and(bool::from))
}

fn geometry<T: Default>(element: &CFType, name: &str, kind: u32) -> Result<Option<T>, i32> {
    let Some(value) = attribute(element, name)? else {
        return Ok(None);
    };
    let mut data = T::default();
    // SAFETY: Each kind is paired with its CGPoint or CGSize output, and only
    // an AXValue is passed to AXValueGetValue.
    let read = unsafe {
        value.type_of() == AXValueGetTypeID()
            && AXValueGetValue(value.as_CFTypeRef(), kind, (&raw mut data).cast())
    };
    Ok(read.then_some(data))
}

fn settable(element: &CFType, name: &str) -> bool {
    let name = CFString::new(name);
    let mut settable = 0u8;
    // SAFETY: The out pointer is a live byte, the Darwin Boolean representation.
    let result = unsafe {
        AXUIElementIsAttributeSettable(
            element.as_CFTypeRef(),
            name.as_concrete_TypeRef(),
            &raw mut settable,
        )
    };
    result == 0 && settable != 0
}

fn set_geometry<T>(element: &CFType, name: &str, kind: u32, data: &T) -> i32 {
    let name = CFString::new(name);
    // SAFETY: Each kind is paired with its matching live CGPoint or CGSize.
    let value = unsafe { AXValueCreate(kind, (data as *const T).cast()) };
    if value.is_null() {
        return -1;
    }
    // SAFETY: AXValueCreate returned an owned value; the call borrows it.
    unsafe {
        let value = CFType::wrap_under_create_rule(value);
        AXUIElementSetAttributeValue(
            element.as_CFTypeRef(),
            name.as_concrete_TypeRef(),
            value.as_CFTypeRef(),
        )
    }
}

/// Whether a window can be tiled: a standard, visible, movable window.
/// Sheets, dialogs, panels, overlays and other subroles are left out.
fn eligible(window: &CFType) -> Result<Option<Rect>, i32> {
    if string(window, "AXRole")?.as_deref() != Some("AXWindow")
        || string(window, "AXSubrole")?.as_deref() != Some("AXStandardWindow")
        || flag(window, "AXMinimized")?
        || flag(window, "AXFullScreen")?
        || !settable(window, "AXPosition")
        || !settable(window, "AXSize")
    {
        return Ok(None);
    }
    let position = geometry::<CGPoint>(window, "AXPosition", POSITION)?;
    let size = geometry::<CGSize>(window, "AXSize", SIZE)?;
    Ok(position.zip(size).map(|(position, size)| Rect {
        x: position.x.round() as i32,
        y: position.y.round() as i32,
        width: size.width.round() as i32,
        height: size.height.round() as i32,
    }))
}

struct App {
    pid: i32,
    bundle_id: Option<String>,
    name: String,
    hidden: bool,
}

/// Regular apps that are running, other than Nimble.
fn running_apps() -> Vec<App> {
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
            .map(|app| {
                let bundle_id = app.bundleIdentifier().map(|id| id.to_string());
                App {
                    pid: app.processIdentifier(),
                    hidden: app.isHidden(),
                    name: app
                        .localizedName()
                        .map(|name| name.to_string())
                        .or_else(|| bundle_id.clone())
                        .unwrap_or_default(),
                    bundle_id,
                }
            })
            .collect()
    })
}

impl AxDesktop {
    fn identify(&mut self, pid: i32, element: CFType) -> WindowId {
        if let Some(known) = self
            .known
            .iter()
            .find(|known| known.pid == pid && known.element == element)
        {
            return known.id;
        }
        self.next += 1;
        self.known.push(Known {
            pid,
            element,
            id: self.next,
        });
        self.next
    }

    /// One app's eligible windows, or the error code that stopped the read.
    /// Stops with a timeout code once `deadline` passes.
    fn read_app(&mut self, app: &App, deadline: Instant) -> Result<Vec<Observed>, i32> {
        // SAFETY: The PID comes from NSRunningApplication. The create returns
        // an owned reference; the timeout bounds every request to it.
        let element = unsafe {
            let element = AXUIElementCreateApplication(app.pid);
            if element.is_null() {
                return Ok(Vec::new());
            }
            let element = CFType::wrap_under_create_rule(element);
            AXUIElementSetMessagingTimeout(element.as_CFTypeRef(), APP_TIMEOUT);
            element
        };
        let Some(windows) =
            attribute(&element, "AXWindows")?.and_then(|value| value.downcast::<CFArray>())
        else {
            return Ok(Vec::new());
        };
        let mut found = Vec::new();
        let mut identified = Vec::new();
        let mut listed = Vec::new();
        for window in windows.get_all_values() {
            if Instant::now() >= deadline {
                return Err(CANNOT_COMPLETE);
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
                // A timeout set on the app element does not reach its windows.
                AXUIElementSetMessagingTimeout(value.as_CFTypeRef(), APP_TIMEOUT);
                value
            };
            listed.push(window.clone());
            match eligible(&window) {
                Ok(Some(frame)) => identified.push((window, frame)),
                Ok(None) => {}
                // The window closed while it was read.
                Err(INVALID_ELEMENT) => {}
                Err(code) => return Err(code),
            }
        }
        // Forget windows of this app that are gone for good: no longer listed
        // and no longer valid. Minimised windows stay listed and are kept.
        self.known.retain(|known| {
            known.pid != app.pid
                || listed.contains(&known.element)
                || !matches!(attribute(&known.element, "AXRole"), Err(INVALID_ELEMENT))
        });
        for (window, frame) in identified {
            let id = self.identify(app.pid, window);
            found.push(Observed {
                id,
                bundle_id: app.bundle_id.clone(),
                app_name: app.name.clone(),
                frame,
            });
        }
        Ok(found)
    }
}

impl Desktop for AxDesktop {
    fn windows(&mut self) -> Result<Vec<Observed>, String> {
        // SAFETY: Reads this process's permission without prompting.
        if !unsafe { AXIsProcessTrusted() } {
            return Err(ACCESSIBILITY.into());
        }
        let deadline = Instant::now() + READ_TIME;
        let apps = running_apps();
        // Keep identities only for apps still running.
        self.known
            .retain(|known| apps.iter().any(|app| app.pid == known.pid));
        let mut last = HashMap::new();
        let mut out = Vec::new();
        for app in apps.iter().filter(|app| !app.hidden) {
            let read = if Instant::now() < deadline {
                self.read_app(app, deadline)
            } else {
                Err(CANNOT_COMPLETE)
            };
            let windows = match read {
                Ok(windows) => windows,
                Err(API_DISABLED) => return Err(ACCESSIBILITY.into()),
                // A slow or busy app keeps the windows it had.
                Err(_) => self.last.get(&app.pid).cloned().unwrap_or_default(),
            };
            out.extend(windows.iter().cloned());
            last.insert(app.pid, windows);
        }
        self.last = last;
        Ok(out)
    }

    fn focused(&self) -> Result<WindowId, String> {
        // SAFETY: Create returns an owned system-wide Accessibility element.
        let system = unsafe { CFType::wrap_under_create_rule(AXUIElementCreateSystemWide()) };
        set_timeout(&system)?;
        let app = attribute(&system, "AXFocusedApplication")
            .ok()
            .flatten()
            .ok_or("No focused application.")?;
        set_timeout(&app)?;
        let window = attribute(&app, "AXFocusedWindow")
            .ok()
            .flatten()
            .ok_or("No focused window.")?;
        self.known
            .iter()
            .find(|k| k.element == window)
            .map(|k| k.id)
            .ok_or_else(|| "Focus an eligible visible window first.".into())
    }
    fn focus(&self, id: WindowId) -> Result<(), String> {
        use objc2_app_kit::{NSApplicationActivationOptions, NSRunningApplication};
        let known = self
            .known
            .iter()
            .find(|k| k.id == id)
            .ok_or("Window closed.")?;
        let raised = autoreleasepool(|_| {
            let Some(app) =
                NSRunningApplication::runningApplicationWithProcessIdentifier(known.pid)
            else {
                return false;
            };
            if !app.activateWithOptions(NSApplicationActivationOptions::empty()) {
                return false;
            }
            // SAFETY: The borrowed element and action live through the call.
            unsafe {
                AXUIElementPerformAction(
                    known.element.as_CFTypeRef(),
                    CFString::new("AXRaise").as_concrete_TypeRef(),
                ) == 0
            }
        });
        raised
            .then_some(())
            .ok_or_else(|| "The app refused to focus this window.".into())
    }
    fn live_frame(&self, id: WindowId) -> Result<Rect, String> {
        let known = self
            .known
            .iter()
            .find(|k| k.id == id)
            .ok_or("Window closed.")?;
        let visible = autoreleasepool(|_| {
            objc2_app_kit::NSRunningApplication::runningApplicationWithProcessIdentifier(known.pid)
                .is_some_and(|app| !app.isHidden() && !app.isTerminated())
        });
        if !visible {
            return Err("Window is no longer visible.".into());
        }
        eligible(&known.element)
            .ok()
            .flatten()
            .ok_or("Could not confirm the window's current frame.".into())
    }
    fn close(&self, id: WindowId) -> Result<(), String> {
        let known = self
            .known
            .iter()
            .find(|k| k.id == id)
            .ok_or("Window closed.")?;
        let button = attribute(&known.element, "AXCloseButton")
            .ok()
            .flatten()
            .ok_or("Window has no close button.")?;
        set_timeout(&button)?;
        // SAFETY: The close button and action are live for the call.
        let result = unsafe {
            AXUIElementPerformAction(
                button.as_CFTypeRef(),
                CFString::new("AXPress").as_concrete_TypeRef(),
            )
        };
        (result == 0)
            .then_some(())
            .ok_or_else(|| "Window refused to close.".into())
    }
    fn apply(&mut self, moves: &[Move]) {
        for m in moves {
            let Some(known) = self.known.iter().find(|known| known.id == m.id) else {
                continue;
            };
            let position = CGPoint::new(f64::from(m.frame.x), f64::from(m.frame.y));
            let size = CGSize::new(f64::from(m.frame.width), f64::from(m.frame.height));
            // Moving first puts the window under the target display's size
            // limits. A refusal is noticed by the engine on the next read.
            set_geometry(&known.element, "AXPosition", POSITION, &position);
            set_geometry(&known.element, "AXSize", SIZE, &size);
            set_geometry(&known.element, "AXPosition", POSITION, &position);
        }
    }
}
