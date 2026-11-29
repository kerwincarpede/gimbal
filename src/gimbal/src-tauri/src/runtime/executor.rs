//! Runs an action's target for this platform, off the main thread.
//!
//! Every run starts from an action the backend loaded from the stored
//! configuration, never from a command string the page sends. Commands run
//! only when the trust store holds their current fingerprint.

use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use serde::Serialize;

use super::action::{Action, AppId, CommandMode, CommandSpec, Platform, Target};
use super::trust::TrustStore;

/// How a run ended.
///
/// Mirrored by `RunOutcome` in `src/runtime/types.ts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum RunOutcome {
    /// The app, folder or URL was handed to the system. For URLs, including
    /// Raycast deeplinks, this does not mean the target finished its work.
    HandedOff,
    /// The command exited.
    Exited {
        code: Option<i32>,
        stdout: String,
        stderr: String,
        truncated: bool,
    },
    TimedOut,
}

/// Why a run did not start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunError {
    Unavailable(Platform),
    Untrusted,
    Invalid(String),
    Failed(String),
}

impl std::fmt::Display for RunError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unavailable(p) => write!(f, "This action has no target on {p:?}."),
            Self::Untrusted => write!(
                f,
                "This command is not trusted yet. Open it in Gimbal and choose Trust this command."
            ),
            Self::Invalid(e) => write!(f, "{e}"),
            Self::Failed(e) => write!(f, "The action could not start: {e}"),
        }
    }
}

/// Starts processes. Faked in tests so nothing real is launched.
pub trait Launcher {
    /// Starts `program` with `args` and returns without waiting.
    fn spawn_detached(&self, program: &str, args: &[String]) -> Result<(), String>;
}

/// The real launcher.
pub struct SystemLauncher;

impl Launcher for SystemLauncher {
    fn spawn_detached(&self, program: &str, args: &[String]) -> Result<(), String> {
        Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("{program}: {e}"))
    }
}

/// The program and arguments that open `target` on `platform`, for every
/// target except commands.
pub fn opener(platform: Platform, target: &Target) -> Option<(String, Vec<String>)> {
    let s = |v: &str| v.to_string();
    match (platform, target) {
        (
            Platform::Macos,
            Target::App {
                app: AppId::BundleId { id },
            },
        ) => Some((s("open"), vec![s("-b"), id.clone()])),
        (Platform::Macos, Target::Folder { path: v } | Target::Url { url: v }) => {
            Some((s("open"), vec![v.clone()]))
        }
        (
            Platform::Windows,
            Target::App {
                app: AppId::Exe { path },
            },
        ) => Some((path.clone(), vec![])),
        (
            Platform::Windows,
            Target::App {
                app: AppId::Aumid { id },
            },
        ) => Some((s("explorer.exe"), vec![format!("shell:AppsFolder\\{id}")])),
        (Platform::Windows, Target::Folder { path }) => {
            Some((s("explorer.exe"), vec![path.clone()]))
        }
        // rundll32 hands the URL over unchanged, unlike `cmd /c start`.
        (Platform::Windows, Target::Url { url }) => Some((
            s("rundll32.exe"),
            vec![s("url.dll,FileProtocolHandler"), url.clone()],
        )),
        (
            Platform::Linux,
            Target::App {
                app: AppId::DesktopId { id },
            },
        ) => {
            let id = id.strip_suffix(".desktop").unwrap_or(id);
            Some((s("gtk-launch"), vec![id.to_string()]))
        }
        (Platform::Linux, Target::Folder { path: v } | Target::Url { url: v }) => {
            Some((s("xdg-open"), vec![v.clone()]))
        }
        _ => None,
    }
}

