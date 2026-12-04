//! IOKit battery notifications and display-sleep assertions.

use std::{ffi::c_void, ptr::null_mut};

use core_foundation::{
    array::{CFArray, CFArrayRef},
    base::{CFType, CFTypeRef, TCFType},
    boolean::CFBoolean,
    dictionary::{CFDictionary, CFDictionaryRef},
    number::CFNumber,
    runloop::{CFRunLoopSource, CFRunLoopSourceRef},
    string::{CFString, CFStringRef},
};

use super::{
    awake::{Assertion, AwakeError},
    reading::power_status,
    reading_types::Battery,
};

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOPSCopyPowerSourcesInfo() -> CFTypeRef;
    fn IOPSCopyPowerSourcesList(info: CFTypeRef) -> CFArrayRef;
    fn IOPSGetPowerSourceDescription(info: CFTypeRef, source: CFTypeRef) -> CFDictionaryRef;
    fn IOPSGetTimeRemainingEstimate() -> f64;
    fn IOPSNotificationCreateRunLoopSource(
        callback: extern "C" fn(*mut c_void),
        context: *mut c_void,
    ) -> CFRunLoopSourceRef;
    fn IOPMAssertionCreateWithName(
        kind: CFStringRef,
        level: u32,
        name: CFStringRef,
        id: *mut u32,
    ) -> i32;
    fn IOPMAssertionRelease(id: u32) -> i32;
}

/// The IOKit assertion used by `caffeinate -d`, not a system-sleep assertion.
pub(super) struct DisplayAssertion(Option<u32>);

impl DisplayAssertion {
    pub(super) fn acquire() -> Result<Self, AwakeError> {
        const ASSERTION_LEVEL_ON: u32 = 255;
        let kind = CFString::new("PreventUserIdleDisplaySleep");
        let name = CFString::new("Nimble: Keep the display awake");
        let mut id = 0;
        // SAFETY: Both strings live through the call and `id` is writable.
        let result = unsafe {
            IOPMAssertionCreateWithName(
                kind.as_concrete_TypeRef(),
                ASSERTION_LEVEL_ON,
                name.as_concrete_TypeRef(),
                &mut id,
            )
        };
        if result == 0 {
            Ok(Self(Some(id)))
        } else {
            Err(AwakeError::Acquire(result))
        }
    }
}

impl Assertion for DisplayAssertion {
    fn release(&mut self) -> Result<(), AwakeError> {
        if let Some(id) = self.0 {
            // SAFETY: The ID was acquired by this handle and has not been released.
            let result = unsafe { IOPMAssertionRelease(id) };
            if result != 0 {
                return Err(AwakeError::Release(result));
            }
            self.0 = None;
        }
        Ok(())
    }
}

impl Drop for DisplayAssertion {
    fn drop(&mut self) {
        let _ = self.release();
    }
}

pub(super) fn notification_source(callback: extern "C" fn(*mut c_void)) -> Option<CFRunLoopSource> {
    // SAFETY: The callback carries no borrowed context. IOKit returns an owned source.
    let source = unsafe { IOPSNotificationCreateRunLoopSource(callback, null_mut()) };
    (!source.is_null()).then(|| unsafe { CFRunLoopSource::wrap_under_create_rule(source) })
}

pub(super) fn battery() -> Option<Battery> {
    // SAFETY: Both Copy functions return owned CF objects or null. The info
    // and source stay alive while we look up the borrowed description.
    let info = unsafe { IOPSCopyPowerSourcesInfo() };
    if info.is_null() {
        return None;
    }
    let info = unsafe { CFType::wrap_under_create_rule(info) };
    let list = unsafe { IOPSCopyPowerSourcesList(info.as_CFTypeRef()) };
    if list.is_null() {
        return None;
    }
    let list = unsafe { CFArray::<CFType>::wrap_under_create_rule(list) };
    list.iter().find_map(|source| {
        let description =
            unsafe { IOPSGetPowerSourceDescription(info.as_CFTypeRef(), source.as_CFTypeRef()) };
        if description.is_null() {
            return None;
        }
        let description =
            unsafe { CFDictionary::<CFString, CFType>::wrap_under_get_rule(description) };
        let text = |key| {
            description
                .find(CFString::new(key))
                .and_then(|value| value.downcast::<CFString>())
        };
        let number = |key| {
            description
                .find(CFString::new(key))
                .and_then(|value| value.downcast::<CFNumber>())?
                .to_i64()
        };
        let boolean = |key| {
            description
                .find(CFString::new(key))
                .and_then(|value| value.downcast::<CFBoolean>())
                .map(bool::from)
        };
        if text("Type").as_ref() != Some(&CFString::new("InternalBattery"))
            || boolean("Is Present") == Some(false)
        {
            return None;
        }
        let max = number("Max Capacity").filter(|max| *max > 0)?;
        let charge = number("Current Capacity")?.clamp(0, max);
        let percent = (100.0 * charge as f64 / max as f64).round() as u8;
        let on_ac = text("Power Source State").as_ref() == Some(&CFString::new("AC Power"));
        let charged = boolean("Is Charged").unwrap_or(percent == 100);
        Some(Battery {
            percent,
            power: power_status(
                on_ac,
                boolean("Is Charging").unwrap_or(false),
                charged,
                number("Time to Full Charge"),
                if on_ac {
                    -1.0
                } else {
                    unsafe { IOPSGetTimeRemainingEstimate() }
                },
            ),
        })
    })
}
