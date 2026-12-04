//! Runs the `[hooks]` commands from tiling.toml when the focused desk or
//! window changes, and the shell commands bound to direct shortcuts.
//!
//! Every command runs off the manager loop. Each hook runs once at a time:
//! changes while it runs collapse into one rerun with the latest values.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde_json::Value;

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

/// The `[hooks]` key that runs when the focused Workspace changes, as the
/// Events screen names it.
pub(super) const WORKSPACE_HOOK: &str = "workspaceChanged";
/// The `[hooks]` key that runs when another window or app takes focus.
pub(super) const FOCUS_HOOK: &str = "focusChanged";

/// How a hook's last run ended, for the Events screen.
///
/// Mirrors `HookResult` in src/live-workspaces/api.ts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct HookResult {
    /// When the run finished, in milliseconds since 1970.
    pub at: u64,
    /// Whether the command exited with code 0.
    pub ok: bool,
    /// The exit code, when the command exited with one.
    pub code: Option<i32>,
    /// What went wrong: the first line of standard error, or why the
    /// command did not finish.
    pub message: Option<String>,
}

/// The last result of each hook, kept while Nimble runs.
static RESULTS: Mutex<BTreeMap<&'static str, HookResult>> = Mutex::new(BTreeMap::new());
/// The focus and previous Workspace the hooks last saw, for Run now.
static SEEN: Mutex<Option<(Focus, String)>> = Mutex::new(None);

fn first_line(text: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(str::to_owned)
}

/// Runs a command and reports a failure on standard error, the only place
/// a background command's problem can go. A closed standard error is
/// ignored rather than a reason to panic.
fn run(spec: &CommandSpec) -> HookResult {
    let script = match &spec.mode {
        CommandMode::Shell { script } => script.as_str(),
        CommandMode::Argv { program, .. } => program.as_str(),
    };
    let outcome = run_command(spec, Platform::current());
    let at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| {
            u64::try_from(time.as_millis()).unwrap_or(u64::MAX)
        });
    let failed = |code, message: Option<String>, problem: String| {
        let _ = writeln!(std::io::stderr(), "Nimble command `{script}` {problem}");
        HookResult {
            at,
            ok: false,
            code,
            message,
        }
    };
    match outcome {
        Ok(RunOutcome::HandedOff) => HookResult {
            at,
            ok: true,
            code: None,
            message: None,
        },
        Ok(RunOutcome::Exited { code: Some(0), .. }) => HookResult {
            at,
            ok: true,
            code: Some(0),
            message: None,
        },
        Ok(RunOutcome::Exited {
            code: Some(code),
            stderr,
            ..
        }) => failed(
            Some(code),
            first_line(&stderr),
            format!("exited with code {code}: {stderr}"),
        ),
        Ok(RunOutcome::Exited { stderr, .. }) => failed(
            None,
            Some(first_line(&stderr).unwrap_or_else(|| "Stopped by a signal.".into())),
            format!("was stopped by a signal: {stderr}"),
        ),
        Ok(RunOutcome::TimedOut) => failed(
            None,
            Some("Stopped after 60 seconds.".into()),
            "was stopped after 60 seconds.".into(),
        ),
        Err(error) => failed(
            None,
            Some(format!("Didn't start: {error}")),
            format!("did not start: {error}"),
        ),
    }
}

/// Keeps `result` as the last run of `hook`.
fn record(hook: &'static str, result: HookResult) {
    RESULTS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(hook, result);
}

/// Each hook's last result, by its `[hooks]` key.
pub(super) fn results() -> Value {
    serde_json::to_value(&*RESULTS.lock().unwrap_or_else(|e| e.into_inner())).unwrap_or(Value::Null)
}

