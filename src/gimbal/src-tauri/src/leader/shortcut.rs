//! Configurable shortcut activation for desktops that can register global
//! keys, with menu-specific destinations and conflict reporting.

use tauri::{AppHandle, Runtime};
use tauri_plugin_global_shortcut::{
    Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutEvent, ShortcutState,
};

use super::model::{LeaderTrigger, TriggerMode};

/// Shortcut choices for someone configuring their first leader.
pub fn suggestions() -> Vec<&'static str> {
    if cfg!(target_os = "macos") {
        vec!["Alt+Space", "Super+Shift+Space", "Control+Alt+Space"]
    } else {
        vec![
            "Control+Alt+Space",
            "Control+Shift+Space",
            "Alt+Shift+Space",
        ]
    }
}

/// Parses a shortcut as the editor records it, such as `Control+Alt+Space`.
/// `Hyper` stands for all four modifiers, as Caps Lock sends them on macOS,
/// so `Hyper+KeyK` and `Control+Alt+Shift+Super+KeyK` are the same shortcut.
pub fn parse(text: &str) -> Result<Shortcut, String> {
    expand_hyper(text)
        .parse::<Shortcut>()
        .map_err(|_| format!("\"{text}\" is not a shortcut Gimbal can register."))
}

/// Spells `Hyper` out as Control, Alt, Shift and Super.
pub fn expand_hyper(text: &str) -> String {
    text.split('+')
        .map(|part| {
            if part.eq_ignore_ascii_case("hyper") {
                "Control+Alt+Shift+Super"
            } else {
                part
            }
        })
        .collect::<Vec<_>>()
        .join("+")
}

pub(super) fn bindings(
    triggers: &[LeaderTrigger],
) -> Result<Vec<(Shortcut, &LeaderTrigger)>, String> {
    triggers
        .iter()
        .filter(|trigger| trigger.mode == TriggerMode::Shortcut)
        .map(|trigger| Ok((parse(&trigger.key)?, trigger)))
        .collect()
}

/// Keeps unchanged registrations and preserves the old shortcuts if a new
/// shortcut is taken. The caller publishes the new destinations after save.
pub fn replace<R: Runtime>(
    app: &AppHandle<R>,
    old: &[Shortcut],
    new: &[Shortcut],
) -> Result<(), String> {
    let plugin = app.global_shortcut();
    let mut added = Vec::new();
    for &shortcut in new.iter().filter(|key| !old.contains(key)) {
        if let Err(error) = plugin.register(shortcut) {
            for registered in added {
                let _ = plugin.unregister(registered);
            }
            return Err(format!(
                "Could not use {shortcut}. Choose another shortcut or check your desktop settings. ({error})"
            ));
        }
        added.push(shortcut);
    }
    let mut removed = Vec::new();
    for &shortcut in old.iter().filter(|key| !new.contains(key)) {
        if let Err(error) = plugin.unregister(shortcut) {
            for key in removed {
                let _ = plugin.register(key);
            }
            for key in added {
                let _ = plugin.unregister(key);
            }
            return Err(error.to_string());
        }
        removed.push(shortcut);
    }
    Ok(())
}

/// Dispatches the saved destination for a pressed global shortcut.
pub fn on_shortcut<R: Runtime>(app: &AppHandle<R>, shortcut: &Shortcut, event: ShortcutEvent) {
    if event.state() == ShortcutState::Pressed {
        super::activate_shortcut(app, shortcut.id());
    }
}

/// One Gimbal Hyper shortcut that needs a Right-Control Carbon hotkey fallback
/// while macOS Secure Input is active.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecureHyperBinding {
    pub key: Code,
    /// User also holds Shift alongside Hyper (only possible when Include Shift is off).
    pub extra_shift: bool,
    pub path: Vec<String>,
}

