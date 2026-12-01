//! The Windows low-level hook keeps the original scan codes across replay.

use std::cell::RefCell;
use std::collections::HashSet;
use std::mem::size_of;

use tauri_plugin_global_shortcut::Code;
use windows::Win32::Foundation::{HINSTANCE, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, GetKeyboardLayout, INPUT, INPUT_0, INPUT_KEYBOARD,
    KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE,
    SendInput, ToUnicodeEx, VIRTUAL_KEY, VK_CAPITAL, VK_CONTROL, VK_ESCAPE, VK_LCONTROL, VK_LMENU,
    VK_LSHIFT, VK_LWIN, VK_MENU, VK_NUMLOCK, VK_RCONTROL, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SCROLL,
    VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetForegroundWindow, GetMessageW, GetWindowThreadProcessId,
    HC_ACTION, KBDLLHOOKSTRUCT, KBDLLHOOKSTRUCT_FLAGS, KillTimer, LLKHF_EXTENDED, LLKHF_INJECTED,
    LLKHF_UP, MSG, SetTimer, SetWindowsHookExW, UnhookWindowsHookEx, WH_KEYBOARD_LL, WM_TIMER,
};

use super::super::hyper::HyperKey;
use super::{Decision, Driver, HyperGate, HyperResponse, HyperTap, InputGate, KeyEvent};

const REPLAY_TAG: usize = 0x4749_4d42;
// Windows emits this synthetic left Control edge immediately before AltGr.
const ALTGR_CONTROL_SCAN: u32 = 0x021d;

struct Hook {
    driver: Driver,
    gate: InputGate,
    hyper: Hyper,
    generation: u64,
    deferred: Option<KBDLLHOOKSTRUCT>,
    altgr_control_swallowed: bool,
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
            hyper: Hyper::default(),
            generation: 0,
            deferred: None,
            altgr_control_swallowed: false,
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
                let (version, releases) =
                    HOOK.with_borrow_mut(|slot| slot.as_mut().map(Hook::tick).unwrap_or_default());
                release_chords(&releases);
                let applied = &driver.input.windows_applied;
                *super::lock(&applied.version) = version;
                applied.changed.notify_all();
            } else {
                DispatchMessageW(&msg);
            }
        };
        let releases = HOOK.with_borrow_mut(|slot| {
            slot.take()
                .map(|mut hook| hook.hyper.cancel())
                .unwrap_or_default()
        });
        release_chords(&releases);
        let _ = KillTimer(None, timer);
        let _ = UnhookWindowsHookEx(hook);
        if result.is_ok() {
            driver.capability(false, None);
        }
        result
    }
}

fn code(key: u32) -> Option<Code> {
    Some(match key {
        0x09 => Code::Tab,
        0x13 => Code::Pause,
        0x14 => Code::CapsLock,
        0x20 => Code::Space,
        0x2d => Code::Insert,
        0x5c => Code::MetaRight,
        0x5d => Code::ContextMenu,
        0x91 => Code::ScrollLock,
        0xa3 => Code::ControlRight,
        0xa5 => Code::AltRight,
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
        0x7c => Code::F13,
        0x7d => Code::F14,
        0x7e => Code::F15,
        0x7f => Code::F16,
        0x80 => Code::F17,
        0x81 => Code::F18,
        0x82 => Code::F19,
        0x83 => Code::F20,
        0x84 => Code::F21,
        0x85 => Code::F22,
        0x86 => Code::F23,
        0x87 => Code::F24,
        _ => return None,
    })
}

fn modified() -> bool {
    [VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN]
        .into_iter()
        // SAFETY: GetAsyncKeyState accepts these virtual-key constants.
        .any(|key| unsafe { GetAsyncKeyState(i32::from(key.0)) } < 0)
}

