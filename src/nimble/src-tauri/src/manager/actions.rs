//! Runs per-Workspace `enter` and `leave` actions after focus settles on a
//! user switch.
//!
//! Actions run off the manager loop, one at a time, leave before enter.
//! Reuses the hook runner's shell bounds (`sh -c`, 60-second limit,
//! process-group stop) and the Bench switch path with re-entry suppression.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde_json::{Value, json};

use super::desk_config::{ActionTrigger, Named, WorkspaceAction};
use super::hooks;
use crate::runtime::{
    action::{AppId, CommandSpec, EnvVar, Platform, Target, valid_url},
    executor::{Launcher as _, RunError, RunOutcome, SystemLauncher, opener, run_command},
};

/// How long focus must stay on the new Workspace before leave/enter actions run.
pub(super) const DEBOUNCE: Duration = Duration::from_millis(300);

/// Maximum characters kept from a failing command's first stderr line.
const MAX_ERROR_LINE: usize = 140;

/// The outcome of the last run of one Workspace action.
///
/// Mirrors `ActionResult` in `src/live-workspaces/api.ts`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ActionResult {
    pub(crate) ok: bool,
    pub(crate) message: String,
    pub(crate) at_ms: u64,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

type ResultKey = (String, ActionTrigger, usize);

/// Remembers each action's last run result for display in the Workspace inspector.
#[derive(Clone, Default)]
pub(super) struct ResultStore {
    entries: Arc<Mutex<BTreeMap<ResultKey, (WorkspaceAction, ActionResult)>>>,
}

impl ResultStore {
    pub(super) fn record(
        &self,
        workspace: &str,
        trigger: ActionTrigger,
        index: usize,
        action: WorkspaceAction,
        result: ActionResult,
    ) {
        self.entries
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert((workspace.to_owned(), trigger, index), (action, result));
    }

    pub(super) fn rename(&self, old: &str, new: &str) {
        if old == new {
            return;
        }
        let mut map = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        let moved: Vec<_> = map.keys().filter(|(ws, _, _)| ws == old).cloned().collect();
        for key in moved {
            if let Some(value) = map.remove(&key) {
                map.insert((new.to_owned(), key.1, key.2), value);
            }
        }
    }

