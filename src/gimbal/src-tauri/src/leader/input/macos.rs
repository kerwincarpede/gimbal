//! Quartz tap for native macOS keys, including the right Command modifier.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::time::Duration;

use core_graphics::event::{
    CGEvent, CGEventFlags, CGEventTap, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement,
    CGEventTapProxy, CGEventType, CallbackResult, EventField, KeyCode,
};
use tauri_plugin_global_shortcut::Code;

use super::{Decision, Driver, HyperGate, HyperResponse, InputGate, KeyEvent};

const REPLAY_TAG: i64 = 0x4749_4d42;
const LEFT_COMMAND_FLAG: u64 = 0x08;
const RIGHT_COMMAND_FLAG: u64 = 0x10;
const HID_SYSTEM_STATE: i32 = 1;
/// The key `hidutil` remaps Caps Lock to while Caps Lock is Hyper.
const HYPER_KEY: u16 = KeyCode::F18;

/// Control, Option, Shift and Command: what Hyper adds to a chorded key.
fn hyper_flags() -> CGEventFlags {
    CGEventFlags::CGEventFlagControl
        | CGEventFlags::CGEventFlagAlternate
        | CGEventFlags::CGEventFlagShift
        | CGEventFlags::CGEventFlagCommand
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFRunLoopDefaultMode: *const c_void;
    fn CFRunLoopRunInMode(mode: *const c_void, seconds: f64, return_after_source: u8) -> i32;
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
            Some("Allow Gimbal in Accessibility and Input Monitoring in System Settings to capture taps and holds.".into()),
        );
            std::thread::sleep(Duration::from_secs(3));
        }
    });
}

fn code(key: u16) -> Option<Code> {
    Some(match key {
        KeyCode::RIGHT_COMMAND => Code::MetaRight,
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
        KeyCode::SHIFT => 0x02,
        KeyCode::RIGHT_SHIFT => 0x04,
        KeyCode::OPTION => 0x20,
        KeyCode::RIGHT_OPTION => 0x40,
        KeyCode::CONTROL => 0x01,
        KeyCode::RIGHT_CONTROL => 0x2000,
        KeyCode::FUNCTION => CGEventFlags::CGEventFlagSecondaryFn.bits(),
        // Caps Lock is a toggle. Do not treat it as a modifier held down.
        _ => 0,
    };
    flags.bits() & flag != 0
}

fn modified(key: u16, flags: CGEventFlags) -> bool {
    let others = CGEventFlags::CGEventFlagShift
        | CGEventFlags::CGEventFlagControl
        | CGEventFlags::CGEventFlagAlternate;
    flags.intersects(others)
        || if key == KeyCode::RIGHT_COMMAND {
            flags.bits() & LEFT_COMMAND_FLAG != 0
        } else {
            flags.contains(CGEventFlags::CGEventFlagCommand)
        }
}

fn replay(proxy: CGEventTapProxy, event: &CGEvent) {
    event.set_integer_value_field(EventField::EVENT_SOURCE_USER_DATA, REPLAY_TAG);
    event.post_from_tap(proxy);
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
            if !matches!(event_type, CGEventType::FlagsChanged) {
                let (hyper_response, generation) =
                    driver.hyper_event(&mut hyper.borrow_mut(), key == HYPER_KEY, down, repeat);
                match hyper_response {
                    HyperResponse::Pass => {}
                    HyperResponse::Consume { open } => {
                        driver.open(open, generation);
                        return CallbackResult::Drop;
                    }
                    HyperResponse::Chord => event.set_flags(flags | hyper_flags()),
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
            while !disabled.get() {
                // SAFETY: Quartz installed a live source on this thread's
                // run loop. The global default mode is a CoreFoundation constant.
                unsafe { CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.008, 1) };
                driver.tick(&mut gate.borrow_mut());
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
        assert_eq!(code(KeyCode::TAB), Some(Code::Tab));
        assert_eq!(code(KeyCode::SPACE), Some(Code::Space));
        assert_eq!(code(KeyCode::F12), Some(Code::F12));
        assert_eq!(code(KeyCode::RETURN), None);

        let right_cmd = CGEventFlags::from_bits_retain(RIGHT_COMMAND_FLAG);
        let left_cmd = CGEventFlags::from_bits_retain(LEFT_COMMAND_FLAG);
        assert!(modifier_down(KeyCode::RIGHT_COMMAND, right_cmd));
        assert!(!modifier_down(KeyCode::RIGHT_COMMAND, left_cmd));
        assert!(!modified(KeyCode::RIGHT_COMMAND, right_cmd));
        assert!(modified(KeyCode::RIGHT_COMMAND, right_cmd | left_cmd));
        assert!(modified(KeyCode::TAB, CGEventFlags::CGEventFlagShift));
        assert!(!modified(KeyCode::TAB, CGEventFlags::empty()));
        // A chorded key carries every Hyper modifier, so it never opens a leader.
        assert!(modified(KeyCode::TAB, hyper_flags()));
        assert_eq!(code(HYPER_KEY), None);
    }
}