fn typed_char(buffer: &[u16], count: i32) -> Option<char> {
    let units = buffer.get(..usize::try_from(count).ok()?)?;
    let mut chars = char::decode_utf16(units.iter().copied());
    match (chars.next(), chars.next()) {
        (Some(Ok(c)), None) if !c.is_control() => Some(c),
        _ => None,
    }
}

fn typed(event: KBDLLHOOKSTRUCT) -> Option<char> {
    let mut state = [0_u8; 256];
    let mut buffer = [0_u16; 8];
    // SAFETY: The virtual keys index the 256-byte keyboard state. The
    // foreground window's thread supplies the layout, and bit 2 asks
    // ToUnicodeEx to leave the keyboard's dead-key state alone.
    let count = unsafe {
        for key in [
            VK_SHIFT,
            VK_LSHIFT,
            VK_RSHIFT,
            VK_CONTROL,
            VK_LCONTROL,
            VK_RCONTROL,
            VK_MENU,
            VK_LMENU,
            VK_RMENU,
        ] {
            if GetAsyncKeyState(i32::from(key.0)) < 0 {
                state[usize::from(key.0)] = 0x80;
            }
        }
        for key in [VK_CAPITAL, VK_NUMLOCK, VK_SCROLL] {
            state[usize::from(key.0)] = (GetKeyState(i32::from(key.0)) & 1) as u8;
        }
        state[usize::try_from(event.vkCode).ok()?] |= 0x80;
        let thread = GetWindowThreadProcessId(GetForegroundWindow(), None);
        let layout = GetKeyboardLayout(thread);
        ToUnicodeEx(
            event.vkCode,
            event.scanCode,
            &state,
            &mut buffer,
            4,
            Some(layout),
        )
    };
    typed_char(&buffer, count)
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
    // Pause has an E1 scan sequence, which SendInput cannot express with
    // the extended-key flag. Replay it by virtual key.
    let by_scan = event.scanCode != 0 && event.vkCode != 0x13;
    if by_scan {
        flags |= KEYEVENTF_SCANCODE;
    }
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(if by_scan { 0 } else { event.vkCode as u16 }),
                wScan: if by_scan { event.scanCode as u16 } else { 0 },
                dwFlags: flags,
                time: 0,
                dwExtraInfo: REPLAY_TAG,
            },
        },
    }
}

fn hyper_key(key: HyperKey) -> VIRTUAL_KEY {
    match key {
        HyperKey::CapsLock => VK_CAPITAL,
        HyperKey::RightCommand => VK_RWIN,
        HyperKey::RightOption => VK_RMENU,
        HyperKey::RightControl => VK_RCONTROL,
        HyperKey::RightShift => VK_RSHIFT,
        HyperKey::LeftCommand => VK_LWIN,
        HyperKey::LeftOption => VK_LMENU,
        HyperKey::LeftControl => VK_LCONTROL,
        HyperKey::LeftShift => VK_LSHIFT,
    }
}

const MODIFIER_PAIRS: [(VIRTUAL_KEY, VIRTUAL_KEY); 4] = [
    (VK_LCONTROL, VK_RCONTROL),
    (VK_LMENU, VK_RMENU),
    (VK_LWIN, VK_RWIN),
    (VK_LSHIFT, VK_RSHIFT),
];

fn virtual_input(key: VIRTUAL_KEY, down: bool) -> INPUT {
    let mut flags = KBDLLHOOKSTRUCT_FLAGS::default();
    if matches!(key, VK_LWIN | VK_RWIN | VK_RCONTROL | VK_RMENU) {
        flags |= LLKHF_EXTENDED;
    }
    if !down {
        flags |= LLKHF_UP;
    }
    input(KBDLLHOOKSTRUCT {
        vkCode: u32::from(key.0),
        flags,
        ..KBDLLHOOKSTRUCT::default()
    })
}

fn encoded(event: KBDLLHOOKSTRUCT) -> u32 {
    (event.scanCode << 9) | (u32::from(event.flags.contains(LLKHF_EXTENDED)) << 8) | event.vkCode
}

