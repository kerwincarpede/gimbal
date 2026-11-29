//! Root-window passive grabs for configured keys. The keyboard is only
//! grabbed during an activation gesture, and normal modifier combinations
//! continue to reach the focused application.

use std::collections::BTreeMap;
use std::time::Duration;

use tauri_plugin_global_shortcut::Code;
use x11rb::CURRENT_TIME;
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xkb::{BoolCtrl, ConnectionExt as _, ID, PerClientFlag};
use x11rb::protocol::xproto::{
    Allow, ConnectionExt, GrabMode, GrabStatus, KEY_PRESS_EVENT, KEY_RELEASE_EVENT, KeyPressEvent,
    ModMask, Window,
};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;

use super::{Decision, Driver, InputGate, KeyEvent, lock};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub(super) fn start(driver: Driver) {
    std::thread::spawn(move || {
        if let Err(error) = run(&driver) {
            driver.capability(
                false,
                Some(format!("X11 key capture is unavailable. {error}")),
            );
        }
    });
}

const KEYS: &[(u32, Code)] = &[
    (0xff09, Code::Tab),
    (0x20, Code::Space),
    (0xffbe, Code::F1),
    (0xffbf, Code::F2),
    (0xffc0, Code::F3),
    (0xffc1, Code::F4),
    (0xffc2, Code::F5),
    (0xffc3, Code::F6),
    (0xffc4, Code::F7),
    (0xffc5, Code::F8),
    (0xffc6, Code::F9),
    (0xffc7, Code::F10),
    (0xffc8, Code::F11),
    (0xffc9, Code::F12),
];

struct Keyboard {
    connection: RustConnection,
    root: Window,
    keys: BTreeMap<u8, Code>,
    locks: Vec<ModMask>,
}

impl Keyboard {
    fn new() -> Result<Self> {
        let (connection, screen) = x11rb::connect(None)?;
        connection.xtest_get_version(2, 2)?.reply()?;
        if !enable_detectable_repeat(&connection)? {
            return Err("The X server lacks detectable keyboard repeat.".into());
        }
        let root = connection.setup().roots[screen].root;
        let mut keyboard = Self {
            connection,
            root,
            keys: BTreeMap::new(),
            locks: Vec::new(),
        };
        keyboard.read_mapping()?;
        Ok(keyboard)
    }

    fn read_mapping(&mut self) -> Result<()> {
        let conn = &self.connection;
        let min = conn.setup().min_keycode;
        let max = conn.setup().max_keycode;
        let keyboard = conn.get_keyboard_mapping(min, max - min + 1)?.reply()?;
        let modifiers = conn.get_modifier_mapping()?.reply()?;
        let keysyms = keyboard
            .keysyms
            .chunks_exact(usize::from(keyboard.keysyms_per_keycode));
        let mut lock_keys = Vec::new();
        self.keys.clear();
        for (keycode, symbols) in (min..=max).zip(keysyms) {
            if let Some((_, code)) = KEYS.iter().find(|(sym, _)| symbols.contains(sym)) {
                self.keys.insert(keycode, *code);
            }
            // Caps Lock, Shift Lock, Num Lock and Scroll Lock.
            if symbols
                .iter()
                .any(|sym| matches!(*sym, 0xffe5 | 0xffe6 | 0xff7f | 0xff14))
            {
                lock_keys.push(keycode);
            }
        }
        let mut locks = vec![0_u16];
        let stride = modifiers.keycodes.len() / 8;
        if stride > 0 {
            for (index, keycodes) in modifiers.keycodes.chunks_exact(stride).enumerate() {
                if keycodes.iter().any(|keycode| lock_keys.contains(keycode)) {
                    let bit = 1_u16 << index;
                    locks.extend(locks.clone().into_iter().map(|mask| mask | bit));
                }
            }
        }
        self.locks = locks.into_iter().map(ModMask::from).collect();
        Ok(())
    }

    fn grab(&self, key: u8) -> Result<()> {
        for &modifiers in &self.locks {
            let result = self
                .connection
                .grab_key(
                    false,
                    self.root,
                    modifiers,
                    key,
                    GrabMode::ASYNC,
                    GrabMode::SYNC,
                )?
                .check();
            if let Err(error) = result {
                self.ungrab(key)?;
                return Err(error.into());
            }
        }
        Ok(())
    }