/// Runs a hook's command once now, as the Events screen's Run now does,
/// with the Workspace and app the hooks last saw, and keeps its result.
///
/// The run waits its turn in the hook's lane, so it never overlaps the
/// hook's own runs. `saved` means the command was just saved: if the
/// manager has already started it for that save, Run now reports that run
/// instead of running it twice.
pub(super) fn run_now(hook: &str, script: Option<&str>, saved: bool) -> Result<HookResult, String> {
    let (hook, lane) = LIVE
        .iter()
        .find(|lane| lane.1 == hook)
        .map(|lane| (lane.1, lane))
        .ok_or_else(|| format!("Nimble has no {hook} event."))?;
    let script = script
        .map(str::trim)
        .filter(|script| !script.is_empty())
        .ok_or("Save a command for this event first.")?;
    let ticket = lane.run_now(seen_spec(script), &default_runner(), saved);
    if !lane.wait(ticket, LANE_WAIT) {
        return Err("The command is still running.".into());
    }
    RESULTS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(hook)
        .cloned()
        .ok_or_else(|| "The command didn't report how it ended.".into())
}

/// `script` with the variables of the focus the hooks last saw.
fn seen_spec(script: &str) -> CommandSpec {
    let seen = SEEN.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let env = seen.map_or_else(
        || variables(&Focus::default(), ""),
        |(focus, previous)| variables(&focus, &previous),
    );
    shell(script, env)
}

/// How long Run now waits: a run under way, then its own, each bounded.
const LANE_WAIT: std::time::Duration = std::time::Duration::from_millis(2 * TIMEOUT_MS + 5_000);
/// How recent a run of the same command must be for Run now to report it.
const JUST_SAVED: std::time::Duration = std::time::Duration::from_secs(10);

/// Runs a command key's shell command off the manager loop.
pub(super) fn run_detached(script: String) {
    std::thread::spawn(move || {
        run(&shell(&script, Vec::new()));
    });
}

/// Runs `script` off the calling thread, as Refresh does for AI usage, and
/// reports how it ended: an error carries the message to show. Returns an
/// error when the thread cannot start.
#[cfg(target_os = "macos")]
pub(crate) fn run_detached_reporting(
    script: String,
    done: impl FnOnce(Result<(), String>) + Send + 'static,
) -> Result<(), String> {
    std::thread::Builder::new()
        .name("run-detached".into())
        .spawn(move || {
            let result = run(&shell(&script, Vec::new()));
            done(if result.ok {
                Ok(())
            } else {
                Err(result
                    .message
                    .unwrap_or_else(|| "The command failed.".into()))
            });
        })
        .map(|_| ())
        .map_err(|error| error.to_string())
}

/// The variables a hook runs with.
fn variables(focus: &Focus, previous: &str) -> Vec<EnvVar> {
    [
        ("NIMBLE_FOCUSED_DESK", focus.desk.as_str()),
        ("NIMBLE_PREVIOUS_DESK", previous),
        ("NIMBLE_FOCUSED_WORKSPACE", focus.desk.as_str()),
        ("NIMBLE_PREVIOUS_WORKSPACE", previous),
        ("NIMBLE_FOCUSED_APP", focus.app.as_str()),
        ("NIMBLE_FOCUSED_BUNDLE_ID", focus.bundle_id.as_str()),
    ]
    .into_iter()
    .map(|(name, value)| EnvVar {
        name: name.into(),
        value: value.to_owned(),
    })
    .collect()
}