/// Finds every leader shortcut that the user triggers by holding Hyper + `key`.
pub fn secure_hyper_bindings(
    triggers: &[LeaderTrigger],
    include_shift: bool,
) -> Vec<SecureHyperBinding> {
    let base = Modifiers::CONTROL | Modifiers::ALT | Modifiers::SUPER;
    let full = base | Modifiers::SHIFT;
    triggers
        .iter()
        .filter(|trigger| trigger.mode == TriggerMode::Shortcut)
        .filter_map(|trigger| {
            let parsed = parse(&trigger.key).ok()?;
            let extra_shift = if include_shift {
                if parsed.mods != full {
                    return None;
                }
                false
            } else if parsed.mods == base {
                false
            } else if parsed.mods == full {
                true
            } else {
                return None;
            };
            Some(SecureHyperBinding {
                key: parsed.key,
                extra_shift,
                path: trigger.path.clone(),
            })
        })
        .collect()
}

/// Synchronises the set of Gimbal Hyper shortcuts that should register as
/// Control fallback hotkeys while macOS Secure Input is active.
#[cfg(target_os = "macos")]
pub fn sync_secure_hotkeys<R: Runtime>(app: &AppHandle<R>, entries: Vec<SecureHyperBinding>) {
    macos_secure::set_entries(app, entries);
}

#[cfg(not(target_os = "macos"))]
pub fn sync_secure_hotkeys<R: Runtime>(_app: &AppHandle<R>, _entries: Vec<SecureHyperBinding>) {}

/// Updates whether macOS Secure Event Input is currently active. Carbon
/// fallback hotkeys are only registered while Secure Input is active so
/// ordinary Control shortcuts (like `Ctrl+K`) are never intercepted elsewhere.
#[cfg(target_os = "macos")]
pub fn set_secure_input_active<R: Runtime>(app: &AppHandle<R>, active: bool) {
    macos_secure::set_active(app, active);
}

#[cfg(not(target_os = "macos"))]
pub fn set_secure_input_active<R: Runtime>(_app: &AppHandle<R>, _active: bool) {}

#[cfg(target_os = "macos")]
mod macos_secure {
    use std::collections::HashMap;
    use std::ffi::c_void;
    use std::ptr;
    use std::sync::{Mutex, OnceLock};

    use tauri::{AppHandle, Runtime};
    use tauri_plugin_global_shortcut::Code;

    use super::SecureHyperBinding;

    const SIGNATURE: u32 = u32::from_be_bytes(*b"GMBH");
    const EVENT_CLASS_KEYBOARD: u32 = u32::from_be_bytes(*b"keyb");
    const EVENT_HOT_KEY_PRESSED: u32 = 5;
    const EVENT_PARAM_DIRECT_OBJECT: u32 = u32::from_be_bytes(*b"----");
    const TYPE_EVENT_HOT_KEY_ID: u32 = u32::from_be_bytes(*b"hkid");
    const EVENT_NOT_HANDLED_ERR: i32 = -9874;
    const SHIFT_KEY_MASK: u32 = 0x0200;
    const CONTROL_KEY_MASK: u32 = 0x1000;
    const HID_SYSTEM_STATE: i32 = 1;
    const RIGHT_CONTROL_FLAG: u64 = 0x2000;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct EventTypeSpec {
        event_class: u32,
        event_kind: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct EventHotKeyID {
        signature: u32,
        id: u32,
    }

    type EventHandlerCallRef = *mut c_void;
    type EventRef = *mut c_void;
    type EventTargetRef = *mut c_void;
    type EventHandlerRef = *mut c_void;
    type EventHotKeyRef = *mut c_void;
    type EventHandlerProc = extern "C" fn(EventHandlerCallRef, EventRef, *mut c_void) -> i32;

    #[link(name = "Carbon", kind = "framework")]
    unsafe extern "C" {
        fn GetApplicationEventTarget() -> EventTargetRef;
        fn InstallEventHandler(
            in_target: EventTargetRef,
            in_handler: EventHandlerProc,
            in_num_types: u32,
            in_list: *const EventTypeSpec,
            in_user_data: *mut c_void,
            out_ref: *mut EventHandlerRef,
        ) -> i32;
        fn GetEventParameter(
            in_event: EventRef,
            in_name: u32,
            in_desired_type: u32,
            out_actual_type: *mut u32,
            in_buffer_size: usize,
            out_actual_size: *mut usize,
            out_data: *mut c_void,
        ) -> i32;
        fn RegisterEventHotKey(
            in_hot_key_code: u32,
            in_hot_key_modifiers: u32,
            in_hot_key_id: EventHotKeyID,
            in_target: EventTargetRef,
            in_options: u32,
            out_ref: *mut EventHotKeyRef,
        ) -> i32;
        fn UnregisterEventHotKey(in_hot_key: EventHotKeyRef) -> i32;
        fn IsSecureEventInputEnabled() -> bool;
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGEventSourceFlagsState(state_id: i32) -> u64;
    }

    struct RegisteredHotKey(EventHotKeyRef);
    // SAFETY: EventHotKeyRef is only registered and unregistered on the main thread.
    unsafe impl Send for RegisteredHotKey {}

    type FireCallback = Box<dyn Fn(Vec<String>) + Send + Sync>;

    struct SecureState {
        handler_installed: bool,
        next_id: u32,
        active: bool,
        desired: Vec<SecureHyperBinding>,
        hotkeys: Vec<RegisteredHotKey>,
        paths: HashMap<u32, Vec<String>>,
        fire: Option<FireCallback>,
    }

    static STATE: OnceLock<Mutex<SecureState>> = OnceLock::new();

    fn state() -> &'static Mutex<SecureState> {
        STATE.get_or_init(|| {
            Mutex::new(SecureState {
                handler_installed: false,
                next_id: 1,
                active: false,
                desired: Vec::new(),
                hotkeys: Vec::new(),
                paths: HashMap::new(),
                fire: None,
            })
        })
    }