    pub(super) fn remove_workspace(&self, workspace: &str) {
        self.entries
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|(ws, _, _), _| ws != workspace);
    }

    pub(super) fn reorder_action(
        &self,
        workspace: &str,
        trigger: ActionTrigger,
        from: usize,
        to: usize,
        len: usize,
    ) {
        if from == to || from >= len || to >= len {
            return;
        }
        let mut map = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        let mut list: Vec<_> = (0..len)
            .map(|i| map.remove(&(workspace.to_owned(), trigger, i)))
            .collect();
        let item = list.remove(from);
        list.insert(to, item);
        for (i, entry) in list.into_iter().enumerate() {
            if let Some(entry) = entry {
                map.insert((workspace.to_owned(), trigger, i), entry);
            }
        }
    }

    pub(super) fn remove_action(&self, workspace: &str, trigger: ActionTrigger, index: usize) {
        let mut map = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        map.remove(&(workspace.to_owned(), trigger, index));
        let shifted: Vec<_> = map
            .keys()
            .filter(|(ws, t, i)| ws == workspace && *t == trigger && *i > index)
            .cloned()
            .collect();
        for key in shifted {
            if let Some(value) = map.remove(&key) {
                map.insert((key.0, key.1, key.2 - 1), value);
            }
        }
    }

    /// Serialises the recorded results aligned with the current configured actions.
    /// Hand-edited actions whose definition no longer matches drop stale results.
    pub(super) fn snapshot_for(&self, named: &[Named]) -> Value {
        let map = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        let mut out = serde_json::Map::new();
        for desk in named {
            let collect = |trigger: ActionTrigger, actions: &[WorkspaceAction]| -> Vec<Value> {
                actions
                    .iter()
                    .enumerate()
                    .map(|(i, action)| {
                        map.get(&(desk.name.clone(), trigger, i))
                            .filter(|(stored, _)| stored == action)
                            .map_or(Value::Null, |(_, result)| json!(result))
                    })
                    .collect()
            };
            let enter = collect(ActionTrigger::Enter, &desk.enter);
            let leave = collect(ActionTrigger::Leave, &desk.leave);
            if enter.iter().any(|v| !v.is_null()) || leave.iter().any(|v| !v.is_null()) {
                out.insert(desk.name.clone(), json!({ "enter": enter, "leave": leave }));
            }
        }
        Value::Object(out)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PendingSwitch {
    target: String,
    ready_at: Instant,
    explicit: bool,
}

/// Debounces Workspace focus transitions so only settled user switches trigger actions.
#[derive(Debug, Default)]
pub(super) struct Tracker {
    settled: Option<String>,
    pending: Option<PendingSwitch>,
    action_bench_switches: usize,
}

impl Tracker {
    /// Clears the settled baseline and any pending switch when management is off,
    /// paused, or yielded.
    pub(super) fn deactivate(&mut self) {
        self.settled = None;
        self.pending = None;
    }

    /// Adopts `desk` as the current settled Workspace without triggering actions
    /// (for Bench switches started by an action, display unplugs, or removals).
    pub(super) fn rebase(&mut self, desk: Option<&str>) {
        self.settled = desk.filter(|d| !d.is_empty()).map(str::to_owned);
        self.pending = None;
    }

    /// Carries the settled or pending Workspace name across a rename without firing actions.
    pub(super) fn rename(&mut self, old: &str, new: &str) {
        if self.settled.as_deref() == Some(old) {
            self.settled = Some(new.to_owned());
        }
        if let Some(pending) = &mut self.pending
            && pending.target == old
        {
            pending.target = new.to_owned();
        }
    }

    /// Records the currently focused Workspace.
    ///
    /// When `active` is false (paused, off, yielded), resets the tracker.
    /// The first active observation establishes the baseline without firing actions.
    pub(super) fn observe(
        &mut self,
        desk: &str,
        active: bool,
        explicit: bool,
        now: Instant,
        debounce: Duration,
    ) {
        if !active {
            self.deactivate();
            return;
        }
        if desk.is_empty() {
            self.settled = None;
            self.pending = None;
            return;
        }
        if !explicit && self.action_bench_switches > 0 {
            if !self.pending.as_ref().is_some_and(|p| p.explicit) {
                self.settled = Some(desk.to_owned());
                self.pending = None;
            }
            return;
        }
        match &self.settled {
            None => {
                self.settled = Some(desk.to_owned());
                self.pending = None;
            }
            Some(settled) if settled == desk => {
                self.pending = None;
            }
            Some(_) => match &mut self.pending {
                Some(pending) if pending.target == desk => {
                    pending.explicit |= explicit;
                }
                _ => {
                    self.pending = Some(PendingSwitch {
                        target: desk.to_owned(),
                        ready_at: now + debounce,
                        explicit,
                    });
                }
            },
        }
    }

    /// Next instant at which a pending switch will settle.
    pub(super) fn settle_at(&self) -> Option<Instant> {
        self.pending.as_ref().map(|p| p.ready_at)
    }

    /// Returns `(from, to)` once the pending switch has stayed settled long enough.
    pub(super) fn take_ready(&mut self, now: Instant, active: bool) -> Option<(String, String)> {
        if !active {
            self.deactivate();
            return None;
        }
        if self.pending.as_ref().is_none_or(|p| now < p.ready_at) {
            return None;
        }
        let pending = self.pending.take()?;
        let from = self.settled.replace(pending.target.clone())?;
        if from == pending.target {
            return None;
        }
        Some((from, pending.target))
    }

    pub(super) fn begin_action_bench(&mut self) {
        self.action_bench_switches += 1;
    }

    pub(super) fn end_action_bench(&mut self) {
        self.action_bench_switches = self.action_bench_switches.saturating_sub(1);
    }

    pub(super) fn in_action_bench(&self) -> bool {
        self.action_bench_switches > 0
    }
}

/// One action scheduled to run for a settled transition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ActionStep {
    pub workspace: String,
    pub trigger: ActionTrigger,
    pub index: usize,
    pub action: WorkspaceAction,
}

/// A settled transition's ordered leave and enter actions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ActionBatch {
    pub from: String,
    pub to: String,
    pub leave: Vec<ActionStep>,
    pub enter: Vec<ActionStep>,
}