type Runner = Arc<dyn Fn(&'static str, &CommandSpec) + Send + Sync>;

fn default_runner() -> Runner {
    Arc::new(|hook, spec| record(hook, run(spec)))
}

/// The lanes of the running app's hooks, shared with Run now.
static LIVE: std::sync::LazyLock<[Lane; 2]> =
    std::sync::LazyLock::new(|| [Lane::new(WORKSPACE_HOOK), Lane::new(FOCUS_HOOK)]);

/// One hook: whether a run is under way, the run to start after it, and
/// numbered tickets so a caller can wait for the run that covers its own.
#[derive(Default)]
struct Slot {
    busy: bool,
    next: Option<(CommandSpec, u64)>,
    /// The last ticket handed out, and the last one whose run finished.
    issued: u64,
    finished: u64,
    /// The last command queued, its ticket and when.
    last: Option<(CommandSpec, u64, std::time::Instant)>,
}

#[derive(Clone)]
struct Lane(Arc<(Mutex<Slot>, std::sync::Condvar)>, &'static str);

impl Lane {
    fn new(hook: &'static str) -> Self {
        Self(Arc::default(), hook)
    }

    fn slot(&self) -> std::sync::MutexGuard<'_, Slot> {
        self.0.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Queues `spec` and returns its ticket.
    fn trigger(&self, spec: CommandSpec, runner: &Runner) -> u64 {
        let mut slot = self.slot();
        self.queue(&mut slot, spec, runner)
    }

    /// Queues `spec` unless it is the command last queued, as when Run now
    /// already ran a command that was just saved.
    fn trigger_new(&self, spec: CommandSpec, runner: &Runner) {
        let mut slot = self.slot();
        if slot.last.as_ref().is_none_or(|(last, _, _)| *last != spec) {
            self.queue(&mut slot, spec, runner);
        }
    }

    /// Queues `spec` for Run now, or, for a command just `saved` that the
    /// lane queued moments ago, returns that run's ticket.
    fn run_now(&self, spec: CommandSpec, runner: &Runner, saved: bool) -> u64 {
        let mut slot = self.slot();
        if saved
            && let Some((last, ticket, at)) = &slot.last
            && *last == spec
            && at.elapsed() < JUST_SAVED
        {
            return *ticket;
        }
        self.queue(&mut slot, spec, runner)
    }

    /// Waits until the run covering `ticket` has finished.
    fn wait(&self, ticket: u64, timeout: std::time::Duration) -> bool {
        let slot = self.slot();
        let (slot, _) = self
            .0
            .1
            .wait_timeout_while(slot, timeout, |slot| slot.finished < ticket)
            .unwrap_or_else(|e| e.into_inner());
        slot.finished >= ticket
    }

    fn queue(&self, slot: &mut Slot, spec: CommandSpec, runner: &Runner) -> u64 {
        slot.issued += 1;
        let ticket = slot.issued;
        slot.last = Some((spec.clone(), ticket, std::time::Instant::now()));
        slot.next = Some((spec, ticket));
        if slot.busy {
            return ticket;
        }
        slot.busy = true;
        let lane = self.clone();
        let runner = runner.clone();
        // Only this worker, with the lock held and nothing queued, frees the
        // lane, so two runs of one hook never overlap.
        std::thread::spawn(move || {
            loop {
                let (spec, ticket) = {
                    let mut slot = lane.slot();
                    match slot.next.take() {
                        Some(next) => next,
                        None => {
                            slot.busy = false;
                            return;
                        }
                    }
                };
                // A run that panics must not strand the lane or a queued run.
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    runner(lane.1, &spec);
                }));
                lane.slot().finished = ticket;
                lane.0.1.notify_all();
            }
        });
        ticket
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
        let [desk, focus] = LIVE.clone();
        Self {
            desk,
            focus,
            ..Self::with_runner(default_runner())
        }
    }
}

