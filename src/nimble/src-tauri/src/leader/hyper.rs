//! Hyper configuration is shared through settings.toml. macOS remaps the
//! selected key through IOKit and records the mapping so it can be restored.
//! Windows and X11 intercept the physical key without a persistent remap.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, Runtime};
use tauri_plugin_global_shortcut::Code;

use super::input::{self, HyperRuntime, Session};
use super::model::{LeaderTrigger, TriggerMode, native_code};
use super::{LeaderState, TRIGGER_STATUS_EVENT, lock};
use crate::runtime::config::write_atomic;

/// The choice's file in the app data folder.
pub const SETTINGS_FILE: &str = "caps-lock-hyper.json";
/// The trigger key a leader uses to open on a Caps Lock tap.
pub const CAPS_LOCK: &str = "CapsLock";

/// USB HID page 7 usages used for `UserKeyMapping`.
pub const CAPS_LOCK_USAGE: u64 = 0x7_0000_0039;
const LEFT_CONTROL_USAGE: u64 = 0x7_0000_00E0;
const LEFT_SHIFT_USAGE: u64 = 0x7_0000_00E1;
const LEFT_OPTION_USAGE: u64 = 0x7_0000_00E2;
const LEFT_COMMAND_USAGE: u64 = 0x7_0000_00E3;
pub const RIGHT_CONTROL_USAGE: u64 = 0x7_0000_00E4;
const RIGHT_SHIFT_USAGE: u64 = 0x7_0000_00E5;
const RIGHT_OPTION_USAGE: u64 = 0x7_0000_00E6;
const RIGHT_COMMAND_USAGE: u64 = 0x7_0000_00E7;
/// Legacy destination used by earlier Nimble versions, kept so upgrading or
/// recovering cleans up any old `hidutil` mapping.
pub const LEGACY_F18_USAGE: u64 = 0x7_0000_006D;
/// Destination key for normal Hyper mode. Apple keyboards have F16–F19 at
/// most, so F20 never collides with a physical function key.
pub const F20_USAGE: u64 = 0x7_0000_006F;

fn supported_session(session: Session) -> bool {
    matches!(session, Session::Macos | Session::Windows | Session::X11)
}

/// Whether Nimble can provide a Hyper key in the current desktop session.
pub fn supported() -> bool {
    cfg!(any(
        target_os = "macos",
        target_os = "windows",
        target_os = "linux"
    )) && supported_session(input::session())
}

fn default_true() -> bool {
    true
}

/// Which physical key acts as Hyper on this computer.
/// Mirrored by `HyperKey` in `src/leader/types.ts`.
#[derive(
    Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "camelCase")]
pub enum HyperKey {
    #[default]
    CapsLock,
    RightCommand,
    RightOption,
    RightControl,
    RightShift,
    LeftControl,
    LeftOption,
    LeftCommand,
    LeftShift,
}

impl HyperKey {
    /// The physical key name shared by the native leader adapters.
    pub(super) const fn code(self) -> Code {
        match self {
            Self::CapsLock => Code::CapsLock,
            Self::RightCommand => Code::MetaRight,
            Self::RightOption => Code::AltRight,
            Self::RightControl => Code::ControlRight,
            Self::RightShift => Code::ShiftRight,
            Self::LeftControl => Code::ControlLeft,
            Self::LeftOption => Code::AltLeft,
            Self::LeftCommand => Code::MetaLeft,
            Self::LeftShift => Code::ShiftLeft,
        }
    }

    /// USB HID Keyboard/Keypad usage (page 7) for this physical key.
    pub const fn hid_usage(self) -> u64 {
        match self {
            Self::CapsLock => CAPS_LOCK_USAGE,
            Self::RightCommand => RIGHT_COMMAND_USAGE,
            Self::RightOption => RIGHT_OPTION_USAGE,
            Self::RightControl => RIGHT_CONTROL_USAGE,
            Self::RightShift => RIGHT_SHIFT_USAGE,
            Self::LeftControl => LEFT_CONTROL_USAGE,
            Self::LeftOption => LEFT_OPTION_USAGE,
            Self::LeftCommand => LEFT_COMMAND_USAGE,
            Self::LeftShift => LEFT_SHIFT_USAGE,
        }
    }
}

/// What a quick solo press of the Hyper key does.
/// Mirrored by `HyperQuickPress` in `src/leader/types.ts`.
#[derive(
    Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "camelCase")]
pub enum QuickPress {
    #[default]
    None,
    Escape,
    CapsLock,
}

/// The Hyper key settings chosen on this computer.
/// Mirrored by `HyperConfig` in `src/leader/types.ts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct HyperConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub key: HyperKey,
    #[serde(default)]
    pub quick_press: QuickPress,
    #[serde(default = "default_true")]
    pub include_shift: bool,
    #[serde(default)]
    pub secure_input: bool,
}

impl Default for HyperConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            key: HyperKey::CapsLock,
            quick_press: QuickPress::None,
            include_shift: true,
            secure_input: false,
        }
    }
}

impl HyperConfig {
    fn reserves_native(&self, key: Code) -> bool {
        self.enabled
            && key != Code::CapsLock
            && (key == self.key.code()
                || (cfg!(target_os = "macos") && self.secure_input && key == Code::ControlRight))
    }
}

fn trigger_problem(
    config: &HyperConfig,
    supported: bool,
    trigger: &LeaderTrigger,
) -> Option<String> {
    if !matches!(trigger.mode, TriggerMode::Tap | TriggerMode::Hold) {
        return None;
    }
    let key = native_code(&trigger.key)?;
    if key == Code::CapsLock
        && !(supported
            && config.enabled
            && config.key == HyperKey::CapsLock
            && config.quick_press == QuickPress::None
            && trigger.mode == TriggerMode::Tap)
    {
        return Some("To tap Caps Lock for a leader, choose Caps Lock as the Hyper Key and set Quick Press to Does Nothing.".into());
    }
    (supported && config.reserves_native(key)).then(|| {
        format!(
            "{} is reserved for Hyper. Choose another key for this leader.",
            trigger.key
        )
    })
}