    fn ungrab(&self, key: u8) -> Result<()> {
        for &modifiers in &self.locks {
            self.connection
                .ungrab_key(key, self.root, modifiers)?
                .check()?;
        }
        Ok(())
    }

    fn fake(&self, key: u8, down: bool) -> Result<u64> {
        let kind = if down {
            KEY_PRESS_EVENT
        } else {
            KEY_RELEASE_EVENT
        };
        let cookie =
            self.connection
                .xtest_fake_input(kind, key, CURRENT_TIME, self.root, 0, 0, 0)?;
        let sequence = cookie.sequence_number();
        cookie.check()?;
        Ok(sequence)
    }

    fn take_keyboard(&self, time: u32) -> Result<()> {
        let status = self
            .connection
            .grab_keyboard(false, self.root, time, GrabMode::ASYNC, GrabMode::ASYNC)?
            .reply()?
            .status;
        if status != GrabStatus::SUCCESS {
            return Err("Could not transfer the X11 keyboard grab.".into());
        }
        Ok(())
    }

    // Reset the swallowed key in the server while the keyboard still
    // routes to us. That stops repeat and makes the later physical release
    // redundant. Release the grab before presenting the menu so selecting
    // an action goes directly to the focused overlay.
    fn finish_hold(&self, key: u8) -> Result<u64> {
        let conn = &self.connection;
        conn.grab_server()?.check()?;
        let result = (|| {
            self.take_keyboard(CURRENT_TIME)?;
            let release = self.fake(key, false);
            conn.ungrab_keyboard(CURRENT_TIME)?.check()?;
            release
        })();
        conn.ungrab_server()?.check()?;
        result
    }

    fn replay(
        &self,
        grabbed: &[u8],
        original: u8,
        event: KeyPressEvent,
        down: bool,
        keep_original: bool,
    ) -> Result<Vec<(u64, u8)>> {
        let conn = &self.connection;
        conn.grab_server()?.check()?;
        let result = (|| {
            let mut ignored = Vec::new();
            if down {
                // The physical keys are down in the core key state, so XTest
                // would ignore another press. Reset both inside an explicit
                // grab before replay. The later physical releases then
                // balance the replayed presses in the focused client.
                self.take_keyboard(event.time)?;
                ignored.push((self.fake(event.detail, false)?, event.detail));
                ignored.push((self.fake(original, false)?, original));
            }
            // XTest has no event tag. Removing passive grabs in this atomic
            // server transaction prevents our own replay from retriggering.
            for &key in grabbed {
                self.ungrab(key)?;
            }
            conn.ungrab_keyboard(CURRENT_TIME)?.check()?;
            if keep_original {
                self.fake(original, true)?;
            }
            self.fake(event.detail, down)?;
            for &key in grabbed {
                self.grab(key)?;
            }
            Ok(ignored)
        })();
        conn.ungrab_server()?.check()?;
        result
    }
}

