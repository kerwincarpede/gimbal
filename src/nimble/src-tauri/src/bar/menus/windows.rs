//! Reads an app's windows through Accessibility, only while the front app
//! panel is open.

use std::ptr;

use core_foundation::array::CFArray;
use core_foundation::base::{CFType, CFTypeID, CFTypeRef, TCFType};
use core_foundation::boolean::CFBoolean;
use core_foundation::string::{CFString, CFStringRef};

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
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
}

/// The longest one app may take to answer one request.
const APP_TIMEOUT: f32 = 0.2;

/// A standard window of the app, as Accessibility reports it.
pub(super) struct Read {
    pub element: CFType,
    pub title: String,
    pub minimized: bool,
}

fn attribute(element: &CFType, name: &str) -> Option<CFType> {
    let name = CFString::new(name);
    let mut value: CFTypeRef = ptr::null();
    // SAFETY: The element is a live Accessibility object and the call fills a
    // live out pointer.
    let result = unsafe {
        AXUIElementCopyAttributeValue(
            element.as_CFTypeRef(),
            name.as_concrete_TypeRef(),
            &raw mut value,
        )
    };
    // SAFETY: A non-null copy result is owned.
    (result == 0 && !value.is_null()).then(|| unsafe { CFType::wrap_under_create_rule(value) })
}

fn text(element: &CFType, name: &str) -> Option<String> {
    attribute(element, name)?
        .downcast::<CFString>()
        .map(|value| value.to_string())
}

/// Brings a minimised window back from the Dock, which raising alone does not.
pub(super) fn unminimize(element: &CFType) -> Result<(), String> {
    let name = CFString::new("AXMinimized");
    let value = CFBoolean::false_value();
    // SAFETY: The element is a live Accessibility object and both other
    // arguments are live CoreFoundation values for the call.
    let result = unsafe {
        AXUIElementSetAttributeValue(
            element.as_CFTypeRef(),
            name.as_concrete_TypeRef(),
            value.as_CFTypeRef(),
        )
    };
    (result == 0)
        .then_some(())
        .ok_or_else(|| "The window could not be restored.".into())
}

/// The app's standard windows, in Accessibility's order, with their titles.
pub(super) fn read(pid: i32) -> Vec<Read> {
    // SAFETY: The create returns an owned reference, or null. The timeout
    // bounds every request to the app.
    let app = unsafe {
        let app = AXUIElementCreateApplication(pid);
        if app.is_null() {
            return Vec::new();
        }
        let app = CFType::wrap_under_create_rule(app);
        AXUIElementSetMessagingTimeout(app.as_CFTypeRef(), APP_TIMEOUT);
        app
    };
    let Some(windows) = attribute(&app, "AXWindows").and_then(|value| value.downcast::<CFArray>())
    else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for window in windows.get_all_values() {
        if window.is_null() {
            continue;
        }
        // SAFETY: The array keeps each non-null element alive.
        let element = unsafe { CFType::wrap_under_get_rule(window) };
        // SAFETY: The type ID is a process constant.
        if element.type_of() != unsafe { AXUIElementGetTypeID() } {
            continue;
        }
        // SAFETY: The element is a live Accessibility object.
        unsafe { AXUIElementSetMessagingTimeout(element.as_CFTypeRef(), APP_TIMEOUT) };
        if text(&element, "AXRole").as_deref() != Some("AXWindow")
            || text(&element, "AXSubrole").is_some_and(|subrole| subrole != "AXStandardWindow")
        {
            continue;
        }
        let minimized = attribute(&element, "AXMinimized")
            .and_then(|value| value.downcast::<CFBoolean>())
            .is_some_and(bool::from);
        found.push(Read {
            title: text(&element, "AXTitle").unwrap_or_default(),
            element,
            minimized,
        });
    }
    found
}