fn released(mut event: KBDLLHOOKSTRUCT) -> INPUT {
    event.flags |= LLKHF_UP;
    input(event)
}

fn send(events: &[INPUT]) -> usize {
    if events.is_empty() {
        return 0;
    }
    // SAFETY: The slice contains initialized INPUT records, tagged to pass
    // straight through our hook.
    unsafe { SendInput(events, size_of::<INPUT>() as i32) as usize }
}

fn modifier_keys(include_shift: bool, mut is_down: impl FnMut(u32) -> bool) -> Vec<VIRTUAL_KEY> {
    MODIFIER_PAIRS[..if include_shift { 4 } else { 3 }]
        .iter()
        .filter_map(|&(left, right)| {
            (!is_down(u32::from(left.0)) && !is_down(u32::from(right.0))).then_some(left)
        })
        .collect()
}

fn chord_inputs(event: KBDLLHOOKSTRUCT, modifiers: &[VIRTUAL_KEY]) -> Vec<INPUT> {
    let mut events: Vec<_> = modifiers
        .iter()
        .map(|key| virtual_input(*key, true))
        .collect();
    events.push(input(event));
    events.extend(modifiers.iter().rev().map(|key| virtual_input(*key, false)));
    events
}

fn send_chord(event: KBDLLHOOKSTRUCT, modifiers: &[VIRTUAL_KEY]) -> bool {
    let events = chord_inputs(event, modifiers);
    let sent = send(&events);
    if sent < events.len() {
        // SendInput inserts a prefix of the batch. Balance each modifier
        // press that was inserted before Windows rejected the rest.
        let pressed = sent.min(modifiers.len());
        let released = sent.saturating_sub(modifiers.len() + 1);
        let missing: Vec<_> = modifiers[..pressed]
            .iter()
            .rev()
            .skip(released)
            .map(|key| virtual_input(*key, false))
            .collect();
        send(&missing);
    }
    sent > modifiers.len()
}

#[derive(Default)]
struct Hyper {
    gate: HyperGate,
    /// The physical source was swallowed and still owes its release.
    source: Option<u32>,
    /// Chord keys delivered to the OS whose physical release has not arrived.
    chords: Vec<KBDLLHOOKSTRUCT>,
    /// Physical keys whose corresponding release was handled during cancel.
    swallowed: HashSet<u32>,
}

impl Hyper {
    fn cancel(&mut self) -> Vec<KBDLLHOOKSTRUCT> {
        if let Some(source) = self.source.take() {
            self.swallowed.insert(source);
        }
        let releases: Vec<_> = self.chords.drain(..).rev().collect();
        self.swallowed.extend(releases.iter().copied().map(encoded));
        releases
    }

    fn sent(&mut self, event: KBDLLHOOKSTRUCT, down: bool, delivered: bool) {
        let key = encoded(event);
        let tracked = self.chords.iter().position(|press| encoded(*press) == key);
        if down && delivered && tracked.is_none() {
            self.chords.push(event);
        } else if !down && let Some(index) = tracked {
            self.chords.remove(index);
        }
    }
}

fn release_chords(releases: &[KBDLLHOOKSTRUCT]) {
    let events: Vec<_> = releases.iter().copied().map(released).collect();
    let sent = send(&events);
    if sent < releases.len() {
        // If SendInput could not deliver a release, let its physical up
        // reach the OS instead of leaving the injected down unbalanced.
        HOOK.with_borrow_mut(|slot| {
            if let Some(hook) = slot.as_mut() {
                for &event in &releases[sent..] {
                    hook.hyper.swallowed.remove(&encoded(event));
                }
            }
        });
    }
}

enum Output {
    Native(Decision, Option<KBDLLHOOKSTRUCT>),
    Consume(Vec<INPUT>),
    Chord {
        include_shift: bool,
        source: VIRTUAL_KEY,
    },
}

