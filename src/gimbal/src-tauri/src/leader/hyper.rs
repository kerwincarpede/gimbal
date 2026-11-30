//! Caps Lock as Hyper on macOS, opt in on each computer.
//!
//! While it is on and Gimbal is running, Caps Lock is remapped to F18 with
//! `hidutil`, so it never toggles. The native tap then treats F18 as Hyper:
//! tapped alone it opens the leader bound to `CapsLock`, and held with another
//! key it adds Control, Option, Shift and Command to that key. Turning it off,
//! losing native capture or quitting restores ordinary Caps Lock.
//!
//! The choice lives in the app data folder, beside trusted commands, so an
//! imported or synced configuration never turns it on. A leader bound to
//! `CapsLock` stays valid everywhere and is simply inactive where this is
//! unsupported or off.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, Runtime};

use super::{LeaderState, TRIGGER_STATUS_EVENT, lock};
use crate::runtime::config::write_atomic;

/// The choice's file in the app data folder.
pub const SETTINGS_FILE: &str = "caps-lock-hyper.json";
/// The trigger key a leader uses to open on a Caps Lock tap.
pub const CAPS_LOCK: &str = "CapsLock";

/// Caps Lock and F18 as HID usages (page 7), as `hidutil` names them.
const CAPS_LOCK_USAGE: u64 = 0x7_0000_0039;
const F18_USAGE: u64 = 0x7_0000_006D;

/// Whether this desktop can remap Caps Lock.
pub const fn supported() -> bool {
    cfg!(target_os = "macos")
}

/// The saved choice. `applied` records that Gimbal's remap is in place, so a
/// crash is undone at the next start without touching anyone else's remap.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub applied: bool,
}

impl Settings {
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

/// Caps Lock as Hyper for the editor, mirrored by `HyperStatus` in
/// `src/leader/types.ts`.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HyperStatus {
    pub supported: bool,
    pub enabled: bool,
    /// The remap is in place and Caps Lock acts as Hyper now.
    pub active: bool,
    pub error: Option<String>,
}

/// The remap Gimbal wants given the choice and native capture. Without
/// capture a remapped Caps Lock would do nothing at all.
pub fn wanted(supported: bool, enabled: bool, capture: bool) -> bool {
    supported && enabled && capture
}

/// The `hidutil` property that maps Caps Lock to F18, or clears the mapping.
pub fn mapping(remap: bool) -> String {
    if remap {
        format!(
            r#"{{"UserKeyMapping":[{{"HIDKeyboardModifierMappingSrc":{CAPS_LOCK_USAGE},"HIDKeyboardModifierMappingDst":{F18_USAGE}}}]}}"#
        )
    } else {
        r#"{"UserKeyMapping":[]}"#.into()
    }
}