fn run(driver: &Driver) -> Result<()> {
    let mut keyboard = Keyboard::new()?;
    let mut grabbed = Vec::new();
    let mut gate = InputGate::default();
    let mut original: Option<u8> = None;
    let mut version = None;
    let mut ignored = Vec::<(u64, u8)>::new();
    loop {
        while let Some((event, sequence)) = keyboard.connection.poll_for_event_with_sequence()? {
            let (event, down) = match event {
                Event::KeyPress(event) => (event, true),
                Event::KeyRelease(event) => (event, false),
                Event::MappingNotify(_) => {
                    for key in grabbed.drain(..) {
                        keyboard.ungrab(key)?;
                    }
                    keyboard.read_mapping()?;
                    version = None;
                    continue;
                }
                _ => continue,
            };
            let replayed = !down && ignored.contains(&(sequence, event.detail));
            ignored.retain(|(seq, _)| *seq >= sequence);
            if replayed {
                continue;
            }
            let code = keyboard.keys.get(&event.detail).copied();
            let (response, generation) = driver.event(
                &mut gate,
                KeyEvent {
                    key: u32::from(event.detail),
                    code,
                    down,
                    repeat: false,
                    injected: event.response_type & 0x80 != 0,
                    modified: false, // The passive grabs only accept lock modifiers.
                },
            );
            match response.decision {
                Decision::Defer => {
                    original = Some(event.detail);
                    keyboard
                        .connection
                        .allow_events(Allow::SYNC_KEYBOARD, event.time)?;
                }
                Decision::Consume => {
                    if original == Some(event.detail) && !down {
                        original = None;
                    }
                    keyboard
                        .connection
                        .allow_events(Allow::SYNC_KEYBOARD, event.time)?;
                }
                // SendEvent ignores grabs. A synthetic edge explicitly sent
                // to our grab window is unrelated to the frozen physical queue.
                Decision::Pass if event.response_type & 0x80 != 0 => {}
                Decision::Pass if !gate.swallowed.is_empty() => {
                    if let Some(first) = original.take() {
                        ignored.extend(keyboard.replay(&grabbed, first, event, down, false)?);
                        gate.swallowed.remove(&u32::from(first));
                        gate.down.clear();
                    }
                }
                Decision::Pass => {
                    original = None;
                    gate.down.clear(); // Further edges go directly to the focused client.
                    keyboard
                        .connection
                        .allow_events(Allow::REPLAY_KEYBOARD, event.time)?;
                }
                Decision::Replay => {
                    if let Some(first) = original.take() {
                        ignored.extend(keyboard.replay(&grabbed, first, event, down, true)?);
                    }
                    gate.down.clear();
                }
            }
            keyboard.connection.flush()?;
            driver.open(response.open, generation);
        }
        let (path, generation) = driver.expire(&mut gate);
        if let Some(key) = original.filter(|&key| gate.swallowed.contains(&u32::from(key))) {
            ignored.push((keyboard.finish_hold(key)?, key));
            gate.swallowed.remove(&u32::from(key));
            gate.down.clear();
            original = None;
        }
        driver.open(path, generation);
        let rules = lock(&driver.input.rules);
        if version != Some(rules.version) {
            version = Some(rules.version);
            let wanted: Vec<_> = keyboard
                .keys
                .iter()
                .filter_map(|(&key, code)| {
                    (!rules.paused && rules.bindings.contains_key(code)).then_some(key)
                })
                .collect();
            drop(rules);
            for key in grabbed.drain(..) {
                keyboard.ungrab(key)?;
            }
            let mut error = None;
            for key in wanted {
                match keyboard.grab(key) {
                    Ok(()) => grabbed.push(key),
                    Err(_) => {
                        let code = keyboard.keys[&key];
                        error = Some(format!(
                            "Could not capture {code}. Check for a desktop binding or choose a shortcut."
                        ));
                    }
                }
            }
            {
                let applied = &driver.input.x11_applied;
                *lock(&applied.status) = (version.unwrap_or_default(), error.clone());
                applied.changed.notify_all();
            }
            driver.capability(true, error);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

// DetectableAutoRepeat is per connection. A repeat is then always a press
// without the synthetic release an ordinary core client would receive.
fn enable_detectable_repeat(conn: &RustConnection) -> Result<bool> {
    if !conn.xkb_use_extension(1, 0)?.reply()?.supported {
        return Ok(false);
    }
    let repeat = PerClientFlag::DETECTABLE_AUTO_REPEAT;
    let reply = conn
        .xkb_per_client_flags(
            u16::from(ID::USE_CORE_KBD),
            repeat,
            repeat,
            BoolCtrl::default(),
            BoolCtrl::default(),
            BoolCtrl::default(),
        )?
        .reply()?;
    Ok(reply.value.contains(repeat))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_table_covers_all_non_macos_native_keys() {
        let codes: std::collections::HashSet<_> = KEYS.iter().map(|(_, code)| *code).collect();
        for expected in [
            Code::Tab,
            Code::Space,
            Code::F1,
            Code::F2,
            Code::F3,
            Code::F4,
            Code::F5,
            Code::F6,
            Code::F7,
            Code::F8,
            Code::F9,
            Code::F10,
            Code::F11,
            Code::F12,
        ] {
            assert!(codes.contains(&expected), "{expected:?}");
        }
        assert!(!codes.contains(&Code::MetaRight));
    }
}