/// Validates newly assigned native triggers against this computer's Hyper setting.
/// An existing shared leader can stay saved when its key is unavailable here.
pub(super) fn validate_trigger_changes(
    state: &LeaderState,
    supported: bool,
    previous: &[LeaderTrigger],
    updated: &[LeaderTrigger],
) -> Result<(), String> {
    let hyper = lock(&state.hyper);
    for trigger in updated {
        if !previous.iter().any(|old| {
            old.path == trigger.path && old.key == trigger.key && old.mode == trigger.mode
        }) && let Some(problem) = trigger_problem(&hyper.settings.config, supported, trigger)
        {
            return Err(problem);
        }
    }
    Ok(())
}

/// One HID source-to-destination mapping Nimble installed on keyboards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppliedRemap {
    pub src: u64,
    pub dst: u64,
}

/// The saved choice. `applied_remap` (and legacy `applied`) records the exact
/// mapping Nimble placed on keyboards, so a crash is undone at the next start
/// without touching anyone else's remap.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(flatten)]
    pub config: HyperConfig,
    #[serde(default)]
    pub applied: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub applied_remap: Option<AppliedRemap>,
}

impl Settings {
    /// The HID remap currently recorded as installed, including migrations
    /// from older files that only stored `applied: true` (Caps Lock -> F18).
    pub fn installed_remap(&self) -> Option<AppliedRemap> {
        self.applied_remap.or_else(|| {
            self.applied.then_some(AppliedRemap {
                src: CAPS_LOCK_USAGE,
                dst: LEGACY_F18_USAGE,
            })
        })
    }

    pub fn load(folder: &Path) -> Self {
        fs::read(folder.join(SETTINGS_FILE))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, folder: &Path) -> Result<(), String> {
        let bytes = serde_json::to_vec(self).map_err(|e| e.to_string())?;
        fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        write_atomic(&folder.join(SETTINGS_FILE), &bytes).map_err(|e| e.to_string())
    }
}

/// Hyper key status and settings for the editor, mirrored by `HyperStatus` in
/// `src/leader/types.ts`.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HyperStatus {
    pub supported: bool,
    pub enabled: bool,
    pub key: HyperKey,
    pub quick_press: QuickPress,
    pub include_shift: bool,
    pub secure_input: bool,
    /// Hyper is live and working right now.
    pub active: bool,
    pub error: Option<String>,
}

/// Whether Hyper should be live given the platform, choice and native capture.
/// Without capture a remapped key would do nothing at all.
pub fn wanted(supported: bool, enabled: bool, capture: bool) -> bool {
    supported && enabled && capture
}

/// The HID keyboard remap Nimble wants installed for `config`.
/// Right Control with Secure Input Compatibility needs no HID remap because
/// the key already sends Right Control.
pub fn desired_remap(config: &HyperConfig, supported: bool, capture: bool) -> Option<AppliedRemap> {
    if !wanted(supported, config.enabled, capture) {
        return None;
    }
    let src = config.key.hid_usage();
    let dst = if config.secure_input {
        RIGHT_CONTROL_USAGE
    } else {
        F20_USAGE
    };
    (src != dst).then_some(AppliedRemap { src, dst })
}

/// Updates a keyboard's `UserKeyMapping` list, removing only Nimble's previous
/// mapping (if any) and installing the new one while preserving unrelated user
/// mappings.
pub fn merge_mappings(
    existing: &[(u64, u64)],
    remove: Option<AppliedRemap>,
    install: Option<AppliedRemap>,
) -> Vec<(u64, u64)> {
    let mut next: Vec<(u64, u64)> = existing
        .iter()
        .copied()
        .filter(|&(src, dst)| {
            if let Some(old) = remove
                && src == old.src
                && dst == old.dst
            {
                return false;
            }
            if let Some(target) = install
                && src == target.src
            {
                return false;
            }
            true
        })
        .collect();
    if let Some(target) = install {
        next.push((target.src, target.dst));
    }
    next
}

/// The state after bringing the remap in line with the choice and capture.
#[derive(Debug, PartialEq, Eq)]
pub struct Transition {
    pub settings: Settings,
    pub active: bool,
    pub error: Option<String>,
    /// The recorded applied remap changed, so the file needs saving.
    pub save: bool,
    /// Something the editor shows changed.
    pub emit: bool,
}

/// Decides what `sync` does, with `apply` standing in for IOKit. When `force`
/// is true (at startup, after a possible reboot or crash), an active target
/// remap is verified and re-applied even if it was already recorded on disk.
/// A failed remap keeps the previous recorded mapping and reports why; the
/// same failure again does not re-announce itself.
pub fn transition(
    settings: &Settings,
    was_active: bool,
    error: Option<&str>,
    supported: bool,
    capture: bool,
    force: bool,
    apply: impl FnOnce(Option<AppliedRemap>, Option<AppliedRemap>) -> Result<(), String>,
) -> Transition {
    let want_live = wanted(supported, settings.config.enabled, capture);
    let current = settings.installed_remap();
    let target = desired_remap(&settings.config, supported, capture);
    let mut next = settings.clone();
    let mut next_error = error.map(str::to_owned);
    if current != target || (force && target.is_some()) {
        match apply(current, target) {
            Ok(()) => {
                next.applied_remap = target;
                next.applied = target.is_some();
                next_error = None;
            }
            Err(failure) => next_error = Some(failure),
        }
    } else if !want_live {
        next_error = None;
    }
    let active = want_live && next.installed_remap() == target && next_error.is_none();
    let save = next.applied_remap != settings.applied_remap || next.applied != settings.applied;
    let emit = save || active != was_active || next_error.as_deref() != error;
    Transition {
        settings: next,
        active,
        error: next_error,
        save,
        emit,
    }
}

/// Undoes any installed remap on quit, clearing it only once removal succeeds
/// so a failure is retried at the next start.
pub fn released(
    settings: &Settings,
    apply: impl FnOnce(Option<AppliedRemap>, Option<AppliedRemap>) -> Result<(), String>,
) -> Settings {
    let mut next = settings.clone();
    if let Some(current) = settings.installed_remap()
        && apply(Some(current), None).is_ok()
    {
        next.applied_remap = None;
        next.applied = false;
    }
    next
}

#[cfg(target_os = "macos")]
mod macos {
    use std::ffi::{CStr, c_char, c_void};
    use std::ptr;
    use std::sync::{Arc, Mutex, OnceLock};

    use core_foundation::{
        array::{CFArray, CFArrayRef},
        base::{CFRelease, CFType, CFTypeRef, TCFType, kCFAllocatorDefault},
        dictionary::{CFDictionary, CFDictionaryRef},
        number::CFNumber,
        string::{CFString, CFStringRef},
    };