    extern "C" fn on_hotkey(
        _next: EventHandlerCallRef,
        event: EventRef,
        _user_data: *mut c_void,
    ) -> i32 {
        let mut hotkey_id = EventHotKeyID::default();
        // SAFETY: Reading EventHotKeyID from Carbon's direct object parameter.
        let status = unsafe {
            GetEventParameter(
                event,
                EVENT_PARAM_DIRECT_OBJECT,
                TYPE_EVENT_HOT_KEY_ID,
                ptr::null_mut(),
                std::mem::size_of::<EventHotKeyID>(),
                ptr::null_mut(),
                (&mut hotkey_id as *mut EventHotKeyID).cast(),
            )
        };
        if status != 0 || hotkey_id.signature != SIGNATURE {
            return EVENT_NOT_HANDLED_ERR;
        }
        // Only fire during Secure Input and when Right Control (the Hyper key)
        // is physically held, never for Left Control.
        // SAFETY: Carbon and CoreGraphics read-only input state queries.
        let right_ctrl_in_secure = unsafe {
            IsSecureEventInputEnabled()
                && (CGEventSourceFlagsState(HID_SYSTEM_STATE) & RIGHT_CONTROL_FLAG) != 0
        };
        if !right_ctrl_in_secure {
            return EVENT_NOT_HANDLED_ERR;
        }
        let path = {
            let guard = state().lock().unwrap_or_else(|p| p.into_inner());
            guard.paths.get(&hotkey_id.id).cloned()
        };
        if let Some(path) = path {
            let guard = state().lock().unwrap_or_else(|p| p.into_inner());
            if let Some(fire) = &guard.fire {
                fire(path);
            }
            return 0;
        }
        EVENT_NOT_HANDLED_ERR
    }

    pub(super) fn set_entries<R: Runtime>(app: &AppHandle<R>, entries: Vec<SecureHyperBinding>) {
        let should_apply = {
            let mut guard = state().lock().unwrap_or_else(|p| p.into_inner());
            if guard.desired == entries {
                return;
            }
            guard.desired = entries;
            guard.active || !guard.hotkeys.is_empty()
        };
        if should_apply {
            apply_on_main(app);
        }
    }