impl Hooks {
    fn with_runner(runner: Runner) -> Self {
        Self {
            last: None,
            config: HookConfig::default(),
            previous_desk: String::new(),
            desk: Lane::new(WORKSPACE_HOOK),
            focus: Lane::new(FOCUS_HOOK),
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
            *SEEN.lock().unwrap_or_else(|e| e.into_inner()) = None;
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
        let desk_edited = config.desk_changed != self.config.desk_changed;
        let focus_edited = config.focus_changed != self.config.focus_changed;
        self.config = config.clone();
        *SEEN.lock().unwrap_or_else(|e| e.into_inner()) =
            Some((focus.clone(), self.previous_desk.clone()));
        let env = || variables(&focus, &self.previous_desk);
        let hook = |script: &Option<String>| {
            script
                .as_deref()
                .filter(|script| !script.trim().is_empty())
                .map(|script| shell(script, env()))
        };
        // An edited command runs for the focus already seen, unless Run now
        // has just run it.
        if let Some(spec) = hook(&config.desk_changed) {
            if desk_changed {
                self.desk.trigger(spec, &self.runner);
            } else if desk_edited {
                self.desk.trigger_new(spec, &self.runner);
            }
        }
        if let Some(spec) = hook(&config.focus_changed) {
            if focus_changed {
                self.focus.trigger(spec, &self.runner);
            } else if focus_edited {
                self.focus.trigger_new(spec, &self.runner);
            }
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
        let hooks = Hooks::with_runner(Arc::new(move |_: &str, spec: &CommandSpec| {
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
        let mut hooks = Hooks::with_runner(Arc::new(move |_: &str, spec: &CommandSpec| {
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
        let mut hooks = Hooks::with_runner(Arc::new(move |_: &str, _: &CommandSpec| {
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
        while running.load(Ordering::SeqCst) > 0 || hooks.desk.slot().busy {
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
        let mut hooks = Hooks::with_runner(Arc::new(move |_: &str, spec: &CommandSpec| {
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
        assert!(run(&spec).ok);
        assert_eq!(std::fs::read_to_string(&out).unwrap(), "Code");
        let failed = run(&shell(
            "echo first >&2; echo second >&2; exit 3",
            Vec::new(),
        ));
        assert!(!failed.ok);
        assert_eq!(failed.code, Some(3));
        assert_eq!(failed.message.as_deref(), Some("first"));
        run_detached(format!("printf done > '{}'", out.display()));
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while std::fs::read_to_string(&out).unwrap() != "done" {
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_detached_run_reports_how_it_ended() {
        let wait = |script: &str| {
            let (tx, rx) = std::sync::mpsc::channel();
            run_detached_reporting(script.to_owned(), move |result| {
                let _ = tx.send(result);
            })
            .unwrap();
            rx.recv_timeout(Duration::from_secs(10)).unwrap()
        };
        assert_eq!(wait("true"), Ok(()));
        assert_eq!(wait("echo nope >&2; exit 3"), Err("nope".to_owned()));
        assert_eq!(wait("exit 4"), Err("The command failed.".to_owned()));
    }

    #[cfg(unix)]
    #[test]
    fn run_now_and_an_edit_run_a_just_saved_command_once() {
        let (mut hooks, rx) = recorded();
        let seen = focus("1", 10, "Editor");
        hooks.observe(seen.clone(), &config());
        next(&rx);
        next(&rx);
        let env = || variables(seen.as_ref().unwrap(), "");
        // Run now first: the manager then sees the edit and doesn't rerun it.
        let ticket = hooks.desk.run_now(shell("bar", env()), &hooks.runner, true);
        assert_eq!(script(&next(&rx)), "bar");
        assert!(hooks.desk.wait(ticket, Duration::from_secs(5)));
        let edited = HookConfig {
            desk_changed: Some("bar".into()),
            ..config()
        };
        hooks.observe(seen.clone(), &edited);
        idle(&rx);
        // The edit first: Run now reports the run the edit started.
        let again = HookConfig {
            desk_changed: Some("baz".into()),
            ..config()
        };
        hooks.observe(seen.clone(), &again);
        assert_eq!(script(&next(&rx)), "baz");
        let ticket = hooks.desk.run_now(shell("baz", env()), &hooks.runner, true);
        assert!(hooks.desk.wait(ticket, Duration::from_secs(5)));
        idle(&rx);
        // Without a save, Run now always runs.
        hooks
            .desk
            .run_now(shell("baz", env()), &hooks.runner, false);
        assert_eq!(script(&next(&rx)), "baz");
    }

    #[test]
    fn run_now_uses_the_last_focus_and_keeps_each_hook_s_result() {
        assert!(run_now("deskMoved", Some("true"), false).is_err());
        assert!(run_now(FOCUS_HOOK, Some("  "), false).is_err());
        assert!(run_now(FOCUS_HOOK, None, false).is_err());
        let failed = run_now(FOCUS_HOOK, Some("sketchybr 2>/dev/null; exit 127"), false).unwrap();
        assert_eq!((failed.ok, failed.code), (false, Some(127)));
        assert_eq!(results()[FOCUS_HOOK]["code"], 127);
        let ran = run_now(
            WORKSPACE_HOOK,
            Some("test -n \"$NIMBLE_FOCUSED_APP\" || exit 0"),
            false,
        )
        .unwrap();
        assert!(ran.ok);
        assert_eq!(results()[WORKSPACE_HOOK]["ok"], true);
        assert!(results()[WORKSPACE_HOOK]["at"].as_u64().unwrap() > 0);
    }
}