    use super::{AppliedRemap, CAPS_LOCK_USAGE, merge_mappings};

    type IOHIDEventSystemClientRef = *mut c_void;
    type IOHIDServiceClientRef = *mut c_void;
    type CFRunLoopRef = *mut c_void;
    type DeviceCallback = extern "C" fn(*mut c_void, *mut c_void, IOHIDServiceClientRef);

    const HID_PAGE_GENERIC_DESKTOP: i32 = 0x01;
    const HID_USAGE_GD_KEYBOARD: i32 = 0x06;
    const IOHID_PARAM_CONNECT_TYPE: u32 = 1;
    const IOHID_CAPS_LOCK_STATE: i32 = 1;

    #[link(name = "IOKit", kind = "framework")]
    unsafe extern "C" {
        fn IOHIDEventSystemClientCreate(allocator: *const c_void) -> IOHIDEventSystemClientRef;
        fn IOHIDEventSystemClientCreateSimpleClient(
            allocator: *const c_void,
        ) -> IOHIDEventSystemClientRef;
        fn IOHIDEventSystemClientSetMatching(
            client: IOHIDEventSystemClientRef,
            matching: CFDictionaryRef,
        );
        fn IOHIDEventSystemClientCopyServices(client: IOHIDEventSystemClientRef) -> CFArrayRef;
        fn IOHIDEventSystemClientRegisterDeviceMatchingCallback(
            client: IOHIDEventSystemClientRef,
            callback: DeviceCallback,
            target: *mut c_void,
            refcon: *mut c_void,
        );
        fn IOHIDEventSystemClientScheduleWithRunLoop(
            client: IOHIDEventSystemClientRef,
            run_loop: CFRunLoopRef,
            mode: CFStringRef,
        );
        fn IOHIDServiceClientCopyProperty(
            service: IOHIDServiceClientRef,
            key: CFStringRef,
        ) -> CFTypeRef;
        fn IOHIDServiceClientSetProperty(
            service: IOHIDServiceClientRef,
            key: CFStringRef,
            property: CFTypeRef,
        ) -> u8;
        fn IOServiceMatching(name: *const c_char) -> *mut c_void;
        fn IOServiceGetMatchingService(main_port: u32, matching: *mut c_void) -> u32;
        fn IOServiceOpen(
            service: u32,
            owning_task: u32,
            connect_type: u32,
            connect: *mut u32,
        ) -> i32;
        fn IOServiceClose(connect: u32) -> i32;
        fn IOObjectRelease(object: u32) -> i32;
        fn IOHIDGetModifierLockState(handle: u32, selector: i32, state: *mut bool) -> i32;
        fn IOHIDSetModifierLockState(handle: u32, selector: i32, state: bool) -> i32;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        static kCFRunLoopDefaultMode: CFStringRef;
        fn CFRunLoopGetCurrent() -> CFRunLoopRef;
        fn CFRunLoopRun();
    }

    unsafe extern "C" {
        static mach_task_self_: u32;
    }

    fn keyboard_matching() -> CFDictionary<CFString, CFNumber> {
        CFDictionary::from_CFType_pairs(&[
            (
                CFString::new("PrimaryUsagePage"),
                CFNumber::from(HID_PAGE_GENERIC_DESKTOP),
            ),
            (
                CFString::new("PrimaryUsage"),
                CFNumber::from(HID_USAGE_GD_KEYBOARD),
            ),
        ])
    }

    fn read_mappings(service: IOHIDServiceClientRef) -> Vec<(u64, u64)> {
        let key = CFString::new("UserKeyMapping");
        // SAFETY: `service` is a live IOHIDServiceClientRef from IOKit and `key` is valid.
        let raw = unsafe { IOHIDServiceClientCopyProperty(service, key.as_concrete_TypeRef()) };
        if raw.is_null() {
            return Vec::new();
        }
        // SAFETY: CopyProperty follows the Create Rule, returning a +1 CFTypeRef.
        let value = unsafe { CFType::wrap_under_create_rule(raw) };
        let Some(array) = value.downcast::<CFArray>() else {
            return Vec::new();
        };
        let src_key = CFString::new("HIDKeyboardModifierMappingSrc");
        let dst_key = CFString::new("HIDKeyboardModifierMappingDst");
        let mut pairs = Vec::new();
        for ptr in array.iter() {
            if ptr.is_null() {
                continue;
            }
            // SAFETY: Non-null elements in `UserKeyMapping` are CFTypeRefs owned by `array`.
            let item = unsafe { CFType::wrap_under_get_rule(*ptr) };
            let Some(dict) = item.downcast::<CFDictionary>() else {
                continue;
            };
            let number = |key: &CFString| {
                dict.find(key.as_CFTypeRef())
                    .filter(|p| !p.is_null())
                    // SAFETY: Dictionary values are live CFTypeRefs while `dict` is alive.
                    .map(|p| unsafe { CFType::wrap_under_get_rule(*p) })
                    .and_then(|v| v.downcast::<CFNumber>())
                    .and_then(|n| n.to_i64())
                    .and_then(|n| u64::try_from(n).ok())
            };
            if let (Some(src), Some(dst)) = (number(&src_key), number(&dst_key)) {
                pairs.push((src, dst));
            }
        }
        pairs
    }

    fn write_mappings(service: IOHIDServiceClientRef, pairs: &[(u64, u64)]) -> bool {
        let src_key = CFString::new("HIDKeyboardModifierMappingSrc");
        let dst_key = CFString::new("HIDKeyboardModifierMappingDst");
        let dicts: Vec<CFDictionary<CFString, CFNumber>> = pairs
            .iter()
            .map(|&(src, dst)| {
                CFDictionary::from_CFType_pairs(&[
                    (src_key.clone(), CFNumber::from(src as i64)),
                    (dst_key.clone(), CFNumber::from(dst as i64)),
                ])
            })
            .collect();
        let array = CFArray::from_CFTypes(&dicts);
        let key = CFString::new("UserKeyMapping");
        // SAFETY: `service` is a valid IOHIDServiceClientRef; `key` and `array` are live CFTypes.
        unsafe {
            IOHIDServiceClientSetProperty(
                service,
                key.as_concrete_TypeRef(),
                array.as_concrete_TypeRef().cast(),
            ) != 0
        }
    }