    pub(super) fn set_active<R: Runtime>(app: &AppHandle<R>, active: bool) {
        let should_apply = {
            let mut guard = state().lock().unwrap_or_else(|p| p.into_inner());
            if guard.active == active {
                return;
            }
            guard.active = active;
            !guard.desired.is_empty() || !guard.hotkeys.is_empty()
        };
        if should_apply {
            apply_on_main(app);
        }
    }

    fn apply_on_main<R: Runtime>(app: &AppHandle<R>) {
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            let mut guard = state().lock().unwrap_or_else(|p| p.into_inner());
            for hk in guard.hotkeys.drain(..) {
                if !hk.0.is_null() {
                    // SAFETY: Registered on the main thread below.
                    let _ = unsafe { UnregisterEventHotKey(hk.0) };
                }
            }
            guard.paths.clear();
            if !guard.active || guard.desired.is_empty() {
                return;
            }
            if guard.fire.is_none() {
                let app = handle.clone();
                guard.fire = Some(Box::new(move |path| {
                    super::super::activate_secure_path(&app, &path);
                }));
            }
            if !guard.handler_installed {
                let spec = EventTypeSpec {
                    event_class: EVENT_CLASS_KEYBOARD,
                    event_kind: EVENT_HOT_KEY_PRESSED,
                };
                let mut handler_ref: EventHandlerRef = ptr::null_mut();
                // SAFETY: Installing a process-lifetime Carbon handler on the main thread.
                let err = unsafe {
                    InstallEventHandler(
                        GetApplicationEventTarget(),
                        on_hotkey,
                        1,
                        &spec,
                        ptr::null_mut(),
                        &mut handler_ref,
                    )
                };
                if err == 0 {
                    guard.handler_installed = true;
                } else {
                    return;
                }
            }
            let entries = guard.desired.clone();
            for entry in entries {
                let Some(vk) = code_to_vk(entry.key) else {
                    continue;
                };
                let id = guard.next_id;
                guard.next_id = guard.next_id.wrapping_add(1).max(1);
                let mods = CONTROL_KEY_MASK | if entry.extra_shift { SHIFT_KEY_MASK } else { 0 };
                let mut hk_ref: EventHotKeyRef = ptr::null_mut();
                // SAFETY: Registering a Carbon hotkey on the main thread while Secure Input is on.
                let err = unsafe {
                    RegisterEventHotKey(
                        vk,
                        mods,
                        EventHotKeyID {
                            signature: SIGNATURE,
                            id,
                        },
                        GetApplicationEventTarget(),
                        0,
                        &mut hk_ref,
                    )
                };
                if err == 0 && !hk_ref.is_null() {
                    guard.hotkeys.push(RegisteredHotKey(hk_ref));
                    guard.paths.insert(id, entry.path);
                }
            }
        });
    }

    pub(super) fn code_to_vk(code: Code) -> Option<u32> {
        Some(match code {
            Code::KeyA => 0x00,
            Code::KeyS => 0x01,
            Code::KeyD => 0x02,
            Code::KeyF => 0x03,
            Code::KeyH => 0x04,
            Code::KeyG => 0x05,
            Code::KeyZ => 0x06,
            Code::KeyX => 0x07,
            Code::KeyC => 0x08,
            Code::KeyV => 0x09,
            Code::KeyB => 0x0B,
            Code::KeyQ => 0x0C,
            Code::KeyW => 0x0D,
            Code::KeyE => 0x0E,
            Code::KeyR => 0x0F,
            Code::KeyY => 0x10,
            Code::KeyT => 0x11,
            Code::Digit1 => 0x12,
            Code::Digit2 => 0x13,
            Code::Digit3 => 0x14,
            Code::Digit4 => 0x15,
            Code::Digit6 => 0x16,
            Code::Digit5 => 0x17,
            Code::Equal => 0x18,
            Code::Digit9 => 0x19,
            Code::Digit7 => 0x1A,
            Code::Minus => 0x1B,
            Code::Digit8 => 0x1C,
            Code::Digit0 => 0x1D,
            Code::BracketRight => 0x1E,
            Code::KeyO => 0x1F,
            Code::KeyU => 0x20,
            Code::BracketLeft => 0x21,
            Code::KeyI => 0x22,
            Code::KeyP => 0x23,
            Code::Enter => 0x24,
            Code::KeyL => 0x25,
            Code::KeyJ => 0x26,
            Code::Quote => 0x27,
            Code::KeyK => 0x28,
            Code::Semicolon => 0x29,
            Code::Backslash => 0x2A,
            Code::Comma => 0x2B,
            Code::Slash => 0x2C,
            Code::KeyN => 0x2D,
            Code::KeyM => 0x2E,
            Code::Period => 0x2F,
            Code::Tab => 0x30,
            Code::Space => 0x31,
            Code::Backquote => 0x32,
            Code::Backspace => 0x33,
            Code::Escape => 0x35,
            Code::F1 => 0x7A,
            Code::F2 => 0x78,
            Code::F3 => 0x63,
            Code::F4 => 0x76,
            Code::F5 => 0x60,
            Code::F6 => 0x61,
            Code::F7 => 0x62,
            Code::F8 => 0x64,
            Code::F9 => 0x65,
            Code::F10 => 0x6D,
            Code::F11 => 0x67,
            Code::F12 => 0x6F,
            Code::ArrowLeft => 0x7B,
            Code::ArrowRight => 0x7C,
            Code::ArrowDown => 0x7D,
            Code::ArrowUp => 0x7E,
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_suggestion_parses() {
        for text in suggestions() {
            assert!(parse(text).is_ok(), "{text}");
        }
    }

    #[test]
    fn recording_and_legacy_spellings_share_an_identity() {
        assert_eq!(
            parse("Control+Alt+KeyK").unwrap().id(),
            parse("Option+Ctrl+K").unwrap().id()
        );
    }

    #[test]
    fn hyper_is_all_four_modifiers() {
        assert_eq!(expand_hyper("Hyper+KeyK"), "Control+Alt+Shift+Super+KeyK");
        assert_eq!(
            parse("Hyper+KeyK").unwrap().id(),
            parse("Control+Alt+Shift+Super+KeyK").unwrap().id()
        );
        assert_ne!(
            parse("Hyper+KeyK").unwrap().id(),
            parse("Control+Alt+Shift+KeyK").unwrap().id()
        );
    }

    #[test]
    fn secure_hyper_bindings_match_active_modifier_set() {
        let triggers = vec![
            LeaderTrigger {
                key: "Hyper+KeyK".into(),
                mode: TriggerMode::Shortcut,
                path: vec!["hyper-k".into()],
                hold_ms: 300,
            },
            LeaderTrigger {
                key: "Control+Alt+Super+KeyJ".into(),
                mode: TriggerMode::Shortcut,
                path: vec!["meh-j".into()],
                hold_ms: 300,
            },
            LeaderTrigger {
                key: "Alt+Space".into(),
                mode: TriggerMode::Shortcut,
                path: vec!["alt-space".into()],
                hold_ms: 300,
            },
        ];
        // With Include Shift on, only four-modifier Hyper shortcuts match.
        assert_eq!(
            secure_hyper_bindings(&triggers, true),
            vec![SecureHyperBinding {
                key: Code::KeyK,
                extra_shift: false,
                path: vec!["hyper-k".into()],
            }]
        );
        // With Include Shift off, three-modifier shortcuts match directly and
        // four-modifier shortcuts match with extra_shift=true.
        assert_eq!(
            secure_hyper_bindings(&triggers, false),
            vec![
                SecureHyperBinding {
                    key: Code::KeyK,
                    extra_shift: true,
                    path: vec!["hyper-k".into()],
                },
                SecureHyperBinding {
                    key: Code::KeyJ,
                    extra_shift: false,
                    path: vec!["meh-j".into()],
                },
            ]
        );
    }

    #[test]
    fn nonsense_is_refused_with_a_message() {
        assert!(parse("Banana+").unwrap_err().contains("Banana+"));
    }
}
