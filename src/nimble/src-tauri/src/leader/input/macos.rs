//! Quartz tap for native macOS keys, including the right Command modifier and
//! the Hyper key.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::time::Duration;

use core_graphics::event::{
    CGEvent, CGEventFlags, CGEventTap, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement,
    CGEventTapProxy, CGEventType, CallbackResult, EventField, KeyCode,
};
use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};
use tauri_plugin_global_shortcut::Code;

use super::{Decision, Driver, HyperGate, HyperResponse, HyperTap, InputGate, KeyEvent};

const REPLAY_TAG: i64 = 0x4749_4d42;
const LEFT_CONTROL_FLAG: u64 = 0x01;
const LEFT_SHIFT_FLAG: u64 = 0x02;
const LEFT_COMMAND_FLAG: u64 = 0x08;
const RIGHT_COMMAND_FLAG: u64 = 0x10;
const LEFT_OPTION_FLAG: u64 = 0x20;
const RIGHT_CONTROL_FLAG: u64 = 0x2000;
const NON_COALESCED_FLAG: u64 = 0x100;
const HID_SYSTEM_STATE: i32 = 1;
/// The key IOKit remaps the Hyper key to when Secure Input Compatibility is off.
const HYPER_KEY: u16 = KeyCode::F20;

/// Left Control, Option, Command (and Shift when enabled) with their
/// side-specific device bits, matching what a physical left-side chord sends.
fn hyper_flags(include_shift: bool) -> CGEventFlags {
    let mut bits = CGEventFlags::CGEventFlagControl.bits()
        | CGEventFlags::CGEventFlagAlternate.bits()
        | CGEventFlags::CGEventFlagCommand.bits()
        | LEFT_CONTROL_FLAG
        | LEFT_OPTION_FLAG
        | LEFT_COMMAND_FLAG
        | NON_COALESCED_FLAG;
    if include_shift {
        bits |= CGEventFlags::CGEventFlagShift.bits() | LEFT_SHIFT_FLAG;
    }
    CGEventFlags::from_bits_retain(bits)
}

/// Applies the configured Hyper modifiers to `flags`, stripping Right Control's
/// device bit when Secure Input Compatibility routes Hyper through Right Control.
fn apply_hyper_flags(
    flags: CGEventFlags,
    include_shift: bool,
    strip_right_control: bool,
) -> CGEventFlags {
    let base = if strip_right_control {
        flags.bits() & !RIGHT_CONTROL_FLAG
    } else {
        flags.bits()
    };
    CGEventFlags::from_bits_retain(base | hyper_flags(include_shift).bits())
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFRunLoopDefaultMode: *const c_void;
    fn CFRunLoopRunInMode(mode: *const c_void, seconds: f64, return_after_source: u8) -> i32;
}

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn IsSecureEventInputEnabled() -> bool;
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventSourceKeyState(state_id: i32, key: u16) -> bool;
    fn CGEventKeyboardGetUnicodeString(
        event: *mut c_void,
        max_length: std::ffi::c_ulong,
        actual_length: *mut std::ffi::c_ulong,
        buffer: *mut u16,
    );
}

/// The one character a key press types with the current layout and
/// modifiers, such as `1` or `a`; nothing for a key that types none or several.
fn typed(event: &CGEvent) -> Option<char> {
    use foreign_types::ForeignType;
    let mut buffer = [0u16; 4];
    let mut length: std::ffi::c_ulong = 0;
    // SAFETY: The event is live for this call, and Quartz writes at most
    // `buffer.len()` UTF-16 units and their count.
    unsafe {
        CGEventKeyboardGetUnicodeString(
            event.as_ptr().cast(),
            buffer.len() as std::ffi::c_ulong,
            &mut length,
            buffer.as_mut_ptr(),
        )
    };
    let units = buffer.get(..usize::try_from(length).ok()?)?;
    let mut chars = char::decode_utf16(units.iter().copied());
    match (chars.next(), chars.next()) {
        (Some(Ok(c)), None) if !c.is_control() => Some(c),
        _ => None,
    }
}

fn key_is_down(key: u32) -> bool {
    // SAFETY: CGEventSourceKeyState queries the HID system key state for a virtual keycode.
    unsafe { CGEventSourceKeyState(HID_SYSTEM_STATE, key as u16) }
}