    fn update_service(
        service: IOHIDServiceClientRef,
        remove: Option<AppliedRemap>,
        install: Option<AppliedRemap>,
    ) -> bool {
        let existing = read_mappings(service);
        let merged = merge_mappings(&existing, remove, install);
        if merged == existing {
            return true;
        }
        if !write_mappings(service, &merged) {
            return false;
        }
        // Verify readback so a silent TCC or driver rejection never leaves
        // Nimble claiming the Hyper key is active.
        let verify = read_mappings(service);
        match install {
            Some(target) => verify.contains(&(target.src, target.dst)),
            None => remove.is_none_or(|old| !verify.contains(&(old.src, old.dst))),
        }
    }

    /// Sets or clears Caps Lock lock state on the macOS HID system so enabling
    /// Hyper never leaves the Caps Lock LED stranded on.
    pub(super) fn set_caps_lock(on: bool) {
        with_hid_system(|connect| {
            // SAFETY: `connect` is an open IOHIDSystem parameter connection.
            let _ = unsafe { IOHIDSetModifierLockState(connect, IOHID_CAPS_LOCK_STATE, on) };
        });
    }

    /// Toggles macOS Caps Lock state (and keyboard LED) for Quick Press.
    pub(super) fn toggle_caps_lock() {
        with_hid_system(|connect| {
            let mut state = false;
            // SAFETY: `connect` is an open IOHIDSystem parameter connection.
            let ok =
                unsafe { IOHIDGetModifierLockState(connect, IOHID_CAPS_LOCK_STATE, &mut state) };
            if ok == 0 {
                let _ =
                    unsafe { IOHIDSetModifierLockState(connect, IOHID_CAPS_LOCK_STATE, !state) };
            }
        });
    }

    fn with_hid_system(run: impl FnOnce(u32)) {
        const SERVICE_NAME: &CStr = c"IOHIDSystem";
        // SAFETY: IOServiceMatching returns a dictionary consumed by IOServiceGetMatchingService.
        let service = unsafe {
            let matching = IOServiceMatching(SERVICE_NAME.as_ptr());
            if matching.is_null() {
                return;
            }
            IOServiceGetMatchingService(0, matching)
        };
        if service == 0 {
            return;
        }
        let mut connect: u32 = 0;
        // SAFETY: `service` is a valid IOKit service port; `mach_task_self_` is our task port.
        let opened = unsafe {
            IOServiceOpen(
                service,
                mach_task_self_,
                IOHID_PARAM_CONNECT_TYPE,
                &mut connect,
            )
        };
        if opened == 0 && connect != 0 {
            run(connect);
            // SAFETY: `connect` was opened above.
            let _ = unsafe { IOServiceClose(connect) };
        }
        // SAFETY: `service` was acquired above.
        let _ = unsafe { IOObjectRelease(service) };
    }

    /// Watches for newly attached USB or Bluetooth keyboards so hot-plugged
    /// keyboards receive the active Hyper key remap automatically.
    struct Watcher {
        desired: Arc<Mutex<Option<AppliedRemap>>>,
    }

    static WATCHER: OnceLock<Watcher> = OnceLock::new();

    extern "C" fn on_keyboard_added(
        _target: *mut c_void,
        _refcon: *mut c_void,
        service: IOHIDServiceClientRef,
    ) {
        if service.is_null() {
            return;
        }
        let Some(watcher) = WATCHER.get() else {
            return;
        };
        let desired = *watcher.desired.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(target) = desired {
            let _ = update_service(service, None, Some(target));
            if target.src == CAPS_LOCK_USAGE {
                set_caps_lock(false);
            }
        }
    }

    fn set_watched_remap(target: Option<AppliedRemap>) {
        if target.is_none() && WATCHER.get().is_none() {
            return;
        }
        let watcher = WATCHER.get_or_init(|| {
            let desired = Arc::new(Mutex::new(None));
            std::thread::spawn(move || {
                // SAFETY: Dedicated background thread owns this HID client and its run loop.
                unsafe {
                    let client = IOHIDEventSystemClientCreate(kCFAllocatorDefault);
                    if client.is_null() {
                        return;
                    }
                    let matching = keyboard_matching();
                    IOHIDEventSystemClientSetMatching(client, matching.as_concrete_TypeRef());
                    IOHIDEventSystemClientRegisterDeviceMatchingCallback(
                        client,
                        on_keyboard_added,
                        ptr::null_mut(),
                        ptr::null_mut(),
                    );
                    // CopyServices primes matching notifications on this client.
                    let existing = IOHIDEventSystemClientCopyServices(client);
                    if !existing.is_null() {
                        CFRelease(existing.cast());
                    }
                    IOHIDEventSystemClientScheduleWithRunLoop(
                        client,
                        CFRunLoopGetCurrent(),
                        kCFRunLoopDefaultMode,
                    );
                    CFRunLoopRun();
                    CFRelease(client.cast());
                }
            });
            Watcher { desired }
        });
        *watcher.desired.lock().unwrap_or_else(|p| p.into_inner()) = target;
    }

    pub(super) fn apply_remap(
        remove: Option<AppliedRemap>,
        install: Option<AppliedRemap>,
    ) -> Result<(), String> {
        // SimpleClient matches what `hidutil` uses and needs no monitor entitlement.
        // SAFETY: CreateSimpleClient returns a +1 client we release before returning.
        let client = unsafe { IOHIDEventSystemClientCreateSimpleClient(kCFAllocatorDefault) };
        if client.is_null() {
            return Err("macOS could not open the HID event system to remap the Hyper key.".into());
        }
        let matching = keyboard_matching();
        // SAFETY: `client` and `matching` are valid.
        let raw_services = unsafe {
            IOHIDEventSystemClientSetMatching(client, matching.as_concrete_TypeRef());
            IOHIDEventSystemClientCopyServices(client)
        };
        let mut total = 0usize;
        let mut updated = 0usize;
        if !raw_services.is_null() {
            // SAFETY: CopyServices returns a +1 CFArray of IOHIDServiceClientRef.
            let services = unsafe { CFArray::<CFType>::wrap_under_create_rule(raw_services) };
            for item in services.iter() {
                total += 1;
                let service = item.as_CFTypeRef() as IOHIDServiceClientRef;
                if update_service(service, remove, install) {
                    updated += 1;
                }
            }
        }
        // SAFETY: `client` was created above and is no longer referenced.
        unsafe { CFRelease(client.cast()) };

        if let Some(target) = install {
            if total == 0 {
                return Err("No keyboard was found to remap for the Hyper key.".into());
            }
            if updated == 0 {
                return Err(
                    "macOS did not apply the Hyper key remap. Allow Nimble in Input Monitoring in System Settings and try again."
                        .into(),
                );
            }
            if target.src == CAPS_LOCK_USAGE {
                set_caps_lock(false);
            }
        } else if remove.is_some() && total > 0 && updated < total {
            return Err("macOS could not restore the Hyper key on every keyboard.".into());
        }
        set_watched_remap(install);
        Ok(())
    }
}