/// Runs `action` on `platform`. Blocks until a command exits, so call it
/// from a worker thread.
pub fn run(
    action: &Action,
    platform: Platform,
    trust: &TrustStore,
    launcher: &dyn Launcher,
) -> Result<RunOutcome, RunError> {
    let target = action.targets.for_platform(platform);
    target
        .validate(platform)
        .map_err(|e| RunError::Invalid(e.to_string()))?;
    match target {
        Target::Unavailable => Err(RunError::Unavailable(platform)),
        Target::Command { command } => {
            if !trust.is_trusted(command) {
                return Err(RunError::Untrusted);
            }
            run_command(command, platform)
        }
        other => {
            let (program, args) = opener(platform, other)
                .ok_or_else(|| RunError::Invalid("That target does not work here.".into()))?;
            launcher
                .spawn_detached(&program, &args)
                .map(|()| RunOutcome::HandedOff)
                .map_err(RunError::Failed)
        }
    }
}

fn read_bounded(
    mut stream: impl Read + Send + 'static,
    limit: usize,
) -> mpsc::Receiver<(Vec<u8>, bool)> {
    let (send, receive) = mpsc::channel();
    thread::spawn(move || {
        let mut kept = Vec::new();
        let mut truncated = false;
        let mut buffer = [0u8; 8192];
        while let Ok(n) = stream.read(&mut buffer) {
            if n == 0 {
                break;
            }
            let room = limit.saturating_sub(kept.len());
            kept.extend_from_slice(&buffer[..n.min(room)]);
            truncated |= n > room;
        }
        let _ = send.send((kept, truncated));
    });
    receive
}