pub(super) fn start(driver: Driver) {
    std::thread::spawn(move || {
        loop {
            run(&driver);
            driver.capability(
            false,
            Some("Allow Nimble in Accessibility and Input Monitoring in System Settings to capture taps and holds.".into()),
        );
            std::thread::sleep(Duration::from_secs(3));
        }
    });
}

fn code(key: u16) -> Option<Code> {
    Some(match key {
        KeyCode::RIGHT_COMMAND => Code::MetaRight,
        KeyCode::RIGHT_OPTION => Code::AltRight,
        KeyCode::RIGHT_CONTROL => Code::ControlRight,
        KeyCode::TAB => Code::Tab,
        KeyCode::SPACE => Code::Space,
        KeyCode::F1 => Code::F1,
        KeyCode::F2 => Code::F2,
        KeyCode::F3 => Code::F3,
        KeyCode::F4 => Code::F4,
        KeyCode::F5 => Code::F5,
        KeyCode::F6 => Code::F6,
        KeyCode::F7 => Code::F7,
        KeyCode::F8 => Code::F8,
        KeyCode::F9 => Code::F9,
        KeyCode::F10 => Code::F10,
        KeyCode::F11 => Code::F11,
        KeyCode::F12 => Code::F12,
        KeyCode::F13 => Code::F13,
        KeyCode::F14 => Code::F14,
        KeyCode::F15 => Code::F15,
        KeyCode::F16 => Code::F16,
        KeyCode::F17 => Code::F17,
        KeyCode::F18 => Code::F18,
        KeyCode::F19 => Code::F19,
        _ => return None,
    })
}

/// A FlagsChanged event has no up/down type. Use the side-specific device
/// bits for the modifier pairs, since the ordinary Command flag stays set
/// when one of two held Command keys is released.
fn modifier_down(key: u16, flags: CGEventFlags) -> bool {
    let flag = match key {
        KeyCode::COMMAND => LEFT_COMMAND_FLAG,
        KeyCode::RIGHT_COMMAND => RIGHT_COMMAND_FLAG,
        KeyCode::SHIFT => LEFT_SHIFT_FLAG,
        KeyCode::RIGHT_SHIFT => 0x04,
        KeyCode::OPTION => LEFT_OPTION_FLAG,
        KeyCode::RIGHT_OPTION => 0x40,
        KeyCode::CONTROL => LEFT_CONTROL_FLAG,
        KeyCode::RIGHT_CONTROL => RIGHT_CONTROL_FLAG,
        KeyCode::FUNCTION => CGEventFlags::CGEventFlagSecondaryFn.bits(),
        // Caps Lock is a toggle. Do not treat it as a modifier held down.
        _ => 0,
    };
    flags.bits() & flag != 0
}

fn modified(key: u16, flags: CGEventFlags) -> bool {
    let mut modifiers = CGEventFlags::CGEventFlagShift
        | CGEventFlags::CGEventFlagControl
        | CGEventFlags::CGEventFlagAlternate
        | CGEventFlags::CGEventFlagCommand;
    let own = match key {
        KeyCode::RIGHT_COMMAND if flags.bits() & LEFT_COMMAND_FLAG == 0 => {
            CGEventFlags::CGEventFlagCommand
        }
        KeyCode::RIGHT_OPTION if flags.bits() & LEFT_OPTION_FLAG == 0 => {
            CGEventFlags::CGEventFlagAlternate
        }
        KeyCode::RIGHT_CONTROL if flags.bits() & LEFT_CONTROL_FLAG == 0 => {
            CGEventFlags::CGEventFlagControl
        }
        _ => CGEventFlags::empty(),
    };
    modifiers.remove(own);
    flags.intersects(modifiers)
}

fn replay(proxy: CGEventTapProxy, event: &CGEvent) {
    event.set_integer_value_field(EventField::EVENT_SOURCE_USER_DATA, REPLAY_TAG);
    event.post_from_tap(proxy);
}

/// Posts a synthetic Escape press and release tagged as replayed so Nimble's
/// own tap passes it straight through.
fn send_escape(proxy: CGEventTapProxy) {
    let Ok(source) = CGEventSource::new(CGEventSourceStateID::HIDSystemState) else {
        return;
    };
    for down in [true, false] {
        if let Ok(event) = CGEvent::new_keyboard_event(source.clone(), KeyCode::ESCAPE, down) {
            event.set_flags(CGEventFlags::empty());
            replay(proxy, &event);
        }
    }
}