impl ActionBatch {
    pub(super) fn build(named: &[Named], from: String, to: String) -> Option<Self> {
        let collect = |name: &str, trigger: ActionTrigger| -> Vec<ActionStep> {
            named
                .iter()
                .find(|desk| desk.name == name)
                .map(|desk| {
                    let list = match trigger {
                        ActionTrigger::Enter => &desk.enter,
                        ActionTrigger::Leave => &desk.leave,
                    };
                    list.iter()
                        .enumerate()
                        .map(|(index, action)| ActionStep {
                            workspace: name.to_owned(),
                            trigger,
                            index,
                            action: action.clone(),
                        })
                        .collect()
                })
                .unwrap_or_default()
        };
        let leave = collect(&from, ActionTrigger::Leave);
        let enter = collect(&to, ActionTrigger::Enter);
        if leave.is_empty() && enter.is_empty() {
            return None;
        }
        Some(Self {
            from,
            to,
            leave,
            enter,
        })
    }
}

pub(super) type CommandRunner =
    Arc<dyn Fn(&CommandSpec) -> Result<RunOutcome, RunError> + Send + Sync>;
pub(super) type TargetRunner = Arc<dyn Fn(&str) -> Result<(), String> + Send + Sync>;
pub(super) type AppOpener = Arc<dyn Fn(&str, Option<&str>) -> Result<(), String> + Send + Sync>;
pub(super) type ResultCallback = Arc<dyn Fn() + Send + Sync>;

/// Injects how each action kind executes so unit tests never run real apps or benches.
#[derive(Clone)]
pub(super) struct ActionExecutors {
    pub command: CommandRunner,
    pub bench: TargetRunner,
    pub open_app: AppOpener,
    pub open_url: TargetRunner,
    pub on_result: ResultCallback,
}

impl ActionExecutors {
    pub(super) fn system(bench: TargetRunner, on_result: ResultCallback) -> Self {
        Self {
            command: Arc::new(|spec| run_command(spec, Platform::current())),
            bench,
            open_app: Arc::new(open_system_app),
            open_url: Arc::new(open_system_url),
            on_result,
        }
    }
}

fn looks_like_bundle_id(app: &str) -> bool {
    !app.ends_with(".app")
        && app.contains('.')
        && !app.contains('/')
        && !app.chars().any(char::is_whitespace)
}

/// Resolves the platform opener for an `app` action string.
pub(super) fn app_opener(platform: Platform, app: &str) -> Option<(String, Vec<String>)> {
    let app = app.trim();
    if app.is_empty() {
        return None;
    }
    match platform {
        Platform::Macos => {
            if looks_like_bundle_id(app) {
                Some(("open".into(), vec!["-b".into(), app.to_owned()]))
            } else {
                Some(("open".into(), vec!["-a".into(), app.to_owned()]))
            }
        }
        Platform::Linux => opener(
            Platform::Linux,
            &Target::App {
                app: AppId::DesktopId { id: app.to_owned() },
            },
        ),
        Platform::Windows => {
            let id = if app.contains('!') && !app.contains('\\') && !app.contains('/') {
                AppId::Aumid { id: app.to_owned() }
            } else {
                AppId::Exe {
                    path: app.to_owned(),
                }
            };
            opener(Platform::Windows, &Target::App { app: id })
        }
    }
}

fn open_system_app(app: &str, label: Option<&str>) -> Result<(), String> {
    let app = app.trim();
    let display = label.filter(|l| !l.trim().is_empty()).unwrap_or(app);
    #[cfg(target_os = "macos")]
    if looks_like_bundle_id(app) {
        let installed = crate::workspace::check_apps(&[AppId::BundleId { id: app.to_owned() }]);
        if installed.first() == Some(&false) {
            return Err(format!("{display} isn’t installed."));
        }
    }
    let (program, args) = app_opener(Platform::current(), app)
        .ok_or_else(|| format!("Cannot open {display} on this platform."))?;
    SystemLauncher
        .spawn_detached(&program, &args)
        .map_err(|error| {
            if Platform::current() == Platform::Macos && error == "open exited with code 1" {
                format!("{display} isn’t installed.")
            } else {
                error
            }
        })
}

