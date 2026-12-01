//! Root-window passive grabs for configured keys. The keyboard is only
//! grabbed during an activation gesture, and normal modifier combinations
//! continue to reach the focused application.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::time::Duration;

use tauri_plugin_global_shortcut::Code;
use x11rb::CURRENT_TIME;
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xkb::{
    BoolCtrl, ConnectionExt as _, EventType, Group, ID, KeySymMap, KeyType, MapPart, NameDetail,
    PerClientFlag, SelectEventsAux,
};
use x11rb::protocol::xproto::{
    Allow, ConnectionExt, GrabMode, GrabStatus, KEY_PRESS_EVENT, KEY_RELEASE_EVENT, KeyButMask,
    KeyPressEvent, ModMask, Window,
};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;

use super::super::hyper::HyperKey;
use super::{
    Decision, Driver, HyperGate, HyperResponse, HyperTap, InputGate, KeyEvent, X11Status, lock,
};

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
    (0xffec, Code::MetaRight),
    (0xffea, Code::AltRight),
    (0xfe03, Code::AltRight), // ISO_Level3_Shift (AltGr).
    (0xffe4, Code::ControlRight),
    (0xff67, Code::ContextMenu),
    (0xffe5, Code::CapsLock),
    (0xff63, Code::Insert),
    (0xff13, Code::Pause),
    (0xff14, Code::ScrollLock),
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
    (0xffca, Code::F13),
    (0xffcb, Code::F14),
    (0xffcc, Code::F15),
    (0xffcd, Code::F16),
    (0xffce, Code::F17),
    (0xffcf, Code::F18),
    (0xffd0, Code::F19),
    (0xffd1, Code::F20),
    (0xffd2, Code::F21),
    (0xffd3, Code::F22),
    (0xffd4, Code::F23),
    (0xffd5, Code::F24),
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

// Tauri already links GDK on Linux. This conversion is display-independent
// and covers legacy X keysyms as well as Unicode and Latin-1 keysyms.
#[link(name = "gdk-3")]
unsafe extern "C" {
    fn gdk_keyval_to_unicode(keyval: u32) -> u32;
}

fn keysym(map: &KeySymMap, types: &[KeyType], state: u16) -> Option<u32> {
    let groups = usize::from(map.group_info & 0x0f);
    if groups == 0 {
        return None;
    }
    let mut group = usize::from((state >> 13) & 0x03);
    if group >= groups {
        group = match map.group_info & 0xc0 {
            0x40 => groups - 1,                                // Clamp to the last group.
            0x80 => usize::from((map.group_info >> 4) & 0x03), // Redirect to a fixed group.
            _ => group % groups,
        };
    }
    let key_type = types.get(usize::from(*map.kt_index.get(group)?))?;
    // Menu letters use the layout's Shift level regardless of Caps Lock.
    let mods = state & !u16::from(ModMask::LOCK) & u16::from(key_type.mods_mask);
    let level = key_type
        .map
        .iter()
        .find(|entry| entry.active && u16::from(entry.mods_mask) == mods)
        .map_or(0, |entry| usize::from(entry.level));
    map.syms
        .get(group * usize::from(map.width) + level)
        .copied()
}

fn keysym_char(symbol: u32) -> Option<char> {
    // SAFETY: GDK accepts any keysym and returns zero for unmapped symbols.
    char::from_u32(unsafe { gdk_keyval_to_unicode(symbol) }).filter(|c| !c.is_control())
}