/// Applies or clears the remap with the system's `hidutil`.
#[cfg(target_os = "macos")]
fn remap(on: bool) -> Result<(), String> {
    let output = std::process::Command::new("/usr/bin/hidutil")
        .args(["property", "--set", &mapping(on)])
        .output()
        .map_err(|e| format!("Could not run hidutil to remap Caps Lock. ({e})"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "macOS refused to remap Caps Lock. ({})",
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

#[cfg(not(target_os = "macos"))]
fn remap(_on: bool) -> Result<(), String> {
    Err("Caps Lock as Hyper needs macOS.".into())
}

/// The state Gimbal keeps between requests.
#[derive(Default)]
pub struct HyperState {
    settings: Settings,
    folder: Option<PathBuf>,
    error: Option<String>,
}

fn folder<R: Runtime>(app: &AppHandle<R>) -> Option<PathBuf> {
    app.path().app_data_dir().ok()
}

/// Loads the choice and undoes a remap a crash left behind.
pub fn start<R: Runtime>(app: &AppHandle<R>) {
    let folder = folder(app);
    let settings = folder.as_deref().map(Settings::load).unwrap_or_default();
    {
        let state = app.state::<LeaderState>();
        let mut hyper = lock(&state.hyper);
        hyper.settings = settings;
        hyper.folder = folder;
    }
    sync(app);
}

/// Records the user's choice and applies it.
pub fn set_enabled<R: Runtime>(app: &AppHandle<R>, enabled: bool) -> Result<HyperStatus, String> {
    if enabled && !supported() {
        return Err("Caps Lock as Hyper needs macOS.".into());
    }
    {
        let state = app.state::<LeaderState>();
        let mut hyper = lock(&state.hyper);
        let mut next = hyper.settings.clone();
        next.enabled = enabled;
        if let Some(folder) = &hyper.folder {
            next.save(folder)?;
        }
        hyper.settings = next;
    }
    // Always announce: the choice changed even when the remap did not, such
    // as while capture still waits for a permission.
    sync_and_announce(app, true);
    Ok(status(app))
}

/// The state after bringing the remap in line with the choice and capture.
#[derive(Debug, PartialEq, Eq)]
pub struct Transition {
    pub settings: Settings,
    pub error: Option<String>,
    /// `applied` changed, so the file needs saving.
    pub save: bool,
    /// Something the editor shows changed.
    pub emit: bool,
}

/// Decides what `sync` does, with `remap` standing in for `hidutil`. A
/// failed remap keeps `applied` as it was and reports why; the same failure
/// again does not re-announce itself.
pub fn transition(
    settings: &Settings,
    error: Option<&str>,
    supported: bool,
    capture: bool,
    remap: impl FnOnce(bool) -> Result<(), String>,
) -> Transition {
    let want = wanted(supported, settings.enabled, capture);
    let mut next = settings.clone();
    let mut next_error = error.map(str::to_owned);
    if want != settings.applied {
        match remap(want) {
            Ok(()) => {
                next.applied = want;
                next_error = None;
            }
            Err(failure) => next_error = Some(failure),
        }
    } else if !want {
        next_error = None;
    }
    Transition {
        save: next.applied != settings.applied,
        emit: next.applied != settings.applied || next_error.as_deref() != error,
        settings: next,
        error: next_error,
    }
}

/// Gives Caps Lock back, clearing `applied` only once `remap` succeeds so a
/// failure is retried at the next start.
pub fn released(settings: &Settings, remap: impl FnOnce(bool) -> Result<(), String>) -> Settings {
    let mut next = settings.clone();
    if settings.applied && remap(false).is_ok() {
        next.applied = false;
    }
    next
}

/// Brings the remap in line with the choice and native capture. Runs at
/// start, on each change of choice and on each capture status change.
pub fn sync<R: Runtime>(app: &AppHandle<R>) {
    sync_and_announce(app, false);
}

fn sync_and_announce<R: Runtime>(app: &AppHandle<R>, always: bool) {
    let state = app.state::<LeaderState>();
    let capture = state.native.capability().available;
    let emit = {
        let mut hyper = lock(&state.hyper);
        let step = transition(
            &hyper.settings,
            hyper.error.as_deref(),
            supported(),
            capture,
            remap,
        );
        if step.save
            && let Some(folder) = &hyper.folder
        {
            let _ = step.settings.save(folder);
        }
        hyper.settings = step.settings;
        hyper.error = step.error;
        state.native.hyper(hyper.settings.applied);
        step.emit
    };
    if emit || always {
        let _ = app.emit(TRIGGER_STATUS_EVENT, ());
    }
}

/// Gives Caps Lock back as Gimbal quits. The choice itself is kept.
pub fn restore<R: Runtime>(app: &AppHandle<R>) {
    let Some(state) = app.try_state::<LeaderState>() else {
        return;
    };
    state.native.hyper(false);
    let mut hyper = lock(&state.hyper);
    let next = released(&hyper.settings, remap);
    if next != hyper.settings
        && let Some(folder) = &hyper.folder
    {
        let _ = next.save(folder);
    }
    hyper.settings = next;
}

pub fn status<R: Runtime>(app: &AppHandle<R>) -> HyperStatus {
    let state = app.state::<LeaderState>();
    let hyper = lock(&state.hyper);
    HyperStatus {
        supported: supported(),
        enabled: hyper.settings.enabled,
        active: hyper.settings.applied,
        error: hyper.error.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_remap_needs_macos_the_choice_and_capture() {
        assert!(wanted(true, true, true));
        assert!(!wanted(false, true, true));
        assert!(!wanted(true, false, true));
        // A permission failure gives Caps Lock back instead of a dead key.
        assert!(!wanted(true, true, false));
    }

    #[test]
    fn the_mapping_sends_caps_lock_to_f18_and_clears_it() {
        let on: serde_json::Value = serde_json::from_str(&mapping(true)).unwrap();
        assert_eq!(
            on["UserKeyMapping"][0]["HIDKeyboardModifierMappingSrc"],
            0x7_0000_0039_u64
        );
        assert_eq!(
            on["UserKeyMapping"][0]["HIDKeyboardModifierMappingDst"],
            0x7_0000_006D_u64
        );
        let off: serde_json::Value = serde_json::from_str(&mapping(false)).unwrap();
        assert_eq!(off["UserKeyMapping"], serde_json::json!([]));
    }

    #[test]
    fn the_choice_is_off_by_default_and_kept_on_this_computer() {
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(Settings::load(folder.path()), Settings::default());
        let on = Settings {
            enabled: true,
            applied: true,
        };
        on.save(folder.path()).unwrap();
        assert_eq!(Settings::load(folder.path()), on);
        fs::write(folder.path().join(SETTINGS_FILE), b"not json").unwrap();
        assert!(!Settings::load(folder.path()).enabled);
    }

    fn on(enabled: bool, applied: bool) -> Settings {
        Settings { enabled, applied }
    }

    fn never(_: bool) -> Result<(), String> {
        panic!("no remap was needed");
    }

    #[test]
    fn turning_it_on_remaps_once_capture_works() {
        let mut calls = Vec::new();
        let step = transition(&on(true, false), None, true, true, |remap| {
            calls.push(remap);
            Ok(())
        });
        assert_eq!(calls, [true]);
        assert_eq!(step.settings, on(true, true));
        assert!(step.save && step.emit);
        // Already applied: nothing more to do.
        let step = transition(&on(true, true), None, true, true, never);
        assert_eq!(step.settings, on(true, true));
        assert!(!step.save && !step.emit);
    }

    #[test]
    fn a_missing_permission_leaves_caps_lock_alone_and_keeps_the_choice() {
        let step = transition(&on(true, false), None, true, false, never);
        assert_eq!(step.settings, on(true, false));
        assert!(!step.save && !step.emit);
    }

    #[test]
    fn losing_capture_or_turning_it_off_gives_caps_lock_back() {
        for (settings, capture) in [(on(true, true), false), (on(false, true), true)] {
            let mut calls = Vec::new();
            let step = transition(&settings, None, true, capture, |remap| {
                calls.push(remap);
                Ok(())
            });
            assert_eq!(calls, [false]);
            assert!(!step.settings.applied);
            assert_eq!(step.settings.enabled, settings.enabled);
            assert!(step.save && step.emit);
        }
    }

    #[test]
    fn a_crash_is_undone_at_the_next_start() {
        // `applied` was left on disk; the choice is off, or this is not a Mac.
        for supported in [true, false] {
            let mut calls = Vec::new();
            let step = transition(&on(false, true), None, supported, true, |remap| {
                calls.push(remap);
                Ok(())
            });
            assert_eq!(calls, [false]);
            assert_eq!(step.settings, on(false, false));
            assert!(step.save);
        }
    }

    #[test]
    fn a_failed_remap_keeps_applied_and_reports_once() {
        let refuse = |_: bool| Err("macOS refused to remap Caps Lock.".to_string());
        let step = transition(&on(true, false), None, true, true, refuse);
        assert_eq!(step.settings, on(true, false));
        assert_eq!(
            step.error.as_deref(),
            Some("macOS refused to remap Caps Lock.")
        );
        assert!(!step.save && step.emit);
        // The same failure again is not announced again.
        let again = transition(&step.settings, step.error.as_deref(), true, true, refuse);
        assert_eq!(again.error, step.error);
        assert!(!again.save && !again.emit);
        // Turning it off clears the error without a remap.
        let off = transition(&on(false, false), step.error.as_deref(), true, true, never);
        assert_eq!(off.error, None);
        assert!(off.emit);
        // A failed restore keeps `applied`, so the next start retries it.
        let stuck = transition(&on(false, true), None, true, true, refuse);
        assert!(stuck.settings.applied);
    }

    #[test]
    fn quitting_clears_applied_only_when_the_remap_is_undone() {
        assert_eq!(released(&on(true, true), |_| Ok(())), on(true, false));
        assert_eq!(
            released(&on(true, true), |_| Err("no".into())),
            on(true, true)
        );
        assert_eq!(released(&on(true, false), never), on(true, false));
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn other_desktops_refuse_the_remap() {
        assert!(!supported());
        assert!(remap(true).is_err());
    }
}
