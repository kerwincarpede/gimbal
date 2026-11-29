//! Checking for, and installing, Stable updates.
//!
//! Installed copies read the `latest.json` of the release GitHub marks as
//! latest: the endpoint in `plugins.updater` in tauri.conf.json, which only
//! promote.yml moves. Edge pre-releases are never latest, so they are
//! installed by hand. Each manifest's packages are signed with the key in
//! tauri.conf.json, and the updater refuses anything else.
//!
//! The page checks once at startup. When it finds a newer version it asks
//! before installing; once `install_update` returns, it restarts Gimbal
//! through the process plugin.
//!
//! A debug build run with `GIMBAL_FAKE_UPDATE` set offers a fake update
//! instead, so the prompt can be seen without a newer release.

use std::sync::{Mutex, MutexGuard};

use tauri::{AppHandle, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};

/// The update the last check found, kept until it is installed or a later
/// check replaces it.
pub struct Pending<T>(Mutex<Option<T>>);

impl<T> Default for Pending<T> {
    fn default() -> Self {
        Self(Mutex::new(None))
    }
}

impl<T> Pending<T> {
    fn lock(&self) -> MutexGuard<'_, Option<T>> {
        // A panic while holding the lock leaves the update as it was.
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Keeps what a check found, or forgets the last one.
    fn keep(&self, found: Option<T>) {
        *self.lock() = found;
    }

    /// Takes the update to install. Refused when there is none.
    fn take(&self) -> Result<T, String> {
        self.lock()
            .take()
            .ok_or_else(|| "There is no update to install. Check for updates again.".into())
    }

    /// Puts back an update whose install failed, so it can be tried again.
    fn put_back(&self, update: T) {
        let mut pending = self.lock();
        if pending.is_none() {
            *pending = Some(update);
        }
    }
}

/// The pending update as the app manages it.
pub type PendingUpdate = Pending<Update>;

/// Checks the Stable release for a version newer than this copy and keeps it
/// as the pending update. Returns its version, or `None` when this copy is up
/// to date.
#[tauri::command]
pub async fn check_update(app: AppHandle) -> Result<Option<String>, String> {
    let failed = |err: tauri_plugin_updater::Error| format!("Could not check for updates: {err}");
    let update = app
        .updater()
        .map_err(failed)?
        .check()
        .await
        .map_err(failed)?;
    let version = update.as_ref().map(|update| update.version.clone());
    app.state::<PendingUpdate>().keep(update);
    Ok(version)
}

/// Downloads and installs the update the last check found. The page restarts
/// Gimbal on it once this returns; on Windows the installer closes Gimbal
/// itself. A failed install keeps the update pending.
#[tauri::command]
pub async fn install_update(app: AppHandle) -> Result<(), String> {
    let pending = app.state::<PendingUpdate>();
    let update = pending.take()?;
    match update.download_and_install(|_, _| {}, || {}).await {
        Ok(()) => Ok(()),
        Err(err) => {
            pending.put_back(update);
            Err(format!("The update could not be installed: {err}"))
        }
    }
}

/// The environment variable that fakes an update in a debug build.
pub const FAKE_UPDATE_VAR: &str = "GIMBAL_FAKE_UPDATE";

/// The version offered when `GIMBAL_FAKE_UPDATE` is `1` rather than a version.
pub const FAKE_UPDATE_VERSION: &str = "99.0.0";

/// The version a fake update offers, from the variable's value: `None` in a
/// release build or when unset or empty, `99.0.0` for `1`, and the value
/// itself otherwise (`GIMBAL_FAKE_UPDATE=0.2.0`).
pub fn fake_update_version(value: Option<&str>, debug: bool) -> Option<String> {
    if !debug {
        return None;
    }
    match value.map(str::trim) {
        None | Some("") => None,
        Some("1") => Some(FAKE_UPDATE_VERSION.into()),
        Some(version) => Some(version.into()),
    }
}

/// The fake update's version, reading `GIMBAL_FAKE_UPDATE` through `lookup`
/// (an environment lookup by name).
fn fake_update_from(lookup: impl Fn(&str) -> Option<String>, debug: bool) -> Option<String> {
    fake_update_version(lookup(FAKE_UPDATE_VAR).as_deref(), debug)
}

/// The fake update's version, or `None` to check for a real one. Always
/// `None` in a release build, whatever the environment says.
#[tauri::command]
pub fn fake_update() -> Option<String> {
    fake_update_from(|name| std::env::var(name).ok(), cfg!(debug_assertions))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_release_build_never_fakes_an_update() {
        assert_eq!(fake_update_version(Some("1"), false), None);
        assert_eq!(fake_update_version(Some("0.2.0"), false), None);
    }

    #[test]
    fn unset_or_empty_checks_for_a_real_update() {
        assert_eq!(fake_update_version(None, true), None);
        assert_eq!(fake_update_version(Some(""), true), None);
        assert_eq!(fake_update_version(Some("  "), true), None);
    }

    #[test]
    fn one_offers_the_fake_version_and_anything_else_is_the_version() {
        assert_eq!(
            fake_update_version(Some("1"), true).as_deref(),
            Some(FAKE_UPDATE_VERSION)
        );
        assert_eq!(
            fake_update_version(Some(" 0.2.0 "), true).as_deref(),
            Some("0.2.0")
        );
    }

    /// An environment holding only `name=value`.
    fn env(name: &'static str, value: &'static str) -> impl Fn(&str) -> Option<String> {
        move |asked| (asked == name).then(|| value.to_string())
    }

    #[test]
    fn the_command_reads_gimbal_fake_update() {
        assert_eq!(
            fake_update_from(env("GIMBAL_FAKE_UPDATE", "1"), true).as_deref(),
            Some(FAKE_UPDATE_VERSION)
        );
    }

    #[test]
    fn other_variables_fake_nothing() {
        assert_eq!(fake_update_from(env("RURU_FAKE_UPDATE", "1"), true), None);
        assert_eq!(fake_update_from(|_| None, true), None);
    }

    #[test]
    fn a_pending_update_is_installed_once() {
        let pending = Pending::default();
        pending.keep(Some("0.2.0"));
        assert_eq!(pending.take(), Ok("0.2.0"));
        assert!(pending.take().unwrap_err().contains("no update to install"));
    }

    #[test]
    fn a_later_check_replaces_or_forgets_the_pending_update() {
        let pending = Pending::default();
        pending.keep(Some("0.2.0"));
        pending.keep(Some("0.3.0"));
        assert_eq!(pending.take(), Ok("0.3.0"));
        pending.keep(Some("0.3.0"));
        pending.keep(None);
        assert!(pending.take().is_err());
    }

    #[test]
    fn a_failed_install_puts_the_update_back_unless_a_newer_check_ran() {
        let pending = Pending::default();
        pending.put_back("0.2.0");
        assert_eq!(pending.take(), Ok("0.2.0"));
        pending.keep(Some("0.3.0"));
        pending.put_back("0.2.0");
        assert_eq!(pending.take(), Ok("0.3.0"));
    }
}