fn run(driver: &Driver) {
    // Both closures run on this thread. No Quartz event crosses threads.
    let gate = RefCell::new(InputGate::default());
    // A new tap starts with no Hyper hold, so a hold lost with the old tap
    // ends here: its release opens nothing and no modifiers linger.
    let hyper = RefCell::new(HyperGate::default());
    let deferred = RefCell::new(None::<CGEvent>);
    let disabled = Cell::new(false);
    let _ = CGEventTap::with_enabled(
        CGEventTapLocation::HID,
        CGEventTapPlacement::HeadInsertEventTap,
        CGEventTapOptions::Default,
        vec![
            CGEventType::KeyDown,
            CGEventType::KeyUp,
            CGEventType::FlagsChanged,
        ],
        |proxy, event_type, event| {
            if matches!(
                event_type,
                CGEventType::TapDisabledByTimeout | CGEventType::TapDisabledByUserInput
            ) {
                // Lost capture can strand a pending key in our own state.
                // Recreate the tap and state instead of activating it later.
                disabled.set(true);
                return CallbackResult::Keep;
            }
            let flags = event.get_flags();
            let key = event.get_integer_value_field(EventField::KEYBOARD_EVENT_KEYCODE) as u16;
            let down = match event_type {
                CGEventType::KeyDown => true,
                CGEventType::FlagsChanged => modifier_down(key, flags),
                _ => false,
            };
            // Do not let the hardware Fn key prevent an F-key trigger.
            if key == KeyCode::FUNCTION
                || event.get_integer_value_field(EventField::EVENT_SOURCE_USER_DATA) == REPLAY_TAG
                || event.get_integer_value_field(EventField::EVENT_SOURCE_UNIX_PROCESS_ID) > 0
            {
                return CallbackResult::Keep;
            }
            let repeat = event.get_integer_value_field(EventField::KEYBOARD_EVENT_AUTOREPEAT) != 0;
            // Synthetic and replayed input returned above, so only physical
            // keys can start or extend a Hyper chord.
            if let Some(config) = driver.hyper_config() {
                let is_flags = matches!(event_type, CGEventType::FlagsChanged);
                let is_hyper_key = if config.secure_input {
                    is_flags && key == KeyCode::RIGHT_CONTROL
                } else {
                    !is_flags && key == HYPER_KEY
                };
                if is_hyper_key || !is_flags {
                    if !is_hyper_key && down && !repeat {
                        let still_down = if config.secure_input {
                            flags.bits() & RIGHT_CONTROL_FLAG != 0
                        } else {
                            key_is_down(u32::from(HYPER_KEY))
                        };
                        hyper.borrow_mut().reconcile_held(still_down);
                    }
                    let (hyper_response, generation) = driver.hyper_event(
                        &mut hyper.borrow_mut(),
                        is_hyper_key,
                        down,
                        repeat,
                        None,
                    );
                    match hyper_response {
                        HyperResponse::Pass => {}
                        HyperResponse::Consume { tap } => {
                            match tap {
                                HyperTap::None => {}
                                HyperTap::OpenLeader(path) => driver.open(Some(path), generation),
                                HyperTap::SendEscape => send_escape(proxy),
                                HyperTap::ToggleCapsLock => super::super::hyper::toggle_caps_lock(),
                            }
                            return CallbackResult::Drop;
                        }
                        HyperResponse::Chord {
                            include_shift,
                            strip_right_control,
                        } => event.set_flags(apply_hyper_flags(
                            flags,
                            include_shift,
                            strip_right_control,
                        )),
                    }
                }
            }
            let flags = event.get_flags();
            if down && !repeat {
                let current = u32::from(key);
                gate.borrow_mut()
                    .reconcile_down(|held| held != current && key_is_down(held));
            }
            let (response, generation) = driver.event(
                &mut gate.borrow_mut(),
                KeyEvent {
                    key: u32::from(key),
                    code: code(key),
                    down,
                    repeat,
                    injected: false,
                    modified: modified(key, flags),
                    text: matches!(event_type, CGEventType::KeyDown)
                        .then(|| typed(event))
                        .flatten(),
                },
            );
            driver.open(response.open, generation);
            let press = gate.borrow().update_deferred(
                response.decision,
                &mut deferred.borrow_mut(),
                || event.clone(),
            );
            match response.decision {
                Decision::Pass => CallbackResult::Keep,
                Decision::Consume | Decision::Defer => CallbackResult::Drop,
                Decision::Replay => {
                    if let Some(press) = press {
                        replay(proxy, &press);
                    }
                    replay(proxy, event);
                    CallbackResult::Drop
                }
            }
        },
        || {
            driver.capability(true, None);
            let mut last_secure = false;
            let mut ticks: u8 = 0;
            while !disabled.get() {
                // SAFETY: Quartz installed a live source on this thread's
                // run loop. The global default mode is a CoreFoundation constant.
                unsafe { CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.008, 1) };
                driver.tick(&mut gate.borrow_mut());
                ticks = ticks.wrapping_add(1);
                if ticks.is_multiple_of(6) {
                    let want_secure = driver
                        .hyper_config()
                        .is_some_and(|config| config.secure_input)
                        // SAFETY: Read-only Carbon query for Secure Event Input state.
                        && unsafe { IsSecureEventInputEnabled() };
                    if want_secure != last_secure {
                        last_secure = want_secure;
                        (driver.secure_input)(want_secure);
                    }
                }
            }
            if last_secure {
                (driver.secure_input)(false);
            }
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_supported_keycodes_and_modifier_flags() {
        assert_eq!(code(KeyCode::RIGHT_COMMAND), Some(Code::MetaRight));
        assert_eq!(code(KeyCode::RIGHT_CONTROL), Some(Code::ControlRight));
        assert_eq!(code(KeyCode::RIGHT_OPTION), Some(Code::AltRight));
        assert_eq!(code(KeyCode::F19), Some(Code::F19));
        assert_eq!(code(KeyCode::TAB), Some(Code::Tab));
        assert_eq!(code(KeyCode::SPACE), Some(Code::Space));
        assert_eq!(code(KeyCode::F12), Some(Code::F12));
        assert_eq!(code(KeyCode::RETURN), None);

        let command = CGEventFlags::CGEventFlagCommand;
        let right_cmd = command | CGEventFlags::from_bits_retain(RIGHT_COMMAND_FLAG);
        let left_cmd = command | CGEventFlags::from_bits_retain(LEFT_COMMAND_FLAG);
        assert!(modifier_down(KeyCode::RIGHT_COMMAND, right_cmd));
        assert!(!modifier_down(KeyCode::RIGHT_COMMAND, left_cmd));
        assert!(!modified(KeyCode::RIGHT_COMMAND, right_cmd));
        assert!(modified(KeyCode::RIGHT_COMMAND, right_cmd | left_cmd));
        assert!(modified(KeyCode::RIGHT_COMMAND, left_cmd));
        assert!(modified(KeyCode::TAB, CGEventFlags::CGEventFlagShift));
        assert!(!modified(KeyCode::TAB, CGEventFlags::empty()));

        // A chorded key carries left Hyper modifiers, so it never opens a leader.
        let with_shift = hyper_flags(true);
        assert!(modified(KeyCode::TAB, with_shift));
        assert!(with_shift.contains(CGEventFlags::CGEventFlagShift));
        assert_ne!(with_shift.bits() & LEFT_CONTROL_FLAG, 0);
        assert_ne!(with_shift.bits() & LEFT_SHIFT_FLAG, 0);
        assert_ne!(with_shift.bits() & LEFT_OPTION_FLAG, 0);
        assert_ne!(with_shift.bits() & LEFT_COMMAND_FLAG, 0);

        let without_shift = hyper_flags(false);
        assert!(!without_shift.contains(CGEventFlags::CGEventFlagShift));
        assert_eq!(without_shift.bits() & LEFT_SHIFT_FLAG, 0);
        assert!(without_shift.contains(CGEventFlags::CGEventFlagControl));
        assert!(without_shift.contains(CGEventFlags::CGEventFlagAlternate));
        assert!(without_shift.contains(CGEventFlags::CGEventFlagCommand));

        // Secure Input strips Right Control's device bit while setting left Hyper flags.
        let rctrl =
            CGEventFlags::CGEventFlagControl | CGEventFlags::from_bits_retain(RIGHT_CONTROL_FLAG);
        let chord = apply_hyper_flags(rctrl, true, true);
        assert_eq!(chord.bits() & RIGHT_CONTROL_FLAG, 0);
        assert_ne!(chord.bits() & LEFT_CONTROL_FLAG, 0);
        assert!(chord.contains(CGEventFlags::CGEventFlagCommand));
        assert_eq!(code(HYPER_KEY), None);
    }
}