struct Keyboard {
    connection: RustConnection,
    root: Window,
    keys: BTreeMap<u8, Code>,
    names: BTreeMap<[u8; 4], u8>,
    symbols: BTreeMap<u8, KeySymMap>,
    types: Vec<KeyType>,
    modifier_masks: BTreeMap<u8, u16>,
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
        let map_parts = MapPart::KEY_TYPES | MapPart::KEY_SYMS | MapPart::MODIFIER_MAP;
        connection
            .xkb_select_events(
                u16::from(ID::USE_CORE_KBD),
                EventType::default(),
                EventType::MAP_NOTIFY,
                map_parts,
                map_parts,
                &SelectEventsAux::default(),
            )?
            .check()?;
        let root = connection.setup().roots[screen].root;
        let mut keyboard = Self {
            connection,
            root,
            keys: BTreeMap::new(),
            names: BTreeMap::new(),
            symbols: BTreeMap::new(),
            types: Vec::new(),
            modifier_masks: BTreeMap::new(),
            locks: Vec::new(),
            lock_mask: 0,
        };
        keyboard.read_mapping()?;
        Ok(keyboard)
    }

    fn read_mapping(&mut self) -> Result<()> {
        let conn = &self.connection;
        let keyboard = conn
            .xkb_get_map(
                u16::from(ID::USE_CORE_KBD),
                MapPart::KEY_TYPES | MapPart::KEY_SYMS,
                MapPart::default(),
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                Default::default(),
                0,
                0,
                0,
                0,
                0,
                0,
            )?
            .reply()?;
        let modifiers = conn.get_modifier_mapping()?.reply()?;
        let names = conn
            .xkb_get_names(u16::from(ID::USE_CORE_KBD), NameDetail::KEY_NAMES)?
            .reply()?;
        self.names = (names.first_key..=names.max_key_code)
            .zip(names.value_list.key_names.unwrap_or_default())
            .map(|(key, name)| (name.name, key))
            .collect();
        self.types = keyboard.map.types_rtrn.unwrap_or_default();
        self.symbols = (keyboard.first_key_sym..=keyboard.max_key_code)
            .zip(keyboard.map.syms_rtrn.unwrap_or_default())
            .collect();
        let mut lock_keys = Vec::new();
        self.keys.clear();
        let sided = [
            (b"RWIN", Code::MetaRight),
            (b"RALT", Code::AltRight),
            (b"RCTL", Code::ControlRight),
        ];
        for (&keycode, map) in &self.symbols {
            let symbols = &map.syms;
            if let Some((_, code)) = KEYS.iter().find(|(sym, code)| {
                symbols.contains(sym)
                    && !sided.iter().any(|(name, sided_code)| {
                        code == sided_code && self.names.contains_key(*name)
                    })
            }) {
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
        for (name, code) in sided {
            if let Some(&keycode) = self.names.get(name) {
                self.keys.insert(keycode, code);
            }
        }
        let mut locks = vec![0_u16];
        let mut lock_mask = 0_u8;
        let stride = modifiers.keycodes.len() / 8;
        self.modifier_masks.clear();
        if stride > 0 {
            for (index, keycodes) in modifiers.keycodes.chunks_exact(stride).enumerate() {
                let bit = 1_u16 << index;
                for &keycode in keycodes.iter().filter(|keycode| **keycode != 0) {
                    *self.modifier_masks.entry(keycode).or_default() |= bit;
                }
                if keycodes.iter().any(|keycode| lock_keys.contains(keycode)) {
                    lock_mask |= bit as u8;
                    locks.extend(locks.clone().into_iter().map(|mask| mask | bit));
                }
            }
        }
        self.locks = locks.into_iter().map(ModMask::from).collect();
        self.lock_mask = lock_mask;
        Ok(())
    }

    fn typed(&self, event: KeyPressEvent, trigger: u8) -> Option<char> {
        // A captured Right Alt (AltGr) is the leader, so its modifier does
        // not change the character that selects an item.
        let trigger_mods = self.modifier_masks.get(&trigger).copied().unwrap_or(0);
        let state = u16::from(event.state) & !(trigger_mods & !u16::from(self.lock_mask));
        keysym(self.symbols.get(&event.detail)?, &self.types, state).and_then(keysym_char)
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
        muted: &[u8],
        initial_state: XkbLockState,
        mut buffered: BufferedKeys,
        queue: &mut EventQueue,
    ) -> Result<()> {
        let edges = self.drain_grabbed(muted, None, &mut buffered, queue)?;
        self.restore_xkb_state(initial_state)?;
        for edge in edges {
            self.fake(edge.key, edge.down)?;
        }
        Ok(())
    }

    fn drain_grabbed(
        &self,
        muted: &[u8],
        skip_rewind: Option<u8>,
        buffered: &mut BufferedKeys,
        queue: &mut EventQueue,
    ) -> Result<Vec<Edge>> {
        let conn = &self.connection;
        loop {
            self.collect_grabbed(muted, queue, buffered)?;
            let mut rewound = false;
            for edge in buffered
                .rewinds()
                .filter(|edge| skip_rewind != Some(edge.key))
            {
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
            if !self.collect_grabbed(muted, queue, buffered)? {
                break;
            }
            self.take_keyboard(CURRENT_TIME)?;
        }
        Ok(std::mem::take(&mut buffered.edges))
    }

    // Reset the trigger while the explicit grab still owns the keyboard.
    // Taking the grab thaws physical edges that raced the timer, so collect
    // those edges and replay them to the original focus before opening.
    fn finish_hold(
        &self,
        grabbed: &[u8],
        muted: &[u8],
        initial_state: XkbLockState,
        first_unrelated: Option<Edge>,
        queue: &mut EventQueue,
    ) -> Result<()> {
        let conn = &self.connection;
        conn.grab_server()?.check()?;
        let result = (|| {
            // Keep Nimble's passive grabs out of the replay. Removing them
            // does not release the current active keyboard grab.
            for &key in grabbed {
                self.ungrab(key)?;
            }
            self.take_keyboard(CURRENT_TIME)?;
            for &key in muted {
                self.fake(key, false)?;
            }
            let mut buffered = BufferedKeys::default();
            if let Some(edge) = first_unrelated {
                buffered.record(edge);
            }
            self.drain_and_replay(muted, initial_state, buffered, queue)?;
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
        muted: &[u8],
        queue: &mut EventQueue,
        buffered: &mut BufferedKeys,
    ) -> Result<bool> {
        let mut added = false;
        while let Some((event, sequence)) = self.connection.poll_for_event_with_sequence()? {
            if let Some(edge) = Edge::physical(&event) {
                if !muted.contains(&edge.key) && !queue.reset_event(sequence, edge) {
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
            self.drain_and_replay(&[], initial_state, buffered, queue)?;
            for &key in grabbed {
                self.grab(key)?;
            }
            Ok(())
        })();
        conn.ungrab_server()?.check()?;
        result
    }
}

const X11_HYPER_MODIFIERS: [[u32; 2]; 4] = [
    [0xffe3, 0xffe4], // Control_L, Control_R
    [0xffe9, 0xffea], // Alt_L, Alt_R
    [0xffeb, 0xffec], // Super_L, Super_R
    [0xffe1, 0xffe2], // Shift_L, Shift_R
];

impl Keyboard {
    fn key_for_symbol(&self, symbol: u32) -> Option<u8> {
        self.symbols
            .iter()
            .find_map(|(&key, map)| map.syms.contains(&symbol).then_some(key))
    }

    fn hyper_key(&self, key: HyperKey) -> Option<u8> {
        let (name, symbol) = match key {
            HyperKey::CapsLock => (b"CAPS", 0xffe5),
            HyperKey::RightCommand => (b"RWIN", 0xffec),
            HyperKey::RightOption => (b"RALT", 0xffea),
            HyperKey::RightControl => (b"RCTL", 0xffe4),
            HyperKey::RightShift => (b"RTSH", 0xffe2),
            HyperKey::LeftCommand => (b"LWIN", 0xffeb),
            HyperKey::LeftOption => (b"LALT", 0xffe9),
            HyperKey::LeftControl => (b"LCTL", 0xffe3),
            HyperKey::LeftShift => (b"LFSH", 0xffe1),
        };
        self.names
            .get(name)
            .copied()
            .or_else(|| self.key_for_symbol(symbol))
    }

    fn grab_hyper(&self, key: u8) -> Result<()> {
        self.connection
            .grab_key(
                false,
                self.root,
                ModMask::ANY,
                key,
                GrabMode::ASYNC,
                GrabMode::SYNC,
            )?
            .check()?;
        Ok(())
    }

    fn ungrab_hyper(&self, key: u8) -> Result<()> {
        self.connection
            .ungrab_key(key, self.root, ModMask::ANY)?
            .check()?;
        Ok(())
    }

    fn hyper_modifiers(&self, include_shift: bool) -> Result<Vec<u8>> {
        let keys = self.connection.query_keymap()?.reply()?.keys;
        let down = |key: u8| keys[usize::from(key / 8)] & (1_u8 << (key % 8)) != 0;
        let mut modifiers = Vec::new();
        for alternatives in &X11_HYPER_MODIFIERS[..if include_shift { 4 } else { 3 }] {
            let mapped: Vec<_> = alternatives
                .iter()
                .filter_map(|&symbol| self.key_for_symbol(symbol))
                .filter(|key| self.modifier_masks.contains_key(key))
                .collect();
            if !mapped.iter().copied().any(down) {
                modifiers.push(
                    *mapped
                        .first()
                        .ok_or("A Hyper modifier is missing from the X11 keymap.")?,
                );
            }
        }
        Ok(modifiers)
    }

    fn tap(&self, key: u8, modifiers: &[u8]) -> Result<()> {
        let mut pressed = Vec::with_capacity(modifiers.len());
        let result = (|| {
            for &modifier in modifiers {
                self.fake(modifier, true)?;
                pressed.push(modifier);
            }
            self.fake(key, true)?;
            if let Err(error) = self.fake(key, false) {
                let _ = self.fake(key, false);
                return Err(error);
            }
            Ok(())
        })();
        // Balance every modifier press even if a later XTest request failed.
        let mut release = Ok(());
        for modifier in pressed.into_iter().rev() {
            if let Err(error) = self.fake(modifier, false) {
                release = Err(error);
            }
        }
        result.and(release)
    }

    fn arm_hyper(&self, time: u32) -> Result<()> {
        self.take_keyboard_sync(time)?;
        self.connection
            .allow_events(Allow::SYNC_KEYBOARD, time)?
            .check()?;
        Ok(())
    }

    // Replay an ordered batch to the focus, then resume capture if the Hyper
    // key is still down. Each chord is complete before the grab is resumed,
    // including when a different X11 client grabs that chord as a shortcut.
    fn replay_hyper(
        &self,
        driver: &Driver,
        capture: &mut HyperCapture,
        first: Option<Edge>,
        grabbed: &[u8],
        queue: &mut EventQueue,
    ) -> Result<()> {
        let conn = &self.connection;
        conn.grab_server()?.check()?;
        let result = (|| {
            for &key in grabbed {
                self.ungrab(key)?;
            }
            self.ungrab_hyper(capture.source)?;
            self.take_keyboard(CURRENT_TIME)?;
            let mut buffered = BufferedKeys::default();
            if let Some(edge) = first {
                buffered.record(edge);
            }
            // Restore the source's up state under the grab before replay.
            // Clearing the lock alone leaves a held Caps Lock in the base modifiers.
            let modifier_source = self.modifier_masks.contains_key(&capture.source);
            if modifier_source || first.is_none() {
                let reset = Edge {
                    key: capture.source,
                    down: false,
                };
                queue
                    .resets
                    .push((self.fake(reset.key, reset.down)?, reset));
            }
            let edges = self.drain_grabbed(&[], Some(capture.source), &mut buffered, queue)?;
            self.restore_xkb_state(capture.locks)?;
            let mut taps = Vec::new();
            for edge in edges {
                if let Some(path) = self.dispatch_hyper(driver, capture, edge, first.is_none())? {
                    taps.push(path);
                }
            }
            if first.is_some() && capture.gate.held {
                let state = conn.xkb_get_state(u16::from(ID::USE_CORE_KBD))?.reply()?;
                capture.locks = XkbLockState {
                    mods: u16::from(state.locked_mods) as u8,
                    group: u8::from(state.locked_group),
                };
                // Restore the hidden down edge under an asynchronous grab
                // so the real release will still arrive. Undo any lock
                // toggle caused by that synthetic press.
                if modifier_source {
                    self.take_keyboard(CURRENT_TIME)?;
                    let reset = Edge {
                        key: capture.source,
                        down: true,
                    };
                    queue
                        .resets
                        .push((self.fake(reset.key, reset.down)?, reset));
                    self.restore_xkb_state(capture.locks)?;
                }
                self.arm_hyper(CURRENT_TIME)?;
            } else {
                capture.gate.reconcile_held(false);
            }
            self.grab_hyper(capture.source)?;
            for &key in grabbed {
                self.grab(key)?;
            }
            for (path, generation) in taps {
                driver.open(Some(path), generation);
            }
            Ok(())
        })();
        if result.is_err() {
            // Release the source if an error interrupted a re-arm after
            // the hidden modifier's synthetic press.
            let _ = self.ungrab_hyper(capture.source);
            if self.take_keyboard(CURRENT_TIME).is_ok() {
                let _ = self.fake(capture.source, false);
                let _ = self.restore_xkb_state(capture.locks);
            }
            let _ = conn.ungrab_keyboard(CURRENT_TIME);
        }
        conn.ungrab_server()?.check()?;
        result
    }

    fn dispatch_hyper(
        &self,
        driver: &Driver,
        capture: &mut HyperCapture,
        edge: Edge,
        cancelled: bool,
    ) -> Result<Option<(Vec<String>, u64)>> {
        let source = edge.key == capture.source;
        if !edge.down && capture.muted.remove(&edge.key) {
            return Ok(None);
        }
        if !cancelled {
            let (response, generation) = driver.hyper_event(
                &mut capture.gate,
                source,
                edge.down,
                false,
                Some(capture.generation),
            );
            match response {
                HyperResponse::Consume { tap } => {
                    match tap {
                        HyperTap::None => {}
                        HyperTap::OpenLeader(path) => return Ok(Some((path, generation))),
                        HyperTap::SendEscape => {
                            if let Some(key) = self.key_for_symbol(0xff1b) {
                                self.tap(key, &[])?;
                            }
                        }
                        HyperTap::ToggleCapsLock => {
                            if let Some(key) = self.key_for_symbol(0xffe5) {
                                self.tap(key, &[])?;
                            }
                        }
                    }
                    return Ok(None);
                }
                HyperResponse::Chord { include_shift, .. }
                    if edge.down && !self.modifier_masks.contains_key(&edge.key) =>
                {
                    self.tap(edge.key, &self.hyper_modifiers(include_shift)?)?;
                    capture.muted.insert(edge.key);
                    return Ok(None);
                }
                HyperResponse::Chord { .. } | HyperResponse::Pass => {}
            }
        }
        if !source {
            self.fake(edge.key, edge.down)?;
        }
        Ok(None)
    }
}

struct HyperCapture {
    source: u8,
    locks: XkbLockState,
    gate: HyperGate,
    muted: BTreeSet<u8>,
    generation: u64,
}

fn install_hyper(
    keyboard: &Keyboard,
    runtime: Option<super::HyperRuntime>,
) -> (Option<u8>, Option<String>) {
    let Some(runtime) = runtime else {
        return (None, None);
    };
    if let Err(error) = keyboard.hyper_modifiers(runtime.include_shift) {
        return (None, Some(error.to_string()));
    }
    let Some(key) = keyboard.hyper_key(runtime.key) else {
        return (
            None,
            Some("The Hyper key is missing from the X11 keymap.".into()),
        );
    };
    match keyboard.grab_hyper(key) {
        Ok(()) => (Some(key), None),
        Err(_) => (None, Some("Could not capture the Hyper key. Check for a desktop binding or choose another key.".into())),
    }
}

fn take_consumed(gate: &mut InputGate, trigger: u8) -> Vec<u8> {
    gate.down.clear();
    gate.holding = None;
    let mut muted = vec![trigger];
    muted.extend(gate.swallowed.drain().filter_map(|key| {
        let key = key as u8;
        (key != trigger).then_some(key)
    }));
    muted
}

fn run(driver: &Driver) -> Result<()> {
    let mut keyboard = Keyboard::new()?;
    let mut grabbed = Vec::new();
    let mut gate = InputGate::default();
    let mut original: Option<(u8, XkbLockState)> = None;
    let mut installed_hyper = None;
    let mut installed_runtime = None;
    let mut capture: Option<HyperCapture> = None;
    let mut version = None;
    let mut queue = EventQueue::default();
    loop {
        let generation = lock(&driver.input.rules).cancelled;
        if capture
            .as_ref()
            .is_some_and(|capture| capture.generation != generation)
            && let Some(mut capture) = capture.take()
        {
            keyboard.replay_hyper(driver, &mut capture, None, &grabbed, &mut queue)?;
        }
        while let Some((event, sequence)) = queue.next(&keyboard.connection)? {
            let (event, down) = match event {
                Event::KeyPress(event) => (event, true),
                Event::KeyRelease(event) => (event, false),
                Event::MappingNotify(_) | Event::XkbMapNotify(_) => {
                    if let Some(mut capture) = capture.take() {
                        keyboard.replay_hyper(driver, &mut capture, None, &grabbed, &mut queue)?;
                    }
                    if let Some(key) = installed_hyper.take() {
                        keyboard.ungrab_hyper(key)?;
                    }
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
            if event.response_type & 0x80 == 0 && original.is_none() {
                if let Some(mut held) = capture.take() {
                    let edge = Edge {
                        key: event.detail,
                        down,
                    };
                    keyboard.replay_hyper(driver, &mut held, Some(edge), &grabbed, &mut queue)?;
                    if held.gate.held {
                        capture = Some(held);
                    }
                    continue;
                }
                if down && installed_hyper == Some(event.detail) {
                    let rules = lock(&driver.input.rules);
                    let current = (rules.hyper == installed_runtime).then_some(rules.cancelled);
                    drop(rules);
                    let mut held = HyperCapture {
                        source: event.detail,
                        locks: XkbLockState::from_event_state(event.state, keyboard.lock_mask),
                        gate: HyperGate::default(),
                        muted: BTreeSet::new(),
                        generation: 0,
                    };
                    let (response, generation) = current
                        .map(|generation| {
                            driver.hyper_event(&mut held.gate, true, true, false, Some(generation))
                        })
                        .unwrap_or((HyperResponse::Pass, 0));
                    if matches!(response, HyperResponse::Consume { .. }) {
                        held.generation = generation;
                        keyboard.take_keyboard_sync(event.time)?;
                        keyboard.restore_xkb_state(held.locks)?;
                        keyboard
                            .connection
                            .allow_events(Allow::SYNC_KEYBOARD, event.time)?
                            .check()?;
                        capture = Some(held);
                    } else {
                        keyboard
                            .connection
                            .allow_events(Allow::REPLAY_KEYBOARD, event.time)?
                            .check()?;
                    }
                    continue;
                }
            }
            let code = keyboard.keys.get(&event.detail).copied();
            // Passive grabs do not observe non-grabbed keys held beforehand.
            // Check live physical key state before deferring so rollover typing
            // (e.g. `e` down, `Space` down) passes straight through.
            let modified = original.is_none()
                && down
                && code.is_some()
                && keyboard.other_keys_down(event.detail)?;
            let text = if down && (gate.pending.is_some() || gate.holding.is_some()) {
                original.and_then(|(trigger, _)| keyboard.typed(event, trigger))
            } else {
                None
            };
            let (response, generation) = driver.event(
                &mut gate,
                KeyEvent {
                    key: u32::from(event.detail),
                    code: code.filter(|code| *code != Code::CapsLock),
                    down,
                    repeat: false,
                    injected: event.response_type & 0x80 != 0,
                    modified,
                    text,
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
                    if let Some((first, initial_state)) =
                        original.filter(|(key, _)| *key == event.detail && !down)
                    {
                        original = None;
                        let muted = take_consumed(&mut gate, first);
                        keyboard.finish_hold(&grabbed, &muted, initial_state, None, &mut queue)?;
                    } else {
                        keyboard
                            .connection
                            .allow_events(Allow::SYNC_KEYBOARD, event.time)?;
                    }
                }
                // SendEvent ignores grabs. A synthetic edge explicitly sent
                // to our grab window is unrelated to the frozen physical queue.
                Decision::Pass if event.response_type & 0x80 != 0 => {}
                Decision::Pass if gate.holding.is_some() || !gate.swallowed.is_empty() => {
                    if let Some((first, initial_state)) = original.take() {
                        let edge = Edge {
                            key: event.detail,
                            down,
                        };
                        let muted = take_consumed(&mut gate, first);
                        keyboard.finish_hold(
                            &grabbed,
                            &muted,
                            initial_state,
                            Some(edge),
                            &mut queue,
                        )?;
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
            let muted = take_consumed(&mut gate, key);
            keyboard.finish_hold(&grabbed, &muted, initial_state, None, &mut queue)?;
            original = None;
        }
        driver.open(path, generation);
        let rules = lock(&driver.input.rules);
        if version != Some(rules.version) {
            let next_version = rules.version;
            let runtime = rules.hyper;
            let wanted: Vec<_> = keyboard
                .keys
                .iter()
                .filter_map(|(&key, code)| {
                    (!rules.paused && *code != Code::CapsLock && rules.bindings.contains_key(code))
                        .then_some(key)
                })
                .collect();
            drop(rules);
            if let Some(mut capture) = capture.take() {
                keyboard.replay_hyper(driver, &mut capture, None, &grabbed, &mut queue)?;
            }
            if let Some(key) = installed_hyper.take() {
                keyboard.ungrab_hyper(key)?;
            }
            for key in grabbed.drain(..) {
                keyboard.ungrab(key)?;
            }
            let hyper_source = runtime.and_then(|config| keyboard.hyper_key(config.key));
            let (key, hyper_error) = install_hyper(&keyboard, runtime);
            installed_hyper = key;
            installed_runtime = key.and(runtime);
            let mut leader_error = None;
            for key in wanted.into_iter().filter(|key| Some(*key) != hyper_source) {
                match keyboard.grab(key) {
                    Ok(()) => grabbed.push(key),
                    Err(_) => {
                        let code = keyboard.keys[&key];
                        leader_error = Some(format!(
                            "Could not capture {code}. Check for a desktop binding or choose a shortcut."
                        ));
                    }
                }
            }
            let hyper_changed = {
                let applied = &driver.input.x11_applied;
                let mut status = lock(&applied.status);
                let hyper_changed = status.hyper_error != hyper_error;
                *status = X11Status {
                    version: next_version,
                    leader_error: leader_error.clone(),
                    hyper_error,
                };
                applied.changed.notify_all();
                hyper_changed
            };
            version = Some(next_version);
            driver.capability(true, leader_error);
            if hyper_changed {
                (driver.notify)();
            }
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
                .finish_hold(&[tab], &[tab], initial_state, None, &mut queue)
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
                        if e.detail == letter_a {
                            assert_eq!(keyboard.typed(e, tab), Some('a'));
                        }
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
        let codes: BTreeSet<_> = KEYS.iter().map(|(_, code)| *code as u32).collect();
        let expected = super::super::super::model::NATIVE_CODES
            .iter()
            .map(|code| *code as u32)
            .collect();
        assert_eq!(codes, expected);
    }

    #[test]
    fn menu_text_uses_the_event_group_and_shift_level() {
        use x11rb::protocol::xkb::KTMapEntry;

        let symbols = KeySymMap {
            kt_index: [0; 4],
            group_info: 2,
            width: 2,
            syms: vec![0x66, 0x46, 0x06c6, 0x06e6],
        };
        let types = [KeyType {
            mods_mask: ModMask::SHIFT | ModMask::LOCK,
            map: [ModMask::SHIFT, ModMask::LOCK]
                .into_iter()
                .map(|mods_mask| KTMapEntry {
                    active: true,
                    mods_mask,
                    level: 1,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }];
        let typed = |state| keysym(&symbols, &types, state).and_then(keysym_char);
        for lock in [0, u16::from(ModMask::LOCK)] {
            let shift = u16::from(ModMask::SHIFT);
            assert_eq!(typed(lock), Some('f'));
            assert_eq!(typed(lock | shift), Some('F'));
            assert_eq!(typed((1 << 13) | lock), Some('ф'));
            assert_eq!(typed((1 << 13) | lock | shift), Some('Ф'));
        }
        assert_eq!(typed(2 << 13), Some('f'));
        assert_eq!(keysym_char(0xffbe), None);
        assert_eq!(keysym_char(0x0101_f600), Some('😀'));
        assert_eq!(keysym_char(0), None);
    }

    fn test_hyper(
        quick_press: super::super::super::hyper::QuickPress,
    ) -> super::super::HyperRuntime {
        super::super::HyperRuntime {
            key: HyperKey::CapsLock,
            quick_press,
            include_shift: true,
            secure_input: false,
        }
    }

    #[test]
    fn rejected_hyper_grab_remains_inactive_on_x11() {
        if std::env::var_os("DISPLAY").is_none() {
            return;
        }
        let _guard = lock_x11_test();
        let other = Keyboard::new().unwrap();
        let keyboard = Keyboard::new().unwrap();
        let runtime = test_hyper(super::super::super::hyper::QuickPress::None);
        let caps = other.hyper_key(runtime.key).unwrap();
        other.grab_hyper(caps).unwrap();

        let (installed, error) = install_hyper(&keyboard, Some(runtime));
        assert_eq!(installed, None);
        assert!(error.unwrap().contains("Could not capture the Hyper key"));

        other.ungrab_hyper(caps).unwrap();
        assert_eq!(install_hyper(&keyboard, Some(runtime)), (Some(caps), None));
        keyboard.ungrab_hyper(caps).unwrap();
    }

    #[test]
    fn hyper_chord_and_quick_press_replay_in_order_on_x11() {
        if std::env::var_os("DISPLAY").is_none() {
            return;
        }
        let _guard = lock_x11_test();
        use std::sync::Arc;
        use x11rb::protocol::xproto::{CreateWindowAux, EventMask, InputFocus, WindowClass};

        let (receiver, screen) = x11rb::connect(None).unwrap();
        let root = receiver.setup().roots[screen].root;
        let window = receiver.generate_id().unwrap();
        receiver
            .create_window(
                x11rb::COPY_DEPTH_FROM_PARENT,
                window,
                root,
                0,
                0,
                200,
                100,
                0,
                WindowClass::INPUT_OUTPUT,
                x11rb::COPY_FROM_PARENT,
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
        let simulator = Keyboard::new().unwrap();
        let runtime = test_hyper(super::super::super::hyper::QuickPress::Escape);
        let driver = Driver {
            input: super::super::NativeInput::default(),
            activate: Arc::new(|_, _| {}),
            choose: Arc::new(|_, _, _| {}),
            notify: Arc::new(|| {}),
        };
        driver.input.set_hyper(Some(runtime));
        let caps = keyboard.hyper_key(runtime.key).unwrap();
        let letter = keyboard.key_for_symbol(0x6b).unwrap();
        let escape = keyboard.key_for_symbol(0xff1b).unwrap();
        let mods = keyboard.hyper_modifiers(true).unwrap();
        let lock_bit = u16::from(ModMask::LOCK);
        let xkb_locks = || {
            let state = keyboard
                .connection
                .xkb_get_state(u16::from(ID::USE_CORE_KBD))
                .unwrap()
                .reply()
                .unwrap();
            u16::from(state.locked_mods)
        };
        keyboard.grab_hyper(caps).unwrap();
        let collect = |expected_lock| {
            receiver.get_input_focus().unwrap().reply().unwrap();
            let mut edges = Vec::new();
            while let Some(event) = receiver.poll_for_event().unwrap() {
                if let Event::KeyPress(key) | Event::KeyRelease(key) = &event {
                    assert_eq!(u16::from(key.state) & lock_bit, expected_lock, "{key:?}");
                }
                edges.extend(Edge::physical(&event));
            }
            edges
        };
        let next = |queue: &mut EventQueue, expected: u8, down: bool| {
            let deadline = std::time::Instant::now() + Duration::from_secs(2);
            loop {
                let Some((event, sequence)) = queue.next(&keyboard.connection).unwrap() else {
                    assert!(
                        std::time::Instant::now() < deadline,
                        "Missing edge for {expected} (down: {down})"
                    );
                    std::thread::sleep(Duration::from_millis(1));
                    continue;
                };
                if let Some(edge) = Edge::physical(&event)
                    && !queue.reset_event(sequence, edge)
                {
                    assert_eq!(
                        edge,
                        Edge {
                            key: expected,
                            down
                        }
                    );
                    return match event {
                        Event::KeyPress(event) | Event::KeyRelease(event) => event,
                        _ => unreachable!(),
                    };
                }
            }
        };
        let mut queue = EventQueue::default();
        let press = |queue: &mut EventQueue| {
            simulator.fake(caps, true).unwrap();
            let event = next(queue, caps, true);
            let mut gate = HyperGate::default();
            let (response, generation) = driver.hyper_event(&mut gate, true, true, false, None);
            assert_eq!(
                response,
                HyperResponse::Consume {
                    tap: HyperTap::None
                }
            );
            let locks = XkbLockState::from_event_state(event.state, keyboard.lock_mask);
            keyboard.take_keyboard_sync(event.time).unwrap();
            keyboard.restore_xkb_state(locks).unwrap();
            keyboard
                .connection
                .allow_events(Allow::SYNC_KEYBOARD, event.time)
                .unwrap()
                .check()
                .unwrap();
            HyperCapture {
                source: caps,
                locks,
                gate,
                muted: BTreeSet::new(),
                generation,
            }
        };
        let mut expected: Vec<_> = mods
            .iter()
            .copied()
            .map(|key| Edge { key, down: true })
            .collect();
        expected.extend([
            Edge {
                key: letter,
                down: true,
            },
            Edge {
                key: letter,
                down: false,
            },
        ]);
        expected.extend(mods.into_iter().rev().map(|key| Edge { key, down: false }));

        for initial_lock in [0, lock_bit] {
            keyboard
                .restore_xkb_state(XkbLockState {
                    mods: initial_lock as u8,
                    group: 0,
                })
                .unwrap();
            let mut capture = press(&mut queue);
            for _ in 0..2 {
                simulator.fake(letter, true).unwrap();
                next(&mut queue, letter, true);
                keyboard
                    .replay_hyper(
                        &driver,
                        &mut capture,
                        Some(Edge {
                            key: letter,
                            down: true,
                        }),
                        &[],
                        &mut queue,
                    )
                    .unwrap();
                assert!(capture.gate.held);
                assert_eq!(collect(initial_lock), expected);
                assert_eq!(xkb_locks(), initial_lock);
            }

            simulator.fake(caps, false).unwrap();
            next(&mut queue, caps, false);
            keyboard
                .replay_hyper(
                    &driver,
                    &mut capture,
                    Some(Edge {
                        key: caps,
                        down: false,
                    }),
                    &[],
                    &mut queue,
                )
                .unwrap();
            assert!(!capture.gate.held);
            assert!(collect(initial_lock).is_empty());
            assert_eq!(xkb_locks(), initial_lock);
        }

        let mut capture = press(&mut queue);
        simulator.fake(caps, false).unwrap();
        next(&mut queue, caps, false);
        keyboard
            .replay_hyper(
                &driver,
                &mut capture,
                Some(Edge {
                    key: caps,
                    down: false,
                }),
                &[],
                &mut queue,
            )
            .unwrap();
        assert_eq!(
            collect(lock_bit),
            [
                Edge {
                    key: escape,
                    down: true
                },
                Edge {
                    key: escape,
                    down: false
                }
            ]
        );
        keyboard.ungrab_hyper(caps).unwrap();
        keyboard
            .restore_xkb_state(XkbLockState { mods: 0, group: 0 })
            .unwrap();
    }
}
