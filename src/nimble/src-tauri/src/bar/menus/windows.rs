//! Reads an app's windows and menus through Accessibility, only while the
//! front app panel is open.

use std::ptr;

use core_foundation::array::CFArray;
use core_foundation::base::{CFType, CFTypeID, CFTypeRef, TCFType};
use core_foundation::boolean::CFBoolean;
use core_foundation::number::CFNumber;
use core_foundation::string::{CFString, CFStringRef};

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXUIElementCreateApplication(pid: i32) -> CFTypeRef;
    fn AXUIElementGetTypeID() -> CFTypeID;
    fn AXUIElementSetMessagingTimeout(element: CFTypeRef, seconds: f32) -> i32;
    fn AXUIElementPerformAction(element: CFTypeRef, action: CFStringRef) -> i32;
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

pub(super) fn attribute(element: &CFType, name: &str) -> Option<CFType> {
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

pub(super) fn text(element: &CFType, name: &str) -> Option<String> {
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

pub(super) fn flag(element: &CFType, name: &str) -> Option<bool> {
    attribute(element, name)?
        .downcast::<CFBoolean>()
        .map(bool::from)
}

pub(super) fn number(element: &CFType, name: &str) -> Option<i64> {
    attribute(element, name)?
        .downcast::<CFNumber>()
        .and_then(|value| value.to_i64())
}

/// The running app's Accessibility element, with its requests bounded.
pub(super) fn application(pid: i32) -> Option<CFType> {
    // SAFETY: The create returns an owned reference, or null. The timeout
    // bounds every request to the app.
    unsafe {
        let app = AXUIElementCreateApplication(pid);
        if app.is_null() {
            return None;
        }
        let app = CFType::wrap_under_create_rule(app);
        AXUIElementSetMessagingTimeout(app.as_CFTypeRef(), APP_TIMEOUT);
        Some(app)
    }
}

/// The Accessibility elements in an array attribute, each with its requests
/// bounded.
pub(super) fn elements(element: &CFType, name: &str) -> Vec<CFType> {
    let Some(array) = attribute(element, name).and_then(|value| value.downcast::<CFArray>()) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for item in array.get_all_values() {
        if item.is_null() {
            continue;
        }
        // SAFETY: The array keeps each non-null element alive.
        let item = unsafe { CFType::wrap_under_get_rule(item) };
        // SAFETY: The type ID is a process constant.
        if item.type_of() != unsafe { AXUIElementGetTypeID() } {
            continue;
        }
        // SAFETY: The element is a live Accessibility object.
        unsafe { AXUIElementSetMessagingTimeout(item.as_CFTypeRef(), APP_TIMEOUT) };
        found.push(item);
    }
    found
}

/// Performs an Accessibility action, such as `AXPress`, on the element.
pub(super) fn perform(element: &CFType, action: &str) -> bool {
    let action = CFString::new(action);
    // SAFETY: The element is a live Accessibility object.
    unsafe { AXUIElementPerformAction(element.as_CFTypeRef(), action.as_concrete_TypeRef()) == 0 }
}

/// The app's standard windows, in Accessibility's order, with their titles.
pub(super) fn read(pid: i32) -> Vec<Read> {
    let Some(app) = application(pid) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for element in elements(&app, "AXWindows") {
        if text(&element, "AXRole").as_deref() != Some("AXWindow")
            || text(&element, "AXSubrole").is_some_and(|subrole| subrole != "AXStandardWindow")
        {
            continue;
        }
        found.push(Read {
            title: text(&element, "AXTitle").unwrap_or_default(),
            minimized: flag(&element, "AXMinimized").unwrap_or(false),
            element,
        });
    }
    found
}
