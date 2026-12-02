//! Runs the `[hooks]` commands from tiling.toml when the focused desk or
//! window changes, and the shell commands bound to direct shortcuts.
//!
//! Every command runs off the manager loop. Each hook runs once at a time:
//! changes while it runs collapse into one rerun with the latest values.

use std::io::Write as _;
use std::sync::{Arc, Mutex};

use crate::runtime::{
    action::{CommandMode, CommandSpec, EnvVar, Platform},
    executor::{RunOutcome, run_command},
};
use crate::tiling::{WindowId, rules::HookConfig};

/// How long a hook or command key may run, and how much output it keeps:
/// the same bounds as a `{ run = "..." }` leader key.
pub(super) const TIMEOUT_MS: u64 = 60_000;
pub(super) const MAX_OUTPUT_BYTES: usize = 65_536;

/// What the hooks report: the focused desk, and the focused window and its app.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Focus {
    pub desk: String,
    pub window: Option<WindowId>,
    pub app: String,
    pub bundle_id: String,
}

/// A shell command with Nimble's usual bounds.
pub(super) fn shell(script: &str, env: Vec<EnvVar>) -> CommandSpec {
    CommandSpec {
        mode: CommandMode::Shell {
            script: script.to_owned(),
        },
        cwd: None,
        env,
        timeout_ms: TIMEOUT_MS,
        max_output_bytes: MAX_OUTPUT_BYTES,
    }
}

/// Runs a command and reports a failure on standard error, the only place
/// a background command's problem can go. A closed standard error is
/// ignored rather than a reason to panic.
fn run(spec: &CommandSpec) {
    let script = match &spec.mode {
        CommandMode::Shell { script } => script.as_str(),
        CommandMode::Argv { program, .. } => program.as_str(),
    };
    let problem = match run_command(spec, Platform::current()) {
        Ok(RunOutcome::Exited { code: Some(0), .. } | RunOutcome::HandedOff) => return,
        Ok(RunOutcome::Exited {
            code: Some(code),
            stderr,
            ..
        }) => format!("exited with code {code}: {stderr}"),
        Ok(RunOutcome::Exited { stderr, .. }) => format!("was stopped by a signal: {stderr}"),
        Ok(RunOutcome::TimedOut) => "was stopped after 60 seconds.".into(),
        Err(error) => format!("did not start: {error}"),
    };
    let _ = writeln!(std::io::stderr(), "Nimble command `{script}` {problem}");
}

/// Runs a command key's shell command off the manager loop.
pub(super) fn run_detached(script: String) {
    std::thread::spawn(move || run(&shell(&script, Vec::new())));
}

type Runner = Arc<dyn Fn(&CommandSpec) + Send + Sync>;

/// One hook: whether a run is under way, and the run to start after it.
#[derive(Default)]
struct Slot {
    busy: bool,
    next: Option<CommandSpec>,
}

#[derive(Clone, Default)]
struct Lane(Arc<Mutex<Slot>>);

impl Lane {
    fn trigger(&self, spec: CommandSpec, runner: &Runner) {
        let mut slot = self.0.lock().unwrap_or_else(|e| e.into_inner());
        slot.next = Some(spec);
        if slot.busy {
            return;
        }
        slot.busy = true;
        drop(slot);
        let lane = self.clone();
        let runner = runner.clone();
        // Only this worker, with the lock held and nothing queued, frees the
        // lane, so two runs of one hook never overlap.
        std::thread::spawn(move || {
            loop {
                let spec = {
                    let mut slot = lane.0.lock().unwrap_or_else(|e| e.into_inner());
                    match slot.next.take() {
                        Some(spec) => spec,
                        None => {
                            slot.busy = false;
                            return;
                        }
                    }
                };
                // A run that panics must not strand the lane or a queued run.
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| runner(&spec)));
            }
        });
    }
}