fn open_system_url(url: &str) -> Result<(), String> {
    let url = url.trim();
    if !valid_url(url) {
        return Err("Enter a full URL, such as https://example.com.".into());
    }
    let (program, args) = opener(
        Platform::current(),
        &Target::Url {
            url: url.to_owned(),
        },
    )
    .ok_or_else(|| "Cannot open URLs on this platform.".to_owned())?;
    SystemLauncher.spawn_detached(&program, &args)
}

fn first_error_line(stderr: &str) -> Option<String> {
    let line = stderr
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())?;
    let mut clipped: String = line.chars().take(MAX_ERROR_LINE).collect();
    if line.chars().count() > MAX_ERROR_LINE {
        clipped.push('…');
    }
    Some(clipped)
}

fn run_step(step: &ActionStep, from: &str, to: &str, executors: &ActionExecutors) -> ActionResult {
    let at_ms = now_ms();
    match &step.action {
        WorkspaceAction::Command { command } => {
            let env = [
                ("NIMBLE_WORKSPACE", step.workspace.as_str()),
                ("NIMBLE_WORKSPACE_EVENT", step.trigger.field()),
                ("NIMBLE_FOCUSED_WORKSPACE", to),
                ("NIMBLE_PREVIOUS_WORKSPACE", from),
                ("NIMBLE_FOCUSED_DESK", to),
                ("NIMBLE_PREVIOUS_DESK", from),
            ]
            .into_iter()
            .map(|(name, value)| EnvVar {
                name: name.into(),
                value: value.to_owned(),
            })
            .collect();
            let spec = hooks::shell(command, env);
            match (executors.command)(&spec) {
                Ok(RunOutcome::Exited { code: Some(0), .. } | RunOutcome::HandedOff) => {
                    ActionResult {
                        ok: true,
                        message: "Ran · exit 0".into(),
                        at_ms,
                    }
                }
                Ok(RunOutcome::Exited {
                    code: Some(code),
                    stderr,
                    ..
                }) => {
                    let message = match first_error_line(&stderr) {
                        Some(line) => format!("Exit {code} · {line}"),
                        None => format!("Exit {code}"),
                    };
                    let _ = writeln!(
                        std::io::stderr(),
                        "Nimble workspace action `{command}` exited with code {code}: {stderr}"
                    );
                    ActionResult {
                        ok: false,
                        message,
                        at_ms,
                    }
                }
                Ok(RunOutcome::Exited { stderr, .. }) => {
                    let message = match first_error_line(&stderr) {
                        Some(line) => format!("Stopped by a signal · {line}"),
                        None => "Stopped by a signal".into(),
                    };
                    ActionResult {
                        ok: false,
                        message,
                        at_ms,
                    }
                }
                Ok(RunOutcome::TimedOut) => {
                    let _ = writeln!(
                        std::io::stderr(),
                        "Nimble workspace action `{command}` was stopped after 60 seconds."
                    );
                    ActionResult {
                        ok: false,
                        message: "Stopped after 60 seconds".into(),
                        at_ms,
                    }
                }
                Err(error) => ActionResult {
                    ok: false,
                    message: format!("Could not start: {error}"),
                    at_ms,
                },
            }
        }
        WorkspaceAction::Bench { bench } => match (executors.bench)(bench) {
            Ok(()) => ActionResult {
                ok: true,
                message: "Switched".into(),
                at_ms,
            },
            Err(message) => ActionResult {
                ok: false,
                message,
                at_ms,
            },
        },
        WorkspaceAction::App { app, label } => match (executors.open_app)(app, label.as_deref()) {
            Ok(()) => ActionResult {
                ok: true,
                message: "Opened".into(),
                at_ms,
            },
            Err(message) => ActionResult {
                ok: false,
                message,
                at_ms,
            },
        },
        WorkspaceAction::Url { url } => match (executors.open_url)(url) {
            Ok(()) => ActionResult {
                ok: true,
                message: "Opened".into(),
                at_ms,
            },
            Err(message) => ActionResult {
                ok: false,
                message,
                at_ms,
            },
        },
    }
}

#[derive(Default)]
struct LaneSlot {
    busy: bool,
    next: Option<ActionBatch>,
}

/// Runs settled Workspace action batches off the manager loop, one action at a time.
#[derive(Clone)]
pub(super) struct ActionRunner {
    slot: Arc<Mutex<LaneSlot>>,
    results: ResultStore,
    executors: ActionExecutors,
}