#[cfg(target_os = "macos")]
fn apply_remap(remove: Option<AppliedRemap>, install: Option<AppliedRemap>) -> Result<(), String> {
    macos::apply_remap(remove, install)
}

/// Toggles macOS Caps Lock state for a Quick Press action.
#[cfg(target_os = "macos")]
pub(super) fn toggle_caps_lock() {
    macos::toggle_caps_lock();
}

/// The state Nimble keeps between requests.
#[derive(Default)]
pub struct HyperState {
    settings: Settings,
    active: bool,
    /// Set at startup so a remap recorded before a crash or reboot is verified
    /// and re-applied on keyboards rather than trusted from disk alone.
    #[cfg(target_os = "macos")]
    needs_verify: bool,
    stopping: bool,
    folder: Option<PathBuf>,
    error: Option<String>,
}

/// The setting holding the Hyper choice, in settings.toml or this
/// computer's override.
pub const SETTING: &str = "hyper";

/// The Hyper choice the settings hold, if any.
fn saved_config<R: Runtime>(app: &AppHandle<R>) -> Option<HyperConfig> {
    let value = app
        .try_state::<crate::runtime::RuntimeState>()?
        .setting(SETTING)?;
    serde_json::from_value(value).ok()
}

fn folder<R: Runtime>(app: &AppHandle<R>) -> Option<PathBuf> {
    app.path().app_data_dir().ok()
}

/// Loads the choice and undoes or re-applies any remap a crash or reboot left behind.
pub fn start<R: Runtime>(app: &AppHandle<R>) {
    let folder = folder(app);
    // The crash state stays in the app data folder; the choice itself lives
    // in settings.toml (or this computer's override).
    let mut settings = folder.as_deref().map(Settings::load).unwrap_or_default();
    if let Some(config) = saved_config(app) {
        settings.config = config;
    }
    {
        let state = app.state::<LeaderState>();
        let mut hyper = lock(&state.hyper);
        if hyper.stopping {
            return;
        }
        hyper.settings = settings;
        #[cfg(target_os = "macos")]
        {
            hyper.needs_verify = true;
        }
        hyper.folder = folder;
    }
    sync(app);
}

/// Applies the Hyper choice from the settings after they changed outside
/// Nimble.
pub fn reapply<R: Runtime>(app: &AppHandle<R>) {
    let Some(config) = saved_config(app) else {
        return;
    };
    let state = app.state::<LeaderState>();
    {
        let mut hyper = lock(&state.hyper);
        if hyper.stopping || hyper.settings.config == config {
            return;
        }
        hyper.settings.config = config;
        hyper.active = false;
    }
    sync_and_announce(app, true);
}

fn validate_config(
    config: &HyperConfig,
    supported: bool,
    native: &input::NativeInput,
) -> Result<(), String> {
    if config.enabled && !supported {
        return Err("The Hyper key needs macOS, Windows or an X11 session.".into());
    }
    if let Some(trigger) = native
        .triggers()
        .into_iter()
        .find(|trigger| native_code(&trigger.key).is_some_and(|key| config.reserves_native(key)))
    {
        return Err(format!(
            "{} is assigned to a leader. Change that leader's key or choose a different Hyper setup.",
            trigger.key
        ));
    }
    Ok(())
}

/// Records the user's Hyper key settings and applies them.
pub fn set_config<R: Runtime>(
    app: &AppHandle<R>,
    config: HyperConfig,
) -> Result<HyperStatus, String> {
    {
        let state = app.state::<LeaderState>();
        let _update = lock(&state.update);
        validate_config(&config, supported(), &state.native)?;
        let mut hyper = lock(&state.hyper);
        if hyper.stopping {
            return Err("Nimble is quitting.".into());
        }
        let mut next = hyper.settings.clone();
        next.config = config;
        if let Some(folder) = &hyper.folder {
            next.save(folder)?;
        }
        // Unchanged choices are not written back, so a hand-edited `hyper`
        // keeps its shape.
        if let Some(runtime) = app.try_state::<crate::runtime::RuntimeState>()
            && saved_config(app).as_ref() != Some(&next.config)
        {
            let value = serde_json::to_value(&next.config).map_err(|e| e.to_string())?;
            runtime.set_setting(SETTING, value)?;
        }
        if hyper.settings.config != next.config {
            hyper.active = false;
        }
        hyper.settings = next;
    }
    // Always announce: the choice changed even when the remap did not, such
    // as while capture still waits for a permission.
    sync_and_announce(app, true);
    Ok(status(app))
}

/// Brings the remap in line with the choice and native capture. Runs at
/// start, on each change of choice and on each capture status change.
pub fn sync<R: Runtime>(app: &AppHandle<R>) {
    sync_and_announce(app, false);
}

fn runtime_config(config: &HyperConfig) -> HyperRuntime {
    HyperRuntime {
        key: config.key,
        quick_press: config.quick_press,
        include_shift: config.include_shift,
        secure_input: cfg!(target_os = "macos") && config.secure_input,
    }
}

#[cfg(target_os = "macos")]
fn sync_capture(state: &LeaderState, hyper: &mut HyperState) -> bool {
    let capture = state.native.capability().available;
    let step = transition(
        &hyper.settings,
        hyper.active,
        hyper.error.as_deref(),
        supported(),
        capture,
        hyper.needs_verify,
        apply_remap,
    );
    if step.save
        && let Some(folder) = &hyper.folder
    {
        let _ = step.settings.save(folder);
    }
    hyper.settings = step.settings;
    hyper.active = step.active;
    hyper.error = step.error;
    if hyper.error.is_none() && (capture || !hyper.settings.config.enabled) {
        hyper.needs_verify = false;
    }
    state
        .native
        .set_hyper(hyper.active.then(|| runtime_config(&hyper.settings.config)));
    step.emit
}

