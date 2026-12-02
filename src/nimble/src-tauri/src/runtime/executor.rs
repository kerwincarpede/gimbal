//! Runs an action's target for this platform, off the main thread.
//!
//! Every run starts from an action the backend loaded from the stored
//! configuration, never from a command string the page sends.

use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;

use super::action::{Action, AppId, CommandMode, CommandSpec, Platform, Target};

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
    Invalid(String),
    Failed(String),
}

impl std::fmt::Display for RunError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unavailable(p) => write!(f, "This action has no target on {p:?}."),
            Self::Invalid(e) => write!(f, "{e}"),
            Self::Failed(e) => write!(f, "The action could not start: {e}"),
        }
    }
}

/// Starts processes. Faked in tests so nothing real is launched.
pub trait Launcher {
    /// Starts `program` with `args` and returns once it is handed off,
    /// without waiting for whatever it opened. An opener that fails at
    /// once is reported as an error.
    fn spawn_detached(&self, program: &str, args: &[String]) -> Result<(), String>;

    /// Waits between two hand-offs that must arrive in order.
    fn pause(&self, gap: Duration) {
        thread::sleep(gap);
    }
}

/// The real launcher.
pub struct SystemLauncher;

/// How long an opener is watched for an early failure, such as `xdg-open`
/// finding no app for a link. One still running after this is handed off.
pub const OPENER_GRACE: Duration = Duration::from_millis(1500);

impl Launcher for SystemLauncher {
    fn spawn_detached(&self, program: &str, args: &[String]) -> Result<(), String> {
        spawn_watched(program, args, OPENER_GRACE).map(|_| ())
    }
}

/// Starts `program`, waits up to `grace` for it to fail, and otherwise
/// leaves a thread to reap it, so no opener is left as a zombie. Returns
/// the child's process ID.
pub fn spawn_watched(program: &str, args: &[String], grace: Duration) -> Result<u32, String> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("{program}: {e}"))?;
    let id = child.id();
    let deadline = Instant::now() + grace;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                return match status.code() {
                    Some(code) if code != 0 && reports_failure_by_exit(program) => {
                        Err(exit_problem(program, code))
                    }
                    _ => Ok(id),
                };
            }
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(20)),
            // Still running (an opener that stays with the app it started):
            // it is handed off, and reaped whenever it exits.
            Ok(None) | Err(_) => {
                thread::spawn(move || {
                    let _ = child.wait();
                });
                return Ok(id);
            }
        }
    }
}

/// Whether a non-zero exit from `program` means the target did not open.
/// `explorer.exe` exits with 1 even when it opened the folder.
fn reports_failure_by_exit(program: &str) -> bool {
    !program.eq_ignore_ascii_case("explorer.exe")
}