impl Hook {
    fn sync(&mut self) -> (u64, Vec<KBDLLHOOKSTRUCT>) {
        let (version, generation) = {
            let rules = super::lock(&self.driver.input.rules);
            (rules.version, rules.cancelled)
        };
        let releases = if generation == self.generation {
            Vec::new()
        } else {
            self.generation = generation;
            self.hyper.gate.sync_cancel(generation);
            self.hyper.cancel()
        };
        (version, releases)
    }

    fn tick(&mut self) -> (u64, Vec<KBDLLHOOKSTRUCT>) {
        let (version, mut releases) = self.sync();
        // A secure desktop (for example, a UAC prompt) can drop physical
        // releases. Forget the old gesture before input returns to this hook.
        // SAFETY: Querying the current foreground window takes no arguments.
        if (self.hyper.source.is_some()
            || !self.hyper.chords.is_empty()
            || !self.hyper.swallowed.is_empty()
            || self.altgr_control_swallowed)
            && unsafe { GetForegroundWindow() }.is_invalid()
        {
            self.hyper.gate = HyperGate::default();
            releases.extend(self.hyper.cancel());
            self.hyper.swallowed.clear();
            self.altgr_control_swallowed = false;
        }
        self.driver.tick(&mut self.gate);
        (version, releases)
    }

    fn altgr_control(&mut self, down: bool) -> bool {
        if !down {
            return std::mem::take(&mut self.altgr_control_swallowed);
        }
        if !self.altgr_control_swallowed && !key_is_down(u32::from(VK_RMENU.0)) {
            let rules = super::lock(&self.driver.input.rules);
            self.altgr_control_swallowed = rules
                .hyper
                .is_some_and(|config| config.key == HyperKey::RightOption)
                || (!rules.paused
                    && !rules.menu_open
                    && rules.bindings.contains_key(&Code::AltRight));
        }
        self.altgr_control_swallowed
    }

    fn event(&mut self, event: KBDLLHOOKSTRUCT, down: bool) -> Output {
        let key = encoded(event);
        if self.hyper.swallowed.contains(&key) {
            if !down {
                self.hyper.swallowed.remove(&key);
            }
            return Output::Consume(Vec::new());
        }
        if let Some(config) = self.driver.hyper_config() {
            let hyper_vk = hyper_key(config.key);
            let source = self.hyper.source == Some(key)
                || (down && event.vkCode == u32::from(hyper_vk.0) && !key_is_down(key));
            if source || self.hyper.source.is_some() {
                let (response, generation) = self.driver.hyper_event(
                    &mut self.hyper.gate,
                    source,
                    down,
                    self.hyper.source == Some(key),
                    Some(self.generation),
                );
                match response {
                    HyperResponse::Consume { tap } => {
                        self.hyper.source = down.then_some(key);
                        let mut replay = Vec::new();
                        if down
                            && self.gate.pending.take().is_some()
                            && let Some(press) = self.deferred.take()
                        {
                            replay.push(input(press));
                        }
                        match tap {
                            HyperTap::None => {}
                            HyperTap::OpenLeader(path) => self.driver.open(Some(path), generation),
                            HyperTap::SendEscape => {
                                replay.extend([
                                    virtual_input(VK_ESCAPE, true),
                                    virtual_input(VK_ESCAPE, false),
                                ]);
                            }
                            HyperTap::ToggleCapsLock => {
                                replay.extend([
                                    virtual_input(VK_CAPITAL, true),
                                    virtual_input(VK_CAPITAL, false),
                                ]);
                            }
                        }
                        return Output::Consume(replay);
                    }
                    HyperResponse::Chord { include_shift, .. }
                        if !MODIFIER_PAIRS.iter().any(|&(left, right)| {
                            [left, right]
                                .into_iter()
                                .any(|key| u32::from(key.0) == event.vkCode)
                        }) && (down
                            || self.hyper.chords.iter().any(|press| encoded(*press) == key)) =>
                    {
                        return Output::Chord {
                            include_shift,
                            source: hyper_vk,
                        };
                    }
                    HyperResponse::Chord { .. } => {
                        // Physical modifiers keep their normal state. An up
                        // edge without a Hyper press also passes unchanged.
                        return Output::Native(Decision::Pass, None);
                    }
                    HyperResponse::Pass => {}
                }
            }
        }
        if !down {
            self.hyper.sent(event, false, false);
        }
        if down {
            self.gate.reconcile_down(key_is_down);
        }
        let text = (down && (self.gate.pending.is_some() || self.gate.holding.is_some()))
            .then(|| typed(event))
            .flatten();
        let (response, generation) = self.driver.event(
            &mut self.gate,
            KeyEvent {
                key,
                code: code(event.vkCode).filter(|code| match code {
                    Code::CapsLock => false, // Only Hyper can open a Caps Lock leader.
                    Code::Insert => event.flags.contains(LLKHF_EXTENDED), // Numpad 0 also sends VK_INSERT.
                    _ => true,
                }),
                down,
                repeat: false,
                injected: false,
                modified: modified(),
                text,
            },
        );
        self.driver.open(response.open, generation);
        let deferred = self
            .gate
            .update_deferred(response.decision, &mut self.deferred, || event);
        Output::Native(response.decision, deferred)
    }
}

