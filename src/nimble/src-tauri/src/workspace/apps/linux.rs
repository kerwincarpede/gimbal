//! Matches running Linux apps by their configured desktop entry and session,
//! and lists the desktop entries a user can launch.

use std::{collections::HashSet, env, fs};

use gio::{
    AppInfo, Cancellable, DBusCallFlags, DBusConnection, DBusConnectionFlags,
    glib::{KeyFile, KeyFileFlags, variant::ToVariant},
    prelude::AppInfoExt,
};

use crate::runtime::action::AppId;

use super::{InstalledApp, desktop_id};

/// The desktop entries shown in app launchers, as desktop-entry IDs without
/// the `.desktop` suffix, which `gtk-launch` starts. Hidden and `NoDisplay`
/// entries, such as URL handlers and helpers, are left out. Works on X11 and
/// Wayland alike, since it reads only the installed entries.
pub(super) fn installed() -> Vec<InstalledApp> {
    AppInfo::all()
        .into_iter()
        .filter(AppInfoExt::should_show)
        .filter_map(|info| {
            let id = info.id()?;
            Some(InstalledApp {
                name: info.display_name().to_string(),
                app: AppId::DesktopId {
                    id: desktop_id(&id).to_owned(),
                },
            })
        })
        .collect()
}

/// The IDs of every installed desktop entry, including those launchers hide.
pub(in crate::workspace) fn entry_ids() -> HashSet<String> {
    AppInfo::all()
        .into_iter()
        .filter_map(|info| info.id().map(|id| desktop_id(&id).to_owned()))
        .collect()
}

pub(super) fn check(apps: &[AppId]) -> Vec<bool> {
    let ids = entry_ids();
    apps.iter()
        .map(|app| match app {
            AppId::DesktopId { id } => ids.contains(desktop_id(id)),
            _ => false,
        })
        .collect()
}

/// The desktop entry GLib recorded when it launched process `pid`, if that
/// process is the one it launched rather than a child that inherited it.
pub(in crate::workspace) fn launched_entry(pid: u32) -> Option<String> {
    let bytes = fs::read(format!("/proc/{pid}/environ")).ok()?;
    launched_entry_in(&bytes, &pid.to_string())
}

fn launched_entry_in(bytes: &[u8], pid: &str) -> Option<String> {
    if variable(bytes, "GIO_LAUNCHED_DESKTOP_FILE_PID=") != Some(pid) {
        return None;
    }
    variable(bytes, "GIO_LAUNCHED_DESKTOP_FILE=")
        .and_then(|value| value.rsplit_once("/applications/"))
        .and_then(|(_, relative)| relative.strip_suffix(".desktop"))
        .map(|path| path.replace('/', "-"))
}

pub(super) fn is_running(id: &str) -> bool {
    let session = env::var("XDG_SESSION_ID").ok();
    let wayland = env::var("WAYLAND_DISPLAY").ok();
    let display = env::var("DISPLAY").ok();
    let desktop = Desktop {
        session: session.as_deref(),
        wayland: wayland.as_deref(),
        display: display.as_deref(),
    };
    let entry = KeyFile::new();
    if id
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
        && gio::dbus_is_name(id)
        && entry
            .load_from_data_dirs(format!("applications/{id}.desktop"), KeyFileFlags::NONE)
            .is_ok()
        && dbus_matches(&entry, id, desktop, bus_owner_environment)
    {
        return true;
    }
    fs::read_dir("/proc").is_ok_and(|processes| {
        processes.flatten().any(|process| {
            let name = process.file_name();
            let Some(pid) = name.to_str().filter(|pid| pid.parse::<u32>().is_ok()) else {
                return false;
            };
            fs::read(process.path().join("environ"))
                .ok()
                .is_some_and(|bytes| matches_process(&bytes, pid, desktop, id))
        })
    })
}

pub(in crate::workspace) fn owns_pid(id: &str, pid: u32) -> bool {
    let session = env::var("XDG_SESSION_ID").ok();
    let display = env::var("DISPLAY").ok();
    let desktop = Desktop {
        session: session.as_deref(),
        display: display.as_deref(),
        wayland: None,
    };
    fs::read(format!("/proc/{pid}/environ"))
        .ok()
        .is_some_and(|bytes| matches_process(&bytes, &pid.to_string(), desktop, id))
}

fn dbus_matches(
    entry: &KeyFile,
    id: &str,
    desktop: Desktop<'_>,
    owner_environment: impl FnOnce(&str) -> Option<Vec<u8>>,
) -> bool {
    entry
        .boolean("Desktop Entry", "DBusActivatable")
        .unwrap_or(false)
        && owner_environment(id).is_some_and(|bytes| desktop.matches(Desktop::from_process(&bytes)))
}

fn bus_owner_environment(id: &str) -> Option<Vec<u8>> {
    let address = env::var("DBUS_SESSION_BUS_ADDRESS").ok()?;
    // Only query an existing local session bus. Never autolaunch a bus or
    // fall back to another transport if the local connection fails.
    if !address.split(';').all(|entry| entry.starts_with("unix:")) {
        return None;
    }
    let bus = DBusConnection::for_address_sync(
        &address,
        DBusConnectionFlags::AUTHENTICATION_CLIENT | DBusConnectionFlags::MESSAGE_BUS_CONNECTION,
        None,
        Cancellable::NONE,
    )
    .ok()?;
    // The bus daemon returns the PID of an existing name owner. This does
    // not send an activation or any other method call to the app itself.
    let (pid,): (u32,) = bus
        .call_sync(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
            "GetConnectionUnixProcessID",
            Some(&(id,).to_variant()),
            None,
            DBusCallFlags::NO_AUTO_START,
            1000,
            Cancellable::NONE,
        )
        .ok()?
        .get()?;
    fs::read(format!("/proc/{pid}/environ")).ok()
}