#[cfg(not(target_os = "macos"))]
fn sync_capture(state: &LeaderState, hyper: &mut HyperState) -> bool {
    let capability = state.native.capability();
    let config = &hyper.settings.config;
    let runtime =
        wanted(supported(), config.enabled, capability.available).then(|| runtime_config(config));
    let capture_error = if config.enabled && !capability.available {
        capability.error
    } else {
        None
    };
    let error = state.native.apply_hyper(runtime).err().or(capture_error);
    let active = runtime.is_some() && error.is_none();
    let changed = hyper.active != active || hyper.error != error;
    hyper.active = active;
    hyper.error = error;
    changed
}

fn sync_and_announce<R: Runtime>(app: &AppHandle<R>, always: bool) {
    let state = app.state::<LeaderState>();
    let (emit, runtime) = {
        let mut hyper = lock(&state.hyper);
        if hyper.stopping {
            return;
        }
        let emit = sync_capture(&state, &mut hyper);
        (
            emit,
            hyper.active.then(|| runtime_config(&hyper.settings.config)),
        )
    };
    super::sync_secure_input(app, runtime);
    let include_shift = status(app).include_shift;
    if lock(&state.bindings).hyper_shift != include_shift {
        super::refresh_saved(app);
    }
    if emit || always {
        let _ = app.emit(TRIGGER_STATUS_EVENT, ());
    }
}

/// Gives the Hyper key back as Nimble quits. The choice itself is kept.
pub fn restore<R: Runtime>(app: &AppHandle<R>) {
    let Some(state) = app.try_state::<LeaderState>() else {
        return;
    };
    {
        let mut hyper = lock(&state.hyper);
        hyper.stopping = true;
        hyper.active = false;
        state.native.pause(true);
        #[cfg(not(target_os = "macos"))]
        let _ = state.native.apply_hyper(None);
        #[cfg(target_os = "macos")]
        {
            state.native.set_hyper(None);
            let next = released(&hyper.settings, apply_remap);
            if next != hyper.settings
                && let Some(folder) = &hyper.folder
            {
                let _ = next.save(folder);
            }
            hyper.settings = next;
        }
    }
    super::sync_secure_input(app, None);
}

/// The active Hyper runtime state, if Hyper is live right now.
pub fn active_runtime<R: Runtime>(app: &AppHandle<R>) -> Option<HyperRuntime> {
    let state = app.state::<LeaderState>();
    let hyper = lock(&state.hyper);
    hyper.active.then(|| runtime_config(&hyper.settings.config))
}

