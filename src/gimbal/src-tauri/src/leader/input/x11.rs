//! Root-window passive grabs for configured keys. The keyboard is only
//! grabbed during an activation gesture, and normal modifier combinations
//! continue to reach the focused application.

use std::collections::{BTreeMap, VecDeque};
use std::time::Duration;

use tauri_plugin_global_shortcut::Code;
use x11rb::CURRENT_TIME;
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xkb::{BoolCtrl, ConnectionExt as _, Group, ID, PerClientFlag};
use x11rb::protocol::xproto::{
    Allow, ConnectionExt, GrabMode, GrabStatus, KEY_PRESS_EVENT, KEY_RELEASE_EVENT, KeyButMask,
    KeyPressEvent, ModMask, Window,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct XkbLockState {
    mods: u8,
    group: u8,
}

impl XkbLockState {
    fn from_event_state(state: KeyButMask, lock_mask: u8) -> Self {
        let bits = u16::from(state);
        Self {
            mods: (bits as u8) & lock_mask,
            group: ((bits >> 13) & 0x3) as u8,
        }
    }
}

fn has_other_key_down(keys: &[u8; 32], key: u8) -> bool {
    keys.iter().enumerate().any(|(byte, &bits)| {
        let mask = if byte == usize::from(key / 8) {
            bits & !(1 << (key % 8))
        } else {
            bits
        };
        mask != 0
    })
}

struct Keyboard {
    connection: RustConnection,
    root: Window,
    keys: BTreeMap<u8, Code>,
    locks: Vec<ModMask>,
    lock_mask: u8,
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
            lock_mask: 0,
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
        let mut lock_mask = 0_u8;
        let stride = modifiers.keycodes.len() / 8;
        if stride > 0 {
            for (index, keycodes) in modifiers.keycodes.chunks_exact(stride).enumerate() {
                if keycodes.iter().any(|keycode| lock_keys.contains(keycode)) {
                    let bit = 1_u16 << index;
                    lock_mask |= bit as u8;
                    locks.extend(locks.clone().into_iter().map(|mask| mask | bit));
                }
            }
        }
        self.locks = locks.into_iter().map(ModMask::from).collect();
        self.lock_mask = lock_mask;
        Ok(())
    }

    fn restore_xkb_state(&self, state: XkbLockState) -> Result<()> {
        // Restore locked/latched modifiers and group to the state captured on
        // the trigger press so replaying buffered lock/group keys via XTest
        // applies each toggle once instead of twice.
        let group = match state.group {
            1 => Group::M2,
            2 => Group::M3,
            3 => Group::M4,
            _ => Group::M1,
        };
        self.connection
            .xkb_latch_lock_state(
                u16::from(ID::USE_CORE_KBD),
                ModMask::from(0xff_u16),
                ModMask::from(u16::from(state.mods)),
                true,
                group,
                ModMask::default(),
                false,
                0,
            )?
            .check()?;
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

    fn other_keys_down(&self, key: u8) -> Result<bool> {
        let keys = self.connection.query_keymap()?.reply()?.keys;
        Ok(has_other_key_down(&keys, key))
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

    // Upgrade a passive key grab to an explicit synchronous keyboard grab so
    // releasing the trigger key refreezes queued events instead of terminating
    // the grab before replay can preserve key order.
    fn take_keyboard_sync(&self, time: u32) -> Result<()> {
        let status = self
            .connection
            .grab_keyboard(false, self.root, time, GrabMode::ASYNC, GrabMode::SYNC)?
            .reply()?
            .status;
        if status != GrabStatus::SUCCESS {
            return Err("Could not hold the X11 synchronous keyboard grab.".into());
        }
        Ok(())
    }

    fn drain_and_replay(
        &self,
        muted: Option<u8>,
        initial_state: XkbLockState,
        mut buffered: BufferedKeys,
        queue: &mut EventQueue,
    ) -> Result<()> {
        let conn = &self.connection;
        loop {
            self.collect_grabbed(muted, queue, &mut buffered)?;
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
            if !self.collect_grabbed(muted, queue, &mut buffered)? {
                break;
            }
            self.take_keyboard(CURRENT_TIME)?;
        }
        if !buffered.edges.is_empty() {
            self.restore_xkb_state(initial_state)?;
            for edge in buffered.edges {
                self.fake(edge.key, edge.down)?;
            }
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
        initial_state: XkbLockState,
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
            self.drain_and_replay(Some(key), initial_state, buffered, queue)?;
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
        muted: Option<u8>,
        queue: &mut EventQueue,
        buffered: &mut BufferedKeys,
    ) -> Result<bool> {
        let mut added = false;
        while let Some((event, sequence)) = self.connection.poll_for_event_with_sequence()? {
            if let Some(edge) = Edge::physical(&event) {
                if muted != Some(edge.key) && !queue.reset_event(sequence, edge) {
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
        initial_state: XkbLockState,
        event: KeyPressEvent,
        down: bool,
        queue: &mut EventQueue,
    ) -> Result<()> {
        let conn = &self.connection;
        conn.grab_server()?.check()?;
        let result = (|| {
            // XTest has no event tag. Removing passive grabs in this atomic
            // server transaction prevents our own replay from retriggering.
            for &key in grabbed {
                self.ungrab(key)?;
            }
            // Take the active grab so any physical edges queued behind the
            // synchronous passive grab thaw into our buffer instead of racing
            // ahead of the replayed key or getting stranded without release.
            self.take_keyboard(CURRENT_TIME)?;
            let mut buffered = BufferedKeys::default();
            buffered.record(Edge {
                key: original,
                down: true,
            });
            buffered.record(Edge {
                key: event.detail,
                down,
            });
            self.drain_and_replay(None, initial_state, buffered, queue)?;
            for &key in grabbed {
                self.grab(key)?;
            }
            Ok(())
        })();
        conn.ungrab_server()?.check()?;
        result
    }
}

fn run(driver: &Driver) -> Result<()> {
    let mut keyboard = Keyboard::new()?;
    let mut grabbed = Vec::new();
    let mut gate = InputGate::default();
    let mut original: Option<(u8, XkbLockState)> = None;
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
            // Passive grabs do not observe non-grabbed keys held beforehand.
            // Check live physical key state before deferring so rollover typing
            // (e.g. `e` down, `Space` down) passes straight through.
            let modified = original.is_none()
                && down
                && code.is_some()
                && keyboard.other_keys_down(event.detail)?;
            let (response, generation) = driver.event(
                &mut gate,
                KeyEvent {
                    key: u32::from(event.detail),
                    code,
                    down,
                    repeat: false,
                    injected: event.response_type & 0x80 != 0,
                    modified,
                    text: None,
                },
            );
            match response.decision {
                Decision::Defer => {
                    original = Some((
                        event.detail,
                        XkbLockState::from_event_state(event.state, keyboard.lock_mask),
                    ));
                    keyboard.take_keyboard_sync(event.time)?;
                    keyboard
                        .connection
                        .allow_events(Allow::SYNC_KEYBOARD, event.time)?;
                }
                Decision::Consume => {
                    if original.is_some_and(|(key, _)| key == event.detail) && !down {
                        original = None;
                        keyboard.connection.ungrab_keyboard(CURRENT_TIME)?.check()?;
                    } else {
                        keyboard
                            .connection
                            .allow_events(Allow::SYNC_KEYBOARD, event.time)?;
                    }
                }
                // SendEvent ignores grabs. A synthetic edge explicitly sent
                // to our grab window is unrelated to the frozen physical queue.
                Decision::Pass if event.response_type & 0x80 != 0 => {}
                Decision::Pass if !gate.swallowed.is_empty() => {
                    if let Some((first, initial_state)) = original.take() {
                        let edge = Edge {
                            key: event.detail,
                            down,
                        };
                        keyboard.finish_hold(
                            &grabbed,
                            first,
                            initial_state,
                            Some(edge),
                            &mut queue,
                        )?;
                        gate.swallowed.remove(&u32::from(first));
                        gate.down.clear();
                    }
                }
                Decision::Pass => {
                    if let Some((first, initial_state)) = original.take() {
                        // A prior non-grabbed key released while the trigger
                        // was deferred: cancel pending and replay both edges
                        // instead of dropping the trigger or orphaning pending.
                        gate.pending = None;
                        keyboard.replay(&grabbed, first, initial_state, event, down, &mut queue)?;
                        gate.down.clear();
                    } else {
                        gate.down.clear(); // Further edges go directly to the focused client.
                        keyboard
                            .connection
                            .allow_events(Allow::REPLAY_KEYBOARD, event.time)?;
                    }
                }
                Decision::Replay => {
                    if let Some((first, initial_state)) = original.take() {
                        keyboard.replay(&grabbed, first, initial_state, event, down, &mut queue)?;
                    }
                    gate.down.clear();
                }
            }
            keyboard.connection.flush()?;
            driver.open(response.open, generation);
        }
        let (path, generation) = driver.expire(&mut gate);
        if let Some((key, initial_state)) =
            original.filter(|(key, _)| gate.swallowed.contains(&u32::from(*key)))
        {
            keyboard.finish_hold(&grabbed, key, initial_state, None, &mut queue)?;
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
    fn xkb_lock_state_extracts_locks_and_group_from_event_state() {
        let mask = u16::from(ModMask::LOCK | ModMask::M2) as u8;
        let state = KeyButMask::from(u16::from(ModMask::LOCK | ModMask::SHIFT) | (2_u16 << 13));
        assert_eq!(
            XkbLockState::from_event_state(state, mask),
            XkbLockState {
                mods: u16::from(ModMask::LOCK) as u8,
                group: 2,
            }
        );
    }

    static X11_TEST_LOCK: std::sync::Mutex<Option<RustConnection>> = std::sync::Mutex::new(None);

    fn lock_x11_test() -> std::sync::MutexGuard<'static, Option<RustConnection>> {
        let mut guard = X11_TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        if guard.is_none() {
            *guard = x11rb::connect(None).ok().map(|(conn, _)| conn);
        }
        guard
    }

    #[test]
    fn lock_toggle_followed_by_printable_key_preserves_xkb_state_in_x11() {
        if std::env::var_os("DISPLAY").is_none() {
            return;
        }
        let _guard = lock_x11_test();
        use x11rb::protocol::xproto::{CreateWindowAux, EventMask, InputFocus, WindowClass};
        use x11rb::{COPY_DEPTH_FROM_PARENT, COPY_FROM_PARENT};

        let (receiver, screen) = x11rb::connect(None).unwrap();
        let (sender, _) = x11rb::connect(None).unwrap();
        let root = receiver.setup().roots[screen].root;
        let window = receiver.generate_id().unwrap();
        receiver
            .create_window(
                COPY_DEPTH_FROM_PARENT,
                window,
                root,
                0,
                0,
                400,
                300,
                0,
                WindowClass::INPUT_OUTPUT,
                COPY_FROM_PARENT,
                &CreateWindowAux::new().event_mask(EventMask::KEY_PRESS | EventMask::KEY_RELEASE),
            )
            .unwrap()
            .check()
            .unwrap();
        receiver.map_window(window).unwrap().check().unwrap();
        receiver
            .set_input_focus(InputFocus::PARENT, window, CURRENT_TIME)
            .unwrap()
            .check()
            .unwrap();

        let keyboard = Keyboard::new().unwrap();
        let min = sender.setup().min_keycode;
        let max = sender.setup().max_keycode;
        let map = sender
            .get_keyboard_mapping(min, max - min + 1)
            .unwrap()
            .reply()
            .unwrap();
        let keycode = |sym: u32| {
            min + map
                .keysyms
                .chunks_exact(usize::from(map.keysyms_per_keycode))
                .position(|values| values.contains(&sym))
                .unwrap() as u8
        };
        let tab = keycode(0xff09);
        let caps = keycode(0xffe5);
        let letter_a = keycode(0x61);
        let send = |key: u8, down: bool| {
            let kind = if down {
                KEY_PRESS_EVENT
            } else {
                KEY_RELEASE_EVENT
            };
            sender
                .xtest_fake_input(kind, key, CURRENT_TIME, root, 0, 0, 0)
                .unwrap()
                .check()
                .unwrap();
        };

        // Ensure Caps Lock starts off, then exercise toggling it on and off again.
        keyboard
            .restore_xkb_state(XkbLockState { mods: 0, group: 0 })
            .unwrap();
        keyboard.grab(tab).unwrap();

        for expected_lock in [true, false] {
            let mut queue = EventQueue::default();
            send(tab, true);
            let lead = loop {
                if let Event::KeyPress(lead) = keyboard.connection.wait_for_event().unwrap() {
                    break lead;
                }
            };
            assert_eq!(lead.detail, tab);
            let initial_state = XkbLockState::from_event_state(lead.state, keyboard.lock_mask);
            keyboard
                .connection
                .allow_events(Allow::SYNC_KEYBOARD, lead.time)
                .unwrap()
                .check()
                .unwrap();
            assert!(keyboard.connection.poll_for_event().unwrap().is_none());

            // Queue Caps Lock down/up followed by printable key 'a' before finish_hold thaws.
            send(caps, true);
            send(caps, false);
            send(letter_a, true);
            send(letter_a, false);

            keyboard
                .finish_hold(&[tab], tab, initial_state, None, &mut queue)
                .unwrap();
            send(tab, false);

            let indicator = keyboard
                .connection
                .xkb_get_indicator_state(u16::from(ID::USE_CORE_KBD))
                .unwrap()
                .reply()
                .unwrap()
                .state;
            assert_eq!(indicator & 1 != 0, expected_lock);

            receiver.get_input_focus().unwrap().reply().unwrap();
            let mut received = Vec::new();
            while let Some(event) = receiver.poll_for_event().unwrap() {
                match event {
                    Event::KeyPress(e) if e.response_type & 0x80 == 0 => {
                        received.push((e.detail, true, e.state.contains(KeyButMask::LOCK)));
                    }
                    Event::KeyRelease(e) if e.response_type & 0x80 == 0 => {
                        received.push((e.detail, false, e.state.contains(KeyButMask::LOCK)));
                    }
                    _ => {}
                }
            }
            // XKB locks Caps Lock on KeyPress and unlocks it on KeyRelease,
            // so the release event itself still carries LOCK while the
            // following printable key sees the toggled state.
            assert_eq!(
                received,
                vec![
                    (caps, true, !expected_lock),
                    (caps, false, true),
                    (letter_a, true, expected_lock),
                    (letter_a, false, expected_lock),
                ]
            );
        }
        keyboard.ungrab(tab).unwrap();
    }

    #[test]
    fn replay_drains_rollover_release_and_preserves_fast_tap_order_in_x11() {
        if std::env::var_os("DISPLAY").is_none() {
            return;
        }
        let _guard = lock_x11_test();
        use x11rb::protocol::xproto::{CreateWindowAux, EventMask, InputFocus, WindowClass};
        use x11rb::{COPY_DEPTH_FROM_PARENT, COPY_FROM_PARENT};

        let (receiver, screen) = x11rb::connect(None).unwrap();
        let (sender, _) = x11rb::connect(None).unwrap();
        let root = receiver.setup().roots[screen].root;
        let window = receiver.generate_id().unwrap();
        receiver
            .create_window(
                COPY_DEPTH_FROM_PARENT,
                window,
                root,
                0,
                0,
                400,
                300,
                0,
                WindowClass::INPUT_OUTPUT,
                COPY_FROM_PARENT,
                &CreateWindowAux::new().event_mask(EventMask::KEY_PRESS | EventMask::KEY_RELEASE),
            )
            .unwrap()
            .check()
            .unwrap();
        receiver.map_window(window).unwrap().check().unwrap();
        receiver
            .set_input_focus(InputFocus::PARENT, window, CURRENT_TIME)
            .unwrap()
            .check()
            .unwrap();

        let keyboard = Keyboard::new().unwrap();
        let min = sender.setup().min_keycode;
        let max = sender.setup().max_keycode;
        let map = sender
            .get_keyboard_mapping(min, max - min + 1)
            .unwrap()
            .reply()
            .unwrap();
        let keycode = |sym: u32| {
            min + map
                .keysyms
                .chunks_exact(usize::from(map.keysyms_per_keycode))
                .position(|values| values.contains(&sym))
                .unwrap() as u8
        };
        let space = keycode(0x20);
        let tab = keycode(0xff09);
        let letter_w = keycode(0x77);
        let letter_a = keycode(0x61);
        let send = |key: u8, down: bool| {
            let kind = if down {
                KEY_PRESS_EVENT
            } else {
                KEY_RELEASE_EVENT
            };
            sender
                .xtest_fake_input(kind, key, CURRENT_TIME, root, 0, 0, 0)
                .unwrap()
                .check()
                .unwrap();
        };
        let is_down_in_keymap = |key: u8| {
            let reply = sender.query_keymap().unwrap().reply().unwrap();
            (reply.keys[usize::from(key / 8)] & (1 << (key % 8))) != 0
        };
        let collect_receiver = || {
            receiver.get_input_focus().unwrap().reply().unwrap();
            let mut edges = Vec::new();
            while let Some(event) = receiver.poll_for_event().unwrap() {
                if let Some(edge) = Edge::physical(&event) {
                    edges.push(edge);
                }
            }
            edges
        };

        // Scenario 1: rollover typing (Space down, w down, Space up queued before replay(down=true)).
        keyboard.grab(space).unwrap();
        let mut queue = EventQueue::default();
        send(space, true);
        let lead = loop {
            if let Event::KeyPress(lead) = keyboard.connection.wait_for_event().unwrap() {
                break lead;
            }
        };
        let initial_state = XkbLockState::from_event_state(lead.state, keyboard.lock_mask);
        keyboard.take_keyboard_sync(lead.time).unwrap();
        keyboard
            .connection
            .allow_events(Allow::SYNC_KEYBOARD, lead.time)
            .unwrap()
            .check()
            .unwrap();
        send(letter_w, true);
        let second = loop {
            if let Event::KeyPress(second) = keyboard.connection.wait_for_event().unwrap() {
                break second;
            }
        };
        // Queue Space release while keyboard is still frozen on `w down`, before replay runs.
        send(space, false);
        keyboard
            .replay(&[space], space, initial_state, second, true, &mut queue)
            .unwrap();
        assert!(
            !is_down_in_keymap(space),
            "Space must not remain stuck down"
        );
        assert!(
            is_down_in_keymap(letter_w),
            "w should still be physically down"
        );
        send(letter_w, false);
        assert!(!is_down_in_keymap(letter_w));
        assert_eq!(
            collect_receiver(),
            vec![
                Edge {
                    key: space,
                    down: true
                },
                Edge {
                    key: letter_w,
                    down: true
                },
                Edge {
                    key: space,
                    down: false
                },
                Edge {
                    key: letter_w,
                    down: false
                },
            ]
        );
        keyboard.ungrab(space).unwrap();

        // Scenario 2: fast tap followed by another key (Tab down, Tab up, a down, a up queued before replay(down=false)).
        keyboard.grab(tab).unwrap();
        let mut queue = EventQueue::default();
        send(tab, true);
        let lead = loop {
            if let Event::KeyPress(lead) = keyboard.connection.wait_for_event().unwrap() {
                break lead;
            }
        };
        let initial_state = XkbLockState::from_event_state(lead.state, keyboard.lock_mask);
        keyboard.take_keyboard_sync(lead.time).unwrap();
        keyboard
            .connection
            .allow_events(Allow::SYNC_KEYBOARD, lead.time)
            .unwrap()
            .check()
            .unwrap();
        send(tab, false);
        let release = loop {
            if let Event::KeyRelease(release) = keyboard.connection.wait_for_event().unwrap() {
                break release;
            }
        };
        send(letter_a, true);
        send(letter_a, false);
        keyboard
            .replay(&[tab], tab, initial_state, release, false, &mut queue)
            .unwrap();
        assert!(!is_down_in_keymap(tab));
        assert!(!is_down_in_keymap(letter_a));
        assert_eq!(
            collect_receiver(),
            vec![
                Edge {
                    key: tab,
                    down: true
                },
                Edge {
                    key: tab,
                    down: false
                },
                Edge {
                    key: letter_a,
                    down: true
                },
                Edge {
                    key: letter_a,
                    down: false
                },
            ]
        );
        keyboard.ungrab(tab).unwrap();
    }

    #[test]
    fn other_keys_down_bitmask_ignores_only_the_trigger_key() {
        let mut keys = [0_u8; 32];
        assert!(!has_other_key_down(&keys, 65));
        keys[65 / 8] |= 1 << (65 % 8);
        assert!(!has_other_key_down(&keys, 65));
        keys[26 / 8] |= 1 << (26 % 8);
        assert!(has_other_key_down(&keys, 65));
    }

    #[test]
    fn prior_key_rollover_passes_and_does_not_orphan_pending_in_x11() {
        if std::env::var_os("DISPLAY").is_none() {
            return;
        }
        let _guard = lock_x11_test();
        use std::time::Instant;
        use x11rb::protocol::xproto::{CreateWindowAux, EventMask, InputFocus, WindowClass};
        use x11rb::{COPY_DEPTH_FROM_PARENT, COPY_FROM_PARENT};

        let (receiver, screen) = x11rb::connect(None).unwrap();
        let (sender, _) = x11rb::connect(None).unwrap();
        let root = receiver.setup().roots[screen].root;
        let window = receiver.generate_id().unwrap();
        receiver
            .create_window(
                COPY_DEPTH_FROM_PARENT,
                window,
                root,
                0,
                0,
                400,
                300,
                0,
                WindowClass::INPUT_OUTPUT,
                COPY_FROM_PARENT,
                &CreateWindowAux::new().event_mask(EventMask::KEY_PRESS | EventMask::KEY_RELEASE),
            )
            .unwrap()
            .check()
            .unwrap();
        receiver.map_window(window).unwrap().check().unwrap();
        receiver
            .set_input_focus(InputFocus::PARENT, window, CURRENT_TIME)
            .unwrap()
            .check()
            .unwrap();

        let keyboard = Keyboard::new().unwrap();
        let min = sender.setup().min_keycode;
        let max = sender.setup().max_keycode;
        let map = sender
            .get_keyboard_mapping(min, max - min + 1)
            .unwrap()
            .reply()
            .unwrap();
        let keycode = |sym: u32| {
            min + map
                .keysyms
                .chunks_exact(usize::from(map.keysyms_per_keycode))
                .position(|values| values.contains(&sym))
                .unwrap() as u8
        };
        let space = keycode(0x20);
        let letter_e = keycode(0x65);
        let send = |key: u8, down: bool| {
            let kind = if down {
                KEY_PRESS_EVENT
            } else {
                KEY_RELEASE_EVENT
            };
            sender
                .xtest_fake_input(kind, key, CURRENT_TIME, root, 0, 0, 0)
                .unwrap()
                .check()
                .unwrap();
        };
        let is_down_in_keymap = |key: u8| {
            let reply = sender.query_keymap().unwrap().reply().unwrap();
            (reply.keys[usize::from(key / 8)] & (1 << (key % 8))) != 0
        };
        let collect_receiver = || {
            receiver.get_input_focus().unwrap().reply().unwrap();
            let mut edges = Vec::new();
            while let Some(event) = receiver.poll_for_event().unwrap() {
                if let Some(edge) = Edge::physical(&event) {
                    edges.push(edge);
                }
            }
            edges
        };

        let tap_space = crate::leader::model::LeaderTrigger {
            key: "Space".into(),
            mode: crate::leader::model::TriggerMode::Tap,
            path: Vec::new(),
            hold_ms: 300,
        };
        keyboard.grab(space).unwrap();

        // 1) e down -> Space down -> Space up -> e up: query_keymap detects e is held so Space passes.
        let mut gate = InputGate::default();
        send(letter_e, true);
        send(space, true);
        let lead = loop {
            if let Event::KeyPress(lead) = keyboard.connection.wait_for_event().unwrap() {
                break lead;
            }
        };
        let modified = keyboard.other_keys_down(lead.detail).unwrap();
        assert!(modified);
        let decision = gate.decide(
            KeyEvent {
                key: u32::from(lead.detail),
                code: Some(Code::Space),
                down: true,
                repeat: false,
                injected: false,
                modified,
                text: None,
            },
            Some(&tap_space),
            Instant::now(),
        );
        assert_eq!(decision.decision, Decision::Pass);
        assert!(gate.pending.is_none());
        gate.down.clear();
        keyboard
            .connection
            .allow_events(Allow::REPLAY_KEYBOARD, lead.time)
            .unwrap()
            .check()
            .unwrap();
        send(space, false);
        send(letter_e, false);
        assert_eq!(
            collect_receiver(),
            vec![
                Edge {
                    key: letter_e,
                    down: true
                },
                Edge {
                    key: space,
                    down: true
                },
                Edge {
                    key: space,
                    down: false
                },
                Edge {
                    key: letter_e,
                    down: false
                },
            ]
        );

        // 2) Race fallback: if Space was deferred and a prior key releases onto the active sync grab,
        // Decision::Pass cancels gate.pending and replays Space down + e up without dropping Space.
        let mut gate = InputGate::default();
        let mut queue = EventQueue::default();
        let now = Instant::now();
        let hold_space = crate::leader::model::LeaderTrigger {
            key: "Space".into(),
            mode: crate::leader::model::TriggerMode::Hold,
            path: Vec::new(),
            hold_ms: 300,
        };
        send(letter_e, true);
        send(space, true);
        let lead = loop {
            if let Event::KeyPress(lead) = keyboard.connection.wait_for_event().unwrap() {
                break lead;
            }
        };
        let initial_state = XkbLockState::from_event_state(lead.state, keyboard.lock_mask);
        let defer = gate.decide(
            KeyEvent {
                key: u32::from(lead.detail),
                code: Some(Code::Space),
                down: true,
                repeat: false,
                injected: false,
                modified: false,
                text: None,
            },
            Some(&hold_space),
            now,
        );
        assert_eq!(defer.decision, Decision::Defer);
        keyboard.take_keyboard_sync(lead.time).unwrap();
        keyboard
            .connection
            .allow_events(Allow::SYNC_KEYBOARD, lead.time)
            .unwrap()
            .check()
            .unwrap();
        send(letter_e, false);
        let rel = loop {
            if let Event::KeyRelease(rel) = keyboard.connection.wait_for_event().unwrap() {
                break rel;
            }
        };
        let pass = gate.decide(
            KeyEvent {
                key: u32::from(rel.detail),
                code: None,
                down: false,
                repeat: false,
                injected: false,
                modified: false,
                text: None,
            },
            None,
            now + Duration::from_millis(50),
        );
        assert_eq!(pass.decision, Decision::Pass);
        gate.pending = None;
        keyboard
            .replay(&[space], space, initial_state, rel, false, &mut queue)
            .unwrap();
        gate.down.clear();
        assert!(gate.expire(now + Duration::from_secs(1)).is_none());
        send(space, false);
        assert!(!is_down_in_keymap(letter_e));
        assert!(!is_down_in_keymap(space));
        assert_eq!(
            collect_receiver(),
            vec![
                Edge {
                    key: letter_e,
                    down: true
                },
                Edge {
                    key: space,
                    down: true
                },
                Edge {
                    key: letter_e,
                    down: false
                },
                Edge {
                    key: space,
                    down: false
                },
            ]
        );
        keyboard.ungrab(space).unwrap();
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
