//! A small local history of completed manager commands and key registration.

use crate::tiling::actions::{Action, desk_verb};
use serde::Serialize;
use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    os::unix::fs::OpenOptionsExt,
    path::PathBuf,
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

const LIMIT: u64 = 1024 * 1024;
const FILES: [&str; 3] = ["commands.jsonl", "commands.1.jsonl", "commands.2.jsonl"];

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum Source {
    Cli,
    Keyboard,
    Manager,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum Verb {
    Focus,
    Move,
    Join,
    Next,
    Previous,
    Resize,
    Balance,
    Flatten,
    ToggleLayout,
    ToggleFloat,
    ToggleFullscreen,
    CloseOthers,
    Reload,
    Service,
    BarFocus,
    ToggleDisplayAwake,
    ToggleNimble,
    WorkspaceSwitch,
    WorkspaceNext,
    WorkspacePrevious,
    WorkspaceBack,
    WorkspaceSend,
    WorkspaceSendAndFollow,
    WorkspaceMoveAllThenSwitch,
    BringAllBack,
    Restore,
    Enable,
    Disable,
    Pause,
    Resume,
    KeyRegistration,
}

impl From<Action> for Verb {
    fn from(action: Action) -> Self {
        match action {
            Action::Focus(_) => Self::Focus,
            Action::Move(_) => Self::Move,
            Action::Join(_) => Self::Join,
            Action::Next => Self::Next,
            Action::Previous => Self::Previous,
            Action::Grow | Action::Shrink => Self::Resize,
            Action::Balance => Self::Balance,
            Action::Flatten => Self::Flatten,
            Action::Layout => Self::ToggleLayout,
            Action::Float => Self::ToggleFloat,
            Action::Fullscreen => Self::ToggleFullscreen,
            Action::CloseOthers => Self::CloseOthers,
            Action::Reload => Self::Reload,
            Action::Service => Self::Service,
            Action::BarFocus => Self::BarFocus,
            Action::ToggleDisplayAwake => Self::ToggleDisplayAwake,
            Action::ToggleNimble => Self::ToggleNimble,
        }
    }
}

impl Verb {
    /// Translate only known, complete verbs. No user-supplied string is logged.
    pub(super) fn from_cli(command: &str) -> Option<Self> {
        if let Some(action) = Action::parse(command) {
            return Some(action.into());
        }
        Some(match desk_verb(command).map_or(command, |verb| verb) {
            "desk-switch" => Self::WorkspaceSwitch,
            "desk-next" => Self::WorkspaceNext,
            "desk-previous" => Self::WorkspacePrevious,
            "desk-back" => Self::WorkspaceBack,
            "desk-send" => Self::WorkspaceSend,
            "desk-send-and-follow" => Self::WorkspaceSendAndFollow,
            "desk-move-all-then-switch" => Self::WorkspaceMoveAllThenSwitch,
            "bring-all-back" => Self::BringAllBack,
            "restore" => Self::Restore,
            "enable" => Self::Enable,
            "disable" => Self::Disable,
            "pause" => Self::Pause,
            "resume" => Self::Resume,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum Code {
    Ok,
    Refused,
    Unavailable,
    #[default]
    Idle,
    Registered,
    Partial,
    Failed,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Entry<'a> {
    time: u64,
    version: &'a str,
    platform: &'static str,
    source: Source,
    verb: Verb,
    result: Code,
}

pub(super) struct Log {
    folder: PathBuf,
    version: String,
    lock: Mutex<()>,
}

impl Log {
    pub(super) fn new(folder: PathBuf, version: String) -> Self {
        Self {
            folder,
            version,
            lock: Mutex::new(()),
        }
    }

    pub(super) fn record(&self, source: Source, verb: Verb, result: Code) {
        let _ = self.write(source, verb, result);
    }

    fn write(&self, source: Source, verb: Verb, result: Code) -> io::Result<()> {
        let _guard = self
            .lock
            .lock()
            .map_err(|_| io::Error::other("Command log lock poisoned"))?;
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let mut line = serde_json::to_vec(&Entry {
            time: time.as_millis().try_into().unwrap_or(u64::MAX),
            version: &self.version,
            platform: std::env::consts::OS,
            source,
            verb,
            result,
        })?;
        line.push(b'\n');
        fs::create_dir_all(&self.folder)?;
        let [current, first, second] = FILES.map(|file| self.folder.join(file));
        match fs::symlink_metadata(&current) {
            Ok(data) if !data.is_file() => {
                return Err(io::Error::other("Command log path is not a regular file"));
            }
            Ok(data) if data.len().saturating_add(line.len() as u64) > LIMIT => {
                absent_ok(fs::remove_file(&second))?;
                absent_ok(fs::rename(&first, &second))?;
                fs::rename(&current, &first)?;
            }
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW)
            .open(current)?;
        let len = file.metadata()?.len();
        if let Err(error) = file.write_all(&line) {
            let _ = file.set_len(len);
            return Err(error);
        }
        Ok(())
    }
}

fn absent_ok(result: io::Result<()>) -> io::Result<()> {
    match result {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    #[test]
    fn bar_focus_is_logged_by_its_own_name() {
        let verb = Verb::from_cli("bar-focus").unwrap();
        assert_eq!(serde_json::to_value(verb).unwrap(), json!("bar-focus"));
    }

    #[test]
    fn display_awake_is_logged_by_its_own_name() {
        let verb = Verb::from_cli("toggle-display-awake").unwrap();
        assert_eq!(
            serde_json::to_value(verb).unwrap(),
            json!("toggle-display-awake")
        );
        assert!(Verb::from_cli("toggle-display-awake off").is_none());
    }

    #[test]
    fn toggle_nimble_is_logged_by_its_own_name() {
        let verb = Verb::from_cli("toggle-nimble").unwrap();
        assert_eq!(serde_json::to_value(verb).unwrap(), json!("toggle-nimble"));
    }

    #[test]
    fn rotates_before_the_next_line_would_cross_one_mib_and_keeps_two_backups() {
        let temp = tempfile::tempdir().unwrap();
        let [current, first, second] = FILES.map(|file| temp.path().join(file));
        fs::write(&first, "first\n").unwrap();
        fs::write(&second, "second\n").unwrap();

        let line = "{} \n";
        let full = line.repeat((LIMIT as usize - 16) / line.len());
        fs::write(&current, &full).unwrap();
        Log::new(temp.path().into(), "0.4.0".into())
            .write(Source::Cli, Verb::Enable, Code::Ok)
            .unwrap();
        assert_eq!(fs::read_to_string(&second).unwrap(), "first\n");
        assert_eq!(fs::read_to_string(&first).unwrap(), full);

        // A new writer continues the existing history on disk.
        Log::new(temp.path().into(), "0.4.1".into())
            .write(Source::Keyboard, Verb::Reload, Code::Refused)
            .unwrap();
        let current = fs::read_to_string(&current).unwrap();
        let entries: Vec<Value> = current
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0]["version"], "0.4.0");
        assert_eq!(entries[1]["version"], "0.4.1");
        assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 3);
    }

    #[test]
    fn concurrent_writers_append_one_complete_line_each() {
        let temp = tempfile::tempdir().unwrap();
        let log = Log::new(temp.path().join("logs"), "0.4.0".into());
        std::thread::scope(|threads| {
            for _ in 0..8 {
                threads.spawn(|| {
                    log.write(Source::Keyboard, Verb::Balance, Code::Ok)
                        .unwrap()
                });
            }
        });
        let lines = fs::read_to_string(log.folder.join(FILES[0])).unwrap();
        assert_eq!(lines.lines().count(), 8);
        for line in lines.lines() {
            let actual: Value = serde_json::from_str(line).unwrap();
            assert!(actual["time"].as_u64().unwrap() > 0);
            assert_eq!(
                actual,
                json!({
                    "time": actual["time"],
                    "version": "0.4.0",
                    "platform": std::env::consts::OS,
                    "source": "keyboard",
                    "verb": "balance",
                    "result": "ok",
                })
            );
        }
    }
}