#[derive(Clone, Copy, Default)]
struct Desktop<'a> {
    session: Option<&'a str>,
    wayland: Option<&'a str>,
    display: Option<&'a str>,
}

impl<'a> Desktop<'a> {
    fn from_process(bytes: &'a [u8]) -> Self {
        Self {
            session: variable(bytes, "XDG_SESSION_ID="),
            wayland: variable(bytes, "WAYLAND_DISPLAY="),
            display: variable(bytes, "DISPLAY="),
        }
    }

    fn matches(self, other: Self) -> bool {
        // Any conflicting signal rules out a match. A matching display can
        // corroborate identity when a service did not inherit a session ID.
        let pairs = [
            (self.session, other.session),
            (self.wayland, other.wayland),
            (self.display, other.display),
        ];
        let mut confirmed = false;
        for (left, right) in pairs {
            if let Some((left, right)) = left.zip(right) {
                if left != right {
                    return false;
                }
                confirmed = true;
            }
        }
        confirmed
    }
}

fn variable<'a>(bytes: &'a [u8], prefix: &str) -> Option<&'a str> {
    bytes
        .split(|byte| *byte == 0)
        .filter_map(|raw| std::str::from_utf8(raw).ok())
        .find_map(|entry| entry.strip_prefix(prefix).filter(|value| !value.is_empty()))
}

fn matches_process(bytes: &[u8], pid: &str, desktop: Desktop<'_>, id: &str) -> bool {
    // Children inherit the launcher's environment, but their PID differs.
    launched_entry_in(bytes, pid).is_some_and(|entry| entry == id)
        && desktop.matches(Desktop::from_process(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gio_requires_the_process_pid_and_matches_nested_desktop_entries() {
        let bytes = b"GIO_LAUNCHED_DESKTOP_FILE=/usr/share/applications/vendor/app.desktop\0GIO_LAUNCHED_DESKTOP_FILE_PID=123\0DISPLAY=:0\0";
        let desktop = Desktop {
            display: Some(":0"),
            ..Desktop::default()
        };
        assert!(matches_process(bytes, "123", desktop, "vendor-app"));
        assert!(!matches_process(bytes, "345", desktop, "vendor-app"));
        assert!(!matches_process(bytes, "123", desktop, "app"));
        assert!(!matches_process(
            bytes,
            "123",
            Desktop::default(),
            "vendor-app"
        ));
    }

    #[test]
    fn launched_entries_come_only_from_the_launched_process() {
        let bytes = b"GIO_LAUNCHED_DESKTOP_FILE=/home/me/.local/share/applications/vendor/app.desktop\0GIO_LAUNCHED_DESKTOP_FILE_PID=42\0";
        assert_eq!(
            launched_entry_in(bytes, "42").as_deref(),
            Some("vendor-app")
        );
        assert_eq!(launched_entry_in(bytes, "43"), None);
        assert_eq!(launched_entry_in(b"PATH=/usr/bin\0", "42"), None);
    }

    #[test]
    fn checks_only_desktop_ids() {
        // Other kinds never resolve here, whatever is installed.
        assert_eq!(
            check(&[
                AppId::BundleId {
                    id: "com.example.App".into()
                },
                AppId::DesktopId {
                    id: "nimble-test-entry-that-is-not-installed".into()
                },
            ]),
            [false, false]
        );
    }

    #[test]
    fn gio_requires_corroboration_and_rejects_a_conflicting_display() {
        let bytes = b"GIO_LAUNCHED_DESKTOP_FILE=/usr/share/applications/org.example.App.desktop\0GIO_LAUNCHED_DESKTOP_FILE_PID=123\0XDG_SESSION_ID=1\0DISPLAY=:0\0";
        let session = Desktop {
            session: Some("1"),
            ..Desktop::default()
        };
        assert!(matches_process(bytes, "123", session, "org.example.App"));
        let other_display = Desktop {
            display: Some(":1"),
            ..session
        };
        assert!(!matches_process(
            bytes,
            "123",
            other_display,
            "org.example.App"
        ));
        let other_session = Desktop {
            session: Some("2"),
            ..session
        };
        assert!(!matches_process(
            bytes,
            "123",
            other_session,
            "org.example.App"
        ));
        let no_session = b"GIO_LAUNCHED_DESKTOP_FILE=/usr/share/applications/org.example.App.desktop\0GIO_LAUNCHED_DESKTOP_FILE_PID=123\0";
        assert!(!matches_process(
            no_session,
            "123",
            session,
            "org.example.App"
        ));
    }

    #[test]
    fn dbus_requires_an_activatable_entry_and_exact_owner_on_the_same_display() {
        let entry = KeyFile::new();
        let desktop = Desktop {
            session: Some("1"),
            wayland: Some("wayland-0"),
            display: None,
        };
        entry
            .load_from_data("[Desktop Entry]\nDBusActivatable=false", KeyFileFlags::NONE)
            .unwrap();
        assert!(!dbus_matches(
            &entry,
            "org.example.App",
            desktop,
            |_| panic!("non-D-Bus entry")
        ));
        entry
            .load_from_data("[Desktop Entry]\nDBusActivatable=true", KeyFileFlags::NONE)
            .unwrap();
        assert!(dbus_matches(&entry, "org.example.App", desktop, |name| {
            assert_eq!(name, "org.example.App");
            Some(b"WAYLAND_DISPLAY=wayland-0\0".to_vec())
        }));
        assert!(!dbus_matches(&entry, "org.example.App", desktop, |_| None));
        assert!(!dbus_matches(&entry, "org.example.App", desktop, |_| {
            Some(b"WAYLAND_DISPLAY=wayland-1\0".to_vec())
        }));
    }
}