/// What the manager reports to the hooks on each loop turn.
pub(super) enum Sample {
    /// Window management is off: unsupported, disabled or quitting.
    Off,
    /// Another owner holds placement for now, such as a bench launch, a
    /// conflicting window manager or missing permission. The hooks keep
    /// what they know and catch up when management resumes.
    Yielded,
    /// Nimble manages windows, with this focus.
    Focused(Focus),
}

#[cfg(test)]
impl Sample {
    pub fn focused(self) -> Option<Focus> {
        match self {
            Self::Focused(focus) => Some(focus),
            _ => None,
        }
    }
}

/// Tracks focus between manager loop turns and runs the hooks that changed.
pub(super) struct Hooks {
    last: Option<Focus>,
    /// The hook commands the last focus ran with, so a hook added or changed
    /// later runs for the focus already seen.
    config: HookConfig,
    previous_desk: String,
    desk: Lane,
    focus: Lane,
    runner: Runner,
}

impl Default for Hooks {
    fn default() -> Self {
        Self::with_runner(Arc::new(run))
    }
}

impl Hooks {
    fn with_runner(runner: Runner) -> Self {
        Self {
            last: None,
            config: HookConfig::default(),
            previous_desk: String::new(),
            desk: Lane::default(),
            focus: Lane::default(),
            runner,
        }
    }

    /// Passes a manager sample on: a yield changes nothing, so a bench
    /// launch neither reruns the hooks nor forgets the previous desk.
    pub fn sample(&mut self, sample: Sample, config: &HookConfig) {
        match sample {
            Sample::Off => self.observe(None, config),
            Sample::Yielded => {}
            Sample::Focused(focus) => self.observe(Some(focus), config),
        }
    }

