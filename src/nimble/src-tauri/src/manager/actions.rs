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

use super::desk_config::{ActionTrigger, Named, WorkspaceAction, valid_workspace_url};
use super::hooks;
use crate::runtime::{
    action::{CommandSpec, EnvVar, Platform, Target},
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
}

/// Debounces Workspace focus transitions so only settled user switches trigger actions.
///
/// While a batch of actions runs, or a Bench switch an action started is still
/// going, the tracker is quiet: it ignores every Workspace change, so an action
/// that switches Workspace or moves focus can't start more actions. Once both
/// end, it adopts the Workspace in focus then without running anything.
#[derive(Debug, Default)]
pub(super) struct Tracker {
    settled: Option<String>,
    pending: Option<PendingSwitch>,
    batch_running: bool,
    action_benches: usize,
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
    pub(super) fn observe(&mut self, desk: &str, active: bool, now: Instant, debounce: Duration) {
        if !active {
            self.deactivate();
            return;
        }
        if desk.is_empty() {
            self.settled = None;
            self.pending = None;
            return;
        }
        if self.quiet() {
            self.pending = None;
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
            Some(_) => {
                // Another sample on the same target keeps its deadline.
                if self.pending.as_ref().is_none_or(|p| p.target != desk) {
                    self.pending = Some(PendingSwitch {
                        target: desk.to_owned(),
                        ready_at: now + debounce,
                    });
                }
            }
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
        if self.quiet() {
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

    /// Whether Workspace changes are being ignored because actions are running.
    pub(super) fn quiet(&self) -> bool {
        self.batch_running || self.action_benches > 0
    }

    /// Starts ignoring Workspace changes while a queued batch runs.
    pub(super) fn begin_batch(&mut self) {
        self.batch_running = true;
        self.pending = None;
    }

    /// Ends a batch, adopting `current` once nothing else keeps the tracker quiet.
    pub(super) fn end_batch(&mut self, current: &str, active: bool) {
        self.batch_running = false;
        self.settle_quiet(current, active);
    }

    /// Starts ignoring Workspace changes until a Bench switch an action started finishes.
    pub(super) fn begin_action_bench(&mut self) {
        self.action_benches += 1;
        self.pending = None;
    }

    /// Ends one action's Bench switch, adopting `current` once nothing else keeps
    /// the tracker quiet.
    pub(super) fn end_action_bench(&mut self, current: &str, active: bool) {
        self.action_benches = self.action_benches.saturating_sub(1);
        self.settle_quiet(current, active);
    }

    fn settle_quiet(&mut self, current: &str, active: bool) {
        if self.quiet() {
            return;
        }
        if active {
            self.rebase(Some(current));
        } else {
            self.deactivate();
        }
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
    /// Collects `from`'s leave and `to`'s enter actions. The batch may be empty,
    /// so it still replaces an older queued transition.
    pub(super) fn build(named: &[Named], from: String, to: String) -> Self {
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
        Self {
            from,
            to,
            leave,
            enter,
        }
    }

    /// The batch, unless it has nothing to run or returns to where it started.
    fn into_runnable(self) -> Option<Self> {
        (self.from != self.to && !(self.leave.is_empty() && self.enter.is_empty())).then_some(self)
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
    /// Called once the worker has run every queued batch and stopped.
    pub on_idle: ResultCallback,
}

impl ActionExecutors {
    pub(super) fn system(
        bench: TargetRunner,
        on_result: ResultCallback,
        on_idle: ResultCallback,
    ) -> Self {
        Self {
            command: Arc::new(|spec| run_command(spec, Platform::current())),
            bench,
            open_app: Arc::new(open_system_app),
            open_url: Arc::new(open_system_url),
            on_result,
            on_idle,
        }
    }
}

fn looks_like_bundle_id(app: &str) -> bool {
    !app.ends_with(".app")
        && app.contains('.')
        && !app.contains('/')
        && !app.chars().any(char::is_whitespace)
}

/// The macOS `open` call for an `app` action: by bundle ID when it looks like
/// one, otherwise by app name. Workspace actions run only on macOS.
pub(super) fn app_opener(app: &str) -> Option<(String, Vec<String>)> {
    let app = app.trim();
    if app.is_empty() {
        return None;
    }
    let flag = if looks_like_bundle_id(app) {
        "-b"
    } else {
        "-a"
    };
    Some(("open".into(), vec![flag.into(), app.to_owned()]))
}

fn open_system_app(app: &str, label: Option<&str>) -> Result<(), String> {
    let app = app.trim();
    let display = label.filter(|l| !l.trim().is_empty()).unwrap_or(app);
    if Platform::current() != Platform::Macos {
        return Err("Workspace actions open apps on macOS.".into());
    }
    #[cfg(target_os = "macos")]
    if looks_like_bundle_id(app) {
        let installed = crate::workspace::check_apps(&[crate::runtime::action::AppId::BundleId {
            id: app.to_owned(),
        }]);
        if installed.first() == Some(&false) {
            return Err(format!("{display} isn’t installed."));
        }
    }
    let (program, args) = app_opener(app).ok_or_else(|| "Choose an app to open.".to_owned())?;
    SystemLauncher
        .spawn_detached(&program, &args)
        .map_err(|error| {
            if error == "open exited with code 1" {
                format!("{display} isn’t installed.")
            } else {
                error
            }
        })
}

fn open_system_url(url: &str) -> Result<(), String> {
    let url = url.trim();
    if !valid_workspace_url(url) {
        return Err("Enter an http://, https:// or mailto: URL.".into());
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
    /// Bumped when management pauses or stops, so a running batch stops
    /// before its next action.
    generation: u64,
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

    /// Drops any queued batch and stops a running one before its next action,
    /// e.g. when management pauses, turns off or quits. The action already
    /// running finishes within its own limit; the rest record nothing.
    pub(super) fn clear_queued(&self) {
        let mut slot = self.slot.lock().unwrap_or_else(|e| e.into_inner());
        slot.next = None;
        slot.generation = slot.generation.wrapping_add(1);
    }

    fn current(&self, generation: u64) -> bool {
        self.slot
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .generation
            == generation
    }

    /// Queues `batch` on the single-worker lane. Transitions arriving while a batch
    /// is running collapse so only the originally left Workspace's leave actions and
    /// the latest settled Workspace's enter actions run next. A transition with no
    /// actions still replaces the queued one's enter actions; a queued batch left
    /// with nothing to run is dropped.
    ///
    /// Returns whether the worker is running a batch.
    pub(super) fn enqueue(&self, batch: ActionBatch) -> bool {
        let mut slot = self.slot.lock().unwrap_or_else(|e| e.into_inner());
        slot.next = match slot.next.take() {
            Some(existing) => ActionBatch {
                from: existing.from,
                to: batch.to,
                leave: existing.leave,
                enter: batch.enter,
            },
            None => batch,
        }
        .into_runnable();
        if slot.busy || slot.next.is_none() {
            return slot.busy;
        }
        slot.busy = true;
        drop(slot);
        let runner = self.clone();
        std::thread::spawn(move || runner.work());
        true
    }

    fn work(&self) {
        loop {
            let next = {
                let mut slot = self.slot.lock().unwrap_or_else(|e| e.into_inner());
                slot.next.take().map(|batch| (batch, slot.generation))
            };
            let Some((batch, generation)) = next else {
                // Tell the manager first, then stop unless it queued another
                // batch meanwhile, so the lane is idle only once it knows.
                (self.executors.on_idle)();
                let mut slot = self.slot.lock().unwrap_or_else(|e| e.into_inner());
                if slot.next.is_none() {
                    slot.busy = false;
                    return;
                }
                continue;
            };
            for step in batch.leave.into_iter().chain(batch.enter) {
                if !self.current(generation) {
                    break;
                }
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    run_step(&step, &batch.from, &batch.to, &self.executors)
                }))
                .unwrap_or_else(|_| ActionResult {
                    ok: false,
                    message: "The action stopped unexpectedly.".into(),
                    at_ms: now_ms(),
                });
                self.results.record(
                    &step.workspace,
                    step.trigger,
                    step.index,
                    step.action,
                    result,
                );
                (self.executors.on_result)();
            }
        }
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
        tracker.observe("Code", true, t0, DEBOUNCE);
        assert!(tracker.settle_at().is_none());
        assert!(
            tracker
                .take_ready(t0 + Duration::from_secs(1), true)
                .is_none()
        );

        // Rapid chain: Code -> Notes -> Mail within 300 ms.
        tracker.observe("Notes", true, t0 + Duration::from_millis(10), DEBOUNCE);
        assert_eq!(tracker.settle_at(), Some(t0 + Duration::from_millis(310)));
        tracker.observe("Mail", true, t0 + Duration::from_millis(100), DEBOUNCE);
        assert_eq!(tracker.settle_at(), Some(t0 + Duration::from_millis(400)));
        // Another sample on Mail does not push out the settle deadline.
        tracker.observe("Mail", true, t0 + Duration::from_millis(250), DEBOUNCE);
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
        tracker.observe("Code", true, t0, DEBOUNCE);
        tracker.observe("Mail", true, t0 + Duration::from_millis(10), DEBOUNCE);
        tracker.observe("Code", true, t0 + Duration::from_millis(150), DEBOUNCE);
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
        tracker.observe("Code", true, t0, DEBOUNCE);
        tracker.observe("Mail", true, t0 + Duration::from_millis(10), DEBOUNCE);
        // Pausing cancels pending switch.
        tracker.observe("Mail", false, t0 + Duration::from_millis(100), DEBOUNCE);
        assert!(tracker.settle_at().is_none());
        assert!(
            tracker
                .take_ready(t0 + Duration::from_secs(1), false)
                .is_none()
        );
        // Resuming on Mail adopts Mail as baseline without firing Code->Mail.
        tracker.observe("Mail", true, t0 + Duration::from_millis(500), DEBOUNCE);
        assert!(tracker.settle_at().is_none());
        assert!(
            tracker
                .take_ready(t0 + Duration::from_secs(1), true)
                .is_none()
        );
        // Subsequent user switch runs normally.
        tracker.observe("Code", true, t0 + Duration::from_millis(600), DEBOUNCE);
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
            on_idle: Arc::new(|| {}),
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
        let batch = ActionBatch::build(&desks, "Code".into(), "Mail".into());
        assert!(runner.enqueue(batch));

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
    fn app_opener_opens_by_bundle_id_or_app_name() {
        assert_eq!(
            app_opener("com.spotify.client"),
            Some((
                "open".into(),
                vec!["-b".into(), "com.spotify.client".into()]
            ))
        );
        assert_eq!(
            app_opener(" Spotify "),
            Some(("open".into(), vec!["-a".into(), "Spotify".into()]))
        );
        assert_eq!(
            app_opener("Visual Studio Code.app"),
            Some((
                "open".into(),
                vec!["-a".into(), "Visual Studio Code.app".into()]
            ))
        );
        assert_eq!(app_opener(" "), None);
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

    /// Executors that report each action on a channel. A command named `slow`
    /// waits for `release` before it returns.
    fn gated(
        release: mpsc::Receiver<()>,
    ) -> (ActionExecutors, mpsc::Receiver<String>, mpsc::Receiver<()>) {
        let (tx, rx) = mpsc::channel::<String>();
        let (idle_tx, idle_rx) = mpsc::channel::<()>();
        let release = Mutex::new(release);
        let tx = Arc::new(Mutex::new(tx));
        let send = move |tx: &Arc<Mutex<mpsc::Sender<String>>>, line: String| {
            tx.lock().unwrap().send(line).unwrap();
        };
        let (t_cmd, t_bench, t_app, t_url) = (tx.clone(), tx.clone(), tx.clone(), tx);
        let idle_tx = Mutex::new(idle_tx);
        let executors = ActionExecutors {
            command: Arc::new(move |spec| {
                let CommandMode::Shell { script } = &spec.mode else {
                    unreachable!();
                };
                send(&t_cmd, format!("cmd:{script}"));
                if script == "slow" {
                    release.lock().unwrap().recv().unwrap();
                }
                Ok(RunOutcome::Exited {
                    code: Some(0),
                    stdout: String::new(),
                    stderr: String::new(),
                    truncated: false,
                })
            }),
            bench: Arc::new(move |name| {
                send(&t_bench, format!("bench:{name}"));
                Ok(())
            }),
            open_app: Arc::new(move |app, _| {
                send(&t_app, format!("app:{app}"));
                Ok(())
            }),
            open_url: Arc::new(move |url| {
                send(&t_url, format!("url:{url}"));
                Ok(())
            }),
            on_result: Arc::new(|| {}),
            on_idle: Arc::new(move || {
                let _ = idle_tx.lock().unwrap().send(());
            }),
        };
        (executors, rx, idle_rx)
    }

    fn command(script: &str) -> WorkspaceAction {
        WorkspaceAction::Command {
            command: script.into(),
        }
    }

    #[test]
    fn stopping_management_stops_a_running_batch_before_its_next_action() {
        let (release_tx, release_rx) = mpsc::channel();
        let (executors, ran, idle) = gated(release_rx);
        let results = ResultStore::default();
        let runner = ActionRunner::new(results.clone(), executors);
        let desks = vec![
            named("Code", vec![], vec![]),
            named(
                "Mail",
                vec![
                    command("slow"),
                    WorkspaceAction::App {
                        app: "com.spotify.client".into(),
                        label: None,
                    },
                    WorkspaceAction::Url {
                        url: "https://mail.example.com".into(),
                    },
                    WorkspaceAction::Bench {
                        bench: "Inbox zero".into(),
                    },
                ],
                vec![],
            ),
        ];
        assert!(runner.enqueue(ActionBatch::build(&desks, "Code".into(), "Mail".into())));
        assert_eq!(
            ran.recv_timeout(Duration::from_secs(5)).unwrap(),
            "cmd:slow"
        );
        runner.clear_queued();
        release_tx.send(()).unwrap();
        idle.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(ran.try_recv().is_err(), "no later action may run");
        let snap = results.snapshot_for(&desks);
        assert_eq!(snap["Mail"]["enter"][0]["ok"], true);
        assert_eq!(snap["Mail"]["enter"][1], Value::Null);
        assert_eq!(snap["Mail"]["enter"][3], Value::Null);

        // A batch queued after management resumes runs in full.
        assert!(runner.enqueue(ActionBatch::build(&desks, "Code".into(), "Mail".into())));
        assert_eq!(
            ran.recv_timeout(Duration::from_secs(5)).unwrap(),
            "cmd:slow"
        );
        release_tx.send(()).unwrap();
        let rest: Vec<_> = (0..3)
            .map(|_| ran.recv_timeout(Duration::from_secs(5)).unwrap())
            .collect();
        assert_eq!(
            rest,
            [
                "app:com.spotify.client",
                "url:https://mail.example.com",
                "bench:Inbox zero"
            ]
        );
    }

    #[test]
    fn a_settled_switch_without_actions_replaces_the_queued_one() {
        let (release_tx, release_rx) = mpsc::channel();
        let (executors, ran, idle) = gated(release_rx);
        let runner = ActionRunner::new(ResultStore::default(), executors);
        let desks = vec![
            named("Code", vec![command("slow")], vec![]),
            named("A", vec![], vec![command("leave-a")]),
            named("B", vec![command("enter-b")], vec![]),
            named("C", vec![], vec![]),
        ];
        // X -> Code runs `slow`, keeping the worker busy.
        assert!(runner.enqueue(ActionBatch::build(&desks, "X".into(), "Code".into())));
        assert_eq!(
            ran.recv_timeout(Duration::from_secs(5)).unwrap(),
            "cmd:slow"
        );
        // A -> B is queued behind it, then an empty B -> C replaces it.
        assert!(runner.enqueue(ActionBatch::build(&desks, "A".into(), "B".into())));
        assert!(runner.enqueue(ActionBatch::build(&desks, "B".into(), "C".into())));
        release_tx.send(()).unwrap();
        idle.recv_timeout(Duration::from_secs(5)).unwrap();
        let rest: Vec<_> = ran.try_iter().collect();
        assert_eq!(rest, ["cmd:leave-a"], "B's enter must not run");

        // Switching back to where the queue started runs nothing.
        assert!(runner.enqueue(ActionBatch::build(&desks, "X".into(), "Code".into())));
        assert_eq!(
            ran.recv_timeout(Duration::from_secs(5)).unwrap(),
            "cmd:slow"
        );
        assert!(runner.enqueue(ActionBatch::build(&desks, "A".into(), "B".into())));
        assert!(runner.enqueue(ActionBatch::build(&desks, "B".into(), "A".into())));
        release_tx.send(()).unwrap();
        idle.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(ran.try_recv().is_err());
        // The worker reports idle just before it marks the lane free.
        let deadline = Instant::now() + Duration::from_secs(5);
        while !runner.is_idle() {
            assert!(Instant::now() < deadline, "the lane never became idle");
            std::thread::sleep(Duration::from_millis(1));
        }

        // An idle lane doesn't start for a switch with nothing to run.
        assert!(!runner.enqueue(ActionBatch::build(&desks, "B".into(), "C".into())));
        assert!(runner.is_idle());
    }

    #[test]
    fn switches_while_actions_run_are_ignored_until_they_finish() {
        let t0 = Instant::now();
        let mut tracker = Tracker::default();
        tracker.observe("Code", true, t0, DEBOUNCE);
        tracker.begin_batch();
        // A command action switching Workspace, or an app moving focus, is ignored.
        tracker.observe("Mail", true, t0, DEBOUNCE);
        tracker.observe("Notes", true, t0, DEBOUNCE);
        assert!(tracker.settle_at().is_none());
        assert!(
            tracker
                .take_ready(t0 + Duration::from_secs(1), true)
                .is_none()
        );
        // A Bench an action started outlives the batch.
        tracker.begin_action_bench();
        tracker.end_batch("Notes", true);
        assert!(tracker.quiet());
        tracker.observe("Mail", true, t0, DEBOUNCE);
        assert!(tracker.settle_at().is_none());
        // Once it finishes, the Workspace in focus becomes the baseline.
        tracker.end_action_bench("Mail", true);
        assert!(!tracker.quiet());
        tracker.observe("Mail", true, t0, DEBOUNCE);
        assert!(tracker.settle_at().is_none());
        tracker.observe("Code", true, t0, DEBOUNCE);
        assert_eq!(
            tracker.take_ready(t0 + DEBOUNCE, true),
            Some(("Mail".into(), "Code".into()))
        );
        // Ending while paused leaves no baseline.
        tracker.begin_batch();
        tracker.end_batch("Code", false);
        tracker.observe("Mail", true, t0, DEBOUNCE);
        assert!(tracker.settle_at().is_none());
    }
}
