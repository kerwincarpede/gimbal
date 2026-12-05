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

pub(super) const TIMEOUT_MS: u64 = 60_000;
pub(super) const MAX_OUTPUT_BYTES: usize = 65_536;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Focus {
    pub desk: String,
    pub window: Option<WindowId>,
    pub app: String,
    pub bundle_id: String,
}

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

pub(super) const WORKSPACE_HOOK: &str = "workspaceChanged";
pub(super) const FOCUS_HOOK: &str = "focusChanged";

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct HookResult {
    pub at: u64,
    pub ok: bool,
    pub code: Option<i32>,
    pub message: Option<String>,
}

static RESULTS: Mutex<BTreeMap<&'static str, HookResult>> = Mutex::new(BTreeMap::new());
static SEEN: Mutex<Option<(Focus, String)>> = Mutex::new(None);

fn first_line(text: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(str::to_owned)
}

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

fn record(hook: &'static str, result: HookResult) {
    RESULTS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(hook, result);
}

pub(super) fn results() -> Value {
    serde_json::to_value(&*RESULTS.lock().unwrap_or_else(|e| e.into_inner())).unwrap_or(Value::Null)
}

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

fn seen_spec(script: &str) -> CommandSpec {
    let seen = SEEN.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let env = seen.map_or_else(
        || variables(&Focus::default(), ""),
        |(focus, previous)| variables(&focus, &previous),
    );
    shell(script, env)
}

const LANE_WAIT: std::time::Duration = std::time::Duration::from_millis(2 * TIMEOUT_MS + 5_000);
const JUST_SAVED: std::time::Duration = std::time::Duration::from_secs(10);

pub(super) fn run_detached(script: String) {
    std::thread::spawn(move || {
        run(&shell(&script, Vec::new()));
    });
}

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

static LIVE: std::sync::LazyLock<[Lane; 2]> =
    std::sync::LazyLock::new(|| [Lane::new(WORKSPACE_HOOK), Lane::new(FOCUS_HOOK)]);

#[derive(Default)]
struct Slot {
    busy: bool,
    next: Option<(CommandSpec, u64)>,
    issued: u64,
    finished: u64,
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

    fn trigger(&self, spec: CommandSpec, runner: &Runner) -> u64 {
        let mut slot = self.slot();
        self.queue(&mut slot, spec, runner)
    }

    fn trigger_new(&self, spec: CommandSpec, runner: &Runner) {
        let mut slot = self.slot();
        if slot.last.as_ref().is_none_or(|(last, _, _)| *last != spec) {
            self.queue(&mut slot, spec, runner);
        }
    }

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

pub(super) enum Sample {
    Off,
    Yielded,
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

pub(super) struct Hooks {
    last: Option<Focus>,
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

    pub fn sample(&mut self, sample: Sample, config: &HookConfig) {
        match sample {
            Sample::Off => self.observe(None, config),
            Sample::Yielded => {}
            Sample::Focused(focus) => self.observe(Some(focus), config),
        }
    }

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
        hooks.observe(focus("1", 11, "Editor"), &config());
        assert_eq!(script(&next(&rx)), "focus");
        idle(&rx);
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
        hooks.sample(Sample::Yielded, &desk_only());
        hooks.sample(Sample::Focused(focus("2", 10, "A").unwrap()), &desk_only());
        idle(&rx);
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
        idle(&starts);
        release.send(()).unwrap();
        let rerun = next(&starts);
        assert_eq!(env(&rerun, "NIMBLE_FOCUSED_DESK"), "4");
        assert_eq!(env(&rerun, "NIMBLE_PREVIOUS_DESK"), "3");
        release.send(()).unwrap();
        idle(&starts);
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

    #[cfg(unix)]
    #[test]
    fn run_now_and_an_edit_run_a_just_saved_command_once() {
        let (mut hooks, rx) = recorded();
        let seen = focus("1", 10, "Editor");
        hooks.observe(seen.clone(), &config());
        next(&rx);
        next(&rx);
        let env = || variables(seen.as_ref().unwrap(), "");
        let ticket = hooks.desk.run_now(shell("bar", env()), &hooks.runner, true);
        assert_eq!(script(&next(&rx)), "bar");
        assert!(hooks.desk.wait(ticket, Duration::from_secs(5)));
        let edited = HookConfig {
            desk_changed: Some("bar".into()),
            ..config()
        };
        hooks.observe(seen.clone(), &edited);
        idle(&rx);
        let again = HookConfig {
            desk_changed: Some("baz".into()),
            ..config()
        };
        hooks.observe(seen.clone(), &again);
        assert_eq!(script(&next(&rx)), "baz");
        let ticket = hooks.desk.run_now(shell("baz", env()), &hooks.runner, true);
        assert!(hooks.desk.wait(ticket, Duration::from_secs(5)));
        idle(&rx);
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