    /// Compares `focus` with the last one seen and runs each hook whose
    /// value changed. The first focus after management starts runs both, so
    /// a status bar shows the state it starts in, and a hook added or
    /// changed runs for the current focus. `None` means Nimble is not
    /// managing windows, and forgets the focus and the previous desk.
    fn observe(&mut self, focus: Option<Focus>, config: &HookConfig) {
        let Some(focus) = focus else {
            self.last = None;
            self.previous_desk.clear();
            return;
        };
        let last = self.last.replace(focus.clone());
        let desk_moved = last.as_ref().is_some_and(|l| l.desk != focus.desk);
        let desk_changed = last.is_none() || desk_moved;
        let focus_changed = last.as_ref().is_none_or(|l| {
            (l.window, &l.app, &l.bundle_id) != (focus.window, &focus.app, &focus.bundle_id)
        });
        if desk_moved && let Some(last) = &last {
            self.previous_desk = last.desk.clone();
        }
        let desk_changed = desk_changed || config.desk_changed != self.config.desk_changed;
        let focus_changed = focus_changed || config.focus_changed != self.config.focus_changed;
        self.config = config.clone();
        let env = || {
            [
                ("NIMBLE_FOCUSED_DESK", &focus.desk),
                ("NIMBLE_PREVIOUS_DESK", &self.previous_desk),
                ("NIMBLE_FOCUSED_WORKSPACE", &focus.desk),
                ("NIMBLE_PREVIOUS_WORKSPACE", &self.previous_desk),
                ("NIMBLE_FOCUSED_APP", &focus.app),
                ("NIMBLE_FOCUSED_BUNDLE_ID", &focus.bundle_id),
            ]
            .into_iter()
            .map(|(name, value)| EnvVar {
                name: name.into(),
                value: value.clone(),
            })
            .collect()
        };
        let hook = |script: &Option<String>| {
            script
                .as_deref()
                .filter(|script| !script.trim().is_empty())
                .map(|script| shell(script, env()))
        };
        if desk_changed && let Some(spec) = hook(&config.desk_changed) {
            self.desk.trigger(spec, &self.runner);
        }
        if focus_changed && let Some(spec) = hook(&config.focus_changed) {
            self.focus.trigger(spec, &self.runner);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    fn env(spec: &CommandSpec, name: &str) -> String {
        spec.env
            .iter()
            .find(|var| var.name == name)
            .map(|var| var.value.clone())
            .unwrap()
    }

    fn script(spec: &CommandSpec) -> String {
        match &spec.mode {
            CommandMode::Shell { script } => script.clone(),
            CommandMode::Argv { .. } => unreachable!(),
        }
    }

    fn focus(desk: &str, window: WindowId, app: &str) -> Option<Focus> {
        Some(Focus {
            desk: desk.into(),
            window: Some(window),
            app: app.into(),
            bundle_id: format!("com.example.{app}"),
        })
    }

    fn config() -> HookConfig {
        HookConfig {
            desk_changed: Some("desk".into()),
            focus_changed: Some("focus".into()),
        }
    }

    /// Hooks whose runs are recorded and finish at once.
    fn recorded() -> (Hooks, mpsc::Receiver<CommandSpec>) {
        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let hooks = Hooks::with_runner(Arc::new(move |spec: &CommandSpec| {
            tx.lock().unwrap().send(spec.clone()).unwrap();
        }));
        (hooks, rx)
    }

    fn next(rx: &mpsc::Receiver<CommandSpec>) -> CommandSpec {
        rx.recv_timeout(Duration::from_secs(5)).unwrap()
    }

    fn idle(rx: &mpsc::Receiver<CommandSpec>) {
        assert!(rx.recv_timeout(Duration::from_millis(100)).is_err());
    }

    #[test]
    fn hooks_run_on_start_and_on_each_change_with_the_desk_and_app() {
        let (mut hooks, rx) = recorded();
        hooks.observe(focus("1", 10, "Editor"), &config());
        let mut runs = [next(&rx), next(&rx)];
        runs.sort_by_key(script);
        assert_eq!(script(&runs[0]), "desk");
        assert_eq!(env(&runs[0], "NIMBLE_FOCUSED_DESK"), "1");
        assert_eq!(env(&runs[0], "NIMBLE_PREVIOUS_DESK"), "");
        assert_eq!(env(&runs[0], "NIMBLE_FOCUSED_WORKSPACE"), "1");
        assert_eq!(env(&runs[0], "NIMBLE_PREVIOUS_WORKSPACE"), "");
        assert_eq!(env(&runs[1], "NIMBLE_FOCUSED_APP"), "Editor");
        assert_eq!(
            env(&runs[1], "NIMBLE_FOCUSED_BUNDLE_ID"),
            "com.example.Editor"
        );
        assert_eq!(runs[1].timeout_ms, TIMEOUT_MS);
        hooks.observe(focus("1", 10, "Editor"), &config());
        idle(&rx);
        // Another window on the same desk changes focus only.
        hooks.observe(focus("1", 11, "Editor"), &config());
        assert_eq!(script(&next(&rx)), "focus");
        idle(&rx);
        // An empty desk changes both, and names the desk it came from.
        hooks.observe(
            Some(Focus {
                desk: "2".into(),
                ..Default::default()
            }),
            &config(),
        );
        let mut runs = [next(&rx), next(&rx)];
        runs.sort_by_key(script);
        assert_eq!(env(&runs[0], "NIMBLE_FOCUSED_DESK"), "2");
        assert_eq!(env(&runs[0], "NIMBLE_PREVIOUS_DESK"), "1");
        assert_eq!(env(&runs[1], "NIMBLE_PREVIOUS_DESK"), "1");
        assert_eq!(env(&runs[0], "NIMBLE_FOCUSED_WORKSPACE"), "2");
        assert_eq!(env(&runs[0], "NIMBLE_PREVIOUS_WORKSPACE"), "1");
        assert_eq!(env(&runs[1], "NIMBLE_PREVIOUS_WORKSPACE"), "1");
        assert_eq!(env(&runs[1], "NIMBLE_FOCUSED_APP"), "");
    }

    #[test]
    fn hooks_stop_with_management_and_skip_missing_commands() {
        let (mut hooks, rx) = recorded();
        let only_desk = HookConfig {
            desk_changed: Some("desk".into()),
            focus_changed: Some("  ".into()),
        };
        hooks.observe(focus("1", 10, "Editor"), &only_desk);
        assert_eq!(script(&next(&rx)), "desk");
        idle(&rx);
        hooks.observe(focus("2", 10, "Editor"), &only_desk);
        assert_eq!(env(&next(&rx), "NIMBLE_PREVIOUS_DESK"), "1");
        hooks.observe(None, &only_desk);
        idle(&rx);
        // Management starting again reports the desk again, with no stale
        // previous desk.
        hooks.observe(focus("1", 10, "Editor"), &only_desk);
        let run = next(&rx);
        assert_eq!(script(&run), "desk");
        assert_eq!(env(&run, "NIMBLE_PREVIOUS_DESK"), "");
        hooks.observe(focus("3", 10, "Editor"), &HookConfig::default());
        idle(&rx);
    }

    #[test]
    fn a_hook_added_or_changed_later_runs_for_the_current_focus() {
        let (mut hooks, rx) = recorded();
        // Management starts before the settings with the hooks are read.
        hooks.observe(focus("1", 10, "Editor"), &HookConfig::default());
        idle(&rx);
        hooks.observe(focus("1", 10, "Editor"), &config());
        let mut runs = [next(&rx), next(&rx)];
        runs.sort_by_key(script);
        assert_eq!(env(&runs[0], "NIMBLE_FOCUSED_DESK"), "1");
        assert_eq!(script(&runs[1]), "focus");
        hooks.observe(focus("1", 10, "Editor"), &config());
        idle(&rx);
        let edited = HookConfig {
            focus_changed: Some("focus --new".into()),
            ..config()
        };
        hooks.observe(focus("1", 10, "Editor"), &edited);
        assert_eq!(script(&next(&rx)), "focus --new");
        idle(&rx);
    }

    fn desk_only() -> HookConfig {
        HookConfig {
            desk_changed: Some("desk".into()),
            focus_changed: None,
        }
    }

    #[test]
    fn a_run_queued_behind_a_panicking_run_still_runs() {
        let (started, starts) = mpsc::channel();
        let (release, released) = mpsc::channel::<()>();
        let started = Mutex::new(started);
        let released = Mutex::new(released);
        let mut hooks = Hooks::with_runner(Arc::new(move |spec: &CommandSpec| {
            started.lock().unwrap().send(spec.clone()).unwrap();
            if env(spec, "NIMBLE_FOCUSED_DESK") == "1" {
                released.lock().unwrap().recv().unwrap();
                panic!("a closed standard error");
            }
        }));
        hooks.observe(focus("1", 1, "A"), &desk_only());
        assert_eq!(env(&next(&starts), "NIMBLE_FOCUSED_DESK"), "1");
        hooks.observe(focus("2", 1, "A"), &desk_only());
        release.send(()).unwrap();
        assert_eq!(env(&next(&starts), "NIMBLE_FOCUSED_DESK"), "2");
        // And the lane is free for the next change.
        hooks.observe(focus("3", 1, "A"), &desk_only());
        assert_eq!(env(&next(&starts), "NIMBLE_FOCUSED_DESK"), "3");
    }

    #[test]
    fn rapid_changes_never_run_one_hook_twice_at_once() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let running = Arc::new(AtomicUsize::new(0));
        let most = Arc::new(AtomicUsize::new(0));
        let runs = Arc::new(AtomicUsize::new(0));
        let (r, m, n) = (running.clone(), most.clone(), runs.clone());
        let mut hooks = Hooks::with_runner(Arc::new(move |_: &CommandSpec| {
            let now = r.fetch_add(1, Ordering::SeqCst) + 1;
            m.fetch_max(now, Ordering::SeqCst);
            std::thread::sleep(Duration::from_micros(200));
            r.fetch_sub(1, Ordering::SeqCst);
            n.fetch_add(1, Ordering::SeqCst);
        }));
        for i in 0..2000 {
            hooks.observe(focus(&i.to_string(), 1, "A"), &desk_only());
            if i % 7 == 0 {
                std::thread::sleep(Duration::from_micros(150));
            }
        }
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while running.load(Ordering::SeqCst) > 0 || hooks.desk.0.lock().unwrap().busy {
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(most.load(Ordering::SeqCst), 1);
        assert!(runs.load(Ordering::SeqCst) > 1);
    }

    #[test]
    fn a_yield_keeps_the_previous_desk_and_reruns_nothing() {
        let (mut hooks, rx) = recorded();
        hooks.sample(Sample::Focused(focus("1", 10, "A").unwrap()), &desk_only());
        next(&rx);
        hooks.sample(Sample::Focused(focus("2", 10, "A").unwrap()), &desk_only());
        next(&rx);
        // A bench launch yields placement, then management resumes.
        hooks.sample(Sample::Yielded, &desk_only());
        hooks.sample(Sample::Focused(focus("2", 10, "A").unwrap()), &desk_only());
        idle(&rx);
        // A bench that changed desk reports the real previous desk.
        hooks.sample(Sample::Yielded, &desk_only());
        hooks.sample(Sample::Focused(focus("3", 10, "A").unwrap()), &desk_only());
        assert_eq!(env(&next(&rx), "NIMBLE_PREVIOUS_DESK"), "2");
        hooks.sample(Sample::Off, &desk_only());
        hooks.sample(Sample::Focused(focus("3", 10, "A").unwrap()), &desk_only());
        assert_eq!(env(&next(&rx), "NIMBLE_PREVIOUS_DESK"), "");
    }

    #[test]
    fn changes_during_a_run_collapse_into_one_rerun_with_the_latest_values() {
        let (started, starts) = mpsc::channel();
        let (release, released) = mpsc::channel::<()>();
        let started = Mutex::new(started);
        let released = Mutex::new(released);
        let mut hooks = Hooks::with_runner(Arc::new(move |spec: &CommandSpec| {
            started.lock().unwrap().send(spec.clone()).unwrap();
            released.lock().unwrap().recv().unwrap();
        }));
        let desk_only = HookConfig {
            desk_changed: Some("desk".into()),
            focus_changed: None,
        };
        hooks.observe(focus("1", 1, "A"), &desk_only);
        assert_eq!(env(&next(&starts), "NIMBLE_FOCUSED_DESK"), "1");
        for desk in ["2", "3", "4"] {
            hooks.observe(focus(desk, 1, "A"), &desk_only);
        }
        // The first run is still going, so nothing else has started.
        idle(&starts);
        release.send(()).unwrap();
        let rerun = next(&starts);
        assert_eq!(env(&rerun, "NIMBLE_FOCUSED_DESK"), "4");
        assert_eq!(env(&rerun, "NIMBLE_PREVIOUS_DESK"), "3");
        release.send(()).unwrap();
        idle(&starts);
        // Once idle, the next change starts a new run.
        hooks.observe(focus("5", 1, "A"), &desk_only);
        assert_eq!(env(&next(&starts), "NIMBLE_FOCUSED_DESK"), "5");
        release.send(()).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_command_runs_with_its_environment() {
        let folder = tempfile::tempdir().unwrap();
        let out = folder.path().join("out");
        let spec = shell(
            &format!("printf %s \"$NIMBLE_FOCUSED_DESK\" > '{}'", out.display()),
            vec![EnvVar {
                name: "NIMBLE_FOCUSED_DESK".into(),
                value: "Code".into(),
            }],
        );
        run(&spec);
        assert_eq!(std::fs::read_to_string(&out).unwrap(), "Code");
        run(&shell("exit 3", Vec::new()));
        run_detached(format!("printf done > '{}'", out.display()));
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while std::fs::read_to_string(&out).unwrap() != "done" {
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}
