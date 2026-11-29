//! Root-window passive grabs for configured keys. The keyboard is only
//! grabbed during an activation gesture, and normal modifier combinations
//! continue to reach the focused application.

use std::collections::{BTreeMap, VecDeque};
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Edge {
    key: u8,
    down: bool,
}

impl Edge {
    fn physical(event: &Event) -> Option<Self> {
        let (key, down) = match event {
            Event::KeyPress(key) => (key, true),
            Event::KeyRelease(key) => (key, false),
            _ => return None,
        };
        (key.response_type & 0x80 == 0).then_some(Self {
            key: key.detail,
            down,
        })
    }
}

#[derive(Default)]
struct EventQueue {
    pending: VecDeque<(Event, u64)>,
    resets: Vec<(u64, Edge)>,
}

impl EventQueue {
    fn next(&mut self, connection: &RustConnection) -> Result<Option<(Event, u64)>> {
        if let Some(event) = self.pending.pop_front() {
            return Ok(Some(event));
        }
        Ok(connection.poll_for_event_with_sequence()?)
    }

    fn reset_event(&mut self, sequence: u64, edge: Edge) -> bool {
        self.resets.retain(|(earlier, _)| *earlier >= sequence);
        if let Some(index) = self
            .resets
            .iter()
            .position(|reset| *reset == (sequence, edge))
        {
            self.resets.swap_remove(index);
            true
        } else {
            false
        }
    }
}

#[derive(Default)]
struct BufferedKeys {
    edges: Vec<Edge>,
    // (State before the first buffered edge, state currently on the server).
    states: BTreeMap<u8, (bool, bool)>,
}

impl BufferedKeys {
    fn record(&mut self, edge: Edge) {
        self.states
            .entry(edge.key)
            .or_insert((!edge.down, edge.down))
            .1 = edge.down;
        self.edges.push(edge);
    }

    fn rewinds(&mut self) -> impl Iterator<Item = Edge> + '_ {
        self.states
            .iter_mut()
            .filter_map(|(&key, (before, actual))| {
                if before == actual {
                    return None;
                }
                *actual = *before;
                Some(Edge { key, down: *before })
            })
    }
}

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

    // Reset the trigger while the explicit grab still owns the keyboard.
    // Taking the grab thaws physical edges that raced the timer, so collect
    // those edges and replay them to the original focus before opening.
    fn finish_hold(
        &self,
        grabbed: &[u8],
        key: u8,
        first_unrelated: Option<Edge>,
        queue: &mut EventQueue,
    ) -> Result<()> {
        let conn = &self.connection;
        conn.grab_server()?.check()?;
        let result = (|| {
            // Keep Gimbal's passive grabs out of the replay. Removing them
            // does not release the current active keyboard grab.
            for &key in grabbed {
                self.ungrab(key)?;
            }
            self.take_keyboard(CURRENT_TIME)?;
            self.fake(key, false)?;
            let mut buffered = BufferedKeys::default();
            if let Some(edge) = first_unrelated {
                buffered.record(edge);
            }
            loop {
                self.collect_grabbed(key, queue, &mut buffered)?;
                let mut rewound = false;
                for edge in buffered.rewinds() {
                    queue.resets.push((self.fake(edge.key, edge.down)?, edge));
                    rewound = true;
                }
                if rewound {
                    continue;
                }
                conn.ungrab_keyboard(CURRENT_TIME)?.check()?;
                // Close the receive side of the grab before replaying. Edges
                // delivered to the grab between the last poll and ungrab
                // still belong to the buffer; later edges go to the focus.
                if !self.collect_grabbed(key, queue, &mut buffered)? {
                    break;
                }
                self.take_keyboard(CURRENT_TIME)?;
            }
            for edge in buffered.edges {
                self.fake(edge.key, edge.down)?;
            }
            for &key in grabbed {
                self.grab(key)?;
            }
            Ok(())
        })();
        conn.ungrab_server()?.check()?;
        result
    }

    fn collect_grabbed(
        &self,
        muted: u8,
        queue: &mut EventQueue,
        buffered: &mut BufferedKeys,
    ) -> Result<bool> {
        let mut added = false;
        while let Some((event, sequence)) = self.connection.poll_for_event_with_sequence()? {
            if let Some(edge) = Edge::physical(&event) {
                if edge.key != muted && !queue.reset_event(sequence, edge) {
                    buffered.record(edge);
                    added = true;
                }
            } else {
                queue.pending.push_back((event, sequence));
            }
        }
        Ok(added)
    }

    fn replay(
        &self,
        grabbed: &[u8],
        original: u8,
        event: KeyPressEvent,
        down: bool,
    ) -> Result<Vec<(u64, Edge)>> {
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
                ignored.push((
                    self.fake(event.detail, false)?,
                    Edge {
                        key: event.detail,
                        down: false,
                    },
                ));
                ignored.push((
                    self.fake(original, false)?,
                    Edge {
                        key: original,
                        down: false,
                    },
                ));
            }
            // XTest has no event tag. Removing passive grabs in this atomic
            // server transaction prevents our own replay from retriggering.
            for &key in grabbed {
                self.ungrab(key)?;
            }
            conn.ungrab_keyboard(CURRENT_TIME)?.check()?;
            self.fake(original, true)?;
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
    let mut queue = EventQueue::default();
    loop {
        while let Some((event, sequence)) = queue.next(&keyboard.connection)? {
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
            if queue.reset_event(
                sequence,
                Edge {
                    key: event.detail,
                    down,
                },
            ) {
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
                        let edge = Edge {
                            key: event.detail,
                            down,
                        };
                        keyboard.finish_hold(&grabbed, first, Some(edge), &mut queue)?;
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
                        queue
                            .resets
                            .extend(keyboard.replay(&grabbed, first, event, down)?);
                    }
                    gate.down.clear();
                }
            }
            keyboard.connection.flush()?;
            driver.open(response.open, generation);
        }
        let (path, generation) = driver.expire(&mut gate);
        if let Some(key) = original.filter(|&key| gate.swallowed.contains(&u32::from(key))) {
            keyboard.finish_hold(&grabbed, key, None, &mut queue)?;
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
    fn buffered_edges_preserve_order_and_restore_pre_grab_key_state() {
        let mut buffer = BufferedKeys::default();
        let first_down = Edge {
            key: 20,
            down: true,
        };
        let first_up = Edge {
            key: 20,
            down: false,
        };
        let held_down = Edge {
            key: 21,
            down: true,
        };
        let existing_up = Edge {
            key: 22,
            down: false,
        };
        for edge in [first_down, held_down, first_up, existing_up] {
            buffer.record(edge);
        }
        assert_eq!(buffer.edges, [first_down, held_down, first_up, existing_up]);
        let rewinds: Vec<_> = buffer.rewinds().collect();
        assert_eq!(
            rewinds,
            [
                Edge {
                    key: 21,
                    down: false
                },
                Edge {
                    key: 22,
                    down: true
                }
            ]
        );
        assert!(buffer.rewinds().next().is_none());
    }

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
