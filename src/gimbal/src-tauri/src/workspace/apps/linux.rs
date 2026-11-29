//! Checks Linux desktop-entry identity through process metadata, independent
//! of the display server. App names and executable basenames are ambiguous.

use std::{env, fs};

pub(super) fn is_running(id: &str) -> bool {
    let Ok(processes) = fs::read_dir("/proc") else {
        return false;
    };
    let session = env::var("XDG_SESSION_ID").ok();
    processes.flatten().any(|process| {
        let name = process.file_name();
        let Some(pid) = name.to_str().filter(|pid| pid.parse::<u32>().is_ok()) else {
            return false;
        };
        fs::read(process.path().join("environ"))
            .ok()
            .is_some_and(|bytes| matches_process(&bytes, pid, session.as_deref(), id))
    })
}

fn matches_process(bytes: &[u8], pid: &str, session: Option<&str>, id: &str) -> bool {
    let mut matches_pid = false;
    let mut desktop_file = None;

    for raw in bytes.split(|byte| *byte == 0) {
        let Ok(entry) = std::str::from_utf8(raw) else {
            continue;
        };
        if let Some(value) = entry.strip_prefix("XDG_SESSION_ID=") {
            if session.is_some_and(|session| session != value) {
                return false;
            }
        } else if let Some(value) = entry.strip_prefix("GIO_LAUNCHED_DESKTOP_FILE_PID=") {
            // Children inherit the launcher's environment but have a
            // different PID. They are not evidence the launched app is open.
            matches_pid = pid == value;
        } else if let Some(value) = entry.strip_prefix("GIO_LAUNCHED_DESKTOP_FILE=") {
            desktop_file = value
                .rsplit_once("/applications/")
                .and_then(|(_, relative)| relative.strip_suffix(".desktop"));
        }
    }
    matches_pid && desktop_file.is_some_and(|path| path.replace('/', "-") == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gio_requires_the_process_pid_and_matches_nested_desktop_entries() {
        let bytes = b"GIO_LAUNCHED_DESKTOP_FILE=/usr/share/applications/vendor/app.desktop\0GIO_LAUNCHED_DESKTOP_FILE_PID=123\0";
        assert!(matches_process(bytes, "123", None, "vendor-app"));
        assert!(!matches_process(bytes, "345", None, "vendor-app"));
        assert!(!matches_process(bytes, "123", None, "app"));
    }

    #[test]
    fn launch_identity_does_not_match_across_known_sessions() {
        let bytes = b"GIO_LAUNCHED_DESKTOP_FILE=/usr/share/applications/org.example.App.desktop\0GIO_LAUNCHED_DESKTOP_FILE_PID=123\0XDG_SESSION_ID=1\0";
        assert!(matches_process(bytes, "123", Some("1"), "org.example.App"));
        assert!(!matches_process(bytes, "123", Some("2"), "org.example.App"));
        assert!(!matches_process(
            bytes,
            "123",
            None,
            "org.example.AppHelper"
        ));
    }
}