unsafe extern "system" fn callback(action: i32, message: WPARAM, details: LPARAM) -> LRESULT {
    if action == HC_ACTION as i32 {
        // SAFETY: WH_KEYBOARD_LL supplies a KBDLLHOOKSTRUCT for HC_ACTION.
        let event = unsafe { *(details.0 as *const KBDLLHOOKSTRUCT) };
        let down = !event.flags.contains(LLKHF_UP);
        if event.dwExtraInfo != REPLAY_TAG && event.scanCode == ALTGR_CONTROL_SCAN {
            // Capture the companion edge with Right Alt so it cannot prevent
            // the native gate from recognising Right Alt on its own.
            if HOOK
                .with_borrow_mut(|slot| slot.as_mut().is_some_and(|hook| hook.altgr_control(down)))
            {
                return LRESULT(1);
            }
        } else if !event.flags.contains(LLKHF_INJECTED) && event.dwExtraInfo != REPLAY_TAG {
            let (_, releases) =
                HOOK.with_borrow_mut(|slot| slot.as_mut().map(Hook::sync).unwrap_or_default());
            release_chords(&releases);
            let output =
                HOOK.with_borrow_mut(|slot| slot.as_mut().map(|hook| hook.event(event, down)));
            match output {
                Some(Output::Consume(replay)) => {
                    send(&replay);
                    return LRESULT(1);
                }
                Some(Output::Chord {
                    include_shift,
                    source,
                }) => {
                    let modifiers = modifier_keys(include_shift, |key| {
                        key != u32::from(source.0) && key_is_down(key)
                    });
                    let delivered = send_chord(event, &modifiers);
                    HOOK.with_borrow_mut(|slot| {
                        if let Some(hook) = slot.as_mut() {
                            hook.hyper.sent(event, down, delivered);
                        }
                    });
                    if delivered {
                        return LRESULT(1);
                    }
                }
                Some(Output::Native(Decision::Consume | Decision::Defer, _)) => return LRESULT(1),
                Some(Output::Native(Decision::Replay, Some(press))) => {
                    if send(&[input(press), input(event)]) == 2 {
                        return LRESULT(1);
                    }
                    // A higher-integrity foreground window may refuse
                    // SendInput. Let the current physical edge through.
                }
                _ => {}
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
    fn key_table_covers_all_non_macos_native_keys() {
        let codes: HashSet<_> = (0..=255).filter_map(code).collect();
        assert_eq!(
            codes,
            super::super::super::model::NATIVE_CODES
                .iter()
                .copied()
                .collect()
        );
        assert_eq!(code(0x5c), Some(Code::MetaRight));
        assert_eq!(code(0xa5), Some(Code::AltRight));
        assert_eq!(code(0xa3), Some(Code::ControlRight));
    }

    #[test]
    fn reads_one_printable_unicode_character_and_ignores_dead_keys() {
        assert_eq!(typed_char(&[b'f' as u16, 0], 1), Some('f'));
        assert_eq!(typed_char(&[0x00e9], 1), Some('é'));
        assert_eq!(typed_char(&[0xd83d, 0xde00], 2), Some('😀'));
        assert_eq!(typed_char(&[0x00b4], -1), None);
        assert_eq!(typed_char(&[0x0008], 1), None);
        assert_eq!(typed_char(&[0xd83d], 1), None);
        assert_eq!(typed_char(&[0x0061, 0x0062], 2), None);
        assert_eq!(typed_char(&[0], 0), None);
    }

    #[test]
    fn hyper_wraps_the_original_edge_and_keeps_physical_modifiers_down() {
        let modifiers = modifier_keys(true, |key| key == u32::from(VK_RCONTROL.0));
        assert_eq!(modifiers, [VK_LMENU, VK_LWIN, VK_LSHIFT]);
        assert_eq!(
            modifier_keys(false, |_| false),
            [VK_LCONTROL, VK_LMENU, VK_LWIN]
        );
        let chord = KBDLLHOOKSTRUCT {
            vkCode: 0x4b,
            scanCode: 0x25,
            ..KBDLLHOOKSTRUCT::default()
        };
        let events: Vec<_> = chord_inputs(chord, &modifiers)
            .iter()
            .map(|event| unsafe { event.Anonymous.ki })
            .collect();
        assert_eq!(
            events.iter().map(|event| event.wVk).collect::<Vec<_>>(),
            [
                VK_LMENU,
                VK_LWIN,
                VK_LSHIFT,
                VIRTUAL_KEY(0),
                VK_LSHIFT,
                VK_LWIN,
                VK_LMENU,
            ]
        );
        assert_eq!(events[3].wScan, chord.scanCode as u16);
        assert!(events.iter().all(|event| event.dwExtraInfo == REPLAY_TAG));
        assert!(
            events[..4]
                .iter()
                .all(|event| !event.dwFlags.contains(KEYEVENTF_KEYUP))
        );
        assert!(
            events[4..]
                .iter()
                .all(|event| event.dwFlags.contains(KEYEVENTF_KEYUP))
        );
    }

    #[test]
    fn cancel_releases_every_delivered_key_and_swallows_the_physical_releases() {
        let first = KBDLLHOOKSTRUCT {
            vkCode: 0x4b,
            scanCode: 0x25,
            ..KBDLLHOOKSTRUCT::default()
        };
        let second = KBDLLHOOKSTRUCT {
            vkCode: 0x47,
            scanCode: 0x22,
            ..KBDLLHOOKSTRUCT::default()
        };
        let mut hyper = Hyper {
            source: Some(u32::from(VK_CAPITAL.0)),
            ..Hyper::default()
        };
        hyper.sent(first, true, true);
        hyper.sent(first, true, true);
        hyper.sent(second, true, true);
        let releases = hyper.cancel();
        assert_eq!(
            releases.iter().copied().map(encoded).collect::<Vec<_>>(),
            [encoded(second), encoded(first)]
        );
        assert!(
            releases
                .into_iter()
                .map(released)
                .all(|event| unsafe { event.Anonymous.ki.dwFlags.contains(KEYEVENTF_KEYUP) })
        );
        assert_eq!(hyper.source, None);
        assert!(hyper.swallowed.contains(&u32::from(VK_CAPITAL.0)));
        assert!(hyper.swallowed.contains(&encoded(first)));
        assert!(hyper.swallowed.contains(&encoded(second)));
        assert!(hyper.cancel().is_empty());
    }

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