/// Runs a trusted command with its bounds.
pub fn run_command(spec: &CommandSpec, platform: Platform) -> Result<RunOutcome, RunError> {
    let mut command = match &spec.mode {
        CommandMode::Argv { program, args } => {
            let mut c = Command::new(program);
            c.args(args);
            c
        }
        CommandMode::Shell { script } if platform == Platform::Windows => {
            let mut c = Command::new("cmd");
            c.args(["/C", script]);
            c
        }
        CommandMode::Shell { script } => {
            let mut c = Command::new("sh");
            c.args(["-c", script]);
            c
        }
    };
    if let Some(cwd) = spec.cwd.as_deref().filter(|c| !c.is_empty()) {
        command.current_dir(cwd);
    }
    for var in &spec.env {
        command.env(&var.name, &var.value);
    }
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| RunError::Failed(e.to_string()))?;
    let stdout = read_bounded(child.stdout.take().expect("piped"), spec.max_output_bytes);
    let stderr = read_bounded(child.stderr.take().expect("piped"), spec.max_output_bytes);
    let deadline = std::time::Instant::now() + Duration::from_millis(spec.timeout_ms);
    let status = loop {
        match child
            .try_wait()
            .map_err(|e| RunError::Failed(e.to_string()))?
        {
            Some(status) => break status,
            None if std::time::Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return Ok(RunOutcome::TimedOut);
            }
            None => thread::sleep(Duration::from_millis(10)),
        }
    };
    let (out, out_cut) = stdout.recv().unwrap_or_default();
    let (err, err_cut) = stderr.recv().unwrap_or_default();
    Ok(RunOutcome::Exited {
        code: status.code(),
        stdout: String::from_utf8_lossy(&out).into_owned(),
        stderr: String::from_utf8_lossy(&err).into_owned(),
        truncated: out_cut || err_cut,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::action::PlatformTargets;
    use std::cell::RefCell;

    #[derive(Default)]
    struct FakeLauncher(RefCell<Vec<(String, Vec<String>)>>);

    impl Launcher for FakeLauncher {
        fn spawn_detached(&self, program: &str, args: &[String]) -> Result<(), String> {
            self.0.borrow_mut().push((program.into(), args.to_vec()));
            Ok(())
        }
    }

    fn action(linux: Target) -> Action {
        Action {
            id: "a".into(),
            label: "A".into(),
            targets: PlatformTargets {
                linux,
                ..PlatformTargets::default()
            },
        }
    }

    fn shell(script: &str) -> CommandSpec {
        CommandSpec {
            mode: CommandMode::Shell {
                script: script.into(),
            },
            cwd: None,
            env: vec![],
            timeout_ms: 5000,
            max_output_bytes: 4,
        }
    }

    #[test]
    fn urls_are_handed_over_unchanged() {
        let url = "raycast://extensions/x?arguments=%7B%7D";
        let launcher = FakeLauncher::default();
        let outcome = run(
            &action(Target::Url { url: url.into() }),
            Platform::Linux,
            &TrustStore::default(),
            &launcher,
        );
        assert_eq!(outcome, Ok(RunOutcome::HandedOff));
        assert_eq!(
            launcher.0.borrow()[0],
            ("xdg-open".into(), vec![url.into()])
        );
        let (_, args) = opener(Platform::Windows, &Target::Url { url: url.into() }).unwrap();
        assert_eq!(args[1], url);
    }

    #[test]
    fn unavailable_targets_say_so() {
        let result = run(
            &action(Target::Unavailable),
            Platform::Linux,
            &TrustStore::default(),
            &FakeLauncher::default(),
        );
        assert_eq!(result, Err(RunError::Unavailable(Platform::Linux)));
    }

    #[test]
    fn untrusted_commands_never_run() {
        let marker = tempfile::tempdir().unwrap();
        let file = marker.path().join("ran");
        let script = format!("touch '{}'", file.display());
        let result = run(
            &action(Target::Command {
                command: shell(&script),
            }),
            Platform::Linux,
            &TrustStore::default(),
            &FakeLauncher::default(),
        );
        assert_eq!(result, Err(RunError::Untrusted));
        assert!(!file.exists());
    }

    #[test]
    fn apps_use_the_platform_id() {
        let app = Target::App {
            app: AppId::BundleId {
                id: "com.apple.Notes".into(),
            },
        };
        assert_eq!(
            opener(Platform::Macos, &app),
            Some(("open".into(), vec!["-b".into(), "com.apple.Notes".into()]))
        );
        let desktop = Target::App {
            app: AppId::DesktopId {
                id: "org.gnome.Nautilus.desktop".into(),
            },
        };
        assert_eq!(
            opener(Platform::Linux, &desktop).unwrap().1,
            vec!["org.gnome.Nautilus".to_string()]
        );
        let aumid = Target::App {
            app: AppId::Aumid {
                id: "Microsoft.WindowsTerminal_8wekyb3d8bbwe!App".into(),
            },
        };
        assert_eq!(opener(Platform::Windows, &aumid).unwrap().0, "explorer.exe");
    }

    #[cfg(unix)]
    #[test]
    fn trusted_commands_run_with_bounds_cwd_and_env() {
        let dir = tempfile::tempdir().unwrap();
        let mut trust = TrustStore::default();
        let mut spec = shell("printf \"$GIMBAL_TEST-$(basename \"$PWD\")\"");
        spec.cwd = Some(dir.path().display().to_string());
        spec.env.push(crate::runtime::action::EnvVar {
            name: "GIMBAL_TEST".into(),
            value: "hello".into(),
        });
        spec.max_output_bytes = 5;
        trust.set(&spec, true).unwrap();
        let outcome = run(
            &action(Target::Command { command: spec }),
            Platform::Linux,
            &trust,
            &FakeLauncher::default(),
        )
        .unwrap();
        assert_eq!(
            outcome,
            RunOutcome::Exited {
                code: Some(0),
                stdout: "hello".into(),
                stderr: String::new(),
                truncated: true,
            }
        );
    }

    #[cfg(unix)]
    #[test]
    fn commands_past_their_timeout_are_stopped() {
        let mut spec = shell("sleep 5");
        spec.timeout_ms = 50;
        assert_eq!(
            run_command(&spec, Platform::Linux),
            Ok(RunOutcome::TimedOut)
        );
    }
}