impl ActionRunner {
    pub(super) fn new(results: ResultStore, executors: ActionExecutors) -> Self {
        Self {
            slot: Arc::new(Mutex::new(LaneSlot::default())),
            results,
            executors,
        }
    }

    /// Cancels any queued (not yet started) batch, e.g. when management pauses or stops.
    pub(super) fn clear_queued(&self) {
        self.slot.lock().unwrap_or_else(|e| e.into_inner()).next = None;
    }

    /// Queues `batch` on the single-worker lane. Transitions arriving while a batch
    /// is running collapse so only the originally left Workspace's leave actions and
    /// the latest settled Workspace's enter actions run next.
    pub(super) fn enqueue(&self, batch: ActionBatch) {
        let mut slot = self.slot.lock().unwrap_or_else(|e| e.into_inner());
        slot.next = match slot.next.take() {
            Some(existing) if existing.from == batch.to => None,
            Some(existing) => Some(ActionBatch {
                from: existing.from,
                to: batch.to,
                leave: existing.leave,
                enter: batch.enter,
            }),
            None => Some(batch),
        };
        if slot.busy || slot.next.is_none() {
            return;
        }
        slot.busy = true;
        drop(slot);
        let runner = self.clone();
        std::thread::spawn(move || {
            loop {
                let batch = {
                    let mut slot = runner.slot.lock().unwrap_or_else(|e| e.into_inner());
                    match slot.next.take() {
                        Some(batch) => batch,
                        None => {
                            slot.busy = false;
                            return;
                        }
                    }
                };
                for step in batch.leave.into_iter().chain(batch.enter) {
                    let result =
                        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                            run_step(&step, &batch.from, &batch.to, &runner.executors)
                        })) {
                            Ok(result) => result,
                            Err(_) => ActionResult {
                                ok: false,
                                message: "The action stopped unexpectedly.".into(),
                                at_ms: now_ms(),
                            },
                        };
                    runner.results.record(
                        &step.workspace,
                        step.trigger,
                        step.index,
                        step.action,
                        result,
                    );
                    (runner.executors.on_result)();
                }
            }
        });
    }

    #[cfg(test)]
    pub(super) fn is_idle(&self) -> bool {
        let slot = self.slot.lock().unwrap_or_else(|e| e.into_inner());
        !slot.busy && slot.next.is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::action::CommandMode;
    use std::sync::mpsc;

    fn named(name: &str, enter: Vec<WorkspaceAction>, leave: Vec<WorkspaceAction>) -> Named {
        Named {
            name: name.into(),
            display: String::new(),
            color: None,
            enter,
            leave,
        }
    }

    #[test]
    fn debounce_collapses_rapid_switches_and_ignores_initial_focus() {
        let t0 = Instant::now();
        let mut tracker = Tracker::default();
        // First active observation only establishes baseline.
        tracker.observe("Code", true, false, t0, DEBOUNCE);
        assert!(tracker.settle_at().is_none());
        assert!(
            tracker
                .take_ready(t0 + Duration::from_secs(1), true)
                .is_none()
        );

        // Rapid chain: Code -> Notes -> Mail within 300 ms.
        tracker.observe(
            "Notes",
            true,
            true,
            t0 + Duration::from_millis(10),
            DEBOUNCE,
        );
        assert_eq!(tracker.settle_at(), Some(t0 + Duration::from_millis(310)));
        tracker.observe(
            "Mail",
            true,
            true,
            t0 + Duration::from_millis(100),
            DEBOUNCE,
        );
        assert_eq!(tracker.settle_at(), Some(t0 + Duration::from_millis(400)));
        // Another sample on Mail does not push out the settle deadline.
        tracker.observe(
            "Mail",
            true,
            false,
            t0 + Duration::from_millis(250),
            DEBOUNCE,
        );
        assert_eq!(tracker.settle_at(), Some(t0 + Duration::from_millis(400)));
        // Before 400 ms, nothing fires.
        assert!(
            tracker
                .take_ready(t0 + Duration::from_millis(399), true)
                .is_none()
        );
        // At 400 ms, leaves Code (actually left) and enters Mail (actually landed).
        assert_eq!(
            tracker.take_ready(t0 + Duration::from_millis(400), true),
            Some(("Code".into(), "Mail".into()))
        );
        assert!(tracker.settle_at().is_none());
    }

    #[test]
    fn switching_back_before_settle_cancels_the_pending_transition() {
        let t0 = Instant::now();
        let mut tracker = Tracker::default();
        tracker.observe("Code", true, false, t0, DEBOUNCE);
        tracker.observe("Mail", true, true, t0 + Duration::from_millis(10), DEBOUNCE);
        tracker.observe(
            "Code",
            true,
            true,
            t0 + Duration::from_millis(150),
            DEBOUNCE,
        );
        assert!(tracker.settle_at().is_none());
        assert!(
            tracker
                .take_ready(t0 + Duration::from_secs(1), true)
                .is_none()
        );
    }

    #[test]
    fn pause_and_off_cancel_pending_and_rebaseline_on_resume() {
        let t0 = Instant::now();
        let mut tracker = Tracker::default();
        tracker.observe("Code", true, false, t0, DEBOUNCE);
        tracker.observe("Mail", true, true, t0 + Duration::from_millis(10), DEBOUNCE);
        // Pausing cancels pending switch.
        tracker.observe(
            "Mail",
            false,
            false,
            t0 + Duration::from_millis(100),
            DEBOUNCE,
        );
        assert!(tracker.settle_at().is_none());
        assert!(
            tracker
                .take_ready(t0 + Duration::from_secs(1), false)
                .is_none()
        );
        // Resuming on Mail adopts Mail as baseline without firing Code->Mail.
        tracker.observe(
            "Mail",
            true,
            false,
            t0 + Duration::from_millis(500),
            DEBOUNCE,
        );
        assert!(tracker.settle_at().is_none());
        assert!(
            tracker
                .take_ready(t0 + Duration::from_secs(1), true)
                .is_none()
        );
        // Subsequent user switch runs normally.
        tracker.observe(
            "Code",
            true,
            true,
            t0 + Duration::from_millis(600),
            DEBOUNCE,
        );
        assert_eq!(
            tracker.take_ready(t0 + Duration::from_millis(900), true),
            Some(("Mail".into(), "Code".into()))
        );
    }

    #[test]
    fn leave_runs_before_enter_and_one_failure_does_not_stop_the_rest() {
        let results = ResultStore::default();
        let (tx, rx) = mpsc::channel::<String>();
        let tx = Arc::new(Mutex::new(tx));
        let t_cmd = tx.clone();
        let t_bench = tx.clone();
        let t_app = tx.clone();
        let t_url = tx.clone();
        let executors = ActionExecutors {
            command: Arc::new(move |spec| {
                let CommandMode::Shell { script } = &spec.mode else {
                    unreachable!();
                };
                assert_eq!(spec.timeout_ms, hooks::TIMEOUT_MS);
                assert_eq!(spec.max_output_bytes, hooks::MAX_OUTPUT_BYTES);
                t_cmd.lock().unwrap().send(format!("cmd:{script}")).unwrap();
                if script == "fail-me" {
                    Ok(RunOutcome::Exited {
                        code: Some(127),
                        stdout: String::new(),
                        stderr: "sh: fail-me: command not found\nsecond line".into(),
                        truncated: false,
                    })
                } else {
                    Ok(RunOutcome::Exited {
                        code: Some(0),
                        stdout: String::new(),
                        stderr: String::new(),
                        truncated: false,
                    })
                }
            }),
            bench: Arc::new(move |name| {
                t_bench
                    .lock()
                    .unwrap()
                    .send(format!("bench:{name}"))
                    .unwrap();
                Ok(())
            }),
            open_app: Arc::new(move |app, _| {
                t_app.lock().unwrap().send(format!("app:{app}")).unwrap();
                Err("Spotify isn’t installed.".into())
            }),
            open_url: Arc::new(move |url| {
                t_url.lock().unwrap().send(format!("url:{url}")).unwrap();
                Ok(())
            }),
            on_result: Arc::new(|| {}),
        };
        let desks = vec![
            named(
                "Code",
                vec![],
                vec![WorkspaceAction::Command {
                    command: "leave-code".into(),
                }],
            ),
            named(
                "Mail",
                vec![
                    WorkspaceAction::Bench {
                        bench: "Inbox zero".into(),
                    },
                    WorkspaceAction::Command {
                        command: "fail-me".into(),
                    },
                    WorkspaceAction::App {
                        app: "com.spotify.client".into(),
                        label: Some("Spotify".into()),
                    },
                    WorkspaceAction::Url {
                        url: "https://mail.example.com".into(),
                    },
                ],
                vec![],
            ),
        ];
        let runner = ActionRunner::new(results.clone(), executors);
        let batch = ActionBatch::build(&desks, "Code".into(), "Mail".into()).unwrap();
        runner.enqueue(batch);

        let ran: Vec<String> = (0..5)
            .map(|_| rx.recv_timeout(Duration::from_secs(5)).unwrap())
            .collect();
        assert_eq!(
            ran,
            [
                "cmd:leave-code",
                "bench:Inbox zero",
                "cmd:fail-me",
                "app:com.spotify.client",
                "url:https://mail.example.com",
            ]
        );
        let deadline = Instant::now() + Duration::from_secs(5);
        while !runner.is_idle() {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }

        let snap = results.snapshot_for(&desks);
        assert_eq!(snap["Code"]["leave"][0]["ok"], true);
        assert_eq!(snap["Mail"]["enter"][0]["ok"], true);
        assert_eq!(snap["Mail"]["enter"][0]["message"], "Switched");
        assert_eq!(snap["Mail"]["enter"][1]["ok"], false);
        assert_eq!(
            snap["Mail"]["enter"][1]["message"],
            "Exit 127 · sh: fail-me: command not found"
        );
        assert_eq!(snap["Mail"]["enter"][2]["ok"], false);
        assert_eq!(
            snap["Mail"]["enter"][2]["message"],
            "Spotify isn’t installed."
        );
        assert_eq!(snap["Mail"]["enter"][3]["ok"], true);
        assert_eq!(snap["Mail"]["enter"][3]["message"], "Opened");
    }

    #[test]
    fn app_opener_handles_macos_linux_and_windows_targets() {
        assert_eq!(
            app_opener(Platform::Macos, "com.spotify.client"),
            Some((
                "open".into(),
                vec!["-b".into(), "com.spotify.client".into()]
            ))
        );
        assert_eq!(
            app_opener(Platform::Macos, "Spotify"),
            Some(("open".into(), vec!["-a".into(), "Spotify".into()]))
        );
        assert_eq!(
            app_opener(Platform::Linux, "spotify.desktop"),
            Some(("gtk-launch".into(), vec!["spotify".into()]))
        );
        assert_eq!(
            app_opener(Platform::Windows, "C:\\Apps\\Mail.exe"),
            Some(("C:\\Apps\\Mail.exe".into(), vec![]))
        );
        assert_eq!(
            app_opener(Platform::Windows, "Pkg_123!App"),
            Some((
                "explorer.exe".into(),
                vec!["shell:AppsFolder\\Pkg_123!App".into()]
            ))
        );
    }

    #[test]
    fn result_store_follows_rename_reorder_and_removal() {
        let store = ResultStore::default();
        let a = WorkspaceAction::Command {
            command: "a".into(),
        };
        let b = WorkspaceAction::Url {
            url: "https://example.com".into(),
        };
        store.record(
            "Mail",
            ActionTrigger::Enter,
            0,
            a.clone(),
            ActionResult {
                ok: true,
                message: "Ran · exit 0".into(),
                at_ms: 1,
            },
        );
        store.record(
            "Mail",
            ActionTrigger::Enter,
            1,
            b.clone(),
            ActionResult {
                ok: false,
                message: "Failed".into(),
                at_ms: 2,
            },
        );
        store.reorder_action("Mail", ActionTrigger::Enter, 0, 1, 2);
        store.rename("Mail", "Inbox");
        let desks = vec![named("Inbox", vec![b.clone(), a.clone()], vec![])];
        let snap = store.snapshot_for(&desks);
        assert_eq!(snap["Inbox"]["enter"][0]["ok"], false);
        assert_eq!(snap["Inbox"]["enter"][1]["ok"], true);
        store.remove_action("Inbox", ActionTrigger::Enter, 0);
        let desks = vec![named("Inbox", vec![a], vec![])];
        let snap = store.snapshot_for(&desks);
        assert_eq!(snap["Inbox"]["enter"][0]["ok"], true);
        store.remove_workspace("Inbox");
        let snap = store.snapshot_for(&desks);
        assert!(snap.get("Inbox").is_none());
    }
}