/// Why an opener that exited with `code` did not open its target.
pub fn exit_problem(program: &str, code: i32) -> String {
    let reason = match (program, code) {
        ("xdg-open", 1) => "the link or path was not understood",
        ("xdg-open", 2) => "the file or folder does not exist",
        ("xdg-open", 3) => "no app is set up to open it",
        ("xdg-open", 4) => "the app that opens it failed",
        ("gtk-launch", _) => "no app has that desktop entry ID",
        _ => "",
    };
    if reason.is_empty() {
        format!("{program} exited with code {code}")
    } else {
        format!("{reason} ({program} exited with code {code})")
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

/// Launches an app in the background when the platform supports it, so a bench
/// switch superseded mid-flight does not steal focus when the app finishes
/// starting.
pub fn opener_background(platform: Platform, target: &Target) -> Option<(String, Vec<String>)> {
    match (platform, target) {
        (
            Platform::Macos,
            Target::App {
                app: AppId::BundleId { id },
            },
        ) => Some(("open".into(), vec!["-g".into(), "-b".into(), id.clone()])),
        _ => opener(platform, target),
    }
}

/// Runs `action` on `platform`. Blocks until a command exits, so call it
/// from a worker thread.
pub fn run(
    action: &Action,
    platform: Platform,
    launcher: &dyn Launcher,
) -> Result<RunOutcome, RunError> {
    run_with(action, platform, launcher, opener)
}

/// Runs `action` on `platform`, opening macOS apps in the background so a
/// superseded switch does not hand focus to a late window.
pub fn run_background(
    action: &Action,
    platform: Platform,
    launcher: &dyn Launcher,
) -> Result<RunOutcome, RunError> {
    run_with(action, platform, launcher, opener_background)
}

type Opener = fn(Platform, &Target) -> Option<(String, Vec<String>)>;

fn run_with(
    action: &Action,
    platform: Platform,
    launcher: &dyn Launcher,
    resolve_opener: Opener,
) -> Result<RunOutcome, RunError> {
    let target = action.targets.for_platform(platform);
    target
        .validate(platform)
        .map_err(|e| RunError::Invalid(e.to_string()))?;
    match target {
        Target::Unavailable => Err(RunError::Unavailable(platform)),
        Target::Command { command } => run_command(command, platform),
        Target::Urls { urls } => open_in_order(urls, platform, launcher),
        other => {
            let (program, args) = resolve_opener(platform, other)
                .ok_or_else(|| RunError::Invalid("That target does not work here.".into()))?;
            launcher
                .spawn_detached(&program, &args)
                .map(|()| RunOutcome::HandedOff)
                .map_err(RunError::Failed)
        }
    }
}

/// The pause between links handed over one at a time, so the browser
/// receives them in their order.
pub const LINK_GAP: Duration = Duration::from_millis(250);

/// Opens `urls` in their order. macOS hands them to one `open`, which
/// passes them to the browser in order; elsewhere each goes to its own
/// opener in turn, a short pause apart.
fn open_in_order(
    urls: &[String],
    platform: Platform,
    launcher: &dyn Launcher,
) -> Result<RunOutcome, RunError> {
    if platform == Platform::Macos {
        return launcher
            .spawn_detached("open", urls)
            .map(|()| RunOutcome::HandedOff)
            .map_err(RunError::Failed);
    }
    for (index, url) in urls.iter().enumerate() {
        if index > 0 {
            launcher.pause(LINK_GAP);
        }
        let (program, args) = opener(platform, &Target::Url { url: url.clone() })
            .ok_or_else(|| RunError::Invalid("That target does not work here.".into()))?;
        launcher
            .spawn_detached(&program, &args)
            .map_err(RunError::Failed)?;
    }
    Ok(RunOutcome::HandedOff)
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

/// How long a command's output is read after it exits, for output a
/// background child still holds open.
const DRAIN_AFTER_EXIT: Duration = Duration::from_millis(250);

/// Runs a command with its bounds.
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
    // Before the command's own variables, so a PATH set there still wins.
    #[cfg(unix)]
    command.env(
        "PATH",
        command_search_path(
            std::env::var_os("PATH").as_deref(),
            std::env::var_os("HOME").as_deref(),
        ),
    );
    for var in &spec.env {
        command.env(&var.name, &var.value);
    }
    // Its own process group on Unix, so a timeout stops the children too.
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| RunError::Failed(e.to_string()))?;
    let stdout = read_bounded(child.stdout.take().expect("piped"), spec.max_output_bytes);
    let stderr = read_bounded(child.stderr.take().expect("piped"), spec.max_output_bytes);
    let deadline = Instant::now() + Duration::from_millis(spec.timeout_ms);
    let status = loop {
        match child
            .try_wait()
            .map_err(|e| RunError::Failed(e.to_string()))?
        {
            Some(status) => break status,
            None if Instant::now() >= deadline => {
                kill_tree(&mut child);
                return Ok(RunOutcome::TimedOut);
            }
            None => thread::sleep(Duration::from_millis(10)),
        }
    };
    // A background child can keep the pipes open after the command exits.
    // What the command wrote is already in the pipe, so wait only briefly
    // for it, never until the deadline.
    let drained = Instant::now() + DRAIN_AFTER_EXIT;
    let collect = |receiver: mpsc::Receiver<(Vec<u8>, bool)>| {
        let left = deadline
            .min(drained)
            .saturating_duration_since(Instant::now());
        receiver.recv_timeout(left).unwrap_or((Vec::new(), true))
    };
    let (out, out_cut) = collect(stdout);
    let (err, err_cut) = collect(stderr);
    Ok(RunOutcome::Exited {
        code: status.code(),
        stdout: String::from_utf8_lossy(&out).into_owned(),
        stderr: String::from_utf8_lossy(&err).into_owned(),
        truncated: out_cut || err_cut,
    })
}

/// Folders package managers install command-line tools into, `~` for the
/// home folder.
#[cfg(unix)]
const TOOL_FOLDERS: &[&str] = &[
    "/opt/homebrew/bin",
    "/opt/homebrew/sbin",
    "/usr/local/bin",
    "/usr/local/sbin",
    "/opt/local/bin",
    "/home/linuxbrew/.linuxbrew/bin",
    "~/.local/bin",
    "~/.cargo/bin",
    "~/.nix-profile/bin",
    "/nix/var/nix/profiles/default/bin",
    "/run/current-system/sw/bin",
    "/snap/bin",
];

/// The search path a command runs with.
///
/// An app opened from the Dock, Finder or a desktop launcher inherits a
/// short system PATH (on macOS, `/usr/bin:/bin:/usr/sbin:/sbin`) that leaves
/// out where Homebrew and other package managers put tools, so a program
/// that runs in a terminal would not be found. Those folders are added after
/// the inherited ones, which keep their order and still win.
#[cfg(unix)]
pub fn command_search_path(
    inherited: Option<&std::ffi::OsStr>,
    home: Option<&std::ffi::OsStr>,
) -> std::ffi::OsString {
    use std::path::PathBuf;
    let mut folders: Vec<PathBuf> = inherited
        .map(|p| std::env::split_paths(p).collect())
        .unwrap_or_default();
    for folder in TOOL_FOLDERS {
        let path = match (folder.strip_prefix("~/"), home) {
            (Some(rest), Some(home)) if !home.is_empty() => PathBuf::from(home).join(rest),
            (Some(_), _) => continue,
            (None, _) => PathBuf::from(folder),
        };
        if !folders.contains(&path) {
            folders.push(path);
        }
    }
    std::env::join_paths(folders).unwrap_or_else(|_| inherited.unwrap_or_default().to_owned())
}

/// Stops a timed-out command and everything it started.
fn kill_tree(child: &mut std::process::Child) {
    #[cfg(unix)]
    {
        // The command leads its own group, so this reaches its children.
        let _ = Command::new("kill")
            .args(["-KILL", "--", &format!("-{}", child.id())])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    #[cfg(windows)]
    {
        let _ = Command::new("taskkill")
            .args(["/T", "/F", "/PID", &child.id().to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// Checks an action can run here before anything is hidden or started, so
/// the overlay can still show why it cannot.
pub fn preflight(action: &Action, platform: Platform) -> Result<(), RunError> {
    let target = action.targets.for_platform(platform);
    target
        .validate(platform)
        .map_err(|e| RunError::Invalid(e.to_string()))?;
    match target {
        Target::Unavailable => Err(RunError::Unavailable(platform)),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::action::PlatformTargets;
    use std::cell::RefCell;

    /// Records what it would start and how often it paused, starting nothing.
    #[derive(Default)]
    struct FakeLauncher(RefCell<Vec<(String, Vec<String>)>>, RefCell<usize>);

    impl Launcher for FakeLauncher {
        fn spawn_detached(&self, program: &str, args: &[String]) -> Result<(), String> {
            self.0.borrow_mut().push((program.into(), args.to_vec()));
            Ok(())
        }

        fn pause(&self, _: Duration) {
            *self.1.borrow_mut() += 1;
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
    fn links_open_in_their_order() {
        let urls = vec![
            "https://a.example".to_string(),
            "raycast://x?y=%7B%7D".into(),
        ];
        let launcher = FakeLauncher::default();
        let links = Target::Urls { urls: urls.clone() };
        let everywhere = Action {
            targets: PlatformTargets {
                windows: links.clone(),
                macos: links.clone(),
                linux: links,
            },
            ..action(Target::Unavailable)
        };
        let run_on = |platform| run(&everywhere, platform, &launcher);
        assert_eq!(run_on(Platform::Macos), Ok(RunOutcome::HandedOff));
        assert_eq!(launcher.0.borrow()[0], ("open".into(), urls.clone()));
        assert_eq!(run_on(Platform::Linux), Ok(RunOutcome::HandedOff));
        assert_eq!(
            launcher.0.borrow()[1..],
            [
                ("xdg-open".to_string(), vec![urls[0].clone()]),
                ("xdg-open".to_string(), vec![urls[1].clone()]),
            ]
        );
        assert_eq!(*launcher.1.borrow(), 1);
    }

    #[test]
    fn unavailable_targets_say_so() {
        let result = run(
            &action(Target::Unavailable),
            Platform::Linux,
            &FakeLauncher::default(),
        );
        assert_eq!(result, Err(RunError::Unavailable(Platform::Linux)));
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
    fn commands_run_with_bounds_cwd_and_env() {
        let dir = tempfile::tempdir().unwrap();
        let mut spec = shell("printf \"$NIMBLE_TEST-$(basename \"$PWD\")\"");
        spec.cwd = Some(dir.path().display().to_string());
        spec.env.push(crate::runtime::action::EnvVar {
            name: "NIMBLE_TEST".into(),
            value: "hello".into(),
        });
        spec.max_output_bytes = 5;
        let outcome = run(
            &action(Target::Command { command: spec }),
            Platform::Linux,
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
    fn background_children_cannot_outlive_the_timeout() {
        let mut spec = shell("sleep 5 & echo started");
        spec.timeout_ms = 300;
        let started = Instant::now();
        let outcome = run_command(&spec, Platform::Linux).unwrap();
        assert!(started.elapsed() < Duration::from_secs(3));
        assert!(matches!(outcome, RunOutcome::Exited { code: Some(0), .. }));
    }

    #[cfg(unix)]
    #[test]
    fn a_background_child_holding_the_output_does_not_hold_the_run() {
        let mut spec = shell("sleep 5 & echo started");
        spec.timeout_ms = 60_000;
        let started = Instant::now();
        let outcome = run_command(&spec, Platform::Linux).unwrap();
        assert!(started.elapsed() < Duration::from_secs(2));
        let RunOutcome::Exited { code, .. } = outcome else {
            panic!("{outcome:?}");
        };
        assert_eq!(code, Some(0));
    }

    #[cfg(unix)]
    #[test]
    fn an_opener_that_fails_at_once_says_why() {
        let args = ["-c".to_string(), "exit 3".to_string()];
        let error = spawn_watched("sh", &args, Duration::from_secs(2)).unwrap_err();
        assert_eq!(error, "sh exited with code 3");
        assert_eq!(
            exit_problem("xdg-open", 3),
            "no app is set up to open it (xdg-open exited with code 3)"
        );
        assert!(exit_problem("gtk-launch", 1).starts_with("no app has that desktop entry ID"));
        assert!(!reports_failure_by_exit("explorer.exe"));
        let ok = ["-c".to_string(), "exit 0".to_string()];
        assert!(spawn_watched("sh", &ok, Duration::from_secs(2)).is_ok());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn an_opener_still_running_is_reaped_when_it_exits() {
        let args = ["-c".to_string(), "sleep 0.3".to_string()];
        let id = spawn_watched("sh", &args, Duration::from_millis(20)).unwrap();
        let entry = format!("/proc/{id}");
        let gone = Instant::now() + Duration::from_secs(5);
        // A zombie keeps its /proc entry until it is waited for.
        while std::path::Path::new(&entry).exists() {
            assert!(Instant::now() < gone, "the opener was never reaped");
            thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn preflight_refuses_what_cannot_run() {
        assert_eq!(
            preflight(&action(Target::Unavailable), Platform::Linux),
            Err(RunError::Unavailable(Platform::Linux))
        );
        assert_eq!(
            preflight(
                &action(Target::Command {
                    command: shell("ls")
                }),
                Platform::Linux
            ),
            Ok(())
        );
        assert_eq!(
            preflight(
                &action(Target::Url {
                    url: "https://example.com".into()
                }),
                Platform::Linux
            ),
            Ok(())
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

    #[cfg(unix)]
    #[test]
    fn tool_folders_follow_the_inherited_path() {
        use std::ffi::OsStr;
        let path = command_search_path(
            Some(OsStr::new("/usr/bin:/bin:/usr/local/bin")),
            Some(OsStr::new("/home/me")),
        );
        let folders: Vec<_> = std::env::split_paths(&path).collect();
        assert_eq!(folders[0], std::path::Path::new("/usr/bin"));
        assert_eq!(folders[2], std::path::Path::new("/usr/local/bin"));
        assert_eq!(folders[3], std::path::Path::new("/opt/homebrew/bin"));
        assert!(folders.contains(&"/home/me/.local/bin".into()));
        let count = |f: &str| {
            folders
                .iter()
                .filter(|p| *p == std::path::Path::new(f))
                .count()
        };
        assert_eq!(count("/usr/local/bin"), 1);
    }

    #[cfg(unix)]
    #[test]
    fn home_folders_are_left_out_without_a_home() {
        let path = command_search_path(None, None);
        assert!(!path.to_string_lossy().contains('~'));
        assert!(path.to_string_lossy().contains("/opt/homebrew/bin"));
    }

    #[cfg(unix)]
    #[test]
    fn commands_find_tools_outside_the_system_path() {
        let spec = CommandSpec {
            max_output_bytes: 4096,
            ..shell("echo \"$PATH\"")
        };
        let Ok(RunOutcome::Exited { stdout, .. }) = run_command(&spec, Platform::Linux) else {
            panic!("the command did not run");
        };
        assert!(stdout.contains("/opt/homebrew/bin"), "{stdout}");
    }

    #[test]
    fn background_opener_uses_open_g_for_macos_bundles_and_preserves_other_targets() {
        let bundle = Target::App {
            app: AppId::BundleId {
                id: "com.example.App".into(),
            },
        };
        assert_eq!(
            opener_background(Platform::Macos, &bundle),
            Some((
                "open".into(),
                vec!["-g".into(), "-b".into(), "com.example.App".into()]
            ))
        );
        let url = Target::Url {
            url: "https://example.com".into(),
        };
        assert_eq!(
            opener_background(Platform::Macos, &url),
            opener(Platform::Macos, &url)
        );

        let launcher = FakeLauncher::default();
        let mac_action = Action {
            id: "bg".into(),
            label: "BG".into(),
            targets: PlatformTargets {
                macos: bundle,
                ..PlatformTargets::default()
            },
        };
        assert_eq!(
            run_background(&mac_action, Platform::Macos, &launcher),
            Ok(RunOutcome::HandedOff)
        );
        assert_eq!(
            launcher.0.borrow()[0],
            (
                "open".into(),
                vec!["-g".into(), "-b".into(), "com.example.App".into()]
            )
        );
    }
}
