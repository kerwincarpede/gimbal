//! The Windows low-level hook keeps the original scan codes across replay.

use std::cell::RefCell;
use std::mem::size_of;

use tauri_plugin_global_shortcut::Code;
use windows::Win32::Foundation::{HINSTANCE, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, SendInput, VIRTUAL_KEY, VK_CONTROL,
    VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, HC_ACTION, KBDLLHOOKSTRUCT, KillTimer,
    LLKHF_EXTENDED, LLKHF_INJECTED, LLKHF_UP, MSG, SetTimer, SetWindowsHookExW,
    UnhookWindowsHookEx, WH_KEYBOARD_LL, WM_TIMER,
};

use super::{Decision, Driver, InputGate, KeyEvent};

const REPLAY_TAG: usize = 0x4749_4d42;

struct Hook {
    driver: Driver,
    gate: InputGate,
    deferred: Option<KBDLLHOOKSTRUCT>,
}

thread_local! {
    static HOOK: RefCell<Option<Hook>> = const { RefCell::new(None) };
}

pub(super) fn start(driver: Driver) {
    std::thread::spawn(move || {
        if let Err(error) = run(&driver) {
            driver.capability(
                false,
                Some(format!(
                    "Windows could not start native key capture. {error}"
                )),
            );
        }
    });
}

fn run(driver: &Driver) -> windows::core::Result<()> {
    HOOK.with_borrow_mut(|slot| {
        *slot = Some(Hook {
            driver: driver.clone(),
            gate: InputGate::default(),
            deferred: None,
        })
    });
    // SAFETY: This module owns the installing thread and its message loop.
    // The callback only accesses the state stored on that thread.
    unsafe {
        let module = GetModuleHandleW(None)?;
        let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(callback), Some(HINSTANCE(module.0)), 0)?;
        let timer = SetTimer(None, 0, 8, None);
        if timer == 0 {
            let error = windows::core::Error::from_thread();
            let _ = UnhookWindowsHookEx(hook);
            return Err(error);
        }
        driver.capability(true, None);
        let mut msg = MSG::default();
        let result = loop {
            let status = GetMessageW(&mut msg, None, 0, 0).0;
            if status <= 0 {
                break if status == 0 {
                    Ok(())
                } else {
                    Err(windows::core::Error::from_thread())
                };
            }
            if msg.message == WM_TIMER {
                HOOK.with_borrow_mut(|slot| {
                    if let Some(hook) = slot.as_mut() {
                        hook.driver.tick(&mut hook.gate);
                    }
                });
            } else {
                DispatchMessageW(&msg);
            }
        };
        let _ = KillTimer(None, timer);
        let _ = UnhookWindowsHookEx(hook);
        result
    }
}

fn code(key: u32) -> Option<Code> {
    Some(match key {
        0x09 => Code::Tab,
        0x20 => Code::Space,
        0x70 => Code::F1,
        0x71 => Code::F2,
        0x72 => Code::F3,
        0x73 => Code::F4,
        0x74 => Code::F5,
        0x75 => Code::F6,
        0x76 => Code::F7,
        0x77 => Code::F8,
        0x78 => Code::F9,
        0x79 => Code::F10,
        0x7a => Code::F11,
        0x7b => Code::F12,
        _ => return None,
    })
}

fn modified() -> bool {
    [VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN]
        .into_iter()
        // SAFETY: GetAsyncKeyState accepts these virtual-key constants.
        .any(|key| unsafe { GetAsyncKeyState(i32::from(key.0)) } < 0)
}

fn key_is_down(encoded: u32) -> bool {
    let vk = (encoded & 0xff) as i32;
    // SAFETY: GetAsyncKeyState accepts any virtual-key code in 0..=255.
    unsafe { GetAsyncKeyState(vk) < 0 }
}

fn input(event: KBDLLHOOKSTRUCT) -> INPUT {
    let mut flags = KEYBD_EVENT_FLAGS::default();
    if event.flags.contains(LLKHF_EXTENDED) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    if event.flags.contains(LLKHF_UP) {
        flags |= KEYEVENTF_KEYUP;
    }
    if event.scanCode != 0 {
        flags |= KEYEVENTF_SCANCODE;
    }
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(if event.scanCode == 0 {
                    event.vkCode as u16
                } else {
                    0
                }),
                wScan: event.scanCode as u16,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: REPLAY_TAG,
            },
        },
    }
}

unsafe extern "system" fn callback(action: i32, message: WPARAM, details: LPARAM) -> LRESULT {
    if action == HC_ACTION as i32 {
        // SAFETY: WH_KEYBOARD_LL supplies a KBDLLHOOKSTRUCT for HC_ACTION.
        let event = unsafe { *(details.0 as *const KBDLLHOOKSTRUCT) };
        let result = HOOK.with_borrow_mut(|slot| {
            let hook = slot.as_mut()?;
            if event.flags.contains(LLKHF_INJECTED) || event.dwExtraInfo == REPLAY_TAG {
                return None;
            }
            let down = !event.flags.contains(LLKHF_UP);
            if down {
                hook.gate.reconcile_down(key_is_down);
            }
            let (response, generation) = hook.driver.event(
                &mut hook.gate,
                KeyEvent {
                    key: (event.scanCode << 9)
                        | (u32::from(event.flags.contains(LLKHF_EXTENDED)) << 8)
                        | event.vkCode,
                    code: code(event.vkCode),
                    down,
                    repeat: false,
                    injected: false,
                    modified: modified(),
                    text: None,
                },
            );
            hook.driver.open(response.open, generation);
            let deferred = hook
                .gate
                .update_deferred(response.decision, &mut hook.deferred, || event);
            Some((response.decision, deferred))
        });
        if let Some((decision, deferred)) = result {
            match decision {
                Decision::Pass => {}
                Decision::Consume | Decision::Defer => return LRESULT(1),
                Decision::Replay => {
                    if let Some(press) = deferred {
                        // SAFETY: Both INPUT records are initialised as keyboard
                        // input. The thread-local borrow ended before SendInput.
                        let events = [input(press), input(event)];
                        let sent = unsafe { SendInput(&events, size_of::<INPUT>() as i32) };
                        if sent == 2 {
                            return LRESULT(1);
                        }
                        // A higher-integrity foreground window may refuse
                        // SendInput. Let the current physical edge through.
                    }
                }
            }
        }
    }
    // SAFETY: Forward the exact original parameters to the next hook.
    unsafe { CallNextHookEx(None, action, message, details) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_virtual_keys_and_tags_replayed_inputs() {
        assert_eq!(code(0x09), Some(Code::Tab));
        assert_eq!(code(0x20), Some(Code::Space));
        assert_eq!(code(0x70), Some(Code::F1));
        assert_eq!(code(0x7b), Some(Code::F12));
        assert_eq!(code(0x41), None);

        let raw = KBDLLHOOKSTRUCT {
            vkCode: 0x09,
            scanCode: 0x0f,
            flags: LLKHF_UP | LLKHF_EXTENDED,
            time: 0,
            dwExtraInfo: 0,
        };
        let built = input(raw);
        let kb = unsafe { built.Anonymous.ki };
        assert_eq!(kb.dwExtraInfo, REPLAY_TAG);
        assert_eq!(kb.wScan, 0x0f);
        assert!(kb.dwFlags.contains(KEYEVENTF_SCANCODE));
        assert!(kb.dwFlags.contains(KEYEVENTF_KEYUP));
        assert!(kb.dwFlags.contains(KEYEVENTF_EXTENDEDKEY));
    }
}