pub fn status<R: Runtime>(app: &AppHandle<R>) -> HyperStatus {
    let state = app.state::<LeaderState>();
    let hyper = lock(&state.hyper);
    HyperStatus {
        supported: supported(),
        enabled: hyper.settings.config.enabled,
        key: hyper.settings.config.key,
        quick_press: hyper.settings.config.quick_press,
        include_shift: hyper.settings.config.include_shift,
        secure_input: hyper.settings.config.secure_input,
        active: hyper.active,
        error: hyper.error.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trigger(key: &str, mode: TriggerMode) -> LeaderTrigger {
        LeaderTrigger {
            key: key.into(),
            mode,
            path: vec!["leader".into()],
            hold_ms: 200,
        }
    }

    #[test]
    fn saving_leaders_rejects_a_new_reserved_key_and_keeps_an_existing_binding() {
        let state = LeaderState::default();
        lock(&state.hyper).settings.config = HyperConfig {
            enabled: true,
            key: HyperKey::RightOption,
            ..HyperConfig::default()
        };
        let tap = trigger("AltRight", TriggerMode::Tap);
        let hold = trigger("AltRight", TriggerMode::Hold);
        let existing = std::slice::from_ref(&tap);
        assert_eq!(
            validate_trigger_changes(&state, true, &[], existing).unwrap_err(),
            "AltRight is reserved for Hyper. Choose another key for this leader."
        );
        assert!(validate_trigger_changes(&state, true, existing, existing).is_ok());
        assert!(validate_trigger_changes(&state, true, existing, &[hold]).is_err());
        let moved = LeaderTrigger {
            path: vec!["other-leader".into()],
            ..tap.clone()
        };
        assert!(validate_trigger_changes(&state, true, existing, &[moved]).is_err());
        assert!(validate_trigger_changes(&state, false, &[], existing).is_ok());
    }

    #[test]
    fn saving_a_new_caps_lock_leader_requires_a_solo_hyper_tap() {
        let state = LeaderState::default();
        let tap = [trigger(CAPS_LOCK, TriggerMode::Tap)];
        let hold = [trigger(CAPS_LOCK, TriggerMode::Hold)];
        assert!(validate_trigger_changes(&state, true, &[], &tap).is_err());

        lock(&state.hyper).settings.config.enabled = true;
        assert!(validate_trigger_changes(&state, true, &[], &tap).is_ok());
        assert!(
            validate_trigger_changes(&state, true, &[], &hold)
                .unwrap_err()
                .contains("To tap Caps Lock for a leader")
        );
        assert!(validate_trigger_changes(&state, false, &[], &tap).is_err());

        lock(&state.hyper).settings.config.quick_press = QuickPress::Escape;
        assert!(validate_trigger_changes(&state, true, &[], &tap).is_err());
        lock(&state.hyper).settings.config.quick_press = QuickPress::None;
        lock(&state.hyper).settings.config.key = HyperKey::RightOption;
        assert!(validate_trigger_changes(&state, true, &[], &tap).is_err());
    }

    #[test]
    fn saving_hyper_rejects_a_key_already_installed_as_a_native_leader() {
        let native = input::NativeInput::default();
        native.configure(&[trigger("MetaRight", TriggerMode::Hold)]);
        let mut config = HyperConfig {
            enabled: true,
            key: HyperKey::RightCommand,
            ..HyperConfig::default()
        };
        assert_eq!(
            validate_config(&config, true, &native).unwrap_err(),
            "MetaRight is assigned to a leader. Change that leader's key or choose a different Hyper setup."
        );
        config.enabled = false;
        assert!(validate_config(&config, true, &native).is_ok());
        config.enabled = true;
        config.key = HyperKey::CapsLock;
        native.configure(&[trigger(CAPS_LOCK, TriggerMode::Tap)]);
        assert!(validate_config(&config, true, &native).is_ok());
    }

    #[test]
    fn secure_input_reserves_right_control_on_macos() {
        let native = input::NativeInput::default();
        native.configure(&[trigger("ControlRight", TriggerMode::Tap)]);
        let config = HyperConfig {
            enabled: true,
            secure_input: true,
            ..HyperConfig::default()
        };
        let result = validate_config(&config, true, &native);
        if cfg!(target_os = "macos") {
            assert!(result.unwrap_err().contains("ControlRight is assigned"));
        } else {
            assert!(result.is_ok());
        }
    }

    #[test]
    fn the_remap_needs_macos_the_choice_and_capture() {
        assert!(wanted(true, true, true));
        assert!(!wanted(false, true, true));
        assert!(!wanted(true, false, true));
        // A permission failure gives the key back instead of a dead key.
        assert!(!wanted(true, true, false));
    }

    #[test]
    fn desired_remap_uses_f20_or_right_control_and_skips_identity() {
        let caps_default = HyperConfig {
            enabled: true,
            ..HyperConfig::default()
        };
        assert_eq!(
            desired_remap(&caps_default, true, true),
            Some(AppliedRemap {
                src: CAPS_LOCK_USAGE,
                dst: F20_USAGE,
            })
        );
        let caps_secure = HyperConfig {
            secure_input: true,
            ..caps_default.clone()
        };
        assert_eq!(
            desired_remap(&caps_secure, true, true),
            Some(AppliedRemap {
                src: CAPS_LOCK_USAGE,
                dst: RIGHT_CONTROL_USAGE,
            })
        );
        // Right Control with Secure Input Compatibility already sends Right Control.
        let rctrl_secure = HyperConfig {
            key: HyperKey::RightControl,
            secure_input: true,
            ..caps_default.clone()
        };
        assert_eq!(desired_remap(&rctrl_secure, true, true), None);
        // Without Secure Input Compatibility, Right Control still remaps to F20.
        let rctrl_normal = HyperConfig {
            key: HyperKey::RightControl,
            secure_input: false,
            ..caps_default
        };
        assert_eq!(
            desired_remap(&rctrl_normal, true, true),
            Some(AppliedRemap {
                src: RIGHT_CONTROL_USAGE,
                dst: F20_USAGE,
            })
        );
    }

    #[test]
    fn merge_mappings_preserves_other_keys_and_replaces_nimbles_entry() {
        let other = (0x7_0000_0035, 0x7_0000_0064);
        let caps_f18 = AppliedRemap {
            src: CAPS_LOCK_USAGE,
            dst: LEGACY_F18_USAGE,
        };
        let caps_f20 = AppliedRemap {
            src: CAPS_LOCK_USAGE,
            dst: F20_USAGE,
        };
        let ropt_f20 = AppliedRemap {
            src: RIGHT_OPTION_USAGE,
            dst: F20_USAGE,
        };
        // Installing over an existing mapping keeps unrelated keys and replaces matching src.
        assert_eq!(
            merge_mappings(
                &[other, (CAPS_LOCK_USAGE, 0x7_0000_0029)],
                None,
                Some(caps_f20)
            ),
            vec![other, (CAPS_LOCK_USAGE, F20_USAGE)]
        );
        // Switching keys removes only Nimble's old mapping and adds the new one.
        assert_eq!(
            merge_mappings(
                &[other, (CAPS_LOCK_USAGE, F20_USAGE)],
                Some(caps_f20),
                Some(ropt_f20)
            ),
            vec![other, (RIGHT_OPTION_USAGE, F20_USAGE)]
        );
        // Removing clears Nimble's entry while leaving unrelated mappings intact.
        assert_eq!(
            merge_mappings(
                &[other, (CAPS_LOCK_USAGE, LEGACY_F18_USAGE)],
                Some(caps_f18),
                None
            ),
            vec![other]
        );
    }

    #[test]
    fn settings_round_trip_and_migrate_older_files() {
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(Settings::load(folder.path()), Settings::default());

        // Legacy file from earlier Nimble versions.
        fs::write(
            folder.path().join(SETTINGS_FILE),
            br#"{"enabled":true,"applied":true}"#,
        )
        .unwrap();
        let migrated = Settings::load(folder.path());
        assert!(migrated.config.enabled);
        assert_eq!(migrated.config.key, HyperKey::CapsLock);
        assert_eq!(migrated.config.quick_press, QuickPress::None);
        assert!(migrated.config.include_shift);
        assert!(!migrated.config.secure_input);
        assert_eq!(
            migrated.installed_remap(),
            Some(AppliedRemap {
                src: CAPS_LOCK_USAGE,
                dst: LEGACY_F18_USAGE,
            })
        );

        let full = Settings {
            config: HyperConfig {
                enabled: true,
                key: HyperKey::RightOption,
                quick_press: QuickPress::Escape,
                include_shift: false,
                secure_input: true,
            },
            applied: true,
            applied_remap: Some(AppliedRemap {
                src: RIGHT_OPTION_USAGE,
                dst: RIGHT_CONTROL_USAGE,
            }),
        };
        full.save(folder.path()).unwrap();
        assert_eq!(Settings::load(folder.path()), full);

        fs::write(folder.path().join(SETTINGS_FILE), b"not json").unwrap();
        assert!(!Settings::load(folder.path()).config.enabled);
    }

    fn cfg(enabled: bool) -> Settings {
        Settings {
            config: HyperConfig {
                enabled,
                ..HyperConfig::default()
            },
            applied: false,
            applied_remap: None,
        }
    }

    fn never(_: Option<AppliedRemap>, _: Option<AppliedRemap>) -> Result<(), String> {
        panic!("no remap was needed");
    }

    #[test]
    fn turning_it_on_remaps_once_capture_works_and_tracks_changes() {
        let mut calls = Vec::new();
        let step = transition(&cfg(true), false, None, true, true, false, |old, new| {
            calls.push((old, new));
            Ok(())
        });
        let f20 = Some(AppliedRemap {
            src: CAPS_LOCK_USAGE,
            dst: F20_USAGE,
        });
        assert_eq!(calls, [(None, f20)]);
        assert_eq!(step.settings.applied_remap, f20);
        assert!(step.active && step.save && step.emit);

        // Already applied: nothing more to do when not forcing startup verification.
        let steady = transition(&step.settings, true, None, true, true, false, never);
        assert!(steady.active && !steady.save && !steady.emit);

        // At startup (force=true), a recorded remap is re-applied after a reboot or crash.
        calls.clear();
        let verified = transition(&step.settings, false, None, true, true, true, |old, new| {
            calls.push((old, new));
            Ok(())
        });
        assert_eq!(calls, [(f20, f20)]);
        assert!(verified.active && !verified.save && verified.emit);

        // Switching to Secure Input Compatibility swaps F20 for Right Control.
        let mut secure = step.settings.clone();
        secure.config.secure_input = true;
        let rctrl = Some(AppliedRemap {
            src: CAPS_LOCK_USAGE,
            dst: RIGHT_CONTROL_USAGE,
        });
        calls.clear();
        let swapped = transition(&secure, true, None, true, true, false, |old, new| {
            calls.push((old, new));
            Ok(())
        });
        assert_eq!(calls, [(f20, rctrl)]);
        assert_eq!(swapped.settings.applied_remap, rctrl);
        assert!(swapped.active && swapped.save && swapped.emit);

        // Switching key to Right Control with Secure Input removes the HID remap while staying active.
        let mut direct = swapped.settings.clone();
        direct.config.key = HyperKey::RightControl;
        calls.clear();
        let identity = transition(&direct, true, None, true, true, false, |old, new| {
            calls.push((old, new));
            Ok(())
        });
        assert_eq!(calls, [(rctrl, None)]);
        assert_eq!(identity.settings.applied_remap, None);
        assert!(identity.active && identity.save && identity.emit);
    }

    #[test]
    fn a_missing_permission_leaves_the_key_alone_and_keeps_the_choice() {
        let step = transition(&cfg(true), false, None, true, false, true, never);
        assert!(!step.active);
        assert_eq!(step.settings.applied_remap, None);
        assert!(!step.save && !step.emit);
    }

    #[test]
    fn losing_capture_or_turning_it_off_restores_the_key() {
        let f20 = AppliedRemap {
            src: CAPS_LOCK_USAGE,
            dst: F20_USAGE,
        };
        let applied_on = Settings {
            config: HyperConfig {
                enabled: true,
                ..HyperConfig::default()
            },
            applied: true,
            applied_remap: Some(f20),
        };
        let applied_off = Settings {
            config: HyperConfig {
                enabled: false,
                ..HyperConfig::default()
            },
            applied: true,
            applied_remap: Some(f20),
        };
        for (settings, capture) in [(applied_on, false), (applied_off, true)] {
            let mut calls = Vec::new();
            let step = transition(&settings, true, None, true, capture, false, |old, new| {
                calls.push((old, new));
                Ok(())
            });
            assert_eq!(calls, [(Some(f20), None)]);
            assert!(!step.active);
            assert_eq!(step.settings.applied_remap, None);
            assert_eq!(step.settings.config.enabled, settings.config.enabled);
            assert!(step.save && step.emit);
        }
    }

    #[test]
    fn a_crash_or_legacy_remap_is_undone_at_the_next_start() {
        let legacy = Settings {
            config: HyperConfig::default(),
            applied: true,
            applied_remap: None,
        };
        let f18 = Some(AppliedRemap {
            src: CAPS_LOCK_USAGE,
            dst: LEGACY_F18_USAGE,
        });
        for supported in [true, false] {
            let mut calls = Vec::new();
            let step = transition(&legacy, false, None, supported, true, true, |old, new| {
                calls.push((old, new));
                Ok(())
            });
            assert_eq!(calls, [(f18, None)]);
            assert!(!step.settings.applied);
            assert_eq!(step.settings.applied_remap, None);
            assert!(step.save);
        }
    }

    #[test]
    fn a_failed_remap_keeps_applied_and_reports_once() {
        let refuse = |_: Option<AppliedRemap>, _: Option<AppliedRemap>| {
            Err("macOS did not apply the Hyper key remap.".to_string())
        };
        let step = transition(&cfg(true), false, None, true, true, false, refuse);
        assert!(!step.active);
        assert_eq!(step.settings.applied_remap, None);
        assert_eq!(
            step.error.as_deref(),
            Some("macOS did not apply the Hyper key remap.")
        );
        assert!(!step.save && step.emit);
        // The same failure again is not announced again.
        let again = transition(
            &step.settings,
            step.active,
            step.error.as_deref(),
            true,
            true,
            false,
            refuse,
        );
        assert_eq!(again.error, step.error);
        assert!(!again.save && !again.emit);
        // Turning it off clears the error without a remap.
        let off = transition(
            &cfg(false),
            false,
            step.error.as_deref(),
            true,
            true,
            false,
            never,
        );
        assert_eq!(off.error, None);
        assert!(off.emit);
    }

    #[test]
    fn quitting_clears_applied_only_when_the_remap_is_undone() {
        let f20 = AppliedRemap {
            src: CAPS_LOCK_USAGE,
            dst: F20_USAGE,
        };
        let active = Settings {
            config: HyperConfig {
                enabled: true,
                ..HyperConfig::default()
            },
            applied: true,
            applied_remap: Some(f20),
        };
        let cleared = released(&active, |old, new| {
            assert_eq!(old, Some(f20));
            assert_eq!(new, None);
            Ok(())
        });
        assert!(!cleared.applied);
        assert_eq!(cleared.applied_remap, None);
        assert_eq!(released(&active, |_, _| Err("no".into())), active);
        assert_eq!(released(&cfg(true), never), cfg(true));
    }

    #[test]
    fn every_hyper_key_has_a_distinct_hid_usage() {
        let keys = [
            HyperKey::CapsLock,
            HyperKey::RightCommand,
            HyperKey::RightOption,
            HyperKey::RightControl,
            HyperKey::RightShift,
            HyperKey::LeftControl,
            HyperKey::LeftOption,
            HyperKey::LeftCommand,
            HyperKey::LeftShift,
        ];
        let mut usages: Vec<u64> = keys.into_iter().map(HyperKey::hid_usage).collect();
        usages.sort_unstable();
        usages.dedup();
        assert_eq!(usages.len(), keys.len());
    }

    #[test]
    fn hyper_support_follows_the_capture_session() {
        assert!(supported_session(Session::Macos));
        assert!(supported_session(Session::Windows));
        assert!(supported_session(Session::X11));
        assert!(!supported_session(Session::Wayland));
    }
}
