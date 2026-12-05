//! Per-login placement ownership and the versioned local command interface.

#[cfg(unix)]
mod command_log;
pub(crate) mod desk_config;
#[cfg(unix)]
mod desks;
pub(crate) mod editor;

pub use crate::tiling::rules::{PendingExclusionRelease, ReleaseState};

/// The setting in settings.toml naming the display each desk prefers, by
/// desk name.
pub const DESK_DISPLAYS: &str = "deskDisplays";

/// Why Workspace commands wait while an edit can be neither finished nor undone.
#[cfg(unix)]
const EDIT_PENDING: &str = "Nimble couldn't finish or undo a Workspace edit. Check that your Nimble folder can be written, then try again.";
/// How long Nimble's keys stay released for the app's key recorder.
#[cfg(unix)]
const RECORD_KEYS_FOR: std::time::Duration = std::time::Duration::from_secs(15);

/// Why nothing is placed while no usable tiling settings have been read.
#[cfg(unix)]
const TILING_UNREAD: &str =
    "Nimble won't place windows until tiling.toml is fixed, so no excluded app is moved.";

/// How long a blocked release of an excluded app's parked windows waits
/// before trying again on its own. A rule or display change, or **Try
/// again**, retries at once.
#[cfg(unix)]
const RELEASE_RETRY: std::time::Duration = std::time::Duration::from_secs(30);

/// What a blocked release saw, so it is retried only when that changes, when
/// asked, or after `RELEASE_RETRY`.
#[cfg(unix)]
#[derive(Clone, PartialEq)]
struct BlockedRelease {
    exclude: Vec<crate::tiling::AppRule>,
    displays: Value,
    retry_at: std::time::Instant,
}

/// Parked windows of excluded apps still waiting to return to view before
/// Nimble releases ownership of them.
pub(crate) fn pending_exclusion_releases() -> Vec<PendingExclusionRelease> {
    #[cfg(unix)]
    if let Some(manager) = MANAGER.get() {
        return manager
            .state
            .lock()
            .unwrap()
            .pending_exclusion_releases
            .clone();
    }
    Vec::new()
}

/// Asks the manager to read the app rules again now, so a rule changed in
/// the app applies within a second instead of at the next sample.
pub(crate) fn rules_changed() {
    #[cfg(unix)]
    if let Some(manager) = MANAGER.get() {
        manager.wake();
    }
}

/// The JSON Schema of the `desks` namespace, the same on every system.
pub fn desks_schema() -> schemars::Schema {
    schemars::schema_for!(desk_config::Config)
}

/// Whether `value` is a readable `desks` namespace.
pub fn check_desks(value: &serde_json::Value) -> Result<(), String> {
    desk_config::Config::parse(Some(value)).map(|_| ())
}
/// The configured workspace names in the order they appear in tiling.toml.
pub(crate) fn desk_names(value: Option<&serde_json::Value>) -> Result<Vec<String>, String> {
    Ok(desk_config::Config::parse(value)?
        .named
        .into_iter()
        .map(|desk| desk.name)
        .collect())
}

#[cfg(unix)]
mod actions;
#[cfg(unix)]
mod endpoint;
#[cfg(all(unix, any(test, target_os = "macos")))]
mod focus;
#[cfg(unix)]
mod hooks;
#[cfg(unix)]
mod install;
#[cfg(unix)]
mod shortcuts;

use crate::tiling::actions::Action;
#[cfg(unix)]
enum Event {
    Key(u32, bool),
    Command(Action, std::sync::mpsc::Sender<Result<(), String>>),
    Wake,
    #[cfg(target_os = "macos")]
    BarChanged,
}

#[cfg(unix)]
use crate::tiling::{
    FocusedWindowApp, Screen, Tiler,
    isolation::{Isolation, Topology},
};
#[cfg(unix)]
use serde_json::{Value, json};
#[cfg(unix)]
use std::sync::{Condvar, Mutex};

#[cfg(unix)]
#[derive(Clone, PartialEq)]
pub(crate) struct Observation {
    pub supported: bool,
    pub permission: bool,
    pub conflict: Option<String>,
    pub focused: Option<String>,
    pub displays: Value,
}

#[cfg(unix)]
struct State {
    observation: Observation,
    focused_window_app: Option<FocusedWindowApp>,
    requested: bool,
    quitting: bool,
    /// Tiling holds still while ownership is kept.
    paused: bool,
    tiling_config: crate::tiling::TilingConfig,
    /// No usable tiling settings have been read yet, so which apps are
    /// excluded is unknown and nothing is placed.
    tiling_unread: bool,
    desks: desks::Desks,
    actions: actions::Tracker,
    desk_error: Option<String>,
    workspace_edit_pending: bool,
    isolation: Isolation,
    isolation_reason: Option<String>,
    isolation_visibility: Option<String>,
    /// Displays skipped or hiding with a sliver, from the last admission.
    isolation_note: Option<String>,
    observed_topology: Option<Topology>,
    isolation_recovery_error: Option<String>,
    pending_exclusion_releases: Vec<PendingExclusionRelease>,
    blocked_release: Option<BlockedRelease>,
    recovery_error: Option<String>,
    login_management_reason: Option<String>,
    tiled: usize,
    tiling_error: Option<String>,
    shortcut_error: Option<String>,
    key_registration: command_log::Code,
    key_action_error: Option<String>,
    /// While a key is being recorded in the app, Nimble's keys stay released
    /// until then so the chord reaches the recorder.
    keys_held_until: Option<std::time::Instant>,
    recipes: usize,
    #[cfg(test)]
    recipe_starts: usize,
    revision: u64,
}

#[cfg(unix)]
impl State {
    fn ownership(&self) -> &'static str {
        if !self.observation.supported {
            "unsupported"
        } else if !self.requested || self.quitting {
            "disabled"
        } else if self.observation.conflict.is_some() {
            "conflict"
        } else if !self.observation.permission {
            "permissionRequired"
        } else if self.recipes > 0 {
            "workspaceRecipe"
        } else {
            "manager"
        }
    }

    /// Whether mandatory journal recovery or a blocked excluded-app release is pending.
    fn recovery_pending(&self) -> bool {
        self.isolation.needs_recovery() || !self.pending_exclusion_releases.is_empty()
    }

    /// Whether windows should be tiled this tick.
    fn tiling(&self) -> bool {
        self.ownership() == "manager"
            && !self.paused
            && !self.workspace_edit_pending
            && !self.tiling_unread
            && !self.recovery_pending()
    }

    /// Whether Nimble's keys should be registered at `now`.
    fn keys_active(&self, now: std::time::Instant) -> bool {
        self.tiling() && self.keys_held_until.is_none_or(|until| now >= until)
    }

    /// Which of Nimble's keys should be registered at `now`: none while a
    /// key is recorded, and only the keys that show Nimble while it manages
    /// no windows.
    #[cfg(unix)]
    fn key_scope(&self, now: std::time::Instant) -> shortcuts::Scope {
        if self.keys_held_until.is_some_and(|until| now < until) {
            shortcuts::Scope::Off
        } else if self.keys_active(now) {
            shortcuts::Scope::All
        } else {
            shortcuts::Scope::Nimble
        }
    }

    fn snapshot(&self) -> Value {
        let env = &self.observation;
        let mode = if self.recovery_pending() {
            "recoveryPending"
        } else if self.tiling() {
            "isolated"
        } else {
            "focus"
        };
        let workspaces = if env.supported {
            self.desks.snapshot(&crate::tiling::screens(&env.displays))
        } else {
            json!([])
        };
        let mut snapshot = json!({"version":1,"revision":self.revision,"host":"running",
            "capabilities":{"management":env.supported,"tiling":env.supported,"desks":env.supported,"workspaces":env.supported},
            "permission":if env.supported {Some(env.permission)} else {None},
            "enabled":self.requested,"ownership":self.ownership(),"conflict":env.conflict,
            "shortcutError":self.shortcut_error,"keyActionError":self.key_action_error,"paused":self.paused,"tiledWindows":self.tiled,"tilingError":self.tiling_error,
            "recoveryError":self.isolation_recovery_error.as_ref().or(self.recovery_error.as_ref()),
            "pendingExclusionReleases":self.pending_exclusion_releases,
            "deskMode":mode,"deskFallbackReason":self.isolation_reason,
            "workspaceMode":mode,"workspaceFallbackReason":self.isolation_reason,
            "focusedApp":env.focused,"deskError":self.desk_error,"workspaceError":self.desk_error,
            "desks":workspaces,"workspaces":workspaces,"displays":env.displays});
        // macOS can keep focus on the previous desk's window after an empty
        // desk is selected. Only suppress a window Nimble can identify.
        let app = self.focused_window_app.as_ref().filter(|app| {
            self.ownership() != "manager"
                || !app.window.is_some_and(|id| {
                    self.desks.belongs_to_other_desk(id)
                        || self.isolation.parked_frame(id).is_some()
                })
        });
        snapshot["focusedWindowAppName"] = json!(app.and_then(|app| app.name.as_deref()));
        snapshot["focusedWindowBundleId"] = json!(app.and_then(|app| app.bundle_id.as_deref()));
        if let Some(reason) = &self.login_management_reason {
            snapshot["loginManagementReason"] = json!(reason);
        }
        snapshot
    }
}

#[cfg(unix)]
type BenchRunner = Box<dyn Fn(&str, Option<&str>) -> Result<(), String> + Send + Sync>;

#[cfg(unix)]
type TilingReader = Box<dyn Fn() -> Result<crate::tiling::TilingConfig, String> + Send + Sync>;

#[cfg(unix)]
struct Manager {
    state: Mutex<State>,
    changed: Condvar,
    observe: Mutex<Box<dyn Fn() -> Observation + Send>>,
    read_desks: Box<dyn Fn() -> Result<desks::Config, String> + Send + Sync>,
    read_tiling: Option<TilingReader>,
    last_good_tiling: Option<TilingReader>,
    /// Whether tiling.toml has been read successfully this session.
    tiling_read: std::sync::atomic::AtomicBool,
    run_bench: BenchRunner,
    events: std::sync::OnceLock<std::sync::mpsc::Sender<Event>>,
    subscribers: std::sync::atomic::AtomicUsize,
    tiler: Mutex<crate::tiling::Tiler>,
    action_results: actions::ResultStore,
    action_runner: std::sync::OnceLock<actions::ActionRunner>,
    action_debounce: std::time::Duration,
    command_log: Option<command_log::Log>,
}

/// The admission note and the visibility reason, together when both exist.
#[cfg(unix)]
fn join_reasons(note: &Option<String>, visibility: &Option<String>) -> Option<String> {
    match (note, visibility) {
        (Some(note), Some(visibility)) => Some(format!("{note} {visibility}")),
        (note, visibility) => note.clone().or_else(|| visibility.clone()),
    }
}

#[cfg(unix)]
impl Manager {
    #[cfg(test)]
    fn new(observe: impl Fn() -> Observation + Send + 'static) -> Self {
        Self::with_config(
            observe,
            || Ok(desks::Config::legacy()),
            Box::new(TestDesktop),
        )
    }

    fn with_config(
        observe: impl Fn() -> Observation + Send + 'static,
        read_desks: impl Fn() -> Result<desks::Config, String> + Send + Sync + 'static,
        desktop: Box<dyn crate::tiling::Desktop>,
    ) -> Self {
        let observation = observe();
        let mut desks = desks::Desks::default();
        let desk_error = match read_desks() {
            Ok(config) => {
                desks.config = config;
                None
            }
            Err(error) => Some(error),
        };
        Self {
            state: Mutex::new(State {
                observation,
                focused_window_app: None,
                requested: false,
                quitting: false,
                paused: false,
                tiling_config: crate::tiling::TilingConfig::default(),
                tiling_unread: false,
                desks,
                actions: actions::Tracker::default(),
                desk_error,
                workspace_edit_pending: false,
                isolation: Isolation::default(),
                isolation_reason: None,
                isolation_visibility: Some(
                    "Waiting for a fresh Workspace visibility sample.".into(),
                ),
                isolation_note: None,
                observed_topology: None,
                isolation_recovery_error: None,
                pending_exclusion_releases: Vec::new(),
                blocked_release: None,
                recovery_error: None,
                login_management_reason: None,
                tiled: 0,
                tiling_error: None,
                shortcut_error: None,
                key_registration: command_log::Code::Idle,
                key_action_error: None,
                recipes: 0,
                #[cfg(test)]
                recipe_starts: 0,
                keys_held_until: None,
                revision: 0,
            }),
            changed: Condvar::new(),
            observe: Mutex::new(Box::new(observe)),
            read_desks: Box::new(read_desks),
            read_tiling: None,
            last_good_tiling: None,
            tiling_read: Default::default(),
            run_bench: Box::new(
                |_, _| Err("Bench actions are unavailable in this session.".into()),
            ),
            subscribers: Default::default(),
            events: Default::default(),
            tiler: Mutex::new(crate::tiling::Tiler::new(desktop)),
            action_results: actions::ResultStore::default(),
            action_runner: std::sync::OnceLock::new(),
            action_debounce: actions::DEBOUNCE,
            command_log: None,
        }
    }

    /// Starts the Workspace action runner. `run_action_bench` switches to a
    /// Bench and calls its `FnOnce` once that switch has really finished, even
    /// after it stops waiting, so the switch it causes runs no actions.
    fn init_action_runner(
        self: &std::sync::Arc<Self>,
        run_action_bench: impl Fn(&str, ActionBenchDone) -> Result<(), String> + Send + Sync + 'static,
    ) {
        self.init_action_runner_with(run_action_bench, actions::ActionExecutors::system);
    }

    fn init_action_runner_with(
        self: &std::sync::Arc<Self>,
        run_action_bench: impl Fn(&str, ActionBenchDone) -> Result<(), String> + Send + Sync + 'static,
        executors: impl FnOnce(
            actions::TargetRunner,
            actions::ResultCallback,
            actions::ResultCallback,
        ) -> actions::ActionExecutors,
    ) {
        let weak = std::sync::Arc::downgrade(self);
        let bench = std::sync::Arc::new(move |name: &str| {
            let guard = ActionBenchGuard::enter(&weak);
            run_action_bench(name, Box::new(move || drop(guard)))
        });
        let weak_notify = std::sync::Arc::downgrade(self);
        let on_result = std::sync::Arc::new(move || {
            if let Some(manager) = weak_notify.upgrade() {
                manager.update(|_| true);
            }
        });
        let weak_idle = std::sync::Arc::downgrade(self);
        let on_idle = std::sync::Arc::new(move || {
            if let Some(manager) = weak_idle.upgrade() {
                let mut state = manager.state.lock().unwrap();
                let (current, active) = (state.desks.focus().0.to_owned(), state.tiling());
                state.actions.end_batch(&current, active);
            }
        });
        let _ = self.action_runner.set(actions::ActionRunner::new(
            self.action_results.clone(),
            executors(bench, on_result, on_idle),
        ));
    }

    fn action_settle_at(&self) -> Option<std::time::Instant> {
        self.state.lock().unwrap().actions.settle_at()
    }

    /// Hands a settled switch's actions to the runner, or stops them once
    /// management is no longer tiling.
    fn poll_actions(&self, now: std::time::Instant) {
        let Some(runner) = self.action_runner.get() else {
            return;
        };
        let mut state = self.state.lock().unwrap();
        let active = state.tiling();
        if !active {
            state.actions.deactivate();
            drop(state);
            runner.clear_queued();
            return;
        }
        if let Some((from, to)) = state.actions.take_ready(now, active) {
            let batch = actions::ActionBatch::build(&state.desks.config.named, from, to);
            // Held with the state lock, so the worker can't end the batch
            // before the tracker hears it started.
            if runner.enqueue(batch) {
                state.actions.begin_batch();
            }
        }
    }

    fn with_tiling(
        mut self,
        read_tiling: impl Fn() -> Result<crate::tiling::TilingConfig, String> + Send + Sync + 'static,
    ) -> Self {
        self.read_tiling = Some(Box::new(read_tiling));
        self
    }

    /// Sets where a broken tiling.toml's last good copy comes from.
    fn with_last_good_tiling(
        mut self,
        last_good: impl Fn() -> Result<crate::tiling::TilingConfig, String> + Send + Sync + 'static,
    ) -> Self {
        self.last_good_tiling = Some(Box::new(last_good));
        self
    }

    /// Reads tiling.toml. A broken file falls back to its last good copy
    /// only until the file has been read once this session; after that the
    /// read fails, so callers keep the newer rules they already hold.
    fn read_tiling(&self) -> Option<Result<crate::tiling::TilingConfig, String>> {
        let read = self.read_tiling.as_ref()?;
        Some(
            read()
                .inspect(|_| self.mark_tiling_read())
                .or_else(|error| self.last_good_tiling().ok_or(error)),
        )
    }

    fn mark_tiling_read(&self) {
        self.tiling_read
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }

    /// The last good copy of tiling.toml, while nothing newer has been read.
    fn last_good_tiling(&self) -> Option<crate::tiling::TilingConfig> {
        if self.tiling_read.load(std::sync::atomic::Ordering::Relaxed) {
            return None;
        }
        self.last_good_tiling.as_ref()?().ok()
    }

    fn with_bench(
        mut self,
        run_bench: impl Fn(&str, Option<&str>) -> Result<(), String> + Send + Sync + 'static,
    ) -> Self {
        self.run_bench = Box::new(run_bench);
        self
    }

    /// Rereads the app rules so a command never acts on an older copy.
    /// Returns whether usable rules are loaded.
    fn reread_tiling(&self, state: &mut State) -> bool {
        if let Some(Ok(tiling)) = self.read_tiling() {
            state.tiling_config = tiling;
            state.tiling_unread = false;
        }
        !state.tiling_unread
    }

    /// Tries a blocked release of excluded apps' parked windows again now,
    /// for **Try again** in App rules. Still blocked comes back as an error.
    fn retry_exclusion_release(&self) -> Result<(), String> {
        let mut state = self.state.lock().unwrap();
        self.reread_tiling(&mut state);
        state.blocked_release = None;
        let screens = crate::tiling::screens(&state.observation.displays);
        let mut tiler = self.tiler.lock().unwrap();
        Self::check_isolation(&mut state, &mut tiler, &screens);
        drop(tiler);
        state.revision += 1;
        self.notify_changed();
        self.wake();
        if state.pending_exclusion_releases.is_empty() {
            Ok(())
        } else {
            Err(state
                .isolation_recovery_error
                .clone()
                .unwrap_or_else(|| "Some excluded windows are still parked.".into()))
        }
    }

    fn bench_command(&self, command: &str, target: Option<&str>) -> Result<(), String> {
        (self.run_bench)(command, target)
    }
    fn notify_changed(&self) {
        self.changed.notify_all();
        #[cfg(target_os = "macos")]
        if crate::bar::has_visible_panels()
            && let Some(tx) = self.events.get()
        {
            let _ = tx.send(Event::BarChanged);
        }
    }

    /// Each display's tiling area under `config`, where Nimble's main window
    /// is kept when it is shown.
    #[cfg(any(test, target_os = "macos"))]
    fn main_window_areas(
        &self,
        config: &crate::tiling::TilingConfig,
    ) -> Vec<crate::main_window::Area> {
        let state = self.state.lock().unwrap();
        crate::tiling::screens(&state.observation.displays)
            .into_iter()
            .map(|screen| crate::main_window::Area {
                id: screen.id.clone(),
                work_area: screen.work_area,
                tiling: config.tiling_area(&screen.id, &screen.name, screen.work_area),
                primary: screen.primary,
            })
            .collect()
    }

    #[cfg(target_os = "macos")]
    fn bar_workspaces(&self) -> crate::bar::Workspaces {
        let state = self.state.lock().unwrap();
        if state.ownership() != "manager" {
            return crate::bar::Workspaces::default();
        }
        let screens = crate::tiling::screens(&state.observation.displays);
        crate::bar::Workspaces {
            managing: true,
            rows: state.desks.bar_rows(&screens),
        }
    }

    #[cfg(target_os = "macos")]
    fn bar_overview(&self) -> crate::bar::overview::Overview {
        use crate::bar::overview::{Overview, OverviewDisplay, OverviewWorkspace};
        use crate::tiling::{actions::DeskCommand, rules::ShortcutValue};
        let state = self.state.lock().unwrap();
        if state.ownership() != "manager" {
            return Overview::default();
        }
        let screens = crate::tiling::screens(&state.observation.displays);
        let tiler = self.tiler.lock().unwrap();
        let config = &state.tiling_config;
        let mut keys = std::collections::BTreeMap::new();
        for (chord, binding) in &config.shortcuts.direct {
            if let ShortcutValue::Command(text) = binding
                && let Some(command) = DeskCommand::parse(text)
                && command.command == "desk-switch"
                && let Some(name) = command.desk
            {
                keys.entry(name).or_insert(chord);
            }
        }
        let mut displays = Vec::<OverviewDisplay>::new();
        for row in state.desks.bar_rows(&screens) {
            let screen = screens
                .iter()
                .find(|screen| Some(&screen.id) == row.display_id.as_ref());
            let display = match displays
                .iter()
                .position(|display| display.id == row.display_id)
            {
                Some(index) => &mut displays[index],
                None => {
                    displays.push(OverviewDisplay {
                        id: row.display_id,
                        name: screen
                            .map_or_else(|| "Unassigned".into(), |screen| screen.name.clone()),
                        workspaces: Vec::new(),
                    });
                    displays.last_mut().unwrap()
                }
            };
            display.workspaces.push(OverviewWorkspace {
                chord: keys.get(&row.name).map(|chord| (*chord).clone()),
                tiles: screen.map_or_else(Vec::new, |screen| {
                    tiler.overview_tiles(&row.name, screen, config)
                }),
                name: row.name,
                showing: row.showing,
                windows: row.windows,
            });
        }
        Overview { displays }
    }

    fn wake(&self) {
        if let Some(tx) = self.events.get() {
            let _ = tx.send(Event::Wake);
        }
    }

    fn management(&self, enable: bool) -> Result<(), String> {
        let mut state = self.state.lock().unwrap();
        if enable {
            if state.workspace_edit_pending {
                return Err(EDIT_PENDING.into());
            }
            if state.quitting {
                return Err("quitting".into());
            }
            if !state.observation.supported {
                return Err("unsupported".into());
            }
            if state.observation.conflict.is_some() {
                return Err("conflict".into());
            }
            if !state.observation.permission {
                return Err("permissionRequired".into());
            }
        }
        if state.requested != enable || (!enable && state.paused) {
            state.requested = enable;
            state.paused &= enable;
            if !enable {
                state.actions.deactivate();
                self.check_after_pause(&mut state);
            }
            state.revision += 1;
            self.notify_changed();
        }
        drop(state);
        if !enable && let Some(runner) = self.action_runner.get() {
            runner.clear_queued();
        }
        self.wake();
        Ok(())
    }

    /// Releases Nimble's keys while the app records one, for at most
    /// `RECORD_KEYS_FOR` in case the app never says it stopped.
    fn record_keys(&self, recording: bool) {
        self.state.lock().unwrap().keys_held_until =
            recording.then(|| std::time::Instant::now() + RECORD_KEYS_FOR);
        self.wake();
    }

    fn pause(&self, pause: bool) {
        let mut state = self.state.lock().unwrap();
        if state.paused != pause {
            state.paused = pause;
            if pause {
                state.actions.deactivate();
                self.check_after_pause(&mut state);
            }
            state.revision += 1;
            self.notify_changed();
        }
        drop(state);
        if pause && let Some(runner) = self.action_runner.get() {
            runner.clear_queued();
        }
        self.wake();
    }

    fn check_after_pause(&self, state: &mut State) {
        state.isolation.require_recovery();
        let screens = crate::tiling::screens(&state.observation.displays);
        Self::check_isolation(state, &mut self.tiler.lock().unwrap(), &screens);
    }

    /// Brings back parked windows belonging to newly excluded apps before
    /// releasing ownership of them. Unrelated parked windows stay parked.
    fn release_excluded_parked(
        state: &mut State,
        tiler: &mut Tiler,
        screens: &[Screen],
    ) -> Result<(), String> {
        let excluded_pending = state.isolation.pending_for_excluded(
            |bundle_id, app_name| state.tiling_config.excludes_macos(bundle_id, app_name),
            ReleaseState::Releasing,
            None,
        );
        if excluded_pending.is_empty() {
            state.blocked_release = None;
            if !state.pending_exclusion_releases.is_empty() && !state.isolation.needs_recovery() {
                // The rule was removed while a release was blocked.
                state.isolation_recovery_error = None;
            }
            state.pending_exclusion_releases.clear();
            return Ok(());
        }
        // A blocked release waits for a change, Try again or the back-off
        // instead of pulling at the window every tick.
        let seen = (
            state.tiling_config.exclude.clone(),
            state.observation.displays.clone(),
        );
        if let Some(blocked) = &state.blocked_release
            && (&blocked.exclude, &blocked.displays) == (&seen.0, &seen.1)
            && std::time::Instant::now() < blocked.retry_at
            && !state.pending_exclusion_releases.is_empty()
        {
            return Err(state
                .isolation_recovery_error
                .clone()
                .unwrap_or_else(|| "Some excluded windows are still parked.".into()));
        }
        // Callers only release while Nimble owns placement; these keep the
        // windows parked and say why if that ever changes.
        if !state.observation.permission {
            let reason = "Workspace recovery needs Accessibility permission.";
            state.pending_exclusion_releases = state.isolation.pending_for_excluded(
                |bundle_id, app_name| state.tiling_config.excludes_macos(bundle_id, app_name),
                ReleaseState::Blocked,
                Some(reason),
            );
            state.isolation_recovery_error = Some(reason.into());
            return Err(reason.into());
        }
        if state.observation.conflict.is_some() || state.recipes > 0 {
            let reason = "Workspace recovery is waiting for exclusive placement access.";
            state.pending_exclusion_releases = state.isolation.pending_for_excluded(
                |bundle_id, app_name| state.tiling_config.excludes_macos(bundle_id, app_name),
                ReleaseState::Blocked,
                Some(reason),
            );
            state.isolation_recovery_error = Some(reason.into());
            return Err(reason.into());
        }
        let tiling_config = state.tiling_config.clone();
        match state.isolation.release_excluded(
            tiler.desktop(),
            screens,
            state.observed_topology.as_ref(),
            |bundle_id, app_name| tiling_config.excludes_macos(bundle_id, app_name),
        ) {
            Ok(report) => {
                tiler.set_parked(&state.isolation);
                for id in report.released_ids {
                    tiler.release_window(screens, id);
                }
                state.pending_exclusion_releases.clear();
                state.blocked_release = None;
                if !state.isolation.needs_recovery() {
                    state.isolation_recovery_error = None;
                }
                Ok(())
            }
            Err((error, blocked)) => {
                tiler.set_parked(&state.isolation);
                state.blocked_release = Some(BlockedRelease {
                    exclude: seen.0,
                    displays: seen.1,
                    retry_at: std::time::Instant::now() + RELEASE_RETRY,
                });
                state.pending_exclusion_releases = blocked;
                state.isolation_recovery_error = Some(error.clone());
                Err(error)
            }
        }
    }

    /// Restore journalled windows only while no other process owns placement.
    /// Mandatory journal recovery is never suppressed by app exclusion rules.
    fn recover_isolation(
        state: &mut State,
        tiler: &mut Tiler,
        screens: &[Screen],
    ) -> Result<(), String> {
        // Recovery finds windows by identity, so an unfinished Workspace edit
        // never holds it back.
        let result = if !state.isolation.has_entries() {
            Ok(())
        } else if !state.observation.permission {
            Err("Workspace recovery needs Accessibility permission.".into())
        } else if state.observation.conflict.is_some() || state.recipes > 0 {
            Err("Workspace recovery is waiting for exclusive placement access.".into())
        } else {
            state.isolation_visibility =
                Some("Waiting for a fresh Workspace visibility sample.".into());
            state
                .isolation
                .recover(tiler.desktop(), screens, state.observed_topology.as_ref())
        };
        tiler.set_parked(&state.isolation);
        state.isolation_recovery_error = result.as_ref().err().cloned();
        let reason = state.isolation_recovery_error.as_deref();
        state.pending_exclusion_releases = state.isolation.pending_for_excluded(
            |bundle_id, app_name| state.tiling_config.excludes_macos(bundle_id, app_name),
            if reason.is_some() {
                ReleaseState::Blocked
            } else {
                ReleaseState::Releasing
            },
            reason,
        );
        if result.is_ok() {
            let excluded_ids: std::collections::BTreeSet<_> = tiler
                .observed
                .iter()
                .filter(|w| {
                    state
                        .tiling_config
                        .excludes_macos(w.bundle_id.as_deref(), &w.app_name)
                })
                .map(|w| w.id)
                .collect();
            for &id in &excluded_ids {
                tiler.release_window(screens, id);
            }
        }
        result
    }

    /// Recheck native bounds and give recovery priority over any normal moves.
    fn check_isolation(
        state: &mut State,
        tiler: &mut Tiler,
        screens: &[Screen],
    ) -> Option<Topology> {
        let active = state.ownership() == "manager" && !state.paused && state.desk_error.is_none();
        let topology = active.then(|| tiler.desktop().isolation_topology());
        state
            .isolation
            .check_topology(topology.as_ref().and_then(|result| result.as_ref().ok()));
        if !active {
            state.isolation.require_recovery();
        }
        if state.isolation.has_entries() && !state.isolation.needs_recovery() {
            let _ = Self::release_excluded_parked(state, tiler, screens);
        }
        if state.isolation.needs_recovery() {
            let _ = Self::recover_isolation(state, tiler, screens);
        }
        state.isolation_note = None;
        let (topology, reason) = if !state.pending_exclusion_releases.is_empty() {
            (None, state.isolation_recovery_error.clone())
        } else {
            match topology {
                Some(Ok(topology)) if state.observed_topology.as_ref() != Some(&topology) => (
                    None,
                    Some("Waiting for a fresh display arrangement.".into()),
                ),
                Some(Ok(topology)) => match state.isolation.admission(&topology, screens) {
                    Ok(note) if tiler.ready_for_isolation() => {
                        state.isolation_note = note;
                        (
                            Some(topology),
                            join_reasons(&state.isolation_note, &state.isolation_visibility),
                        )
                    }
                    Ok(_) => (
                        None,
                        Some("Waiting for the window manager's first placement sample.".into()),
                    ),
                    Err(reason) => (None, Some(reason)),
                },
                Some(Err(error)) => (None, Some(error)),
                None => (None, None),
            }
        };
        if topology.is_none() {
            state.isolation_visibility =
                Some("Waiting for a fresh Workspace visibility sample.".into());
        }
        state.isolation_reason = reason;
        topology
    }

    fn report_desk_visibility(
        state: &mut State,
        tiler: &mut Tiler,
        screens: &[Screen],
        topology: &Topology,
    ) {
        let mut view = state.desks.view(screens);
        view.members.retain(|id, _| !state.desks.is_excluded(*id));
        state.isolation_visibility = if !tiler.desktop().fresh_isolation_snapshot() {
            Some("The Workspace’s Accessibility sample is incomplete.".into())
        } else if let Some(reason) = state.isolation.skipped_reason(&view) {
            Some(reason)
        } else if state.isolation.visible_inactive_windows(
            topology,
            &view,
            &tiler.isolation_candidates(&state.tiling_config),
        ) {
            Some(
                "An inactive Workspace has a visible window. Switch to its Workspace to reconcile."
                    .into(),
            )
        } else {
            None
        };
        state.isolation_reason = join_reasons(&state.isolation_note, &state.isolation_visibility);
    }

    fn refresh(&self) {
        self.refresh_with(|state, tiler| {
            // While managing, the loop publishes new focus with desk selection.
            if state.ownership() != "manager" {
                return Self::sample_window_app(state, tiler);
            }
            false
        });
    }

    fn sample_window_app(state: &mut State, tiler: &mut Tiler) -> bool {
        let next = if state.observation.supported && state.observation.permission {
            tiler.desktop().focused_window_app()
        } else {
            None
        };
        let changed = next != state.focused_window_app;
        state.focused_window_app = next;
        changed
    }

    fn refresh_with(&self, after_refresh: impl FnOnce(&mut State, &mut Tiler) -> bool) {
        // Serialise desktop reads so an older sample cannot overwrite a newer one.
        let observe = self.observe.lock().unwrap();
        let config = (self.read_desks)();
        let tiling_update = self.read_tiling().and_then(Result::ok);
        let native_topology = || {
            self.tiler
                .lock()
                .unwrap()
                .desktop()
                .recovery_topology()
                .ok()
        };
        let before = native_topology();
        let next = observe();
        let observed_topology =
            before.filter(|topology| native_topology().as_ref() == Some(topology));
        self.update(|state| {
            let before_desk = state.desks.focus().0.to_owned();
            let mut changed = next != state.observation;
            let new_topology = next.displays != state.observation.displays;
            state.observation = next;
            state.observed_topology = observed_topology;
            if let Some(tiling) = tiling_update
                && (tiling != state.tiling_config || state.tiling_unread)
            {
                state.tiling_config = tiling;
                state.tiling_unread = false;
                changed = true;
            }
            match config {
                Ok(config) => {
                    // Reading settles an unfinished Workspace edit first, so
                    // a successful read means none is waiting.
                    let changed_config = config != state.desks.config
                        || state.desk_error.is_some()
                        || state.workspace_edit_pending;
                    state.workspace_edit_pending = false;
                    changed |= changed_config;
                    if changed_config {
                        state.isolation.reset_gate();
                    }
                    state.desks.replace_config(
                        config,
                        &crate::tiling::screens(&state.observation.displays),
                    );
                    state.desk_error = None;
                }
                Err(error) => {
                    changed |= state.desk_error.as_ref() != Some(&error);
                    state.desk_error = Some(error);
                }
            }
            let screens = crate::tiling::screens(&state.observation.displays);
            if new_topology {
                state.isolation.reset_gate();
                state.desks.reconcile_selection(&screens);
            }
            let after_desk = state.desks.focus().0.to_owned();
            if before_desk != after_desk {
                if state.tiling() {
                    state.actions.rebase(Some(&after_desk));
                } else {
                    state.actions.deactivate();
                }
            }
            let before = (
                state.isolation.needs_recovery(),
                state.isolation_reason.clone(),
                state.isolation_recovery_error.clone(),
                state.pending_exclusion_releases.clone(),
            );
            let mut tiler = self.tiler.lock().unwrap();
            Self::check_isolation(state, &mut tiler, &screens);
            changed |= after_refresh(state, &mut tiler);
            changed
                || before
                    != (
                        state.isolation.needs_recovery(),
                        state.isolation_reason.clone(),
                        state.isolation_recovery_error.clone(),
                        state.pending_exclusion_releases.clone(),
                    )
        });
    }
    /// Requests window management as Nimble starts, unless something makes
    /// placement unsafe. A launch from the login item also needs Start at
    /// login and the opt-in to resume management at login.
    #[cfg(any(test, target_os = "macos"))]
    fn manage_at_launch(
        &self,
        login_launch: bool,
        start_at_login: Result<bool, String>,
        opted_in: bool,
    ) {
        // Refresh also attempts journal recovery while placement is still off.
        self.refresh();
        self.update(|state| {
            let reason = match (login_launch, start_at_login) {
                (true, Err(error)) => Some(format!("Could not check Start at login: {error}")),
                (true, Ok(false)) => Some("Start at login is off.".into()),
                (true, Ok(true)) if !opted_in => {
                    Some("Resume window management at login is off.".into())
                }
                _ if state.recovery_pending() => Some("Workspace recovery was pending.".into()),
                _ if !state.observation.supported || !state.observation.permission => {
                    Some("Window management needs Accessibility permission.".into())
                }
                _ => {
                    if let Some(app) = &state.observation.conflict {
                        Some(format!("Another window manager was running: {app}."))
                    } else if state.recipes > 0 {
                        Some("A Bench was running.".into())
                    } else {
                        None
                    }
                }
            };
            if reason.is_none() {
                state.requested = true;
            }
            state.login_management_reason = reason;
            true
        });
    }

    fn recipe(&self, active: bool) {
        self.update(|state| {
            let idle = state.recipes == 0;
            if active {
                state.recipes += 1;
                #[cfg(test)]
                {
                    state.recipe_starts += 1;
                }
            } else {
                state.recipes = state.recipes.saturating_sub(1);
            }
            idle != (state.recipes == 0)
        });
    }

    fn desk_command(
        &self,
        command: &str,
        target: Option<&str>,
        no_wrap: bool,
    ) -> Result<(), String> {
        self.execute_desk_action(command, target, no_wrap, false, |_| Ok(None))
    }

    /// Bench sends share desk-send's transfer and rollback, without raising or
    /// focusing windows. A landing selection uses desk-switch's focus history.
    #[cfg(any(target_os = "macos", test))]
    fn desk_action(
        &self,
        command: &str,
        target: Option<&str>,
        bench: bool,
        identify: impl FnOnce(
            &mut crate::tiling::Tiler,
        ) -> Result<Option<crate::tiling::WindowId>, String>,
    ) -> Result<(), String> {
        self.execute_desk_action(command, target, false, bench, identify)
    }

    fn execute_desk_action(
        &self,
        command: &str,
        target: Option<&str>,
        no_wrap: bool,
        bench: bool,
        identify: impl FnOnce(
            &mut crate::tiling::Tiler,
        ) -> Result<Option<crate::tiling::WindowId>, String>,
    ) -> Result<(), String> {
        let mut state = self.state.lock().unwrap();
        if state.ownership() != "manager" {
            return Err(state.ownership().into());
        }
        if state.workspace_edit_pending {
            return Err(EDIT_PENDING.into());
        }
        if bench && state.paused {
            return Err("Window management is paused.".into());
        }
        let screens = crate::tiling::screens(&state.observation.displays);
        if !self.reread_tiling(&mut state) {
            return Err(TILING_UNREAD.into());
        }
        let mut tiler = self.tiler.lock().unwrap();
        state.isolation.retry_hiding();
        let topology = Self::check_isolation(&mut state, &mut tiler, &screens);
        if state.recovery_pending() {
            return Err("Restore the pending Workspace windows before changing Workspaces.".into());
        }
        let effective_config =
            effective(&state.tiling_config, &state.desks.config.overlay, &screens);
        let active_overlay = if state.tiling_config.excludes_macos(
            Some(&state.desks.config.overlay),
            &state.desks.config.overlay,
        ) {
            ""
        } else {
            &state.desks.config.overlay
        };
        tiler.set_overlay(active_overlay);
        for (id, desk) in tiler.take_reassigned() {
            state.desks.assign(id, &desk);
        }
        let sent = identify(&mut tiler)?;
        if sent.is_some_and(|id| state.isolation.parked_frame(id).is_some()) {
            return Err("Bring back the parked bench window before sending it.".into());
        }
        let mut desks = state.desks.clone();
        if let Err(error) = tiler.sample() {
            if topology.is_some() {
                state.isolation.decline(error.clone());
                state.isolation_reason = Some(error.clone());
                state.revision += 1;
                self.notify_changed();
            }
            return Err(error);
        }
        desks.prune(tiler.known_ids());
        desks.update_exclusions(&tiler.observed, &effective_config);
        let focused = tiler.focused();
        if bench && sent.is_some_and(|id| desks.is_excluded(id)) {
            return Err("Excluded · not positioned".into());
        }
        desks.observe_with_mode(&tiler.observed, focused, &screens, topology.is_some());
        let Some(switch) = desks.switch(
            command,
            target,
            no_wrap,
            &tiler.observed,
            sent.or(focused),
            &screens,
        )?
        else {
            return Ok(());
        };
        #[cfg(target_os = "macos")]
        let _layout_change = tiler.desktop().layout_change();
        let mut overlay_error = None;
        if let Some(topology) = &topology {
            let view = desks.view(&screens);
            let candidates = tiler.isolation_candidates(&effective_config);
            if sent.is_some_and(|id| !candidates.iter().any(|window| window.id == id)) {
                return Err(
                    "The bench window is ineligible for isolated Workspace placement.".into(),
                );
            }
            let unparked_transfers = tiler
                .observed
                .iter()
                .filter(|window| {
                    desks.is_excluded(window.id)
                        && switch.moves.iter().any(|movement| movement.id == window.id)
                })
                .cloned()
                .collect::<Vec<_>>();
            let result = state.isolation.switch(
                tiler.desktop(),
                crate::tiling::isolation::Switch {
                    selection_only: matches!(
                        command,
                        "desk-switch" | "desk-back" | "desk-next" | "desk-previous"
                    ),
                    topology: topology.clone(),
                    screens: &screens,
                    view: &view,
                    windows: &candidates,
                    display: &switch.display,
                    transfers: &switch.moves,
                    unparked_transfers: &unparked_transfers,
                },
            );
            tiler.set_parked(&state.isolation);
            if let Err(error) = result {
                state.isolation.decline(error.clone());
                state.isolation_reason = Some(error.clone());
                state.revision += 1;
                self.notify_changed();
                return Err(error);
            }
            let transferred = switch
                .moves
                .iter()
                .filter(|movement| {
                    state.isolation.parked_frame(movement.id).is_none()
                        && candidates.iter().any(|window| window.id == movement.id)
                        && view.members.contains_key(&movement.id)
                })
                .copied()
                .collect::<Vec<_>>();
            tiler.record_transfers(&transferred);
            // Move the sticky overlay across displays after the isolated
            // transaction commits, through the same read-back and transfer-recording
            // path focus-only mode uses, without parking or journalling it.
            let overlay_moves = switch
                .moves
                .iter()
                .filter(|movement| !view.members.contains_key(&movement.id))
                .copied()
                .collect::<Vec<_>>();
            if let Err(error) = tiler.place(&overlay_moves, &screens) {
                overlay_error = Some(match tiler.undo(&overlay_moves) {
                    Ok(()) => error,
                    Err(undo) => format!(
                        "{error} Could not undo the transfer: {undo} Choose Bring all windows back to retry recovery."
                    ),
                });
            }
        } else if let Err(error) = tiler.place(&switch.moves, &screens) {
            return match tiler.undo(&switch.moves) {
                Ok(()) => Err(error),
                Err(undo) => Err(format!(
                    "{error} Could not undo the transfer: {undo} Choose Bring all windows back to retry recovery."
                )),
            };
        }
        // Raising and focus are best effort. An app that declines focus never
        // undoes the switch, and wherever focus ends up is acknowledged so
        // the next tick does not select the old desk again.
        if sent.is_none() {
            tiler.raise(&switch.raise);
            if let Some(id) = switch.focus {
                let _ = tiler.focus(id);
            }
        }
        desks.acknowledge_focus(tiler.focused());
        // Tile the selected desk immediately. If an isolated move appears
        // unsettled in this read, recover before placing anything else.
        tiler.set_desks(desks.view(&screens));
        if state.tiling() {
            match tiler.retile(&screens, Some(&effective_config)) {
                Ok(()) => state.tiled = tiler.tiled(),
                Err(error) if topology.is_some() => {
                    tiler.set_desks(state.desks.view(&screens));
                    state.isolation.decline(error.clone());
                    state.isolation_reason = Some(error.clone());
                    state.revision += 1;
                    self.notify_changed();
                    return Err(error);
                }
                Err(_) => {}
            }
        }
        state.desks = desks;
        if let Some(topology) = &topology {
            Self::report_desk_visibility(&mut state, &mut tiler, &screens, topology);
        }
        for (id, desk) in tiler.take_reassigned() {
            state.desks.assign(id, &desk);
        }
        Self::sample_window_app(&mut state, &mut tiler);
        let current_desk = state.desks.focus().0.to_owned();
        let tiling = state.tiling();
        state.actions.observe(
            &current_desk,
            tiling,
            std::time::Instant::now(),
            self.action_debounce,
        );
        state.revision += 1;
        self.notify_changed();
        // Run the hooks for the new desk now, not at the next tick. A bench
        // sends many windows without changing focus, so the tick is enough.
        if !bench && let Some(tx) = self.events.get() {
            let _ = tx.send(Event::Wake);
        }
        overlay_error.map_or(Ok(()), Err)
    }

    /// The focus the hooks report, while this process manages windows.
    /// Reads only the last sample, so it never waits on an app.
    #[cfg(test)]
    fn hook_focus(&self) -> hooks::Sample {
        let state = self.state.lock().unwrap();
        let tiler = self.tiler.lock().unwrap();
        Self::hook_sample(&state, &tiler)
    }

    /// The hooks' view of `state`, read under the same locks as the tick
    /// that loaded the settings and desks it reports.
    fn hook_sample(state: &State, tiler: &Tiler) -> hooks::Sample {
        match state.ownership() {
            "manager" => {}
            "unsupported" | "disabled" => return hooks::Sample::Off,
            _ => return hooks::Sample::Yielded,
        }
        let (desk, window) = state.desks.focus();
        let bundle_id = state.observation.focused.clone();
        // Report the frontmost excluded app even if it has no eligible Workspace window.
        if let Some(excluded) = tiler.focused_excluded(&state.tiling_config) {
            return hooks::Sample::Focused(hooks::Focus {
                desk: desk.to_owned(),
                window: Some(excluded.id),
                app: excluded.app_name.clone(),
                bundle_id: excluded.bundle_id.clone().or(bundle_id).unwrap_or_default(),
            });
        }
        // The sampled app can be a tick old, so only trust it when the
        // tiler sees no focused window of its own.
        if let Some(focused_app) = state.focused_window_app.as_ref()
            && tiler.focused().is_none()
            && state.tiling_config.excludes_macos(
                focused_app.bundle_id.as_deref(),
                focused_app.name.as_deref().unwrap_or(""),
            )
        {
            return hooks::Sample::Focused(hooks::Focus {
                desk: desk.to_owned(),
                window: focused_app.window,
                app: focused_app.name.clone().unwrap_or_default(),
                bundle_id: focused_app
                    .bundle_id
                    .clone()
                    .or(bundle_id)
                    .unwrap_or_default(),
            });
        }
        // The focused window's app, else the frontmost app by its bundle ID.
        let app = tiler
            .observed
            .iter()
            .find(|w| Some(w.id) == window)
            .or_else(|| {
                tiler
                    .observed
                    .iter()
                    .find(|w| bundle_id.is_some() && w.bundle_id == bundle_id)
            });
        hooks::Sample::Focused(hooks::Focus {
            desk: desk.to_owned(),
            window,
            app: app.map(|w| w.app_name.clone()).unwrap_or_default(),
            bundle_id: app
                .and_then(|w| w.bundle_id.clone())
                .or(bundle_id)
                .unwrap_or_default(),
        })
    }

    /// Serialises a saved-frame placement with tiling and observes membership before the
    /// move, so a saved monitor does not implicitly become a desk-send.
    #[cfg(any(target_os = "macos", test))]
    fn bench_frame(
        &self,
        identify: impl FnOnce(&mut crate::tiling::Tiler) -> Result<crate::tiling::WindowId, String>,
        place: impl FnOnce() -> Result<(), String>,
    ) -> Result<(), String> {
        let mut state = self.state.lock().unwrap();
        if !self.reread_tiling(&mut state) {
            return Err(TILING_UNREAD.into());
        }
        let screens = crate::tiling::screens(&state.observation.displays);
        let mut tiler = self.tiler.lock().unwrap();
        for (id, desk) in tiler.take_reassigned() {
            state.desks.assign(id, &desk);
        }
        let topology = Self::check_isolation(&mut state, &mut tiler, &screens);
        if state.recovery_pending() {
            return Err(
                "Restore the pending Workspace windows before placing a bench window.".into(),
            );
        }
        let id = identify(&mut tiler);
        if state.isolation.has_entries()
            && id
                .as_ref()
                .map_or(true, |&id| state.isolation.parked_frame(id).is_some())
        {
            return Err(
                "Bring back the parked Workspace windows before using saved placement.".into(),
            );
        }
        let id = id.ok();
        if !screens.is_empty() && tiler.sample().is_ok() {
            let State {
                desks,
                tiling_config,
                ..
            } = &mut *state;
            desks.prune(tiler.known_ids());
            desks.update_exclusions(&tiler.observed, tiling_config);
            desks.observe_with_mode(
                &tiler.observed,
                tiler.focused(),
                &screens,
                topology.is_some(),
            );
        }
        if let Some(id) = id
            && tiler.observed.iter().any(|w| {
                w.id == id
                    && state
                        .tiling_config
                        .excludes_macos(w.bundle_id.as_deref(), &w.app_name)
            })
        {
            return Err("Excluded · not positioned".into());
        }
        let result = place();
        if let Some(id) = id {
            // Even a partially refused placement may have moved the window.
            tiler.acknowledge_placement(id);
        }
        state.revision += 1;
        self.notify_changed();
        result
    }

    /// Returns windows to their saved frames. `sweep` also gathers windows
    /// stranded off every display; without it, as on quit, a session that
    /// never placed a window has nothing to do and needs no permission.
    fn recover(&self, sweep: bool) -> Result<(), String> {
        let mut state = self.state.lock().unwrap();
        if !state.observation.supported {
            return Err("unsupported".into());
        }
        // Release ownership even on a partial failure. A later tick must not
        // tile the windows again while the person restores permission.
        state.requested = false;
        state.paused = false;
        state.actions.deactivate();
        if let Some(runner) = self.action_runner.get() {
            runner.clear_queued();
        }
        // Held with the state lock, so no tick or desk command can place a
        // window between this check and the restore.
        let mut tiler = self.tiler.lock().unwrap();
        let journalled = state.isolation.has_entries();
        let restrict_sweep = journalled || state.isolation.used();
        if !sweep && !tiler.has_placements() && !journalled {
            state.revision += 1;
            self.notify_changed();
            return Ok(());
        }
        let result = (|| {
            let rules_read = self.reread_tiling(&mut state);
            let screens = crate::tiling::screens(&state.observation.displays);
            state.isolation.require_recovery();
            Self::recover_isolation(&mut state, &mut tiler, &screens)?;
            if !state.observation.permission {
                return Err("Recovery needs Accessibility permission.".to_owned());
            }
            if state.recipes > 0 {
                return Err("A Bench is running.".into());
            }
            if state.observation.conflict.is_some() {
                return Err("Another window manager owns placement.".into());
            }
            let config = state.tiling_config.clone();
            tiler.set_overlay(&state.desks.config.overlay);
            // Without readable rules a sweep can't tell which apps are
            // excluded, so it only replays what Nimble itself moved.
            if sweep && !restrict_sweep && rules_read {
                tiler.collect_stranded(&screens, &config)?;
            }
            tiler.run(crate::tiling::Command::Restore, &screens, &config)?;
            Ok(())
        })();
        drop(tiler);
        if result.is_ok() {
            state.tiled = 0;
            state.tiling_error = None;
        }
        state.recovery_error = if state.isolation_recovery_error.is_none() {
            result.as_ref().err().cloned()
        } else {
            None
        };
        state.revision += 1;
        self.notify_changed();
        result
    }

    /// Stops placement and restores this session's frames on quit. A session
    /// that is unsupported or never placed a window has nothing to do.
    fn exit(&self) -> Result<(), String> {
        {
            let mut state = self.state.lock().unwrap();
            if !state.observation.supported {
                return Ok(());
            }
            // Released under the state lock, so no tick or desk command can
            // place a window after this check.
            state.quitting = true;
            state.requested = false;
            state.paused = false;
            state.actions.deactivate();
            if let Some(runner) = self.action_runner.get() {
                runner.clear_queued();
            }
            if !self.tiler.lock().unwrap().has_placements() && !state.isolation.has_entries() {
                return Ok(());
            }
        }
        // Polling stops once placement is disabled, so read today's displays
        // and permission instead of trusting the last sample.
        self.refresh();
        self.recover(false)
    }

    /// Refresh desktop state and reconcile desk focus before waking subscribers.
    fn tick(
        &self,
        refresh: bool,
        config: &mut crate::tiling::TilingConfig,
        settings: impl FnOnce() -> Result<crate::tiling::TilingConfig, String>,
    ) -> hooks::Sample {
        let mut sample = hooks::Sample::Off;
        let debounce = self.action_debounce;
        let settings = || settings().inspect(|_| self.mark_tiling_read());
        let fallback = || self.last_good_tiling();
        let tile = |state: &mut State, tiler: &mut Tiler| {
            let (next, changed) =
                Self::tile_state(state, tiler, config, settings, fallback, debounce);
            sample = next;
            (refresh && Self::sample_window_app(state, tiler)) || changed
        };
        if refresh {
            self.refresh_with(tile);
        } else {
            self.update(|state| tile(state, &mut self.tiler.lock().unwrap()));
        }
        sample
    }

    #[cfg(test)]
    fn tile(
        &self,
        config: &mut crate::tiling::TilingConfig,
        settings: impl FnOnce() -> Result<crate::tiling::TilingConfig, String>,
    ) -> hooks::Sample {
        self.tick(false, config, settings)
    }

    /// Track membership and reread settings while Nimble owns placement,
    /// including while paused. Invalid settings keep the previous config.
    fn tile_state(
        state: &mut State,
        tiler: &mut Tiler,
        config: &mut crate::tiling::TilingConfig,
        settings: impl FnOnce() -> Result<crate::tiling::TilingConfig, String>,
        fallback: impl FnOnce() -> Option<crate::tiling::TilingConfig>,
        action_debounce: std::time::Duration,
    ) -> (hooks::Sample, bool) {
        use crate::tiling::{Command, screens};
        let mut error = None;
        if state.ownership() == "manager" {
            let mut apply = |state: &mut State, next: crate::tiling::TilingConfig| {
                // Hooks never move a window, and exclude rule additions use
                // targeted parked-window release without unparking unrelated
                // apps. Other layout edits reset the isolation gate.
                let mut layout = config.clone();
                layout.hooks = next.hooks.clone();
                layout.exclude = next.exclude.clone();
                layout.problems = next.problems.clone();
                if layout != next {
                    state.isolation.reset_gate();
                }
                *config = next;
                state.tiling_config = config.clone();
                state.tiling_unread = false;
            };
            match settings() {
                Ok(next) => apply(state, next),
                // A broken tiling.toml keeps the rules already read this
                // session, which may be newer than the loop's copy. Before
                // any read it falls back to its last good copy, so its
                // exclusions still hold; with none, nothing is placed.
                Err(failure) => match fallback() {
                    Some(last_good) => {
                        apply(state, last_good);
                        error = Some(format!(
                            "{failure} Nimble is using the last good copy until it's fixed."
                        ));
                    }
                    None if state.tiling_unread => {
                        error = Some(format!("{failure} {TILING_UNREAD}"))
                    }
                    None => {
                        let held = state.tiling_config.clone();
                        apply(state, held);
                        error = Some(failure);
                    }
                },
            }
        }
        let screens = screens(&state.observation.displays);
        let before = (
            state.tiled,
            state.tiling_error.clone(),
            state.desks.snapshot(&screens),
            state.isolation.needs_recovery(),
            state.isolation_reason.clone(),
            state.isolation_recovery_error.clone(),
            state.pending_exclusion_releases.clone(),
        );
        let topology = Self::check_isolation(state, tiler, &screens);
        let overlay = if state.tiling_config.excludes_macos(
            Some(&state.desks.config.overlay),
            &state.desks.config.overlay,
        ) {
            ""
        } else {
            &state.desks.config.overlay
        };
        tiler.set_overlay(overlay);
        tiler.set_desks(state.desks.view(&screens));
        let config = effective(config, overlay, &screens);
        let command = Command::Tick {
            active: state.tiling(),
        };
        let result = tiler.run(command, &screens, &config).and_then(|tiled| {
            if state.ownership() == "manager" && !state.recovery_pending() && !state.tiling_unread {
                if state.paused {
                    let _ = tiler.sample()?;
                }
                state.desks.prune(tiler.known_ids());
                state.desks.update_exclusions(&tiler.observed, &config);
                // New windows may already have focus while their read frame
                // is still on the display their app chose for them.
                for (id, desk) in tiler.take_reassigned() {
                    state.desks.assign(id, &desk);
                }
                state.desks.observe_with_mode(
                    &tiler.observed,
                    tiler.focused(),
                    &screens,
                    topology.is_some(),
                );
                if !state.paused {
                    let mut moves = state
                        .desks
                        .follow(&screens, &tiler.managed_observed(&config));
                    // A window this tick already tiled on its desk's
                    // display needs no second move there.
                    moves.retain(|m| {
                        !tiler.just_tiled(m.id) && state.isolation.parked_frame(m.id).is_none()
                    });
                    tiler.place(&moves, &screens)?;
                }
                if let Some(topology) = &topology {
                    Self::report_desk_visibility(state, tiler, &screens, topology);
                }
            }
            Ok(tiled)
        });
        match result {
            Ok(tiled) => state.tiled = tiled,
            Err(e) => {
                if state.isolation.has_entries() && !state.isolation.needs_recovery() {
                    state.isolation.decline(e.clone());
                    state.isolation_reason = Some(e.clone());
                }
                error = Some(e);
            }
        }
        state.tiling_error = error;
        let changed = before
            != (
                state.tiled,
                state.tiling_error.clone(),
                state.desks.snapshot(&screens),
                state.isolation.needs_recovery(),
                state.isolation_reason.clone(),
                state.isolation_recovery_error.clone(),
                state.pending_exclusion_releases.clone(),
            );
        let current_desk = state.desks.focus().0.to_owned();
        let tiling = state.tiling();
        state.actions.observe(
            &current_desk,
            tiling,
            std::time::Instant::now(),
            action_debounce,
        );
        (Self::hook_sample(state, tiler), changed)
    }

    fn window_action(
        &self,
        action: Action,
        config: &crate::tiling::TilingConfig,
    ) -> Result<(), String> {
        // Rules may have changed since the loop last read them, and a
        // window released by a newer exclusion must never be tiled again.
        let fresh = self.read_tiling().and_then(Result::ok);
        let config = fresh.as_ref().unwrap_or(config);
        let mut state = self.state.lock().unwrap();
        if !state.tiling() {
            return Err("Enable and resume the window manager first.".into());
        }
        state.tiling_config = config.clone();
        let displays = crate::tiling::screens(&state.observation.displays);
        let overlay = if config.excludes_macos(
            Some(&state.desks.config.overlay),
            &state.desks.config.overlay,
        ) {
            String::new()
        } else {
            state.desks.config.overlay.clone()
        };
        let view = state.desks.view(&displays);
        let mut tiler = self.tiler.lock().unwrap();
        tiler.set_overlay(&overlay);
        tiler.set_desks(view);
        let result = tiler.action(action, &displays, &effective(config, &overlay, &displays));
        if result.is_ok() {
            state.tiled = tiler.tiled();
            for (id, desk) in tiler.take_reassigned() {
                state.desks.assign(id, &desk);
            }
            state.revision += 1;
            self.notify_changed();
        }
        result
    }

    fn update(&self, change: impl FnOnce(&mut State) -> bool) {
        let mut state = self.state.lock().unwrap();
        if change(&mut state) {
            state.revision += 1;
            self.notify_changed();
        }
    }
}

/// Called once a Bench switch started by a Workspace action has finished.
#[cfg(unix)]
type ActionBenchDone = Box<dyn FnOnce() + Send>;

/// Keeps Workspace actions quiet while a Bench switch an action started runs.
#[cfg(unix)]
struct ActionBenchGuard {
    manager: std::sync::Weak<Manager>,
}

#[cfg(unix)]
impl ActionBenchGuard {
    fn enter(manager: &std::sync::Weak<Manager>) -> Self {
        if let Some(manager) = manager.upgrade() {
            manager.state.lock().unwrap().actions.begin_action_bench();
        }
        Self {
            manager: manager.clone(),
        }
    }
}

#[cfg(unix)]
impl Drop for ActionBenchGuard {
    fn drop(&mut self) {
        if let Some(manager) = self.manager.upgrade() {
            let mut state = manager.state.lock().unwrap();
            let (current, active) = (state.desks.focus().0.to_owned(), state.tiling());
            state.actions.end_action_bench(&current, active);
        }
    }
}

#[cfg(all(unix, test))]
struct TestDesktop;

#[cfg(all(unix, test))]
impl crate::tiling::Desktop for TestDesktop {
    fn windows(&mut self) -> Result<Vec<crate::tiling::Observed>, String> {
        Err("Tiling is unsupported in this session.".into())
    }

    fn apply(&mut self, _: &[crate::tiling::Move]) {}
}

/// The tiling settings with the configured desk overlay always floating, and
/// display rules that name part of a display's name given its full name.
#[cfg(unix)]
fn effective(
    config: &crate::tiling::TilingConfig,
    overlay: &str,
    screens: &[crate::tiling::Screen],
) -> crate::tiling::TilingConfig {
    let names: Vec<&str> = screens.iter().map(|s| s.name.as_str()).collect();
    let mut config = config.clone().with_display_names(&names);
    if !overlay.is_empty() && !config.excludes_macos(Some(overlay), overlay) {
        config.float.push(crate::tiling::rules::AppRule {
            platform: Some(crate::runtime::action::Platform::Macos),
            app_name: Some(overlay.to_owned()),
            bundle_id: Some(overlay.to_owned()),
            ..Default::default()
        });
    }
    config
}

#[cfg(unix)]
static MANAGER: std::sync::OnceLock<std::sync::Arc<Manager>> = std::sync::OnceLock::new();

// A recipe can start before the manager worker finishes its initial desktop
// sample. Carry those reservations into the new state before it can place.
#[cfg(unix)]
static EARLY_RECIPES: Mutex<usize> = Mutex::new(0);

pub(crate) fn start(app: tauri::AppHandle, args: &[String]) {
    #[cfg(target_os = "macos")]
    let marked_for_login = crate::background::has_login_item_marker(args);
    #[cfg(not(target_os = "macos"))]
    let _ = args;
    #[cfg(unix)]
    std::thread::spawn(move || {
        #[cfg(target_os = "macos")]
        let login_launch = marked_for_login && crate::background::is_login_item_process(&app);
        let config_app = app.clone();
        let settings_app = app.clone();
        let settings = move || {
            use tauri::Manager as _;
            let store = settings_app.state::<crate::runtime::RuntimeState>().store();
            // Polled every second, so read only tiling.toml, without
            // refreshing the backup.
            let tiling = store
                .peek_namespace("tiling")
                .map_err(|error| error.to_string())?;
            crate::tiling::TilingConfig::from_namespace(tiling.as_ref())
        };
        let read_desks = move || {
            use tauri::Manager as _;
            let store = config_app.state::<crate::runtime::RuntimeState>().store();
            let value = store.peek_namespace("desks").map_err(|e| e.to_string())?;
            let runtime = config_app.state::<crate::runtime::RuntimeState>();
            let value = runtime.desks(&store, value);
            let displays = runtime.setting(DESK_DISPLAYS);
            Ok(desks::Config::parse(value.as_ref())?.with_displays(displays.as_ref()))
        };
        let read_tiling_app = app.clone();
        // tiling.toml as it is now, without writing its last good copy.
        let read_tiling = move || {
            use tauri::Manager as _;
            let store = read_tiling_app
                .state::<crate::runtime::RuntimeState>()
                .store();
            let tiling = store
                .peek_namespace("tiling")
                .map_err(|error| error.to_string())?;
            crate::tiling::TilingConfig::from_namespace(tiling.as_ref())
        };
        let last_good_app = app.clone();
        // The last good copy of a broken tiling.toml, without writing it.
        let last_good_tiling = move || {
            use tauri::Manager as _;
            let store = last_good_app
                .state::<crate::runtime::RuntimeState>()
                .store();
            let tiling = store
                .read_namespace("tiling")
                .map_err(|error| error.to_string())?;
            crate::tiling::TilingConfig::from_namespace(tiling.as_ref())
        };
        let observe_app = app.clone();
        let observe = move || crate::workspace::manager_observation(&observe_app);
        let bench_app = app.clone();
        let run_bench = move |command: &str, target: Option<&str>| {
            crate::workspace::run_cli(&bench_app, command, target)
        };
        let mut manager =
            Manager::with_config(observe, read_desks, crate::tiling::system_desktop(&app))
                .with_tiling(read_tiling)
                .with_last_good_tiling(last_good_tiling)
                .with_bench(run_bench);
        {
            use tauri::Manager as _;
            let folder = app.state::<crate::runtime::RuntimeState>().logs_folder();
            manager.command_log = Some(command_log::Log::new(
                folder,
                crate::app_version(app.package_info()),
            ));
        }
        #[cfg(target_os = "macos")]
        {
            use tauri::Manager as _;
            let runtime = app.state::<crate::runtime::RuntimeState>();
            let path = runtime.workspace_data().join("desk-recovery.json");
            let mut state = manager.state.lock().unwrap();
            state.workspace_edit_pending = runtime.store().has_workspace_edit();
            // Nothing is placed until the app rules have been read once.
            state.tiling_unread = true;
            state.isolation = Isolation::open(Ok(path));
        }
        {
            use tauri::Manager as _;
            let mut state = manager.state.lock().unwrap();
            if state.desk_error.is_some() {
                let runtime = app.state::<crate::runtime::RuntimeState>();
                let store = runtime.store();
                if let Ok(value) = store.read_namespace("desks")
                    && let Ok(config) = desks::Config::parse(runtime.desks(&store, value).as_ref())
                {
                    let displays = runtime.setting(DESK_DISPLAYS);
                    state.desks.config = config.with_displays(displays.as_ref());
                }
            }
        }
        let manager = {
            let early_recipes = EARLY_RECIPES.lock().unwrap();
            manager.state.lock().unwrap().recipes = *early_recipes;
            MANAGER.get_or_init(|| std::sync::Arc::new(manager)).clone()
        };
        let action_bench_app = app.clone();
        manager.init_action_runner(move |name: &str, done| {
            crate::workspace::switch_from_workspace_action(&action_bench_app, name, done)
        });
        let (tx, rx) = std::sync::mpsc::channel();
        if manager.events.set(tx.clone()).is_err() {
            return;
        }
        #[cfg(target_os = "macos")]
        {
            let watched = manager.clone();
            // A busy manager is managing windows, so keep watching then.
            focus::watch(tx.clone(), move || {
                watched
                    .subscribers
                    .load(std::sync::atomic::Ordering::Relaxed)
                    > 0
                    || watched
                        .state
                        .try_lock()
                        .map_or(true, |state| state.requested)
            });
        }
        #[cfg(target_os = "macos")]
        {
            crate::dropzone::install(app.clone());
            let watched = manager.clone();
            // Only while Nimble places windows; a busy manager is.
            crate::tiling::watch::start(move || {
                watched
                    .state
                    .try_lock()
                    .map_or(true, |state| state.tiling())
            });
        }
        #[cfg(target_os = "macos")]
        let login_item = crate::background::prepare_login_item(&app);
        #[cfg(target_os = "macos")]
        if let Err(error) = &login_item {
            eprintln!("Nimble could not prepare its login item: {error}");
        }
        let initialise = || {
            #[cfg(target_os = "macos")]
            {
                use tauri::Manager as _;
                let runtime = app.state::<crate::runtime::RuntimeState>();
                manager.manage_at_launch(
                    login_launch,
                    login_item,
                    crate::background::resume_window_management_at_login(runtime.data_folder()),
                );
            }
        };
        if let Err(error) = endpoint::host(manager.clone(), initialise) {
            eprintln!("Nimble CLI unavailable: {error}");
            return;
        }
        run_loop(&app, &manager, settings, tx, rx);
    });
    #[cfg(not(unix))]
    let _ = app;
}

#[cfg(unix)]
struct KeyLoop<'a, R> {
    registrar: &'a R,
    tx: &'a std::sync::mpsc::Sender<Event>,
    keys: shortcuts::Shortcuts,
    /// Direct-key sync cannot tell whether temporary service keys would register.
    service_error: Option<String>,
}

#[cfg(unix)]
impl<R: shortcuts::Registrar> KeyLoop<'_, R> {
    fn sync(
        &mut self,
        manager: &Manager,
        config: &crate::tiling::TilingConfig,
        scope: shortcuts::Scope,
    ) -> Result<(), String> {
        let active = scope == shortcuts::Scope::All;
        let service = active && self.keys.in_service();
        let result = self.keys.sync(
            self.registrar,
            self.tx,
            &config.shortcuts,
            scope,
            std::time::Instant::now(),
        );
        let error = match &result {
            Ok(refused) => refused.clone(),
            Err(error) => Some(error.clone()),
        };
        if service {
            self.service_error = error.clone();
        }
        let error = match (&self.service_error, error) {
            (Some(service), Some(error)) if active && service != &error => {
                Some(format!("{error} {service}"))
            }
            (Some(service), None) if active => Some(service.clone()),
            (_, error) => error,
        };
        use command_log::Code;
        let registration = match (error.is_some(), self.keys.has_registered()) {
            (true, false) => Code::Failed,
            (true, true) => Code::Partial,
            (false, true) => Code::Registered,
            (false, false) => Code::Idle,
        };
        manager.update(|state| {
            if state.shortcut_error == error {
                return false;
            }
            state.shortcut_error = error;
            true
        });
        manager.key_registration(registration);
        result.map(|_| ())
    }

    fn window_binding(
        &mut self,
        manager: &Manager,
        action: Action,
        config: &mut crate::tiling::TilingConfig,
        settings: impl FnOnce() -> Result<crate::tiling::TilingConfig, String>,
    ) -> Result<(), String> {
        if !matches!(action, Action::Reload | Action::Service) {
            return manager.window_action(action, config);
        }
        if !manager.state.lock().unwrap().tiling() {
            return Err("Enable and resume the window manager first.".into());
        }
        match action {
            Action::Reload => {
                let next = settings()?;
                self.keys.cancel();
                let result = self.sync(manager, &next, shortcuts::Scope::All);
                if result.is_ok() {
                    *config = next;
                } else {
                    // Keep retrying the failed bindings until the next settings read,
                    // rather than briefly reporting success from the old bindings.
                    config.shortcuts = next.shortcuts;
                }
                result
            }
            Action::Service => {
                self.keys.service();
                let result = self.sync(manager, config, shortcuts::Scope::All);
                if result.is_err() {
                    self.keys.cancel();
                }
                result
            }
            _ => unreachable!(),
        }
    }
}

#[cfg(unix)]
impl Manager {
    fn key_desk_action(&self, desk: &crate::tiling::actions::DeskCommand) -> Result<(), String> {
        if !self.state.lock().unwrap().tiling() {
            return Err("Enable and resume the window manager first.".into());
        }
        self.desk_command(desk.command, desk.desk.as_deref(), desk.no_wrap)
    }

    fn log_command(
        &self,
        source: command_log::Source,
        verb: command_log::Verb,
        result: command_log::Code,
    ) {
        if let Some(log) = &self.command_log {
            log.record(source, verb, result);
        }
    }

    fn log_outcome(
        &self,
        source: command_log::Source,
        verb: command_log::Verb,
        result: &Result<(), String>,
    ) {
        let code = if result.is_ok() {
            command_log::Code::Ok
        } else {
            command_log::Code::Refused
        };
        self.log_command(source, verb, code);
    }

    fn key_registration(&self, code: command_log::Code) {
        let previous = {
            let mut state = self.state.lock().unwrap();
            std::mem::replace(&mut state.key_registration, code)
        };
        if previous != code {
            self.log_command(
                command_log::Source::Manager,
                command_log::Verb::KeyRegistration,
                code,
            );
        }
    }

    fn complete_desk_key(&self, desk: &crate::tiling::actions::DeskCommand) {
        let result = self.key_desk_action(desk);
        if let Some(verb) = command_log::Verb::from_cli(desk.command) {
            self.log_outcome(command_log::Source::Keyboard, verb, &result);
        }
        self.complete_command(result, None);
    }

    fn complete_window_command(
        &self,
        action: Action,
        result: Result<(), String>,
        response: Option<std::sync::mpsc::Sender<Result<(), String>>>,
    ) {
        // The endpoint records CLI outcomes, including commands that never queued.
        if response.is_none() {
            self.log_outcome(command_log::Source::Keyboard, action.into(), &result);
        }
        self.complete_command(result, response);
    }

    fn complete_command(
        &self,
        result: Result<(), String>,
        response: Option<std::sync::mpsc::Sender<Result<(), String>>>,
    ) {
        if let Some(response) = response {
            let _ = response.send(result);
            return;
        }
        let error = result.err();
        self.update(|state| {
            if state.key_action_error == error {
                return false;
            }
            state.key_action_error = error;
            true
        });
    }
}

#[cfg(unix)]
fn run_loop(
    app: &tauri::AppHandle,
    manager: &Manager,
    settings: impl Fn() -> Result<crate::tiling::TilingConfig, String>,
    tx: std::sync::mpsc::Sender<Event>,
    rx: std::sync::mpsc::Receiver<Event>,
) {
    use crate::tiling::TilingConfig;
    use std::time::{Duration, Instant};
    let mut config = TilingConfig::default();
    let mut key_loop = KeyLoop {
        registrar: app,
        tx: &tx,
        keys: shortcuts::Shortcuts::default(),
        service_error: None,
    };
    let mut hooks = hooks::Hooks::default();
    let mut tick = Instant::now();
    #[cfg(target_os = "macos")]
    let mut bar_workspaces = None;
    #[cfg(target_os = "macos")]
    let mut bar_overview = None;
    #[cfg(target_os = "macos")]
    let mut awake_chord = None;
    loop {
        let now = Instant::now();
        if now >= tick {
            let refresh = manager
                .subscribers
                .load(std::sync::atomic::Ordering::Relaxed)
                > 0
                || {
                    let state = manager.state.lock().unwrap();
                    state.requested || state.isolation.has_entries()
                };
            let sample = manager.tick(refresh, &mut config, &settings);
            hooks.sample(sample, &config.hooks);
            // Keep Nimble's window inside the tiling area as the bar or gaps change.
            #[cfg(target_os = "macos")]
            {
                let areas = manager.main_window_areas(&config);
                // Capsules line up with the windows' left and right edges.
                crate::bar::publish_window_edges(
                    app,
                    areas
                        .iter()
                        .map(|area| {
                            (
                                area.id.clone(),
                                (area.tiling.x, area.tiling.x + area.tiling.width),
                            )
                        })
                        .collect(),
                );
                // The window may show after the first areas arrive, so its
                // first placement is retried until it happens.
                if crate::main_window::publish(areas) || crate::main_window::awaits_placement() {
                    crate::main_window::place(app);
                }
            }
            tick = Instant::now() + Duration::from_secs(1);
        }
        #[cfg(target_os = "macos")]
        if crate::bar::has_visible_panels() {
            let next = manager.bar_workspaces();
            if bar_workspaces.as_ref() != Some(&next) {
                crate::bar::publish(app, next.clone());
                bar_workspaces = Some(next);
            }
        } else {
            bar_workspaces = None;
        }
        #[cfg(target_os = "macos")]
        {
            let id = crate::bar::panels::PanelId::Overview;
            let sessions =
                if crate::bar::has_visible_panels() && crate::bar::panels::is_open(app, id) {
                    crate::bar::open_sessions(app, id)
                } else {
                    Vec::new()
                };
            if sessions.is_empty() {
                bar_overview = None;
            } else {
                let next = (sessions, manager.bar_overview());
                if bar_overview.as_ref() != Some(&next) {
                    crate::bar::publish_overview(app, next.0.clone(), next.1.clone());
                    bar_overview = Some(next);
                }
            }
        }
        manager.poll_actions(Instant::now());
        let scope = manager.state.lock().unwrap().key_scope(Instant::now());
        if key_loop.sync(manager, &config, scope).is_err() {
            // A failed one-shot registration must release all temporary keys.
            key_loop.keys.cancel();
            let _ = key_loop.keys.sync(
                app,
                &tx,
                &config.shortcuts,
                shortcuts::Scope::Off,
                Instant::now(),
            );
        }
        #[cfg(target_os = "macos")]
        {
            let next = key_loop.keys.direct_chord(Action::ToggleDisplayAwake);
            if awake_chord != next {
                awake_chord = next;
                crate::bar::device::set_awake_stop_chord(app, next.map(|key| key.to_string()));
            }
        }
        let until = [
            Some(tick),
            key_loop.keys.repeat_at(),
            manager.action_settle_at(),
        ]
        .into_iter()
        .flatten()
        .min()
        .unwrap_or(tick);
        let event = rx.recv_timeout(until.saturating_duration_since(Instant::now()));
        use shortcuts::Binding;
        let (binding, response) = match event {
            Ok(Event::Command(action, response)) => (Some(Binding::Window(action)), Some(response)),
            Ok(Event::Key(id, pressed)) => (key_loop.keys.key(id, pressed, Instant::now()), None),
            #[cfg(target_os = "macos")]
            Ok(Event::BarChanged) => continue,
            Ok(Event::Wake) => {
                tick = Instant::now();
                continue;
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => (
                key_loop.keys.repeat(Instant::now()).map(Binding::Window),
                None,
            ),
            Err(_) => return,
        };
        let action = match binding {
            Some(Binding::Window(action)) => action,
            // A key queued just before a pause does nothing once paused.
            Some(Binding::Desk(desk)) => {
                crate::bar::release_keyboard();
                manager.complete_desk_key(&desk);
                continue;
            }
            Some(Binding::Run(script)) => {
                if manager.state.lock().unwrap().tiling() {
                    hooks::run_detached(script);
                    manager.complete_command(Ok(()), None);
                }
                continue;
            }
            Some(Binding::Escape) | None => continue,
        };
        let result = match action {
            Action::ToggleDisplayAwake => crate::bar::device::toggle_display_awake(app),
            Action::ToggleNimble => crate::main_window::toggle(app),
            Action::BarFocus => {
                if manager.state.lock().unwrap().tiling() {
                    crate::bar::focus(app)
                } else {
                    Err("Enable and resume the window manager first.".into())
                }
            }
            _ => {
                // A window command acts on the app in front, not on the bar.
                crate::bar::release_keyboard();
                key_loop.window_binding(manager, action, &mut config, &settings)
            }
        };
        if action == Action::Reload && result.is_ok() {
            tick = Instant::now();
        }
        manager.complete_window_command(action, result, response);
    }
}

pub(crate) struct Recipe;
impl Drop for Recipe {
    fn drop(&mut self) {
        recipe(false);
    }
}

/// Gives a newly visible Workspace bar the manager's latest state.
#[cfg(target_os = "macos")]
pub(crate) fn bar_changed() {
    if let Some(tx) = MANAGER.get().and_then(|manager| manager.events.get()) {
        let _ = tx.send(Event::BarChanged);
    }
}

/// A window finished moving or resizing by hand: look at the layout now
/// instead of at the next tick.
#[cfg(target_os = "macos")]
pub(crate) fn window_settled() {
    if let Some(manager) = MANAGER.get() {
        manager.wake();
    }
}

/// The manager is busy with a step or command.
#[cfg(target_os = "macos")]
pub(crate) struct Busy;

/// What dropping the window being dragged now would do: the part of a tile
/// to light up, whether it swaps or inserts, and the dragged window's
/// number; `None` when there is no zone. Never waits on a busy manager; it
/// answers `Busy` then, so the caller keeps what it shows.
#[cfg(target_os = "macos")]
pub(crate) fn drop_zone_now() -> Result<
    Option<(
        crate::tiling::Rect,
        crate::tiling::dropzone::Zone,
        Option<u32>,
    )>,
    Busy,
> {
    let Some(manager) = MANAGER.get() else {
        return Ok(None);
    };
    let tiler = manager.tiler.try_lock().map_err(|_| Busy)?;
    Ok(tiler.drop_zone_now())
}

/// Lets the watcher sample a held window without waiting on a layout pass.
#[cfg(target_os = "macos")]
pub(crate) fn track_drag() -> bool {
    MANAGER
        .get()
        .and_then(|manager| manager.tiler.try_lock().ok())
        .is_some_and(|mut tiler| tiler.track_drag())
}

/// The mouse went up after a drag: remember where the window was dropped.
#[cfg(target_os = "macos")]
pub(crate) fn record_drop(point: Option<(i32, i32)>) {
    if let Some(manager) = MANAGER.get() {
        manager.tiler.lock().unwrap().record_drop(point);
    }
}

/// What the focus highlight needs to know about `window`: whether tiling
/// is paused and its desk's colour. Never waits on a busy manager; `None`
/// then means "keep what you had".
pub(crate) fn highlight_context(window: u64) -> Option<crate::highlight::Context> {
    #[cfg(unix)]
    {
        let manager = MANAGER.get()?;
        let state = manager.state.try_lock().ok()?;
        Some(crate::highlight::Context {
            paused: state.paused && state.requested,
            desk_color: state.desks.color_of(window),
        })
    }
    #[cfg(not(unix))]
    {
        let _ = window;
        Some(crate::highlight::Context::default())
    }
}

fn recipe(active: bool) {
    #[cfg(unix)]
    {
        let mut early = EARLY_RECIPES.lock().unwrap();
        if let Some(manager) = MANAGER.get() {
            drop(early);
            manager.recipe(active);
            if let Some(tx) = manager.events.get() {
                let _ = tx.send(Event::Wake);
            }
        } else if active {
            *early += 1;
        } else {
            *early = early.saturating_sub(1);
        }
    }
    #[cfg(not(unix))]
    let _ = active;
}

pub(crate) fn reserve_recipe() -> Recipe {
    recipe(true);
    Recipe
}

/// Sends a bench slot through the manager's live AX identity table. This never
/// follows the window or changes focus, even for a superseded switch.
#[cfg(target_os = "macos")]
pub(crate) fn send_bench_window(
    pid: i32,
    element: core_foundation::base::CFType,
    desk: &str,
) -> Result<(), String> {
    let manager = MANAGER.get().ok_or("Window management is unavailable.")?;
    manager.refresh();
    manager.desk_action("desk-send", Some(desk), true, |tiler| {
        tiler.identify(pid, element).map(Some)
    })
}

/// Looks up a captured AX element without identifying, managing or moving it.
/// Exactly one CFEqual match is required; session IDs, titles and frames are
/// deliberately not used to join the two desktops. Also returns the logical
/// frame of a window parked off-screen on an inactive desk, so a capture never
/// saves where it is parked.
#[cfg(target_os = "macos")]
pub(crate) fn capture_bench_window(
    element: &core_foundation::base::CFType,
) -> (Result<(String, usize), String>, Option<crate::tiling::Rect>) {
    match MANAGER.get() {
        Some(manager) => manager.capture_window(element),
        None => (Err("Window management is unavailable.".into()), None),
    }
}

#[cfg(target_os = "macos")]
impl Manager {
    fn capture_window(
        &self,
        element: &core_foundation::base::CFType,
    ) -> (Result<(String, usize), String>, Option<crate::tiling::Rect>) {
        let state = self.state.lock().unwrap();
        let tiler = self.tiler.lock().unwrap();
        let matched_ids = equal_elements(
            element,
            tiler
                .capture_elements()
                .into_iter()
                .map(|(id, candidate)| (candidate, id))
                .collect(),
        );
        if matched_ids.len() == 1
            && tiler.observed.iter().any(|w| {
                w.id == matched_ids[0]
                    && state
                        .tiling_config
                        .excludes_macos(w.bundle_id.as_deref(), &w.app_name)
            })
        {
            return (Err("Excluded · not positioned".into()), None);
        }
        let logical = captured_frame(element, tiler.capture_elements(), |id| {
            state.isolation.parked_frame(id)
        });
        let assignment = if state.ownership() != "manager" || state.paused {
            Err("Enable and unpause window management to capture workspaces and order.".into())
        } else if state.recovery_pending() {
            // Trees stop updating until recovery finishes, so they may be stale.
            Err(
                "Restore the pending Workspace windows before capturing workspaces and order."
                    .into(),
            )
        } else if state.desk_error.is_some() || state.tiling_error.is_some() {
            Err("Window management could not read the current workspace layout.".into())
        } else {
            let windows = tiler
                .capture_windows()
                .into_iter()
                .filter(|(_, desk, _)| {
                    state
                        .desks
                        .config
                        .named
                        .iter()
                        .any(|named| named.name == *desk)
                })
                .collect();
            match_captured_element(element, windows)
        };
        (assignment, logical)
    }
}

/// Values whose retained element is CFEqual to `element`.
#[cfg(target_os = "macos")]
fn equal_elements<T>(
    element: &core_foundation::base::CFType,
    candidates: Vec<(core_foundation::base::CFType, T)>,
) -> Vec<T> {
    use core_foundation::base::{CFEqual, TCFType};
    candidates
        .into_iter()
        .filter(|(candidate, _)| {
            // SAFETY: Both retained CF objects are alive for the comparison.
            unsafe { CFEqual(candidate.as_CFTypeRef(), element.as_CFTypeRef()) != 0 }
        })
        .map(|(_, value)| value)
        .collect()
}

/// The logical frame of the one known window equal to `element`, when parked.
#[cfg(target_os = "macos")]
fn captured_frame(
    element: &core_foundation::base::CFType,
    known: Vec<(crate::tiling::WindowId, core_foundation::base::CFType)>,
    parked_frame: impl Fn(crate::tiling::WindowId) -> Option<crate::tiling::Rect>,
) -> Option<crate::tiling::Rect> {
    let ids = equal_elements(
        element,
        known
            .into_iter()
            .map(|(id, element)| (element, id))
            .collect(),
    );
    match ids.as_slice() {
        [id] => parked_frame(*id),
        _ => None,
    }
}

#[cfg(target_os = "macos")]
fn match_captured_element(
    element: &core_foundation::base::CFType,
    windows: Vec<(core_foundation::base::CFType, String, usize)>,
) -> Result<(String, usize), String> {
    let matches = equal_elements(
        element,
        windows
            .into_iter()
            .map(|(candidate, desk, order)| (candidate, (desk, order)))
            .collect(),
    );
    match matches.as_slice() {
        [(desk, order)] => Ok((desk.clone(), *order)),
        [] => Err("Unmanaged window, or no live workspace tree position.".into()),
        _ => Err("More than one managed Accessibility element matched; skipped.".into()),
    }
}

/// Places a saved bench frame without overriding desk recovery or treating it as a manual drop.
#[cfg(target_os = "macos")]
pub(crate) fn place_bench_frame(
    pid: i32,
    element: core_foundation::base::CFType,
    place: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    if let Some(manager) = MANAGER.get() {
        manager.bench_frame(|tiler| tiler.identify(pid, element), place)
    } else {
        place()
    }
}

/// Selects a bench's landing desk and its most recently focused live window.
#[cfg(target_os = "macos")]
pub(crate) fn select_bench_desk(desk: &str) -> Result<(), String> {
    let manager = MANAGER.get().ok_or("Window management is unavailable.")?;
    manager.refresh();
    manager.desk_action("desk-switch", Some(desk), true, |_| Ok(None))
}

/// Returns windows to their original visible frames while their AX identities are live.
pub(crate) fn recover() -> Result<(), String> {
    #[cfg(unix)]
    if let Some(manager) = MANAGER.get() {
        manager.refresh();
        return manager.recover(true);
    }
    Err("Window management is unavailable in this session.".into())
}

/// Attempt to return session frames before the updater requests a restart.
pub(crate) async fn prepare_for_restart() {
    #[cfg(unix)]
    if let Some(manager) = MANAGER.get() {
        match tauri::async_runtime::spawn_blocking(move || manager.exit()).await {
            Ok(Ok(())) => {}
            Ok(Err(error)) => {
                eprintln!("Could not recover Nimble's windows before restarting: {error}")
            }
            Err(error) => eprintln!("Could not complete restart recovery: {error}"),
        }
    }
}

/// Wait for recovery on a worker thread before honouring a normal quit.
pub(crate) fn recover_before_exit(
    app: &tauri::AppHandle,
    code: Option<i32>,
    api: &tauri::ExitRequestApi,
) {
    #[cfg(unix)]
    {
        use std::sync::atomic::{AtomicU8, Ordering};
        const IDLE: u8 = 0;
        const RECOVERING: u8 = 1;
        const FINISHED: u8 = 2;
        static EXIT_STATE: AtomicU8 = AtomicU8::new(IDLE);

        let Some(manager) = MANAGER.get() else {
            return;
        };
        if code == Some(tauri::RESTART_EXIT_CODE) {
            // The updater already recovered before allowing this restart.
            // Tauri does not let listeners delay its restart event.
            return;
        }
        let begin = match EXIT_STATE.compare_exchange(
            IDLE,
            RECOVERING,
            Ordering::AcqRel,
            Ordering::Acquire,
        ) {
            Ok(_) => true,
            Err(FINISHED) => return,
            Err(_) => false,
        };
        api.prevent_exit();
        if begin {
            let app = app.clone();
            std::thread::spawn(move || {
                if let Err(error) = manager.exit() {
                    eprintln!("Could not recover Nimble's windows before quitting: {error}");
                }
                EXIT_STATE.store(FINISHED, Ordering::Release);
                app.exit(code.unwrap_or(0));
            });
        }
    }
    #[cfg(not(unix))]
    let _ = (app, code, api);
}

fn run_cli_action(action: Action, text: &str) -> Result<(), String> {
    if !cfg!(target_os = "macos") && action == Action::ToggleDisplayAwake {
        return Err(crate::bar::device::DISPLAY_AWAKE_UNSUPPORTED.into());
    }
    #[cfg(unix)]
    return endpoint::client(text, None, false);
    #[cfg(not(unix))]
    {
        let _ = text;
        Err("Window management is unsupported in this session.".into())
    }
}

/// Dispatches recognised CLI commands before any GUI plugins start.
pub fn dispatch() -> Option<i32> {
    let mut args = std::env::args_os().skip(1);
    let first = args.next()?;
    let command = first.to_str()?;
    if matches!(command, "focus" | "move" | "resize" | "join") || Action::parse(command).is_some() {
        let mut words = vec![command.to_owned()];
        words.extend(args.map(|arg| arg.to_string_lossy().into_owned()));
        let text = words.join(" ");
        let Some(action) = Action::parse(&text) else {
            eprintln!("Unknown window command: {text}");
            return Some(2);
        };
        return Some(match run_cli_action(action, &text) {
            Ok(()) => 0,
            Err(error) => {
                eprintln!("{error}");
                1
            }
        });
    }
    use crate::tiling::actions::{DeskCommand, desk_verb};
    if desk_verb(command).is_some() {
        let raw: Vec<_> = args.collect();
        let Some(rest) = raw
            .iter()
            .map(|arg| arg.to_str())
            .collect::<Option<Vec<_>>>()
        else {
            eprintln!("Invalid arguments for nimble {command}.");
            return Some(2);
        };
        let Some(desk) = DeskCommand::from_args(command, &rest) else {
            eprintln!("Invalid arguments for nimble {command}.");
            return Some(2);
        };
        #[cfg(unix)]
        let result = endpoint::client(desk.command, desk.desk.as_deref(), desk.no_wrap);
        #[cfg(not(unix))]
        let result: Result<(), String> = {
            let _ = desk;
            Err("Window management is unsupported in this session.".into())
        };
        return Some(match result {
            Ok(()) => 0,
            Err(message) => {
                eprintln!("{message}");
                1
            }
        });
    }
    if !matches!(
        command,
        "status"
            | "snapshot"
            | "subscribe"
            | "enable"
            | "disable"
            | "pause"
            | "resume"
            | "restore"
            | "bring-all-back"
            | "bench-switch"
            | "bench-back"
            | "bench-reapply"
            | "install-cli"
            | "uninstall-cli"
    ) {
        return None;
    }
    let needs_target = command == "bench-switch";
    let argument = args.next();
    let target = argument.as_deref().and_then(|s| s.to_str());
    if needs_target != argument.is_some()
        || (argument.is_some() && target.is_none())
        || args.next().is_some()
    {
        eprintln!("Invalid arguments for nimble {command}.");
        return Some(2);
    }
    #[cfg(unix)]
    let result = match command {
        "install-cli" => install::change(true),
        "uninstall-cli" => install::change(false),
        _ => endpoint::client(command, target, false),
    };
    #[cfg(not(unix))]
    let result: Result<(), String> =
        Err("Window management is unsupported in this session.".into());
    Some(match result {
        Ok(()) => 0,
        Err(message) => {
            eprintln!("{message}");
            1
        }
    })
}

#[cfg(all(test, not(target_os = "macos")))]
mod platform_tests {
    use super::*;

    #[test]
    fn display_awake_does_not_need_a_running_manager_to_report_unsupported() {
        let text = "toggle-display-awake";
        let action = Action::parse(text).unwrap();
        assert_eq!(
            run_cli_action(action, text),
            Err("Keeping the display awake requires macOS.".into())
        );
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::{sync::Arc, time::Duration};

    fn observation() -> Observation {
        Observation {
            supported: true,
            permission: true,
            conflict: None,
            focused: None,
            displays: json!([]),
        }
    }

    fn snapshot(manager: &Manager) -> Value {
        manager.state.lock().unwrap().snapshot()
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn capture_requires_exactly_one_equal_retained_element() {
        use core_foundation::{base::TCFType, string::CFString};
        let a = CFString::new("window A").as_CFType();
        let equal = CFString::new("window A").as_CFType();
        let other = CFString::new("window B").as_CFType();
        assert_eq!(
            match_captured_element(&a, vec![(equal.clone(), "Code".into(), 2)]),
            Ok(("Code".into(), 2))
        );
        assert!(
            match_captured_element(&a, vec![(other, "Code".into(), 2)])
                .unwrap_err()
                .contains("Unmanaged")
        );
        assert!(
            match_captured_element(
                &a,
                vec![(a.clone(), "Code".into(), 1), (equal, "Mail".into(), 0)]
            )
            .unwrap_err()
            .contains("More than one")
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn capture_reads_a_parked_window_by_its_logical_frame() {
        use core_foundation::{base::TCFType, string::CFString};
        let element = CFString::new("parked").as_CFType();
        let other = CFString::new("visible").as_CFType();
        let logical = crate::tiling::Rect {
            x: 1920,
            y: 0,
            width: 960,
            height: 1080,
        };
        let parked = |id: crate::tiling::WindowId| (id == 7).then_some(logical);
        assert_eq!(
            captured_frame(
                &element,
                vec![(3, other.clone()), (7, element.clone())],
                parked
            ),
            Some(logical)
        );
        // Not parked, unknown or ambiguous: keep the live frame.
        assert_eq!(
            captured_frame(&element, vec![(3, element.clone())], parked),
            None
        );
        assert_eq!(captured_frame(&element, vec![(3, other)], parked), None);
        assert_eq!(
            captured_frame(
                &element,
                vec![(7, element.clone()), (8, element.clone())],
                parked
            ),
            None
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn pending_recovery_refuses_capture_even_with_manager_ownership() {
        use core_foundation::{base::TCFType, string::CFString};
        let folder = tempfile::tempdir().unwrap();
        let journal = folder.path().join("desk-recovery.json");
        std::fs::write(&journal, b"Unreadable journal").unwrap();
        let manager = Manager::new(observation);
        manager.update(|state| {
            state.requested = true;
            state.isolation = Isolation::open(Ok(journal));
            true
        });
        manager.refresh();
        assert_eq!(manager.state.lock().unwrap().ownership(), "manager");
        let (assignment, _) = manager.capture_window(&CFString::new("window").as_CFType());
        assert!(
            assignment
                .unwrap_err()
                .contains("pending Workspace windows")
        );
    }

    #[test]
    fn recording_a_key_releases_nimble_s_keys_for_a_while() {
        let manager = Manager::new(observation);
        manager.update(|state| {
            state.requested = true;
            true
        });
        let now = std::time::Instant::now();
        assert!(manager.state.lock().unwrap().keys_active(now));
        manager.record_keys(true);
        let state = manager.state.lock().unwrap();
        assert!(!state.keys_active(now));
        assert!(state.keys_active(now + RECORD_KEYS_FOR + std::time::Duration::from_secs(1)));
        drop(state);
        manager.record_keys(false);
        assert!(manager.state.lock().unwrap().keys_active(now));
        manager.pause(true);
        assert!(!manager.state.lock().unwrap().keys_active(now));
    }

    #[test]
    fn a_normal_launch_manages_windows_without_the_login_preferences() {
        let manual = Manager::new(observation);
        manual.manage_at_launch(false, Ok(false), false);
        assert_eq!(snapshot(&manual)["ownership"], "manager");
        assert!(snapshot(&manual).get("loginManagementReason").is_none());

        let unchecked = Manager::new(observation);
        unchecked.manage_at_launch(false, Err("launchd".into()), false);
        assert_eq!(snapshot(&unchecked)["ownership"], "manager");
    }

    #[test]
    fn login_management_requires_both_preferences() {
        let login_disabled = Manager::new(observation);
        login_disabled.manage_at_launch(true, Ok(false), true);
        assert_eq!(snapshot(&login_disabled)["ownership"], "disabled");
        assert_eq!(
            snapshot(&login_disabled)["loginManagementReason"],
            "Start at login is off."
        );

        let unreadable = Manager::new(observation);
        unreadable.manage_at_launch(true, Err("launchd".into()), true);
        assert_eq!(snapshot(&unreadable)["ownership"], "disabled");
        assert_eq!(
            snapshot(&unreadable)["loginManagementReason"],
            "Could not check Start at login: launchd"
        );

        let resume_disabled = Manager::new(observation);
        resume_disabled.manage_at_launch(true, Ok(true), false);
        assert_eq!(snapshot(&resume_disabled)["ownership"], "disabled");
        assert_eq!(
            snapshot(&resume_disabled)["loginManagementReason"],
            "Resume window management at login is off."
        );

        let opted_in = Manager::new(observation);
        opted_in.manage_at_launch(true, Ok(true), true);
        assert_eq!(snapshot(&opted_in)["ownership"], "manager");
    }

    #[test]
    fn the_main_window_area_is_each_display_s_tiling_area() {
        let manager = Manager::new(|| Observation {
            displays: json!([
                {"id": "laptop", "name": "Built-in", "primary": true,
                    "workArea": {"x": 0, "y": 25, "width": 1440, "height": 875}},
                {"id": "wide", "name": "Wide", "primary": false,
                    "workArea": {"x": 1440, "y": 0, "width": 2560, "height": 1440}},
            ]),
            ..observation()
        });
        manager.refresh();
        let config: crate::tiling::TilingConfig =
            serde_json::from_value(json!({"outer": 10})).unwrap();
        let areas = manager.main_window_areas(&config);
        assert_eq!(areas.len(), 2);
        assert!(areas[0].primary && !areas[1].primary);
        assert_eq!(areas[0].work_area.height, 875);
        let tiling = areas[1].tiling;
        assert_eq!(
            (tiling.x, tiling.y, tiling.width, tiling.height),
            (1450, 10, 2540, 1420)
        );
    }

    #[test]
    fn a_normal_launch_keeps_the_safety_checks() {
        let without_permission = Manager::new(|| Observation {
            permission: false,
            ..observation()
        });
        without_permission.manage_at_launch(false, Ok(false), false);
        assert_eq!(snapshot(&without_permission)["ownership"], "disabled");
        assert_eq!(
            snapshot(&without_permission)["loginManagementReason"],
            "Window management needs Accessibility permission."
        );

        let competitor = Manager::new(|| Observation {
            conflict: Some("yabai".into()),
            ..observation()
        });
        competitor.manage_at_launch(false, Ok(true), true);
        assert_eq!(snapshot(&competitor)["ownership"], "disabled");
        assert_eq!(
            snapshot(&competitor)["loginManagementReason"],
            "Another window manager was running: yabai."
        );

        let active_recipe = Manager::new(observation);
        active_recipe.recipe(true);
        active_recipe.manage_at_launch(false, Ok(false), false);
        assert_eq!(snapshot(&active_recipe)["ownership"], "disabled");
        assert_eq!(
            snapshot(&active_recipe)["loginManagementReason"],
            "A Bench was running."
        );
    }

    #[test]
    fn blocked_login_management_does_not_retry_after_permission_returns() {
        let observed = Arc::new(Mutex::new(Observation {
            permission: false,
            ..observation()
        }));
        let obs = observed.clone();
        let manager = Manager::new(move || obs.lock().unwrap().clone());
        manager.manage_at_launch(true, Ok(true), true);
        assert_eq!(snapshot(&manager)["ownership"], "disabled");
        assert!(
            snapshot(&manager)["loginManagementReason"]
                .as_str()
                .unwrap()
                .contains("Accessibility")
        );
        observed.lock().unwrap().permission = true;
        manager.refresh();
        assert_eq!(snapshot(&manager)["ownership"], "disabled");
    }

    #[test]
    fn login_management_leaves_placement_with_other_managers_and_recipes() {
        let competitor = Manager::new(|| Observation {
            conflict: Some("AeroSpace".into()),
            ..observation()
        });
        competitor.manage_at_launch(true, Ok(true), true);
        assert_eq!(snapshot(&competitor)["ownership"], "disabled");
        assert!(
            snapshot(&competitor)["loginManagementReason"]
                .as_str()
                .unwrap()
                .contains("AeroSpace")
        );

        let active_recipe = Manager::new(observation);
        active_recipe.recipe(true);
        active_recipe.manage_at_launch(true, Ok(true), true);
        assert_eq!(snapshot(&active_recipe)["ownership"], "disabled");
        assert!(
            snapshot(&active_recipe)["loginManagementReason"]
                .as_str()
                .unwrap()
                .contains("Bench")
        );
        active_recipe.recipe(false);
        assert_eq!(snapshot(&active_recipe)["ownership"], "disabled");
    }

    #[test]
    fn login_management_attempts_journal_recovery_before_requesting_placement() {
        let folder = tempfile::tempdir().unwrap();
        let journal = folder.path().join("desk-recovery.json");
        std::fs::write(&journal, b"Unreadable journal").unwrap();
        let manager = Manager::new(observation);
        manager.state.lock().unwrap().isolation = Isolation::open(Ok(journal));
        assert!(snapshot(&manager)["recoveryError"].is_null());

        manager.manage_at_launch(true, Ok(true), true);

        assert_eq!(snapshot(&manager)["ownership"], "disabled");
        assert_eq!(snapshot(&manager)["deskMode"], "recoveryPending");
        assert!(
            snapshot(&manager)["recoveryError"]
                .as_str()
                .unwrap()
                .contains("journal")
        );
        assert_eq!(
            snapshot(&manager)["loginManagementReason"],
            "Workspace recovery was pending."
        );
    }

    #[test]
    fn pending_journal_blocks_placement_even_with_manager_ownership() {
        let folder = tempfile::tempdir().unwrap();
        let journal = folder.path().join("desk-recovery.json");
        std::fs::write(&journal, b"Unreadable journal").unwrap();
        let manager = Manager::new(observation);
        manager.update(|state| {
            state.requested = true;
            state.isolation = Isolation::open(Ok(journal));
            true
        });
        manager.refresh();
        let state = manager.state.lock().unwrap();
        assert_eq!(state.ownership(), "manager");
        assert!(!state.tiling());
        assert_eq!(state.snapshot()["deskMode"], "recoveryPending");
        assert!(
            state.snapshot()["recoveryError"]
                .as_str()
                .unwrap()
                .contains("journal")
        );
        drop(state);
        assert!(
            manager
                .bench_frame(
                    |_| panic!("recovery must finish before identifying the bench window"),
                    || panic!("recovery must finish before writing the saved frame"),
                )
                .unwrap_err()
                .contains("pending Workspace windows")
        );
    }

    #[test]
    fn environment_changes_yield_and_restore_requested_ownership() {
        let environment = Arc::new(Mutex::new(observation()));
        let observed = environment.clone();
        let manager = Manager::new(move || observed.lock().unwrap().clone());
        assert_eq!(snapshot(&manager)["ownership"], "disabled");
        manager.update(|state| {
            state.requested = true;
            true
        });
        assert_eq!(snapshot(&manager)["ownership"], "manager");
        environment.lock().unwrap().permission = false;
        manager.refresh();
        assert_eq!(snapshot(&manager)["ownership"], "permissionRequired");
        assert_eq!(snapshot(&manager)["enabled"], true);
        assert_eq!(snapshot(&manager)["revision"], 2);
        environment.lock().unwrap().permission = true;
        manager.refresh();
        assert_eq!(snapshot(&manager)["ownership"], "manager");
        environment.lock().unwrap().conflict = Some("AeroSpace".into());
        manager.refresh();
        assert_eq!(snapshot(&manager)["ownership"], "conflict");
        assert_eq!(snapshot(&manager)["revision"], 4);
        environment.lock().unwrap().conflict = None;
        manager.refresh();
        assert_eq!(snapshot(&manager)["ownership"], "manager");
        assert_eq!(snapshot(&manager)["revision"], 5);
        manager.refresh();
        assert_eq!(snapshot(&manager)["revision"], 5);
    }

    struct Fake(Arc<Mutex<Vec<crate::tiling::Move>>>);

    impl crate::tiling::Desktop for Fake {
        fn windows(&mut self) -> Result<Vec<crate::tiling::Observed>, String> {
            Ok(vec![crate::tiling::Observed {
                id: 1,
                bundle_id: None,
                app_name: "Editor".into(),
                frame: crate::tiling::Rect {
                    x: 5,
                    y: 5,
                    width: 50,
                    height: 50,
                },
            }])
        }
        fn apply(&mut self, moves: &[crate::tiling::Move]) {
            self.0.lock().unwrap().extend_from_slice(moves);
        }
    }

    #[test]
    fn the_loop_tiles_only_while_owning_and_restores_on_request() {
        let manager = Manager::new(|| Observation {
            displays: json!([{"id": "A", "name": "Built-in", "primary": true,
                "workArea": {"x": 0, "y": 0, "width": 1000, "height": 500}}]),
            ..observation()
        });
        let applied = Arc::new(Mutex::new(Vec::new()));
        *manager.tiler.lock().unwrap() = crate::tiling::Tiler::new(Box::new(Fake(applied.clone())));
        let mut config = crate::tiling::TilingConfig::default();
        let settings = || {
            crate::tiling::TilingConfig::from_namespace(Some(
                &json!({"inner":32,"shortcuts":{"direct":{"Alt+Q":"next"}}}),
            ))
        };
        manager.tile(&mut config, settings);
        assert!(applied.lock().unwrap().is_empty());
        manager.update(|state| {
            state.requested = true;
            true
        });
        manager.tile(&mut config, settings);
        assert_eq!(applied.lock().unwrap().len(), 1);
        assert_eq!(snapshot(&manager)["tiledWindows"], 1);
        manager.recipe(true);
        manager.tile(&mut config, || Err("unused".into()));
        assert_eq!(snapshot(&manager)["tilingError"], Value::Null);
        manager.recipe(false);
        manager.tile(&mut config, || {
            crate::tiling::TilingConfig::from_namespace(Some(&json!({"shortcuts":{"direct":[]}})))
        });
        assert!(
            snapshot(&manager)["tilingError"]
                .as_str()
                .unwrap()
                .contains("tiling settings")
        );
        assert_eq!(config.inner, crate::tiling::rules::InnerGapInput::All(32));
        assert_eq!(config.shortcuts.direct["Alt+Q"], "next".into());
        manager.tile(&mut config, || Ok(Default::default()));
        assert_eq!(snapshot(&manager)["tilingError"], Value::Null);
        assert!(config.shortcuts.direct.is_empty());
        manager.recover(false).unwrap();
        let last = *applied.lock().unwrap().last().unwrap();
        assert_eq!((last.frame.x, last.frame.width), (5, 50));
        assert_eq!(snapshot(&manager)["tiledWindows"], 0);
    }

    #[test]
    fn settings_and_hooks_are_read_while_paused_but_not_while_disabled() {
        let manager = Manager::new(|| Observation {
            displays: json!([{"id": "A", "name": "Built-in", "primary": true,
                "workArea": {"x": 0, "y": 0, "width": 1000, "height": 500}}]),
            ..observation()
        });
        let applied = Arc::new(Mutex::new(Vec::new()));
        *manager.tiler.lock().unwrap() = crate::tiling::Tiler::new(Box::new(Fake(applied.clone())));
        let mut config = crate::tiling::TilingConfig::default();
        let settings = || {
            crate::tiling::TilingConfig::from_namespace(Some(
                &json!({"hooks":{"deskChanged":"bar"}}),
            ))
        };
        assert!(matches!(
            manager.tile(&mut config, settings),
            hooks::Sample::Off
        ));
        assert_eq!(config.hooks.desk_changed, None);
        manager.update(|state| {
            state.requested = true;
            state.paused = true;
            true
        });
        let sample = manager.tile(&mut config, settings);
        assert_eq!(config.hooks.desk_changed.as_deref(), Some("bar"));
        assert_eq!(sample.focused().unwrap().desk, "1");
        assert!(applied.lock().unwrap().is_empty());
        assert_eq!(manager.hook_focus().focused().unwrap().desk, "1");
        manager.recipe(true);
        assert!(matches!(manager.hook_focus(), hooks::Sample::Yielded));
        manager.recipe(false);
    }

    #[test]
    fn effective_settings_float_the_overlay_and_resolve_partial_display_names() {
        let config = crate::tiling::TilingConfig::from_namespace(Some(
            &json!({"displays":[{"name":"u2720","inner":3}]}),
        ))
        .unwrap();
        let screens = crate::tiling::screens(&json!([
            {"id":"a","name":"DELL U2720Q","primary":true,
             "workArea":{"x":0,"y":0,"width":1000,"height":800}}
        ]));
        let effective = effective(&config, "OpenWhispr", &screens);
        assert_eq!(
            effective.inner_for("a", "DELL U2720Q"),
            crate::tiling::tree::InnerGaps::all(3)
        );
        assert!(effective.floats(None, "openwhispr"));
        assert_eq!(effective.shortcuts, config.shortcuts);
    }

    #[test]
    fn quitting_without_placements_needs_no_permission_and_stops_placement() {
        let manager = Manager::new(|| Observation {
            permission: false,
            ..observation()
        });
        manager.update(|state| {
            state.requested = true;
            true
        });
        assert_eq!(manager.recover(false), Ok(()));
        assert_eq!(snapshot(&manager)["ownership"], "disabled");
        assert!(manager.recover(true).is_err());
    }

    /// Moves windows as asked, optionally reporting every frame as cached.
    struct Settling {
        windows: Arc<Mutex<Vec<crate::tiling::Observed>>>,
        applied: Arc<Mutex<Vec<crate::tiling::Move>>>,
        busy: bool,
    }

    impl crate::tiling::Desktop for Settling {
        fn windows(&mut self) -> Result<Vec<crate::tiling::Observed>, String> {
            Ok(self.windows.lock().unwrap().clone())
        }
        fn stale(&self) -> std::collections::BTreeSet<crate::tiling::WindowId> {
            if self.busy {
                self.windows.lock().unwrap().iter().map(|w| w.id).collect()
            } else {
                Default::default()
            }
        }
        fn focused(&self) -> Result<crate::tiling::WindowId, String> {
            Ok(1)
        }
        fn focus(&self, _: crate::tiling::WindowId) -> Result<(), String> {
            Ok(())
        }
        fn apply(&mut self, moves: &[crate::tiling::Move]) {
            self.applied.lock().unwrap().extend_from_slice(moves);
            if self.busy {
                return;
            }
            for m in moves {
                for w in self.windows.lock().unwrap().iter_mut() {
                    if w.id == m.id {
                        w.frame = m.frame;
                    }
                }
            }
        }
    }

    fn editor_at(x: i32) -> Arc<Mutex<Vec<crate::tiling::Observed>>> {
        Arc::new(Mutex::new(vec![crate::tiling::Observed {
            id: 1,
            bundle_id: None,
            app_name: "Editor".into(),
            frame: crate::tiling::Rect {
                x,
                y: 5,
                width: 50,
                height: 50,
            },
        }]))
    }

    fn two_displays() -> Value {
        json!([
            {"id":"ext","name":"HISENSE","primary":true,
             "workArea":{"x":0,"y":0,"width":1000,"height":500}},
            {"id":"int","name":"Retina","primary":false,"builtIn":true,
             "workArea":{"x":1000,"y":0,"width":800,"height":500}}
        ])
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn overview_groups_the_manager_layout_and_lists_only_direct_switch_chords() {
        let manager = Manager::new(|| Observation {
            displays: two_displays(),
            ..observation()
        });
        *manager.tiler.lock().unwrap() =
            crate::tiling::Tiler::new(Box::new(Fake(Arc::new(Mutex::new(Vec::new())))));
        manager.update(|state| {
            state.requested = true;
            state.desks.config = serde_json::from_value(json!({
                "named": [
                    {"name": "Code", "display": "ext"},
                    {"name": "Mail", "display": "int"},
                    {"name": "Empty", "display": "ext"}
                ]
            }))
            .unwrap();
            state.desks.assign(1, "Code");
            true
        });
        let mut config = crate::tiling::TilingConfig::default();
        manager.tile(&mut config, || {
            crate::tiling::TilingConfig::from_namespace(Some(&json!({
                "shortcuts": {"direct": {
                    "Alt+1": "desk-send Code",
                    "Alt+2": "workspace-switch Code",
                    "Alt+3": "desk-send Empty"
                }}
            })))
        });

        let data = manager.bar_overview();
        let [external, internal] = data.displays.as_slice() else {
            panic!("expected two display groups, got {:?}", data.displays);
        };
        assert_eq!(
            (external.id.as_deref(), external.name.as_str()),
            (Some("ext"), "HISENSE")
        );
        assert_eq!(
            (internal.id.as_deref(), internal.name.as_str()),
            (Some("int"), "Retina")
        );
        let [code, empty] = external.workspaces.as_slice() else {
            panic!("expected both Workspaces on the external display");
        };
        assert_eq!(code.name, "Code");
        assert_eq!(code.chord.as_deref(), Some("Alt+2"));
        assert!(code.showing);
        assert_eq!(code.windows, 1);
        assert_eq!(code.tiles.len(), 1);
        assert_eq!(
            (code.tiles[0].id, code.tiles[0].app.as_str()),
            (1, "Editor")
        );
        assert_eq!(empty.name, "Empty");
        assert!(!empty.showing);
        assert!(empty.chord.is_none());
        assert_eq!(empty.windows, 0);
        assert!(empty.tiles.is_empty());
        assert_eq!(internal.workspaces[0].name, "Mail");

        // A Workspace uses the primary display as fallback while any display
        // exists. The unassigned group can only appear with no known displays.
        manager.update(|state| {
            state.observation.displays = json!([]);
            true
        });
        let data = manager.bar_overview();
        let [unassigned] = data.displays.as_slice() else {
            panic!("expected a single unassigned group");
        };
        assert!(unassigned.id.is_none());
        assert_eq!(unassigned.name, "Unassigned");
        assert_eq!(unassigned.workspaces.len(), 3);
        assert!(
            unassigned
                .workspaces
                .iter()
                .all(|row| row.tiles.is_empty() && !row.showing)
        );
    }

    #[test]
    fn a_send_read_back_from_a_busy_app_is_not_undone() {
        let manager = Manager::new(|| Observation {
            displays: two_displays(),
            ..observation()
        });
        let applied = Arc::new(Mutex::new(Vec::new()));
        *manager.tiler.lock().unwrap() = crate::tiling::Tiler::new(Box::new(Settling {
            windows: editor_at(5),
            applied: applied.clone(),
            busy: true,
        }));
        manager.update(|state| {
            state.requested = true;
            true
        });
        manager
            .desk_command("desk-send-and-follow", Some("7"), false)
            .unwrap();
        let applied = applied.lock().unwrap();
        assert_eq!(applied.len(), 1, "the send must not be undone");
        assert_eq!(applied[0].frame.x, 1005);
    }

    #[test]
    fn quitting_restores_onto_the_displays_connected_now() {
        let displays = Arc::new(Mutex::new(two_displays()));
        let observed = displays.clone();
        let manager = Manager::new(move || Observation {
            displays: observed.lock().unwrap().clone(),
            ..observation()
        });
        let applied = Arc::new(Mutex::new(Vec::new()));
        *manager.tiler.lock().unwrap() = crate::tiling::Tiler::new(Box::new(Settling {
            windows: editor_at(1100),
            applied: applied.clone(),
            busy: false,
        }));
        manager.update(|state| {
            state.requested = true;
            true
        });
        manager.tile(&mut Default::default(), || Ok(Default::default()));
        manager.update(|state| {
            state.requested = false;
            true
        });
        // The built-in display goes away after polling has stopped.
        *displays.lock().unwrap() = json!([two_displays()[0]]);
        manager.exit().unwrap();
        let last = *applied.lock().unwrap().last().unwrap();
        assert_eq!((last.frame.x, last.frame.y), (0, 0));
    }

    #[test]
    fn quitting_an_unsupported_session_is_silent() {
        let manager = Manager::new(|| Observation {
            supported: false,
            ..observation()
        });
        assert_eq!(manager.exit(), Ok(()));
    }

    #[test]
    fn ten_desk_switches_focus_same_app_windows_without_starting_recipes() {
        use crate::tiling::{Desktop, Move, Observed, Rect, Tiler, WindowId};

        struct SameApp {
            focused: Arc<Mutex<WindowId>>,
        }

        impl Desktop for SameApp {
            fn windows(&mut self) -> Result<Vec<Observed>, String> {
                Ok([(1, 10), (2, 120), (3, 1010)]
                    .into_iter()
                    .map(|(id, x)| Observed {
                        id,
                        bundle_id: Some("test.editor".into()),
                        app_name: "Editor".into(),
                        frame: Rect {
                            x,
                            y: 20,
                            width: 100,
                            height: 100,
                        },
                    })
                    .collect())
            }

            fn focused(&self) -> Result<WindowId, String> {
                Ok(*self.focused.lock().unwrap())
            }

            fn focus(&self, id: WindowId) -> Result<(), String> {
                *self.focused.lock().unwrap() = id;
                Ok(())
            }

            fn apply(&mut self, moves: &[Move]) {
                assert!(
                    moves.is_empty(),
                    "focus-only commands must leave frames alone"
                );
            }
        }

        let manager = Manager::new(|| Observation {
            displays: json!([
                {"id":"ext","name":"HISENSE","primary":true,"appKitScreenIndex":0,
                 "workArea":{"x":0,"y":0,"width":1000,"height":800}},
                {"id":"int","name":"Retina","primary":false,"builtIn":true,"appKitScreenIndex":1,
                 "workArea":{"x":1000,"y":0,"width":800,"height":500}}
            ]),
            ..observation()
        });
        let focused = Arc::new(Mutex::new(2));
        *manager.tiler.lock().unwrap() = Tiler::new(Box::new(SameApp {
            focused: focused.clone(),
        }));
        let (tx, events) = std::sync::mpsc::channel();
        manager.events.set(tx).ok().unwrap();
        assert!(matches!(manager.hook_focus(), hooks::Sample::Off));
        manager.update(|state| {
            state.requested = true;
            true
        });
        manager
            .desk_command("desk-switch", Some("7"), false)
            .unwrap();
        // A switch wakes the loop, so the hooks see it at once.
        assert!(matches!(events.try_recv(), Ok(Event::Wake)));
        manager
            .desk_command("desk-send-and-follow", Some("2"), false)
            .unwrap();
        assert_eq!(*focused.lock().unwrap(), 2);

        for (desk, window) in [("1", 1), ("2", 2)].into_iter().cycle().take(10) {
            manager
                .desk_command("desk-switch", Some(desk), false)
                .unwrap();
            assert_eq!(*focused.lock().unwrap(), window);
            let state = snapshot(&manager);
            let active = state["desks"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|entry| entry["active"] == true)
                .map(|entry| entry["name"].as_str().unwrap())
                .collect::<Vec<_>>();
            assert_eq!(active, [desk, "7"]);
            assert_eq!(state["desks"][6]["appKitScreenIndex"], 1);
        }
        assert_eq!(manager.state.lock().unwrap().recipe_starts, 0);
        let focus = manager.hook_focus().focused().unwrap();
        assert_eq!(focus.desk, "2");
        assert_eq!(focus.window, Some(2));
        assert_eq!(focus.app, "Editor");
        assert_eq!(focus.bundle_id, "test.editor");
        assert!(
            manager
                .desk_command("desk-switch", Some("Absent"), false)
                .is_err()
        );
        assert_eq!(manager.hook_focus().focused().unwrap().desk, "2");
    }

    #[test]
    fn desk_sends_tile_the_destination_tree_and_keep_or_follow_the_selection() {
        use crate::tiling::{Desktop, Move, Observed, Rect, Tiler, WindowId};

        struct Desk {
            windows: Arc<Mutex<Vec<Observed>>>,
            focused: Arc<Mutex<WindowId>>,
        }

        impl Desktop for Desk {
            fn windows(&mut self) -> Result<Vec<Observed>, String> {
                Ok(self.windows.lock().unwrap().clone())
            }
            fn live_frame(&self, id: WindowId) -> Result<Rect, String> {
                self.windows
                    .lock()
                    .unwrap()
                    .iter()
                    .find(|w| w.id == id)
                    .map(|w| w.frame)
                    .ok_or("Window closed.".into())
            }
            fn focused(&self) -> Result<WindowId, String> {
                Ok(*self.focused.lock().unwrap())
            }
            fn focus(&self, id: WindowId) -> Result<(), String> {
                *self.focused.lock().unwrap() = id;
                Ok(())
            }
            fn apply(&mut self, moves: &[Move]) {
                for m in moves {
                    for w in self.windows.lock().unwrap().iter_mut() {
                        if w.id == m.id {
                            w.frame = m.frame;
                        }
                    }
                }
            }
        }

        let windows = Arc::new(Mutex::new(
            [(1, 10), (2, 100), (3, 1100)]
                .into_iter()
                .map(|(id, x)| Observed {
                    id,
                    bundle_id: None,
                    app_name: "Editor".into(),
                    frame: Rect {
                        x,
                        y: 5,
                        width: 50,
                        height: 50,
                    },
                })
                .collect::<Vec<_>>(),
        ));
        let focused = Arc::new(Mutex::new(1));
        let manager = Manager::new(|| Observation {
            displays: two_displays(),
            ..observation()
        });
        *manager.tiler.lock().unwrap() = Tiler::new(Box::new(Desk {
            windows: windows.clone(),
            focused: focused.clone(),
        }));
        manager.update(|state| {
            state.requested = true;
            true
        });
        let no_gaps =
            || crate::tiling::TilingConfig::from_namespace(Some(&json!({"inner": 0, "outer": 0})));
        manager.tile(&mut Default::default(), no_gaps);
        let frame = |id: WindowId| {
            windows
                .lock()
                .unwrap()
                .iter()
                .find(|w| w.id == id)
                .unwrap()
                .frame
        };
        let active = |manager: &Manager| {
            snapshot(manager)["desks"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|desk| desk["active"] == true)
                .map(|desk| desk["name"].as_str().unwrap().to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(frame(1).width, 500);
        assert_eq!(frame(3).width, 800);
        assert_eq!(snapshot(&manager)["tiledWindows"], 3);

        // Sending without following keeps desk 1 selected and focuses the
        // window left on it, which now fills the display.
        let sent = frame(1);
        manager.desk_command("desk-send", Some("2"), false).unwrap();
        assert_eq!(*focused.lock().unwrap(), 2);
        assert_eq!(active(&manager), ["1", "6"]);
        assert_eq!(frame(1), sent);
        assert_eq!((frame(2).x, frame(2).width), (0, 1000));
        assert_eq!(snapshot(&manager)["tiledWindows"], 2);

        // Sending and following merges the window into desk 6's tree.
        manager
            .desk_command("desk-send-and-follow", Some("6"), false)
            .unwrap();
        assert_eq!(*focused.lock().unwrap(), 2);
        assert_eq!((frame(3).x, frame(3).width), (1000, 400));
        assert_eq!((frame(2).x, frame(2).width), (1400, 400));

        // Switching to desk 2 tiles the window sent there and focuses it.
        manager
            .desk_command("desk-switch", Some("2"), false)
            .unwrap();
        assert_eq!(*focused.lock().unwrap(), 1);
        assert_eq!(active(&manager), ["2", "6"]);
        assert_eq!((frame(1).x, frame(1).width), (0, 1000));

        // A bench sends the identified slot, not the focused window, and
        // never follows or focuses it. The existing desk tree still tiles.
        manager
            .desk_action("desk-send", Some("2"), true, |_| Ok(Some(3)))
            .unwrap();
        assert_eq!(*focused.lock().unwrap(), 1);
        assert_eq!(active(&manager), ["2", "6"]);
        assert_eq!(
            manager
                .state
                .lock()
                .unwrap()
                .desks
                .view(&crate::tiling::screens(&two_displays()))
                .members[&3],
            "2"
        );
        assert_eq!((frame(3).x, frame(3).width), (500, 500));
        // The landing selection uses the desk's last-focused window (2),
        // rather than the newly sent slot (3).
        manager
            .desk_action("desk-switch", Some("6"), true, |_| Ok(None))
            .unwrap();
        assert_eq!(*focused.lock().unwrap(), 2);
        assert_eq!(active(&manager), ["2", "6"]);
        let before = frame(3);
        assert_eq!(
            manager.desk_action("desk-send", Some("missing"), true, |_| Ok(Some(3))),
            Err("Unknown Workspace.".into())
        );
        assert_eq!(frame(3), before);
        // The unknown target falls back onto the saved monitor, without
        // turning a programmatic move into a manual drop on desk 6.
        let fallback = Rect {
            x: 1100,
            y: 30,
            width: 200,
            height: 300,
        };
        manager
            .bench_frame(
                |_| Ok(3),
                || {
                    windows
                        .lock()
                        .unwrap()
                        .iter_mut()
                        .find(|w| w.id == 3)
                        .unwrap()
                        .frame = fallback;
                    Ok(())
                },
            )
            .unwrap();
        for _ in 0..4 {
            manager.tile(&mut Default::default(), no_gaps);
        }
        assert_eq!(frame(3), fallback);
        assert_eq!(
            manager
                .state
                .lock()
                .unwrap()
                .desks
                .view(&crate::tiling::screens(&two_displays()))
                .members[&3],
            "2"
        );
        // Later manual changes are still recognised normally.
        windows
            .lock()
            .unwrap()
            .iter_mut()
            .find(|w| w.id == 3)
            .unwrap()
            .frame
            .x += 30;
        for _ in 0..3 {
            manager.tile(&mut Default::default(), no_gaps);
        }
        assert_eq!(
            manager
                .state
                .lock()
                .unwrap()
                .desks
                .view(&crate::tiling::screens(&two_displays()))
                .members[&3],
            "6"
        );
        assert_eq!(manager.state.lock().unwrap().recipe_starts, 0);
    }

    #[test]
    fn bench_routes_require_active_unpaused_management() {
        let manager = Manager::new(observation);
        for (requested, paused, permission, conflict, supported, error) in [
            (false, false, true, None, true, "disabled"),
            (true, true, true, None, true, "Window management is paused."),
            (true, false, false, None, true, "permissionRequired"),
            (true, false, true, Some("Other tiler"), true, "conflict"),
            (true, false, true, None, false, "unsupported"),
        ] {
            manager.update(|state| {
                state.requested = requested;
                state.paused = paused;
                state.observation.permission = permission;
                state.observation.conflict = conflict.map(str::to_owned);
                state.observation.supported = supported;
                true
            });
            assert_eq!(
                manager.desk_action("desk-send", Some("1"), true, |_| panic!(
                    "must not read or identify a window"
                )),
                Err(error.into())
            );
        }
    }

    #[test]
    fn a_declined_focus_neither_undoes_a_switch_nor_selects_the_old_desk_again() {
        use crate::tiling::{Desktop, Move, Observed, Rect, Tiler, WindowId};

        /// Focus on window 2 is declined, and its app's other window, 3,
        /// takes focus instead, as an app may when it is activated.
        struct Declining {
            focused: Arc<Mutex<WindowId>>,
            raised: Arc<Mutex<Vec<WindowId>>>,
        }

        impl Desktop for Declining {
            fn windows(&mut self) -> Result<Vec<Observed>, String> {
                Ok([(1, 10), (2, 400), (3, 700)]
                    .into_iter()
                    .map(|(id, x)| Observed {
                        id,
                        bundle_id: None,
                        app_name: "Editor".into(),
                        frame: Rect {
                            x,
                            y: 5,
                            width: 50,
                            height: 50,
                        },
                    })
                    .collect())
            }
            fn focused(&self) -> Result<WindowId, String> {
                Ok(*self.focused.lock().unwrap())
            }
            fn focus(&self, id: WindowId) -> Result<(), String> {
                if id == 2 {
                    *self.focused.lock().unwrap() = 3;
                    return Err("The requested window did not receive focus.".into());
                }
                *self.focused.lock().unwrap() = id;
                Ok(())
            }
            fn raise(&self, id: WindowId) -> Result<(), String> {
                self.raised.lock().unwrap().push(id);
                Ok(())
            }
            fn apply(&mut self, moves: &[Move]) {
                assert!(moves.is_empty(), "desks here never move windows");
            }
        }

        let focused = Arc::new(Mutex::new(2));
        let raised = Arc::new(Mutex::new(Vec::new()));
        let manager = Manager::new(|| Observation {
            displays: two_displays(),
            ..observation()
        });
        *manager.tiler.lock().unwrap() = Tiler::new(Box::new(Declining {
            focused: focused.clone(),
            raised: raised.clone(),
        }));
        manager.update(|state| {
            state.requested = true;
            true
        });
        let first = || {
            snapshot(&manager)["desks"]
                .as_array()
                .unwrap()
                .iter()
                .find(|desk| desk["active"] == true)
                .map(|desk| desk["name"].as_str().unwrap().to_owned())
        };
        // Desks only: paused, so nothing is tiled.
        manager.update(|state| {
            state.paused = true;
            true
        });
        manager.tile(&mut Default::default(), || Ok(Default::default()));
        manager.desk_command("desk-send", Some("2"), false).unwrap();
        assert_eq!(*focused.lock().unwrap(), 1);
        // Desk 1 keeps windows 1 and 3; 3 rises under the focused window 1.
        assert_eq!(*raised.lock().unwrap(), [3]);
        manager
            .desk_command("desk-switch", Some("2"), false)
            .unwrap();
        assert_eq!(*focused.lock().unwrap(), 3);
        assert_eq!(first().as_deref(), Some("2"));
        manager.tile(&mut Default::default(), || Ok(Default::default()));
        assert_eq!(first().as_deref(), Some("2"));
    }

    #[test]
    fn a_window_sent_across_displays_reaches_its_tile_after_a_refused_resize() {
        use crate::tiling::{Desktop, Move, Observed, Rect, Tiler, WindowId};

        /// Keeps a window's size on the first write after it crosses to
        /// another display, as macOS does for some apps.
        struct Crossing {
            windows: Arc<Mutex<Vec<Observed>>>,
            crossed: Arc<Mutex<bool>>,
        }

        impl Desktop for Crossing {
            fn windows(&mut self) -> Result<Vec<Observed>, String> {
                Ok(self.windows.lock().unwrap().clone())
            }
            fn focused(&self) -> Result<WindowId, String> {
                Ok(1)
            }
            fn focus(&self, _: WindowId) -> Result<(), String> {
                Ok(())
            }
            fn apply(&mut self, moves: &[Move]) {
                for m in moves {
                    for w in self.windows.lock().unwrap().iter_mut() {
                        if w.id == m.id {
                            let crossing = (w.frame.x < 1000) != (m.frame.x < 1000);
                            let mut crossed = self.crossed.lock().unwrap();
                            if crossing {
                                *crossed = true;
                                w.frame.x = m.frame.x;
                                w.frame.y = m.frame.y;
                                w.frame.height = w.frame.height.min(500);
                            } else if std::mem::take(&mut *crossed) {
                                // The first resize after crossing is refused.
                            } else {
                                w.frame = m.frame;
                            }
                        }
                    }
                }
            }
        }

        let windows = Arc::new(Mutex::new(vec![Observed {
            id: 1,
            bundle_id: None,
            app_name: "TextEdit".into(),
            frame: Rect {
                x: 10,
                y: 10,
                width: 600,
                height: 480,
            },
        }]));
        let manager = Manager::new(|| Observation {
            displays: two_displays(),
            ..observation()
        });
        *manager.tiler.lock().unwrap() = Tiler::new(Box::new(Crossing {
            windows: windows.clone(),
            crossed: Default::default(),
        }));
        manager.update(|state| {
            state.requested = true;
            true
        });
        let no_gaps =
            || crate::tiling::TilingConfig::from_namespace(Some(&json!({"inner": 0, "outer": 0})));
        let mut config = Default::default();
        manager.tile(&mut config, no_gaps);
        manager
            .desk_command("desk-send-and-follow", Some("7"), false)
            .unwrap();
        for _ in 0..4 {
            manager.tile(&mut config, no_gaps);
        }
        let frame = windows.lock().unwrap()[0].frame;
        assert_eq!(
            (frame.x, frame.y, frame.width, frame.height),
            (1000, 0, 800, 500)
        );
    }

    #[test]
    fn nested_recipes_notify_and_yield_until_the_last_reservation_finishes() {
        let manager = Arc::new(Manager::new(observation));
        manager.update(|state| {
            state.requested = true;
            true
        });
        let (ready, waiting) = std::sync::mpsc::channel();
        let watching = manager.clone();
        let waiter = std::thread::spawn(move || {
            let state = watching.state.lock().unwrap();
            let revision = state.revision;
            ready.send(()).unwrap();
            let (state, timeout) = watching
                .changed
                .wait_timeout_while(state, Duration::from_secs(2), |state| {
                    state.revision == revision
                })
                .unwrap();
            assert!(!timeout.timed_out());
            assert_eq!(state.ownership(), "workspaceRecipe");
            assert_eq!(state.revision, revision + 1);
        });
        waiting.recv_timeout(Duration::from_secs(2)).unwrap();
        manager.recipe(true);
        waiter.join().unwrap();
        manager.recipe(true);
        assert_eq!(snapshot(&manager)["revision"], 2);
        manager.recipe(false);
        assert_eq!(snapshot(&manager)["ownership"], "workspaceRecipe");
        assert_eq!(snapshot(&manager)["revision"], 2);
        manager.recipe(false);
        assert_eq!(snapshot(&manager)["ownership"], "manager");
        assert_eq!(snapshot(&manager)["revision"], 3);
        manager.recipe(false);
        assert_eq!(snapshot(&manager)["revision"], 3);
    }

    struct IsolatedDesktopState {
        windows: Vec<crate::tiling::Observed>,
        /// Windows that are currently minimised, fullscreen or excluded/protected:
        /// live in `known_ids` (so membership persists) but absent from `windows()`.
        hidden_or_protected: std::collections::BTreeSet<crate::tiling::WindowId>,
        focused: Option<crate::tiling::WindowId>,
        raised: Vec<crate::tiling::WindowId>,
        closed: Vec<crate::tiling::WindowId>,
        topology: Topology,
        stale: std::collections::BTreeSet<crate::tiling::WindowId>,
        unavailable: std::collections::BTreeSet<crate::tiling::WindowId>,
        permission_lost: bool,
        fresh_snapshot: bool,
        refuse_parking: Option<crate::tiling::WindowId>,
        written: Vec<crate::tiling::Move>,
    }

    struct IsolatedFake(Arc<Mutex<IsolatedDesktopState>>);

    impl IsolatedFake {
        fn identity(
            id: crate::tiling::WindowId,
            bundle_id: &str,
        ) -> crate::tiling::isolation::Identity {
            crate::tiling::isolation::Identity {
                pid: 400 + (id as i32 / 100),
                started: (100, 200),
                bundle_id: bundle_id.to_owned(),
                identifier: format!("ax-win-{id}"),
                number: id as u32,
            }
        }
    }

    impl crate::tiling::Desktop for IsolatedFake {
        fn windows(&mut self) -> Result<Vec<crate::tiling::Observed>, String> {
            let state = self.0.lock().unwrap();
            if state.permission_lost {
                return Err("Accessibility permission required.".into());
            }
            Ok(state
                .windows
                .iter()
                .filter(|w| !state.hidden_or_protected.contains(&w.id))
                .cloned()
                .collect())
        }

        fn focused(&self) -> Result<crate::tiling::WindowId, String> {
            let state = self.0.lock().unwrap();
            if state.permission_lost {
                return Err("Accessibility permission required.".into());
            }
            state
                .focused
                .filter(|id| !state.hidden_or_protected.contains(id))
                .ok_or_else(|| "No eligible focused window.".into())
        }

        fn live_frame(&self, id: crate::tiling::WindowId) -> Result<crate::tiling::Rect, String> {
            let state = self.0.lock().unwrap();
            if state.hidden_or_protected.contains(&id) {
                return Err("Window is not eligible.".into());
            }
            state
                .windows
                .iter()
                .find(|w| w.id == id)
                .map(|w| w.frame)
                .ok_or_else(|| "Window closed.".into())
        }

        fn focus(&self, id: crate::tiling::WindowId) -> Result<(), String> {
            let mut state = self.0.lock().unwrap();
            state.focused = Some(id);
            Ok(())
        }

        fn raise(&self, id: crate::tiling::WindowId) -> Result<(), String> {
            self.0.lock().unwrap().raised.push(id);
            Ok(())
        }

        fn close(&self, id: crate::tiling::WindowId) -> Result<(), String> {
            let mut state = self.0.lock().unwrap();
            state.closed.push(id);
            state.windows.retain(|w| w.id != id);
            Ok(())
        }

        fn known_ids(&self) -> Option<std::collections::BTreeSet<crate::tiling::WindowId>> {
            Some(
                self.0
                    .lock()
                    .unwrap()
                    .windows
                    .iter()
                    .map(|w| w.id)
                    .collect(),
            )
        }

        fn stale(&self) -> std::collections::BTreeSet<crate::tiling::WindowId> {
            self.0.lock().unwrap().stale.clone()
        }

        fn isolation_topology(&self) -> Result<Topology, String> {
            Ok(self.0.lock().unwrap().topology.clone())
        }

        fn fresh_isolation_snapshot(&self) -> bool {
            self.0.lock().unwrap().fresh_snapshot
        }

        fn isolation_identity(
            &self,
            id: crate::tiling::WindowId,
        ) -> Result<crate::tiling::isolation::Identity, crate::tiling::isolation::IdentityError>
        {
            use crate::tiling::isolation::IdentityError;
            let state = self.0.lock().unwrap();
            if state.permission_lost {
                return Err(IdentityError::Read(
                    "Accessibility permission required.".into(),
                ));
            }
            if state.unavailable.contains(&id) {
                return Err(IdentityError::Window {
                    number: None,
                    reason: "Ambiguous or protected window identity.",
                });
            }
            let window = state
                .windows
                .iter()
                .find(|w| w.id == id && !state.hidden_or_protected.contains(&w.id))
                .ok_or_else(|| "Window unavailable.".to_owned())?;
            let bundle = window.bundle_id.as_deref().unwrap_or("org.nimble.App");
            Ok(Self::identity(id, bundle))
        }

        fn resolve_isolation(
            &mut self,
            key: &crate::tiling::isolation::Identity,
        ) -> Result<
            Option<(crate::tiling::WindowId, crate::tiling::Rect)>,
            crate::tiling::isolation::IdentityError,
        > {
            let state = self.0.lock().unwrap();
            let id = u64::from(key.number);
            if state.permission_lost {
                return Err(crate::tiling::isolation::IdentityError::Read(
                    "Accessibility permission required.".into(),
                ));
            }
            if state.unavailable.contains(&id) || state.hidden_or_protected.contains(&id) {
                return Err(key.refusal("Protected, stale or ambiguous identity."));
            }
            Ok(state.windows.iter().find(|w| w.id == id).and_then(|w| {
                let bundle = w.bundle_id.as_deref().unwrap_or("org.nimble.App");
                (Self::identity(id, bundle) == *key).then_some((id, w.frame))
            }))
        }

        fn apply(&mut self, moves: &[crate::tiling::Move]) {
            let mut state = self.0.lock().unwrap();
            for &movement in moves {
                state.written.push(movement);
                if state.refuse_parking == Some(movement.id)
                    && state
                        .topology
                        .iter()
                        .any(|(_, bounds)| movement.frame.y == bounds.y + bounds.height - 1)
                {
                    continue;
                }
                if let Some(window) = state.windows.iter_mut().find(|w| w.id == movement.id) {
                    window.frame = movement.frame;
                }
            }
        }
    }

    fn isolated_displays() -> Value {
        json!([
            {"id":"ext","name":"HISENSE","primary":true,"appKitScreenIndex":0,
             "workArea":{"x":0,"y":20,"width":1000,"height":760}},
            {"id":"int","name":"Retina","primary":false,"builtIn":true,"appKitScreenIndex":1,
             "workArea":{"x":1000,"y":20,"width":800,"height":480}}
        ])
    }

    fn isolated_topology() -> Topology {
        vec![
            (
                1,
                crate::tiling::Rect {
                    x: 0,
                    y: 0,
                    width: 1000,
                    height: 800,
                },
            ),
            (
                2,
                crate::tiling::Rect {
                    x: 1000,
                    y: 0,
                    width: 800,
                    height: 500,
                },
            ),
        ]
    }

    fn observed_win(
        id: crate::tiling::WindowId,
        bundle_id: &str,
        app_name: &str,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
    ) -> crate::tiling::Observed {
        crate::tiling::Observed {
            id,
            bundle_id: Some(bundle_id.into()),
            app_name: app_name.into(),
            frame: crate::tiling::Rect {
                x,
                y,
                width,
                height,
            },
        }
    }

    fn isolated_manager(
        desktop: Arc<Mutex<IsolatedDesktopState>>,
        obs: Arc<Mutex<Observation>>,
        journal: std::path::PathBuf,
    ) -> Manager {
        let obs_reader = obs.clone();
        let manager = Manager::with_config(
            move || obs_reader.lock().unwrap().clone(),
            move || Ok(desks::Config::legacy()),
            Box::new(IsolatedFake(desktop)),
        );
        manager.update(|state| {
            state.requested = true;
            state.isolation = Isolation::open(Ok(journal));
            true
        });
        manager.refresh();
        manager
    }

    fn rider_config(float_rider: bool) -> crate::tiling::TilingConfig {
        let float = if float_rider {
            json!([{"bundleId": "com.jetbrains.rider"}])
        } else {
            json!([])
        };
        crate::tiling::TilingConfig::from_namespace(Some(&json!({
            "inner": 0,
            "outer": 0,
            "float": float
        })))
        .unwrap()
    }

    fn frame_in(
        desktop: &Arc<Mutex<IsolatedDesktopState>>,
        id: crate::tiling::WindowId,
    ) -> crate::tiling::Rect {
        desktop
            .lock()
            .unwrap()
            .windows
            .iter()
            .find(|w| w.id == id)
            .unwrap()
            .frame
    }

    #[test]
    fn isolated_rider_rule_alt_x_empty_desk_duplicate_titles_and_rule_changes() {
        let dir = tempfile::tempdir().unwrap();
        let journal = dir.path().join("desk-recovery.json");
        let rider_a_initial = crate::tiling::Rect {
            x: 120,
            y: 90,
            width: 420,
            height: 300,
        };
        let rider_b_initial = crate::tiling::Rect {
            x: 560,
            y: 130,
            width: 360,
            height: 260,
        };
        let overlay_initial = crate::tiling::Rect {
            x: 420,
            y: 700,
            width: 120,
            height: 40,
        };
        let desktop = Arc::new(Mutex::new(IsolatedDesktopState {
            windows: vec![
                observed_win(1, "com.mitchellh.ghostty", "Ghostty", 10, 40, 300, 300),
                // Two Rider windows sharing the same app/title keep independent frames and identities.
                observed_win(2, "com.jetbrains.rider", "Rider", 120, 90, 420, 300),
                observed_win(3, "com.jetbrains.rider", "Rider", 560, 130, 360, 260),
                observed_win(4, "com.apple.Safari", "Safari", 40, 40, 300, 300),
                observed_win(5, "com.openwhispr.app", "OpenWhispr", 420, 700, 120, 40),
            ],
            hidden_or_protected: Default::default(),
            focused: Some(1),
            raised: Vec::new(),
            closed: Vec::new(),
            topology: isolated_topology(),
            stale: Default::default(),
            unavailable: Default::default(),
            permission_lost: false,
            fresh_snapshot: true,
            refuse_parking: None,
            written: Vec::new(),
        }));
        let obs = Arc::new(Mutex::new(Observation {
            displays: isolated_displays(),
            ..observation()
        }));
        let manager = isolated_manager(desktop.clone(), obs.clone(), journal);
        let mut config = rider_config(true);
        let float_on = || Ok(rider_config(true));

        // Initial tick puts all HISENSE windows on desk 1, tiling only Ghostty and Safari.
        manager.tile(&mut config, float_on);
        assert_eq!(snapshot(&manager)["tiledWindows"], 2);
        assert_eq!(frame_in(&desktop, 2), rider_a_initial);
        assert_eq!(frame_in(&desktop, 3), rider_b_initial);

        // Move Safari (4) to desk 2 (inactive) so desk 1 has Ghostty + both Rider floats,
        // and desk 2 has Safari (parked).
        desktop.lock().unwrap().focused = Some(4);
        manager.desk_command("desk-send", Some("2"), false).unwrap();
        assert_eq!(snapshot(&manager)["deskMode"], "isolated");
        assert_eq!(snapshot(&manager)["tiledWindows"], 1);
        assert!(frame_in(&desktop, 4).x >= 999 || frame_in(&desktop, 4).y >= 799);

        // Hand-move both Rider windows to distinct positions.
        let rider_a_moved = crate::tiling::Rect {
            x: 180,
            y: 110,
            width: 450,
            height: 320,
        };
        let rider_b_moved = crate::tiling::Rect {
            x: 520,
            y: 220,
            width: 340,
            height: 250,
        };
        for w in &mut desktop.lock().unwrap().windows {
            if w.id == 2 {
                w.frame = rider_a_moved;
            } else if w.id == 3 {
                w.frame = rider_b_moved;
            }
        }
        manager.tile(&mut config, float_on);

        // Switch desk 1 -> desk 2: Ghostty AND both Rider floats park; Safari restores;
        // OpenWhispr overlay stays visible at its frame.
        manager
            .desk_command("desk-switch", Some("2"), false)
            .unwrap();
        assert_eq!(snapshot(&manager)["deskMode"], "isolated");
        for id in [1, 2, 3] {
            let f = frame_in(&desktop, id);
            assert!(f.x >= 999 && f.y >= 799, "window {id} should park: {f:?}");
        }
        assert_eq!(
            frame_in(&desktop, 4),
            crate::tiling::Rect {
                x: 0,
                y: 20,
                width: 1000,
                height: 760
            }
        );
        assert_eq!(frame_in(&desktop, 5), overlay_initial);

        // Switch back desk 2 -> desk 1: both Rider windows return to their exact hand-moved frames.
        manager
            .desk_command("desk-switch", Some("1"), false)
            .unwrap();
        assert_eq!(frame_in(&desktop, 2), rider_a_moved);
        assert_eq!(frame_in(&desktop, 3), rider_b_moved);
        assert_eq!(snapshot(&manager)["tiledWindows"], 1);

        // Switch desk 1 -> empty desk 3: Ghostty AND both Rider floats park; overlay stays visible.
        manager
            .desk_command("desk-switch", Some("3"), false)
            .unwrap();
        assert_eq!(snapshot(&manager)["deskMode"], "isolated");
        for id in [1, 2, 3] {
            let f = frame_in(&desktop, id);
            assert!(
                f.x >= 999 && f.y >= 799,
                "window {id} should park on empty desk"
            );
        }
        assert_eq!(frame_in(&desktop, 5), overlay_initial);
        manager
            .desk_command("desk-switch", Some("1"), false)
            .unwrap();
        assert_eq!(frame_in(&desktop, 2), rider_a_moved);
        assert_eq!(frame_in(&desktop, 3), rider_b_moved);

        // Manually float Ghostty with Alt+X, hand-move it, and verify it parks and restores too.
        desktop.lock().unwrap().focused = Some(1);
        manager.window_action(Action::Float, &config).unwrap();
        assert_eq!(snapshot(&manager)["tiledWindows"], 0);
        let ghostty_moved = crate::tiling::Rect {
            x: 40,
            y: 60,
            width: 380,
            height: 280,
        };
        desktop.lock().unwrap().windows[0].frame = ghostty_moved;
        manager.tile(&mut config, float_on);
        manager
            .desk_command("desk-switch", Some("2"), false)
            .unwrap();
        assert!(frame_in(&desktop, 1).x >= 999);
        manager
            .desk_command("desk-switch", Some("1"), false)
            .unwrap();
        assert_eq!(frame_in(&desktop, 1), ghostty_moved);
        assert_eq!(snapshot(&manager)["tiledWindows"], 0);

        // Un-float Ghostty and Rider A with Alt+X: both join desk 1's tile tree and park as tiles.
        desktop.lock().unwrap().focused = Some(1);
        manager.window_action(Action::Float, &config).unwrap();
        desktop.lock().unwrap().focused = Some(2);
        manager.window_action(Action::Float, &config).unwrap();
        assert_eq!(snapshot(&manager)["tiledWindows"], 2);
        manager
            .desk_command("desk-switch", Some("2"), false)
            .unwrap();
        assert!(frame_in(&desktop, 2).x >= 999);
        manager
            .desk_command("desk-switch", Some("1"), false)
            .unwrap();
        assert_eq!(frame_in(&desktop, 2).width, 500);
        // Re-float Rider A with Alt+X: returns to its saved hand-moved floating frame.
        desktop.lock().unwrap().focused = Some(2);
        manager.window_action(Action::Float, &config).unwrap();
        assert_eq!(frame_in(&desktop, 2), rider_a_moved);
        assert_eq!(snapshot(&manager)["tiledWindows"], 1);

        // Rule change while Rider windows are parked: removing Rider's float rule recovers parked
        // windows safely and tiles Rider when its desk is selected.
        manager
            .desk_command("desk-switch", Some("2"), false)
            .unwrap();
        assert!(frame_in(&desktop, 2).x >= 999);
        manager.tile(&mut config, || Ok(rider_config(false)));
        // Parked windows were recovered on config change; switching to desk 1 now tiles Rider too.
        manager
            .desk_command("desk-switch", Some("1"), false)
            .unwrap();
        assert_eq!(snapshot(&manager)["tiledWindows"], 3);
        assert_eq!(
            frame_in(&desktop, 2).width + frame_in(&desktop, 3).width + frame_in(&desktop, 1).width,
            1000
        );
    }

    #[test]
    fn sticky_overlay_follows_and_close_others_stays_tiled_only() {
        let dir = tempfile::tempdir().unwrap();
        let journal = dir.path().join("desk-recovery.json");
        let desktop = Arc::new(Mutex::new(IsolatedDesktopState {
            windows: vec![
                observed_win(1, "com.mitchellh.ghostty", "Ghostty", 10, 40, 300, 300),
                observed_win(2, "com.apple.Safari", "Safari", 20, 40, 300, 300),
                observed_win(3, "com.jetbrains.rider", "Rider", 150, 120, 400, 300),
                observed_win(4, "com.apple.mail", "Mail", 1050, 40, 300, 300),
                observed_win(5, "com.openwhispr.app", "OpenWhispr", 400, 700, 120, 40),
            ],
            hidden_or_protected: Default::default(),
            focused: Some(1),
            raised: Vec::new(),
            closed: Vec::new(),
            topology: isolated_topology(),
            stale: Default::default(),
            unavailable: Default::default(),
            permission_lost: false,
            fresh_snapshot: true,
            refuse_parking: None,
            written: Vec::new(),
        }));
        let obs = Arc::new(Mutex::new(Observation {
            displays: isolated_displays(),
            ..observation()
        }));

        // The overlay follows across displays immediately without parking
        // or taking focus, records its transfer so Bring all windows back restores it,
        // refuses Alt+X and desk-send, and CloseOthers stays tiled-only.
        let iso_mgr = isolated_manager(desktop.clone(), obs, journal);
        let mut config = rider_config(true);
        let float_on = || Ok(rider_config(true));
        let overlay_on_ext = crate::tiling::Rect {
            x: 400,
            y: 700,
            width: 120,
            height: 40,
        };
        desktop.lock().unwrap().windows[4].frame = overlay_on_ext;
        desktop.lock().unwrap().focused = Some(1);
        iso_mgr.tile(&mut config, float_on);
        iso_mgr
            .desk_command("desk-switch", Some("6"), false)
            .unwrap();
        assert_eq!(desktop.lock().unwrap().focused, Some(4));
        assert!(frame_in(&desktop, 5).x >= 1000 && frame_in(&desktop, 5).x < 1799);

        // Overlay refuses Alt+X and desk-send.
        desktop.lock().unwrap().focused = Some(5);
        assert!(iso_mgr.window_action(Action::Float, &config).is_err());
        assert!(iso_mgr.desk_command("desk-send", Some("1"), false).is_err());

        // Close others is tiled-only: focused on Rider refuses; focused on Ghostty closes Safari
        // while leaving Rider and OpenWhispr untouched.
        iso_mgr
            .desk_command("desk-switch", Some("1"), false)
            .unwrap();
        desktop.lock().unwrap().focused = Some(3);
        assert!(iso_mgr.window_action(Action::CloseOthers, &config).is_err());
        desktop.lock().unwrap().focused = Some(1);
        iso_mgr.window_action(Action::CloseOthers, &config).unwrap();
        assert_eq!(desktop.lock().unwrap().closed, vec![2]);
        assert!(desktop.lock().unwrap().windows.iter().any(|w| w.id == 3));
        assert!(desktop.lock().unwrap().windows.iter().any(|w| w.id == 5));

        // Switch back to Built-in so the overlay moves across displays in isolated mode, then
        // verify Bring all windows back returns the overlay to its original frame on HISENSE.
        iso_mgr
            .desk_command("desk-switch", Some("6"), false)
            .unwrap();
        assert!(frame_in(&desktop, 5).x >= 1000);
        iso_mgr.recover(true).unwrap();
        assert_eq!(frame_in(&desktop, 5), overlay_on_ext);
    }

    #[test]
    fn a_mirrored_display_is_skipped_by_name_while_the_other_display_still_hides() {
        let dir = tempfile::tempdir().unwrap();
        let journal = dir.path().join("desk-recovery.json");
        let desktop = Arc::new(Mutex::new(IsolatedDesktopState {
            windows: vec![
                observed_win(1, "com.mitchellh.ghostty", "Ghostty", 10, 40, 300, 300),
                observed_win(2, "com.apple.Safari", "Safari", 20, 40, 300, 300),
            ],
            hidden_or_protected: Default::default(),
            focused: Some(1),
            raised: Vec::new(),
            closed: Vec::new(),
            // The Retina display is mirrored, so the native sample leaves it out.
            topology: vec![isolated_topology()[0]],
            stale: Default::default(),
            unavailable: Default::default(),
            permission_lost: false,
            fresh_snapshot: true,
            refuse_parking: None,
            written: Vec::new(),
        }));
        let obs = Arc::new(Mutex::new(Observation {
            displays: isolated_displays(),
            ..observation()
        }));
        let manager = isolated_manager(desktop.clone(), obs, journal);
        let mut config = rider_config(false);
        let float_off = || Ok(rider_config(false));
        manager.tile(&mut config, float_off);
        desktop.lock().unwrap().focused = Some(2);
        manager.desk_command("desk-send", Some("2"), false).unwrap();
        assert!(frame_in(&desktop, 2).x >= 999 || frame_in(&desktop, 2).y >= 799);
        let status = snapshot(&manager);
        assert_eq!(status["workspaceMode"], "isolated");
        let reason = status["workspaceFallbackReason"].as_str().unwrap();
        assert!(reason.contains("Skipped Retina"), "{reason}");
        assert!(!reason.contains("HISENSE"), "{reason}");
    }

    #[test]
    fn sending_floats_across_displays_alone_in_move_all_and_via_bench_preserves_size_and_focus() {
        let dir = tempfile::tempdir().unwrap();
        let journal = dir.path().join("desk-recovery.json");
        let desktop = Arc::new(Mutex::new(IsolatedDesktopState {
            windows: vec![
                observed_win(1, "com.mitchellh.ghostty", "Ghostty", 10, 40, 300, 300),
                // Oversize Rider window larger than Built-in (800x480) to verify work-area fitting.
                observed_win(2, "com.jetbrains.rider", "Rider", 80, 60, 920, 600),
                // Secondary Rider window that fits Built-in and should retain its exact size.
                observed_win(3, "com.jetbrains.rider", "Rider", 650, 300, 320, 220),
                observed_win(4, "com.apple.mail", "Mail", 1050, 40, 300, 300),
                observed_win(5, "com.openwhispr.app", "OpenWhispr", 400, 700, 120, 40),
            ],
            hidden_or_protected: Default::default(),
            focused: Some(1),
            raised: Vec::new(),
            closed: Vec::new(),
            topology: isolated_topology(),
            stale: Default::default(),
            unavailable: Default::default(),
            permission_lost: false,
            fresh_snapshot: true,
            refuse_parking: None,
            written: Vec::new(),
        }));
        let obs = Arc::new(Mutex::new(Observation {
            displays: isolated_displays(),
            ..observation()
        }));
        let manager = isolated_manager(desktop.clone(), obs, journal);
        let mut config = rider_config(true);
        let float_on = || Ok(rider_config(true));
        manager.tile(&mut config, float_on);
        assert_eq!(snapshot(&manager)["tiledWindows"], 2); // Ghostty on ext, Mail on int

        // 1. Single desk-send of oversize Rider (2) to active desk 6 (Built-in):
        //    fits into Built-in's work area (800x480), does not retile Mail, keeps focus on desk 1
        //    (Ghostty), and leaves OpenWhispr on HISENSE.
        desktop.lock().unwrap().focused = Some(2);
        manager.desk_command("desk-send", Some("6"), false).unwrap();
        assert_eq!(
            frame_in(&desktop, 2),
            crate::tiling::Rect {
                x: 1000,
                y: 20,
                width: 800,
                height: 480,
            }
        );
        assert_eq!(
            frame_in(&desktop, 4),
            crate::tiling::Rect {
                x: 1000,
                y: 20,
                width: 800,
                height: 480,
            }
        );
        assert_eq!(desktop.lock().unwrap().focused, Some(1));
        assert_eq!(manager.hook_focus().focused().unwrap().desk, "1");
        assert!(frame_in(&desktop, 5).x < 1000);
        assert_eq!(snapshot(&manager)["tiledWindows"], 2);

        // 2. Single desk-send of secondary Rider (3) to INACTIVE desk 7 (Built-in):
        //    parks Rider 3 in Built-in's corner with activation fitted to Built-in and retains size.
        desktop.lock().unwrap().focused = Some(3);
        manager.desk_command("desk-send", Some("7"), false).unwrap();
        assert_eq!(desktop.lock().unwrap().focused, Some(1));
        assert!(frame_in(&desktop, 3).x >= 1799 && frame_in(&desktop, 3).y >= 499);
        manager
            .desk_command("desk-switch", Some("7"), false)
            .unwrap();
        let rider_3_on_int = frame_in(&desktop, 3);
        assert_eq!((rider_3_on_int.width, rider_3_on_int.height), (320, 220));
        assert!(rider_3_on_int.x >= 1000 && rider_3_on_int.x + rider_3_on_int.width <= 1800);
        assert!(rider_3_on_int.y >= 20 && rider_3_on_int.y + rider_3_on_int.height <= 500);
        assert_eq!(snapshot(&manager)["tiledWindows"], 1); // Only Ghostty on ext; Rider 3 floats

        // 3. Single desk-send-and-follow of Rider 3 back to desk 1 (HISENSE):
        //    retains size, follows focus to Rider 3, moves overlay back to HISENSE.
        desktop.lock().unwrap().focused = Some(3);
        manager
            .desk_command("desk-send-and-follow", Some("1"), false)
            .unwrap();
        assert_eq!(desktop.lock().unwrap().focused, Some(3));
        assert_eq!(manager.hook_focus().focused().unwrap().desk, "1");
        assert_eq!(
            (frame_in(&desktop, 3).width, frame_in(&desktop, 3).height),
            (320, 220)
        );
        assert!(frame_in(&desktop, 3).x < 1000);
        assert!(frame_in(&desktop, 5).x < 1000);

        // 4. Bench-routed float (Rider 3) in isolated mode succeeds (never falls back to saved
        //    rectangles), retains size on Built-in, does not retile or steal focus.
        desktop.lock().unwrap().focused = Some(1);
        manager
            .desk_action("desk-send", Some("7"), true, |_| Ok(Some(3)))
            .unwrap();
        assert_eq!(desktop.lock().unwrap().focused, Some(1));
        assert_eq!(
            (frame_in(&desktop, 3).width, frame_in(&desktop, 3).height),
            (320, 220)
        );
        assert!(frame_in(&desktop, 3).x >= 1000 && frame_in(&desktop, 3).x < 1799);
        assert_eq!(snapshot(&manager)["tiledWindows"], 1);

        // 5. Mixed desk-move-all-then-switch (Ghostty tile + Rider 3 float back on desk 1 -> desk 6):
        //    Ghostty tiles alongside Mail on desk 6; Rider 3 stays floating with retained size;
        //    OpenWhispr follows to Built-in without taking focus.
        manager
            .desk_action("desk-send", Some("1"), true, |_| Ok(Some(3)))
            .unwrap();
        desktop.lock().unwrap().focused = Some(1);
        manager
            .desk_command("desk-move-all-then-switch", Some("6"), false)
            .unwrap();
        assert_eq!(manager.hook_focus().focused().unwrap().desk, "6");
        assert_eq!(desktop.lock().unwrap().focused, Some(1));
        assert_eq!(snapshot(&manager)["tiledWindows"], 2); // Mail + Ghostty tiled on desk 6
        assert_eq!(frame_in(&desktop, 1).width, 400);
        assert_eq!(frame_in(&desktop, 4).width, 400);
        // Rider 2 and Rider 3 remain floating on desk 6 (never inserted into tile tree).
        assert_eq!(
            (frame_in(&desktop, 3).width, frame_in(&desktop, 3).height),
            (320, 220)
        );
        assert!(frame_in(&desktop, 3).x >= 1000 && frame_in(&desktop, 3).x + 320 <= 1800);
        assert!(frame_in(&desktop, 5).x >= 1000);
    }

    #[test]
    fn all_refused_switch_selects_the_destination_and_retries_without_reset() {
        let dir = tempfile::tempdir().unwrap();
        let journal = dir.path().join("desk-recovery.json");
        let desktop = Arc::new(Mutex::new(IsolatedDesktopState {
            windows: vec![
                observed_win(1, "com.apple.TextEdit", "TextEdit", 1100, 60, 200, 200),
                observed_win(2, "com.apple.TextEdit", "TextEdit", 1400, 80, 250, 230),
            ],
            hidden_or_protected: Default::default(),
            focused: Some(1),
            raised: vec![],
            closed: vec![],
            topology: isolated_topology(),
            stale: Default::default(),
            unavailable: [1, 2].into(),
            permission_lost: false,
            fresh_snapshot: true,
            refuse_parking: None,
            written: vec![],
        }));
        let obs = Arc::new(Mutex::new(Observation {
            displays: isolated_displays(),
            ..observation()
        }));
        let manager = isolated_manager(desktop.clone(), obs, journal.clone());
        let mut config = rider_config(false);
        let mut tick = || manager.tile(&mut config, || Ok(rider_config(false)));
        let select = |desk| {
            manager
                .desk_command("desk-switch", Some(desk), false)
                .unwrap()
        };
        tick();
        select("6");
        let before = [frame_in(&desktop, 1), frame_in(&desktop, 2)];
        desktop.lock().unwrap().written.clear();
        select("7");
        tick();
        assert_eq!(manager.state.lock().unwrap().desks.focus().0, "7");
        let status = snapshot(&manager);
        assert_eq!(status["workspaceMode"], "isolated");
        let reason = status["workspaceFallbackReason"].as_str().unwrap();
        for id in [1, 2] {
            assert!(reason.contains(&format!("TextEdit tracked window {id}")));
        }
        assert_eq!([frame_in(&desktop, 1), frame_in(&desktop, 2)], before);
        assert!(desktop.lock().unwrap().written.is_empty());
        assert!(!journal.exists());

        desktop.lock().unwrap().windows.retain(|w| w.id == 1);
        tick();
        assert!(
            !snapshot(&manager)["workspaceFallbackReason"]
                .as_str()
                .unwrap()
                .contains("window 2")
        );
        desktop.lock().unwrap().unavailable.clear();
        select("6");
        assert!(snapshot(&manager)["workspaceFallbackReason"].is_null());
        let original = frame_in(&desktop, 1);
        select("7");
        assert_eq!(snapshot(&manager)["workspaceMode"], "isolated");
        assert!(frame_in(&desktop, 1).x >= 1799);
        select("6");
        assert_eq!(frame_in(&desktop, 1), original);
    }

    #[test]
    fn the_next_switch_retries_hiding_after_a_verified_rollback() {
        let dir = tempfile::tempdir().unwrap();
        let desktop = Arc::new(Mutex::new(IsolatedDesktopState {
            windows: vec![
                observed_win(
                    1,
                    "com.microsoft.edgemac",
                    "Microsoft Edge",
                    10,
                    40,
                    300,
                    300,
                ),
                observed_win(2, "com.jetbrains.rider", "Rider", 180, 110, 420, 300),
            ],
            hidden_or_protected: Default::default(),
            focused: Some(1),
            raised: Vec::new(),
            closed: Vec::new(),
            topology: isolated_topology(),
            stale: Default::default(),
            unavailable: Default::default(),
            permission_lost: false,
            fresh_snapshot: true,
            refuse_parking: None,
            written: Vec::new(),
        }));
        let obs = Arc::new(Mutex::new(Observation {
            displays: isolated_displays(),
            ..observation()
        }));
        let manager = isolated_manager(desktop.clone(), obs, dir.path().join("recovery.json"));
        let mut config = rider_config(true);
        manager.tile(&mut config, || Ok(rider_config(true)));
        let original = [frame_in(&desktop, 1), frame_in(&desktop, 2)];
        desktop.lock().unwrap().refuse_parking = Some(2);

        let switch = |target| manager.desk_command("desk-switch", Some(target), false);
        let error = switch("2").unwrap_err();
        assert_eq!(error, "A window did not reach its requested frame.");
        assert_eq!([frame_in(&desktop, 1), frame_in(&desktop, 2)], original);
        manager.refresh();
        assert!(!manager.state.lock().unwrap().recovery_pending());
        assert_eq!(snapshot(&manager)["workspaceFallbackReason"], error);

        desktop.lock().unwrap().refuse_parking = None;
        switch("2").unwrap();
        assert_eq!(manager.state.lock().unwrap().desks.focus().0, "2");
        assert!(frame_in(&desktop, 1).x >= 999);
        assert!(frame_in(&desktop, 2).x >= 999);
        assert!(snapshot(&manager)["workspaceFallbackReason"].is_null());

        switch("1").unwrap();
        assert_eq!([frame_in(&desktop, 1), frame_in(&desktop, 2)], original);
    }

    #[test]
    fn isolated_floats_handle_hotplug_permission_loss_protected_windows_crash_replay_and_bring_all_back()
     {
        let dir = tempfile::tempdir().unwrap();
        let journal = dir.path().join("desk-recovery.json");
        let rider_ext = crate::tiling::Rect {
            x: 180,
            y: 110,
            width: 420,
            height: 300,
        };
        let rider_int = crate::tiling::Rect {
            x: 1120,
            y: 80,
            width: 360,
            height: 240,
        };
        let minimised_frame = crate::tiling::Rect {
            x: 200,
            y: 200,
            width: 300,
            height: 200,
        };
        let desktop = Arc::new(Mutex::new(IsolatedDesktopState {
            windows: vec![
                observed_win(1, "com.mitchellh.ghostty", "Ghostty", 10, 40, 300, 300),
                observed_win(2, "com.jetbrains.rider", "Rider", 180, 110, 420, 300),
                observed_win(3, "com.jetbrains.rider", "Rider", 1120, 80, 360, 240),
                // Minimised/fullscreen/protected float: never moved on speculation.
                observed_win(4, "com.jetbrains.rider", "Rider", 200, 200, 300, 200),
            ],
            hidden_or_protected: [4].into(),
            focused: Some(1),
            raised: Vec::new(),
            closed: Vec::new(),
            topology: isolated_topology(),
            stale: Default::default(),
            unavailable: Default::default(),
            permission_lost: false,
            fresh_snapshot: true,
            refuse_parking: None,
            written: Vec::new(),
        }));
        let obs = Arc::new(Mutex::new(Observation {
            displays: isolated_displays(),
            ..observation()
        }));
        let manager = isolated_manager(desktop.clone(), obs.clone(), journal.clone());
        let mut config = rider_config(true);
        let float_on = || Ok(rider_config(true));
        manager.tile(&mut config, float_on);

        // Stale float aborts isolated switch before writing anything and reports why.
        desktop.lock().unwrap().stale.insert(2);
        desktop.lock().unwrap().written.clear();
        assert!(
            manager
                .desk_command("desk-switch", Some("2"), false)
                .is_err()
        );
        assert!(desktop.lock().unwrap().written.is_empty());
        assert_eq!(snapshot(&manager)["deskMode"], "isolated");
        desktop.lock().unwrap().stale.clear();

        // The next switch retries after the stale sample. A local refusal on a
        // float leaves the float put while Ghostty parks and the selection commits.
        desktop.lock().unwrap().unavailable.insert(2);
        manager
            .desk_command("desk-switch", Some("2"), false)
            .unwrap();
        manager.tile(&mut config, float_on);
        assert_eq!(manager.state.lock().unwrap().desks.focus().0, "2");
        assert!(frame_in(&desktop, 1).x >= 999);
        assert_eq!(frame_in(&desktop, 2), rider_ext);
        let status = snapshot(&manager);
        assert_eq!(status["workspaceMode"], "isolated");
        assert!(
            status["workspaceFallbackReason"]
                .as_str()
                .unwrap()
                .contains("Rider tracked window 2")
        );
        desktop.lock().unwrap().unavailable.clear();

        // Retry the same selection without resetting the gate. Then park Rider (3)
        // on Built-in by switching to desk 7. The minimised Rider (4) stays put.
        manager
            .desk_command("desk-switch", Some("2"), false)
            .unwrap();
        manager
            .desk_command("desk-switch", Some("7"), false)
            .unwrap();
        assert!(frame_in(&desktop, 1).x >= 999);
        assert!(frame_in(&desktop, 2).x >= 999);
        assert!(frame_in(&desktop, 3).x >= 1799);
        assert_eq!(frame_in(&desktop, 4), minimised_frame);

        // Hotplug: unplug Built-in display while Rider (3) is parked on it.
        // Refresh recovers all parked windows onto HISENSE, fitting Rider 3 onto HISENSE.
        let ext_only_displays = json!([isolated_displays()[0]]);
        let ext_only_topology = vec![isolated_topology()[0]];
        obs.lock().unwrap().displays = ext_only_displays;
        desktop.lock().unwrap().topology = ext_only_topology;
        manager.refresh();
        manager.tile(&mut config, float_on);
        assert_eq!(frame_in(&desktop, 2), rider_ext);
        let recovered_3 = frame_in(&desktop, 3);
        assert!(recovered_3.x >= 0 && recovered_3.x + recovered_3.width <= 1000);
        assert_eq!((recovered_3.width, recovered_3.height), (360, 240));
        assert_eq!(frame_in(&desktop, 4), minimised_frame);
        // Rider (3) keeps its desk 6 membership while Built-in is unplugged.
        assert_eq!(
            manager
                .state
                .lock()
                .unwrap()
                .desks
                .view(&crate::tiling::screens(&json!([isolated_displays()[0]])))
                .members[&3],
            "6"
        );

        // Replug Built-in display: desk 6's float (3) rehomes back to Built-in via follow()
        // retaining its size and staying floating (never tiled).
        obs.lock().unwrap().displays = isolated_displays();
        desktop.lock().unwrap().topology = isolated_topology();
        manager.refresh();
        manager.tile(&mut config, float_on);
        assert!(frame_in(&desktop, 3).x >= 1000);
        assert_eq!(
            (frame_in(&desktop, 3).width, frame_in(&desktop, 3).height),
            (360, 240)
        );

        // Now park Ghostty (1) and Rider (2) again to test a parked float that becomes
        // minimised/protected before switching back to its desk and before recovery.
        manager
            .desk_command("desk-switch", Some("1"), false)
            .unwrap();
        manager
            .desk_command("desk-switch", Some("2"), false)
            .unwrap();
        let rider_parked = frame_in(&desktop, 2);
        assert!(frame_in(&desktop, 1).x >= 999);
        assert!(rider_parked.x >= 999);

        // User minimises the parked Rider float (2) before switching back to desk 1:
        // switching back must refuse without moving the minimised float on speculation,
        // and preserve pending recovery.
        desktop.lock().unwrap().hidden_or_protected.insert(2);
        desktop.lock().unwrap().written.clear();
        assert!(
            manager
                .desk_command("desk-switch", Some("1"), false)
                .is_err()
        );
        assert!(
            desktop.lock().unwrap().written.iter().all(|m| m.id != 2),
            "must not speculatively move a minimised parked float"
        );
        assert_eq!(frame_in(&desktop, 2), rider_parked);
        assert_eq!(snapshot(&manager)["deskMode"], "recoveryPending");
        assert_eq!(
            manager.desk_command("desk-switch", Some("1"), false),
            Err("Restore the pending Workspace windows before changing Workspaces.".into())
        );
        assert_eq!(frame_in(&desktop, 2), rider_parked);

        // Recovery returns Ghostty (1) and keeps the minimised Rider (2) pending
        // in the journal until it can be moved safely.
        desktop.lock().unwrap().written.clear();
        assert!(manager.recover(true).is_err());
        assert!(frame_in(&desktop, 1).x < 999);
        assert!(
            desktop.lock().unwrap().written.iter().all(|m| m.id != 2),
            "recovery must not move a minimised parked float"
        );
        assert_eq!(frame_in(&desktop, 2), rider_parked);
        assert_eq!(snapshot(&manager)["deskMode"], "recoveryPending");

        // Once Rider (2) is un-minimised, Bring all windows back restores it to its exact
        // hand-moved frame and clears pending recovery.
        desktop.lock().unwrap().hidden_or_protected.remove(&2);
        manager.recover(true).unwrap();
        assert_eq!(frame_in(&desktop, 2), rider_ext);
        assert_eq!(snapshot(&manager)["deskMode"], "focus");

        // Re-enable management, park Ghostty (1) and Rider (2) again, and test permission loss,
        // crash replay with ambiguous identity, and Bring all windows back.
        manager.update(|state| {
            state.requested = true;
            state.isolation.reset_gate();
            true
        });
        manager.refresh();
        manager.tile(&mut config, float_on);
        manager
            .desk_command("desk-switch", Some("1"), false)
            .unwrap();
        manager
            .desk_command("desk-switch", Some("2"), false)
            .unwrap();
        assert!(frame_in(&desktop, 1).x >= 999);
        assert!(frame_in(&desktop, 2).x >= 999);

        // Simulate permission loss: recovery stays pending without moving windows.
        obs.lock().unwrap().permission = false;
        desktop.lock().unwrap().permission_lost = true;
        desktop.lock().unwrap().written.clear();
        manager.refresh();
        assert_eq!(snapshot(&manager)["deskMode"], "recoveryPending");
        assert!(desktop.lock().unwrap().written.is_empty());
        assert!(frame_in(&desktop, 2).x >= 999);

        // Simulate crash replay: a brand-new Manager opens the on-disk journal!
        // Permission returns, but Rider (2) is temporarily ambiguous/protected (and minimised
        // before recovery).
        obs.lock().unwrap().permission = true;
        desktop.lock().unwrap().permission_lost = false;
        desktop.lock().unwrap().unavailable.insert(2);
        let restarted = isolated_manager(desktop.clone(), obs.clone(), journal);
        // Ghostty (1) recovered; Rider (2) stays pending in journal without speculative moves.
        assert!(frame_in(&desktop, 1).x < 999);
        assert!(frame_in(&desktop, 2).x >= 999);
        assert_eq!(snapshot(&restarted)["deskMode"], "recoveryPending");
        assert_eq!(frame_in(&desktop, 4), minimised_frame);

        // Once Rider (2) is available again, Bring all windows back restores it to its exact
        // hand-moved frame and clears pending recovery.
        desktop.lock().unwrap().unavailable.clear();
        restarted.recover(true).unwrap();
        assert_eq!(frame_in(&desktop, 2), rider_ext);
        assert_eq!(frame_in(&desktop, 4), minimised_frame);
        assert_eq!(snapshot(&restarted)["deskMode"], "focus");
        assert!(snapshot(&restarted)["recoveryError"].is_null());
        assert_eq!(
            frame_in(&desktop, 3),
            rider_int.with_size_check(frame_in(&desktop, 3))
        );
    }

    trait RectCheck {
        fn with_size_check(self, actual: crate::tiling::Rect) -> crate::tiling::Rect;
    }
    impl RectCheck for crate::tiling::Rect {
        fn with_size_check(self, actual: crate::tiling::Rect) -> crate::tiling::Rect {
            assert_eq!((actual.width, actual.height), (self.width, self.height));
            actual
        }
    }
    #[test]
    fn no_wrap_at_boundary_is_a_silent_no_op_for_focus_history_monitors_and_hooks() {
        use crate::tiling::{Desktop, Move, Observed, Rect, WindowId};

        struct SpyDesktop {
            focused: Arc<Mutex<WindowId>>,
            focus_calls: Arc<Mutex<Vec<WindowId>>>,
            raise_calls: Arc<Mutex<Vec<WindowId>>>,
            moves: Arc<Mutex<Vec<Move>>>,
        }

        impl Desktop for SpyDesktop {
            fn windows(&mut self) -> Result<Vec<Observed>, String> {
                Ok([(1, 10), (2, 1020)]
                    .into_iter()
                    .map(|(id, x)| Observed {
                        id,
                        bundle_id: Some("test.editor".into()),
                        app_name: "Editor".into(),
                        frame: Rect {
                            x,
                            y: 20,
                            width: 100,
                            height: 100,
                        },
                    })
                    .collect())
            }
            fn focused(&self) -> Result<WindowId, String> {
                Ok(*self.focused.lock().unwrap())
            }
            fn focus(&self, id: WindowId) -> Result<(), String> {
                self.focus_calls.lock().unwrap().push(id);
                *self.focused.lock().unwrap() = id;
                Ok(())
            }
            fn raise(&self, id: WindowId) -> Result<(), String> {
                self.raise_calls.lock().unwrap().push(id);
                Ok(())
            }
            fn apply(&mut self, moves: &[Move]) {
                self.moves.lock().unwrap().extend_from_slice(moves);
            }
        }

        let desks_config = desks::Config::parse(Some(&json!({
            "named": [
                {"name": "Code", "display": "ext"},
                {"name": "Docs", "display": "ext"},
                {"name": "Notes", "display": "int"}
            ],
            "overlay": ""
        })))
        .unwrap();
        let focused = Arc::new(Mutex::new(1));
        let focus_calls = Arc::new(Mutex::new(Vec::new()));
        let raise_calls = Arc::new(Mutex::new(Vec::new()));
        let moves = Arc::new(Mutex::new(Vec::new()));
        let manager = Manager::with_config(
            || Observation {
                displays: two_displays(),
                focused: Some("test.editor".into()),
                ..observation()
            },
            move || Ok(desks_config.clone()),
            Box::new(SpyDesktop {
                focused: focused.clone(),
                focus_calls: focus_calls.clone(),
                raise_calls: raise_calls.clone(),
                moves: moves.clone(),
            }),
        );
        let (tx, events) = std::sync::mpsc::channel();
        manager.events.set(tx).ok().unwrap();
        manager.refresh();
        manager.update(|state| {
            state.requested = true;
            state.paused = true;
            true
        });
        manager.tile(&mut Default::default(), || Ok(Default::default()));

        // Move Code -> Docs -> Code so back history is Docs.
        manager.desk_command("desk-next", None, true).unwrap();
        assert!(matches!(events.try_recv(), Ok(Event::Wake)));
        assert_eq!(manager.hook_focus().focused().unwrap().desk, "Docs");
        manager.desk_command("desk-previous", None, true).unwrap();
        assert!(matches!(events.try_recv(), Ok(Event::Wake)));
        assert_eq!(manager.hook_focus().focused().unwrap().desk, "Code");

        // Clear recorded desktop calls before hitting the first boundary.
        focus_calls.lock().unwrap().clear();
        raise_calls.lock().unwrap().clear();
        moves.lock().unwrap().clear();
        let before_snap = snapshot(&manager);
        let before_hook = manager.hook_focus().focused().unwrap();

        // First end: successful no-op.
        assert_eq!(manager.desk_command("desk-previous", None, true), Ok(()));
        assert!(events.try_recv().is_err(), "no-op must not wake hooks");
        assert!(focus_calls.lock().unwrap().is_empty());
        assert!(raise_calls.lock().unwrap().is_empty());
        assert!(moves.lock().unwrap().is_empty());
        assert_eq!(snapshot(&manager), before_snap);
        assert_eq!(manager.hook_focus().focused().unwrap(), before_hook);
        assert_eq!(
            manager
                .tile(&mut Default::default(), || Ok(Default::default()))
                .focused()
                .unwrap(),
            before_hook
        );

        // Back history is preserved: desk-back still returns to Docs.
        manager.desk_command("desk-back", None, false).unwrap();
        assert!(matches!(events.try_recv(), Ok(Event::Wake)));
        assert_eq!(manager.hook_focus().focused().unwrap().desk, "Docs");

        // Step to the last desk (Notes on int) and hit the far boundary.
        manager.desk_command("desk-next", None, true).unwrap();
        assert!(matches!(events.try_recv(), Ok(Event::Wake)));
        assert_eq!(manager.hook_focus().focused().unwrap().desk, "Notes");
        focus_calls.lock().unwrap().clear();
        raise_calls.lock().unwrap().clear();
        moves.lock().unwrap().clear();
        let end_snap = snapshot(&manager);
        let end_hook = manager.hook_focus().focused().unwrap();

        assert_eq!(manager.desk_command("desk-next", None, true), Ok(()));
        assert!(events.try_recv().is_err(), "no-op must not wake hooks");
        assert!(focus_calls.lock().unwrap().is_empty());
        assert!(raise_calls.lock().unwrap().is_empty());
        assert!(moves.lock().unwrap().is_empty());
        assert_eq!(snapshot(&manager), end_snap);
        assert_eq!(manager.hook_focus().focused().unwrap(), end_hook);

        // Wrapping without --no-wrap still wraps from Notes to Code.
        manager.desk_command("desk-next", None, false).unwrap();
        assert!(matches!(events.try_recv(), Ok(Event::Wake)));
        assert_eq!(manager.hook_focus().focused().unwrap().desk, "Code");
    }

    /// A manager whose Workspaces come from a real configuration folder, as
    /// the app's are, with its parked-window journal in the local folder.
    struct EditorSetup {
        _dirs: [tempfile::TempDir; 4],
        runtime: Arc<crate::runtime::RuntimeState>,
        manager: Manager,
        desktop: Arc<Mutex<IsolatedDesktopState>>,
        journal: std::path::PathBuf,
    }

    impl EditorSetup {
        fn new(tiling: &str, windows: Vec<crate::tiling::Observed>) -> Self {
            let dirs = [(); 4].map(|()| tempfile::tempdir().unwrap());
            let [config, app_config, app_data, local] = &dirs;
            std::fs::write(config.path().join("tiling.toml"), tiling).unwrap();
            let runtime = Arc::new(crate::runtime::RuntimeState::open_in(
                app_config.path().into(),
                app_data.path().into(),
                local.path().into(),
                config.path(),
            ));
            let desktop = Arc::new(Mutex::new(IsolatedDesktopState {
                focused: windows.first().map(|window| window.id),
                windows,
                hidden_or_protected: Default::default(),
                raised: Vec::new(),
                closed: Vec::new(),
                topology: isolated_topology(),
                stale: Default::default(),
                unavailable: Default::default(),
                permission_lost: false,
                fresh_snapshot: true,
                refuse_parking: None,
                written: Vec::new(),
            }));
            let reader = runtime.clone();
            let manager = Manager::with_config(
                || Observation {
                    displays: isolated_displays(),
                    ..observation()
                },
                move || {
                    let store = reader.store();
                    let value = store.peek_namespace("desks").map_err(|e| e.to_string())?;
                    desks::Config::parse(reader.desks(&store, value).as_ref())
                },
                Box::new(IsolatedFake(desktop.clone())),
            );
            let journal = local.path().join("desk-recovery.json");
            manager.update(|state| {
                state.requested = true;
                state.isolation = Isolation::open(Ok(journal.clone()));
                true
            });
            manager.refresh();
            Self {
                _dirs: dirs,
                runtime,
                manager,
                desktop,
                journal,
            }
        }

        fn edit(&self, edit: editor::Edit) -> Result<String, String> {
            let store = self.runtime.store();
            editor::commit(
                Some(&self.manager),
                &self.runtime,
                &store.folder().display().to_string(),
                &store.current_revision().unwrap(),
                &edit,
            )
        }

        fn tiling(&self) -> String {
            std::fs::read_to_string(self.runtime.store().file("tiling")).unwrap()
        }

        fn names(&self) -> Vec<String> {
            let state = self.manager.state.lock().unwrap();
            state
                .desks
                .config
                .named
                .iter()
                .map(|desk| desk.name.clone())
                .collect()
        }

        fn parked(&self, id: crate::tiling::WindowId) -> bool {
            frame_in(&self.desktop, id).x >= 999
        }
    }

    const ISOLATED_TILING: &str = "version = 1\n[workspaces]\nmode = \"isolated\"\nnamed = [{ name = 'Code', display = 'HISENSE' }, { name = 'Chat', display = 'HISENSE' }]\n";

    fn two_windows() -> Vec<crate::tiling::Observed> {
        vec![
            observed_win(1, "com.mitchellh.ghostty", "Ghostty", 10, 40, 300, 300),
            observed_win(2, "com.apple.Safari", "Safari", 400, 40, 300, 300),
        ]
    }

    #[test]
    fn workspace_edits_remap_live_state_and_recover_parked_windows_before_removal() {
        let setup = EditorSetup::new(ISOLATED_TILING, two_windows());
        let mut config = crate::tiling::TilingConfig::default();
        setup.manager.tile(&mut config, || Ok(Default::default()));
        setup
            .manager
            .desk_command("desk-switch", Some("Chat"), false)
            .unwrap();
        assert!(setup.parked(1) && setup.parked(2));

        // A rename carries the parked windows, membership and selection.
        setup
            .edit(editor::Edit::Rename {
                name: "Code".into(),
                target: "Review".into(),
            })
            .unwrap();
        assert!(
            setup.tiling().contains("name = \"Review\""),
            "{}",
            setup.tiling()
        );
        assert_eq!(setup.names(), ["Review", "Chat"]);
        {
            let state = setup.manager.state.lock().unwrap();
            assert_eq!(state.isolation.count_for("Review"), 2);
            assert_eq!(state.isolation.count_for("Code"), 0);
            let screens = crate::tiling::screens(&isolated_displays());
            assert_eq!(state.desks.view(&screens).members[&1], "Review");
        }
        assert!(
            std::fs::read_to_string(&setup.journal)
                .unwrap()
                .contains("\"Review\"")
        );

        // Recovery that cannot run stops the removal before anything is written.
        let before = setup.tiling();
        setup.manager.update(|state| {
            state.observation.permission = false;
            true
        });
        let remove = || editor::Edit::Remove {
            name: "Review".into(),
            target: Some("Chat".into()),
        };
        assert!(setup.edit(remove()).unwrap_err().contains("Accessibility"));
        assert_eq!(setup.tiling(), before);
        assert!(setup.parked(1) && setup.parked(2));

        setup.manager.update(|state| {
            state.observation.permission = true;
            true
        });
        setup.edit(remove()).unwrap();
        assert!(
            !setup.parked(1) && !setup.parked(2),
            "windows came back first"
        );
        assert!(!setup.tiling().contains("Review"));
        assert_eq!(setup.names(), ["Chat"]);
        let state = setup.manager.state.lock().unwrap();
        let screens = crate::tiling::screens(&isolated_displays());
        assert_eq!(state.desks.view(&screens).members[&1], "Chat");
        assert!(!state.isolation.has_entries());
    }

    #[test]
    fn a_pending_workspace_edit_never_blocks_bringing_windows_back() {
        let setup = EditorSetup::new(ISOLATED_TILING, two_windows());
        let mut config = crate::tiling::TilingConfig::default();
        setup.manager.tile(&mut config, || Ok(Default::default()));
        setup
            .manager
            .desk_command("desk-switch", Some("Chat"), false)
            .unwrap();
        assert!(setup.parked(1) && setup.parked(2));
        let before = setup.tiling();

        // tiling.toml is written, the journal fails, and so does undoing.
        crate::runtime::config::fail_durable_writes(Some((2, usize::MAX)));
        assert!(
            setup
                .edit(editor::Edit::Rename {
                    name: "Code".into(),
                    target: "Review".into(),
                })
                .is_err()
        );
        {
            let state = setup.manager.state.lock().unwrap();
            assert!(state.workspace_edit_pending);
            assert!(!state.tiling());
        }
        assert!(
            setup
                .manager
                .desk_command("desk-switch", Some("Chat"), false)
                .unwrap_err()
                .contains("couldn't finish or undo")
        );

        // Bring all windows back restores them by identity.
        setup.manager.recover(true).unwrap();
        assert!(!setup.parked(1) && !setup.parked(2));

        // Once files can be written, the next read undoes the edit.
        crate::runtime::config::fail_durable_writes(None);
        setup.manager.refresh();
        assert!(!setup.manager.state.lock().unwrap().workspace_edit_pending);
        assert_eq!(setup.tiling(), before);
        assert!(!setup.runtime.store().has_workspace_edit());
    }

    #[test]
    fn management_tiles_each_display_as_one_group_without_workspaces() {
        let setup = EditorSetup::new(
            "version = 1\n[workspaces]\nnamed = [{ name = 'Solo' }]\n",
            two_windows(),
        );
        let mut config = crate::tiling::TilingConfig::default();
        setup.manager.tile(&mut config, || Ok(Default::default()));
        assert_eq!(snapshot(&setup.manager)["tiledWindows"], 2);

        setup
            .edit(editor::Edit::Remove {
                name: "Solo".into(),
                target: None,
            })
            .unwrap();
        assert!(setup.names().is_empty());
        assert!(setup.tiling().contains("named = []"));
        setup.desktop.lock().unwrap().written.clear();
        setup.manager.refresh();
        setup.manager.tile(&mut config, || Ok(Default::default()));
        let status = snapshot(&setup.manager);
        assert_eq!(status["ownership"], "manager");
        assert_eq!(status["tiledWindows"], 2);
        assert_eq!(status["tilingError"], Value::Null);
        assert_eq!(status["workspaces"], json!([]));
        let left = frame_in(&setup.desktop, 1);
        let right = frame_in(&setup.desktop, 2);
        assert!(
            left.x + left.width <= right.x,
            "both share HISENSE side by side"
        );
        assert!(right.x + right.width <= 1000);

        // Starting with none behaves the same.
        let empty = EditorSetup::new("version = 1\n[workspaces]\nnamed = []\n", two_windows());
        empty.manager.tile(&mut config, || Ok(Default::default()));
        assert_eq!(snapshot(&empty.manager)["tiledWindows"], 2);
        assert_eq!(snapshot(&empty.manager)["workspaces"], json!([]));
    }

    #[test]
    fn saving_a_rename_or_removal_carries_or_drops_workspace_actions_in_memory() {
        use super::desk_config::{ActionTrigger, WorkspaceAction};
        let setup = EditorSetup::new(
            "version = 1\n[workspaces]\nnamed = [\
             { name = 'Code', display = 'HISENSE', enter = [{ command = 'echo in' }], \
             leave = [{ url = 'https://example.com' }] }, \
             { name = 'Chat', display = 'HISENSE' }]\n",
            two_windows(),
        );
        setup
            .manager
            .tile(&mut Default::default(), || Ok(Default::default()));
        let actions = |name: &str| {
            let state = setup.manager.state.lock().unwrap();
            let desk = state.desks.config.named.iter().find(|d| d.name == name)?;
            Some((desk.enter.clone(), desk.leave.clone()))
        };
        let (enter, leave) = actions("Code").unwrap();
        assert_eq!(
            enter,
            [WorkspaceAction::Command {
                command: "echo in".into()
            }]
        );
        setup.manager.action_results.record(
            "Code",
            ActionTrigger::Enter,
            0,
            enter[0].clone(),
            actions::ActionResult {
                ok: true,
                message: "Ran · exit 0".into(),
                at_ms: 1,
            },
        );
        let results = || {
            let state = setup.manager.state.lock().unwrap();
            setup
                .manager
                .action_results
                .snapshot_for(&state.desks.config.named)
        };

        setup
            .edit(editor::Edit::Rename {
                name: "Code".into(),
                target: "Review".into(),
            })
            .unwrap();
        assert_eq!(actions("Review"), Some((enter.clone(), leave.clone())));
        assert_eq!(actions("Code"), None);
        assert_eq!(results()["Review"]["enter"][0]["ok"], true);
        assert!(results().get("Code").is_none());
        // The renamed Workspace stays the settled one, so nothing runs.
        setup
            .manager
            .tile(&mut Default::default(), || Ok(Default::default()));
        assert!(setup.manager.action_settle_at().is_none());

        setup
            .edit(editor::Edit::Remove {
                name: "Review".into(),
                target: Some("Chat".into()),
            })
            .unwrap();
        assert_eq!(setup.names(), ["Chat"]);
        assert_eq!(actions("Chat"), Some((Vec::new(), Vec::new())));
        assert_eq!(results(), json!({}));
        assert!(!setup.tiling().contains("echo in"));
        assert!(!setup.tiling().contains("example.com"));
        setup
            .manager
            .tile(&mut Default::default(), || Ok(Default::default()));
        assert!(setup.manager.action_settle_at().is_none());
    }

    /// A desktop with one window on each of `two_displays`.
    struct ActionDesktop {
        focused: Arc<Mutex<crate::tiling::WindowId>>,
    }

    impl crate::tiling::Desktop for ActionDesktop {
        fn windows(&mut self) -> Result<Vec<crate::tiling::Observed>, String> {
            Ok([(1, 10), (2, 1020)]
                .into_iter()
                .map(|(id, x)| crate::tiling::Observed {
                    id,
                    bundle_id: Some("test.app".into()),
                    app_name: "App".into(),
                    frame: crate::tiling::Rect {
                        x,
                        y: 20,
                        width: 100,
                        height: 100,
                    },
                })
                .collect())
        }
        fn focused(&self) -> Result<crate::tiling::WindowId, String> {
            Ok(*self.focused.lock().unwrap())
        }
        fn focus(&self, id: crate::tiling::WindowId) -> Result<(), String> {
            *self.focused.lock().unwrap() = id;
            Ok(())
        }
        fn raise(&self, _: crate::tiling::WindowId) -> Result<(), String> {
            Ok(())
        }
        fn apply(&mut self, _: &[crate::tiling::Move]) {}
    }

    /// A tiling manager with `named` Workspaces and a 300 ms action debounce.
    fn action_manager(named: Value) -> Arc<Manager> {
        let config = desks::Config::parse(Some(&named)).unwrap();
        let mut manager = Manager::with_config(
            || Observation {
                displays: two_displays(),
                focused: Some("test.app".into()),
                ..observation()
            },
            move || Ok(config.clone()),
            Box::new(ActionDesktop {
                focused: Arc::new(Mutex::new(1)),
            }),
        );
        manager.action_debounce = std::time::Duration::from_millis(300);
        let manager = Arc::new(manager);
        manager.management(true).unwrap();
        manager.tile(&mut Default::default(), || Ok(Default::default()));
        manager
    }

    fn wait_for_actions(manager: &Manager) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !manager.action_runner.get().unwrap().is_idle() {
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    /// Switches to `name` as a person would and lets the switch settle.
    fn settle_switch(manager: &Manager, name: &str) {
        manager
            .desk_command("desk-switch", Some(name), false)
            .unwrap();
        let settle = manager.action_settle_at().unwrap();
        manager.poll_actions(settle);
    }

    /// Executors that log each action on a channel instead of running it.
    /// A command runs `script` through `command`, which can block or switch.
    fn logged_executors(
        log: std::sync::mpsc::Sender<String>,
        command: impl Fn(&str) + Send + Sync + 'static,
    ) -> impl FnOnce(
        actions::TargetRunner,
        actions::ResultCallback,
        actions::ResultCallback,
    ) -> actions::ActionExecutors {
        move |bench, on_result, on_idle| {
            let log = Arc::new(Mutex::new(log));
            let (app_log, url_log, cmd_log) = (log.clone(), log.clone(), log);
            actions::ActionExecutors {
                command: Arc::new(move |spec| {
                    let crate::runtime::action::CommandMode::Shell { script } = &spec.mode else {
                        unreachable!();
                    };
                    cmd_log
                        .lock()
                        .unwrap()
                        .send(format!("cmd:{script}"))
                        .unwrap();
                    command(script);
                    Ok(crate::runtime::executor::RunOutcome::Exited {
                        code: Some(0),
                        stdout: String::new(),
                        stderr: String::new(),
                        truncated: false,
                    })
                }),
                bench,
                open_app: Arc::new(move |app, _| {
                    app_log.lock().unwrap().send(format!("app:{app}")).unwrap();
                    Ok(())
                }),
                open_url: Arc::new(move |url| {
                    url_log.lock().unwrap().send(format!("url:{url}")).unwrap();
                    Ok(())
                }),
                on_result,
                on_idle,
            }
        }
    }

    #[test]
    fn workspace_actions_debounce_order_pause_failing_command_and_bench_no_reentry() {
        use std::sync::mpsc;
        use std::time::{Duration, Instant};

        let tmp = tempfile::tempdir().unwrap();
        let log_file = tmp.path().join("order.log");
        let log_path = log_file.display().to_string();

        let named = json!({
            "named": [
                {
                    "name": "Code",
                    "display": "ext",
                    "enter": [{"command": format!("printf 'enter:Code\\n' >> '{log_path}'")}],
                    "leave": [{"command": format!("printf 'leave:Code\\n' >> '{log_path}'")}]
                },
                {
                    "name": "Transient",
                    "display": "ext",
                    "enter": [{"command": format!("printf 'enter:Transient\\n' >> '{log_path}'")}],
                    "leave": [{"command": format!("printf 'leave:Transient\\n' >> '{log_path}'")}]
                },
                {
                    "name": "Mail",
                    "display": "ext",
                    "enter": [
                        {"command": "echo 'boom stderr' >&2; exit 42"},
                        {"bench": "Inbox zero"},
                        {"command": format!("printf 'enter:Mail:%s:%s\\n' \"$NIMBLE_PREVIOUS_WORKSPACE\" \"$NIMBLE_FOCUSED_WORKSPACE\" >> '{log_path}'")}
                    ],
                    "leave": [{"command": format!("printf 'leave:Mail\\n' >> '{log_path}'")}]
                },
                {
                    "name": "Notes",
                    "display": "int",
                    "enter": [{"command": format!("printf 'enter:Notes\\n' >> '{log_path}'")}],
                    "leave": [{"command": format!("printf 'leave:Notes\\n' >> '{log_path}'")}]
                }
            ],
            "overlay": ""
        });
        let manager = action_manager(named);

        // Bench runner that simulates a Bench whose landingWorkspace switches to Notes!
        let (bench_tx, bench_rx) = mpsc::channel::<String>();
        let bench_tx = Mutex::new(bench_tx);
        let bench_mgr = Arc::downgrade(&manager);
        manager.init_action_runner(move |name: &str, done| {
            bench_tx.lock().unwrap().send(name.to_owned()).unwrap();
            let manager = bench_mgr.upgrade().unwrap();
            // Simulates `select_bench_desk("Notes")` called by Bench switch.
            manager.desk_action("desk-switch", Some("Notes"), true, |_| Ok(None))?;
            done();
            Ok(())
        });
        let wait_idle = |manager: &Arc<Manager>| wait_for_actions(manager);

        // The first tick set the baseline ("Code") and runs NO actions.

        assert!(manager.action_settle_at().is_none());
        manager.poll_actions(Instant::now() + Duration::from_secs(1));
        wait_idle(&manager);
        assert!(!log_file.exists());

        // Switching while paused runs NOTHING (not even after 300ms or after resume).
        manager.pause(true);
        manager
            .desk_command("desk-switch", Some("Transient"), false)
            .unwrap();
        assert!(manager.action_settle_at().is_none());
        manager.poll_actions(Instant::now() + Duration::from_secs(1));
        wait_idle(&manager);
        assert!(!log_file.exists());

        // Resume on Transient -> re-baselines to Transient without running actions.
        manager.pause(false);
        manager.tile(&mut Default::default(), || Ok(Default::default()));
        assert!(manager.action_settle_at().is_none());

        // Switch Transient -> Code and settle.
        manager
            .desk_command("desk-switch", Some("Code"), false)
            .unwrap();
        let settle = manager.action_settle_at().unwrap();
        // Before 300ms: nothing runs.
        manager.poll_actions(settle - Duration::from_millis(1));
        wait_idle(&manager);
        assert!(!log_file.exists());
        // At 300ms: leave Transient, then enter Code.
        manager.poll_actions(settle);
        wait_idle(&manager);
        assert_eq!(
            std::fs::read_to_string(&log_file).unwrap(),
            "leave:Transient\nenter:Code\n"
        );
        std::fs::remove_file(&log_file).unwrap();

        // Rapid switches Code -> Transient -> Mail within 300 ms:
        // Transient is skipped; Code's leave runs before Mail's enter;
        // Mail's first command fails (exit 42), does NOT stop Bench "Inbox zero" or the 3rd command;
        // Bench "Inbox zero" switches Workspace to Notes, which must NOT trigger Mail's leave or Notes's enter!
        manager
            .desk_command("desk-switch", Some("Transient"), false)
            .unwrap();
        manager
            .desk_command("desk-switch", Some("Mail"), false)
            .unwrap();
        let settle = manager.action_settle_at().unwrap();
        manager.poll_actions(settle);
        assert_eq!(
            bench_rx.recv_timeout(Duration::from_secs(5)).unwrap(),
            "Inbox zero"
        );
        wait_idle(&manager);

        // Even after ticking and advancing past debounce on Notes, no re-entry actions fire!
        manager.tile(&mut Default::default(), || Ok(Default::default()));
        assert!(manager.action_settle_at().is_none());
        manager.poll_actions(Instant::now() + Duration::from_secs(1));
        wait_idle(&manager);

        assert_eq!(
            std::fs::read_to_string(&log_file).unwrap(),
            "leave:Code\nenter:Mail:Code:Mail\n"
        );

        // Verify per-row results were recorded for both failing and succeeding actions.
        let results = {
            let state = manager.state.lock().unwrap();
            manager
                .action_results
                .snapshot_for(&state.desks.config.named)
        };
        assert_eq!(results["Code"]["leave"][0]["ok"], true);
        assert_eq!(results["Mail"]["enter"][0]["ok"], false);
        assert_eq!(
            results["Mail"]["enter"][0]["message"],
            "Exit 42 · boom stderr"
        );
        assert_eq!(results["Mail"]["enter"][1]["ok"], true);
        assert_eq!(results["Mail"]["enter"][1]["message"], "Switched");
        assert_eq!(results["Mail"]["enter"][2]["ok"], true);

        // A subsequent real user switch from Notes -> Code runs Notes's leave and Code's enter!
        std::fs::remove_file(&log_file).unwrap();
        manager
            .desk_command("desk-switch", Some("Code"), false)
            .unwrap();
        let settle = manager.action_settle_at().unwrap();
        manager.poll_actions(settle);
        wait_idle(&manager);
        assert_eq!(
            std::fs::read_to_string(&log_file).unwrap(),
            "leave:Notes\nenter:Code\n"
        );
    }

    #[test]
    fn pausing_during_a_slow_action_stops_the_rest_of_the_batch() {
        use std::sync::mpsc;
        use std::time::Duration;

        let manager = action_manager(json!({
            "named": [
                {"name": "Code", "display": "ext"},
                {"name": "Mail", "display": "ext", "enter": [
                    {"command": "slow"},
                    {"app": "com.spotify.client"},
                    {"url": "https://mail.example.com"},
                    {"bench": "Inbox zero"},
                ]},
            ],
            "overlay": "",
        }));
        let (log_tx, log) = mpsc::channel();
        let (release_tx, release) = mpsc::channel::<()>();
        let release = Mutex::new(release);
        let bench_log = Mutex::new(log_tx.clone());
        manager.init_action_runner_with(
            move |name: &str, done| {
                bench_log
                    .lock()
                    .unwrap()
                    .send(format!("bench:{name}"))
                    .unwrap();
                done();
                Ok(())
            },
            logged_executors(log_tx, move |script| {
                if script == "slow" {
                    release.lock().unwrap().recv().unwrap();
                }
            }),
        );

        settle_switch(&manager, "Mail");
        assert_eq!(
            log.recv_timeout(Duration::from_secs(5)).unwrap(),
            "cmd:slow"
        );
        manager.pause(true);
        release_tx.send(()).unwrap();
        wait_for_actions(&manager);
        assert_eq!(log.try_iter().collect::<Vec<_>>(), Vec::<String>::new());
        let results = {
            let state = manager.state.lock().unwrap();
            manager
                .action_results
                .snapshot_for(&state.desks.config.named)
        };
        assert_eq!(results["Mail"]["enter"][0]["ok"], true);
        assert_eq!(results["Mail"]["enter"][1], Value::Null);
        assert_eq!(results["Mail"]["enter"][2], Value::Null);
        assert_eq!(results["Mail"]["enter"][3], Value::Null);

        // Turning management off works the same way.
        manager.pause(false);
        manager.tile(&mut Default::default(), || Ok(Default::default()));
        settle_switch(&manager, "Code");
        settle_switch(&manager, "Mail");
        assert_eq!(
            log.recv_timeout(Duration::from_secs(5)).unwrap(),
            "cmd:slow"
        );
        manager.management(false).unwrap();
        release_tx.send(()).unwrap();
        wait_for_actions(&manager);
        assert!(log.try_recv().is_err());
    }

    #[test]
    fn actions_ignore_switches_they_cause_until_a_timed_out_bench_finishes() {
        use std::sync::mpsc;
        use std::time::{Duration, Instant};

        let manager = action_manager(json!({
            "named": [
                {"name": "Start", "display": "ext"},
                {"name": "Code", "display": "ext", "enter": [{"command": "switch Mail"}]},
                {"name": "Mail", "display": "ext", "enter": [{"command": "enter Mail"}]},
                {"name": "Inbox", "display": "ext", "enter": [{"bench": "Inbox zero"}]},
                {"name": "Notes", "display": "int", "enter": [{"command": "enter Notes"}]},
            ],
            "overlay": "",
        }));
        let (log_tx, log) = mpsc::channel();
        let pending_done = Arc::new(Mutex::new(None));
        let bench_done = pending_done.clone();
        let bench_manager = Arc::downgrade(&manager);
        let switch_manager = Arc::downgrade(&manager);
        manager.init_action_runner_with(
            move |_: &str, done| {
                // The Bench lands on Notes, then outlives the 60-second wait.
                let manager = bench_manager.upgrade().unwrap();
                manager.desk_action("desk-switch", Some("Notes"), true, |_| Ok(None))?;
                *bench_done.lock().unwrap() = Some(done);
                Err("The Bench switch did not finish within 60 seconds.".into())
            },
            // `nimble workspace-switch Mail` run by a command action.
            logged_executors(log_tx, move |script| {
                if let Some(target) = script.strip_prefix("switch ") {
                    let manager = switch_manager.upgrade().unwrap();
                    manager
                        .desk_command("desk-switch", Some(target), false)
                        .unwrap();
                }
            }),
        );
        let quiet_poll = |manager: &Manager| {
            manager.tile(&mut Default::default(), || Ok(Default::default()));
            assert!(manager.action_settle_at().is_none());
            manager.poll_actions(Instant::now() + Duration::from_secs(1));
            wait_for_actions(manager);
        };

        // Code's command switches to Mail; Mail's actions don't run.
        settle_switch(&manager, "Code");
        wait_for_actions(&manager);
        quiet_poll(&manager);
        assert_eq!(manager.hook_focus().focused().unwrap().desk, "Mail");
        assert_eq!(log.try_iter().collect::<Vec<_>>(), ["cmd:switch Mail"]);

        // A Bench action that lands on Notes and times out keeps actions quiet
        // until the switch really finishes.
        settle_switch(&manager, "Inbox");
        wait_for_actions(&manager);
        quiet_poll(&manager);
        manager
            .desk_command("desk-switch", Some("Mail"), false)
            .unwrap();
        quiet_poll(&manager);
        assert!(log.try_recv().is_err());
        let results = {
            let state = manager.state.lock().unwrap();
            manager
                .action_results
                .snapshot_for(&state.desks.config.named)
        };
        assert_eq!(results["Inbox"]["enter"][0]["ok"], false);
        (pending_done.lock().unwrap().take().unwrap())();
        quiet_poll(&manager);
        assert!(log.try_recv().is_err());

        // Afterwards, a switch you make runs its actions again.
        settle_switch(&manager, "Notes");
        wait_for_actions(&manager);
        assert_eq!(log.try_iter().collect::<Vec<_>>(), ["cmd:enter Notes"]);
    }

    #[test]
    fn a_broken_tiling_file_at_startup_uses_the_last_good_rules_or_places_nothing() {
        let desktop = Arc::new(Mutex::new(IsolatedDesktopState {
            windows: vec![
                observed_win(1, "com.mitchellh.ghostty", "Ghostty", 40, 40, 400, 400),
                observed_win(2, "com.grabit.app", "Grab-it", 180, 120, 360, 260),
            ],
            hidden_or_protected: Default::default(),
            focused: Some(1),
            raised: Vec::new(),
            closed: Vec::new(),
            topology: isolated_topology(),
            stale: Default::default(),
            unavailable: Default::default(),
            permission_lost: false,
            fresh_snapshot: true,
            refuse_parking: None,
            written: Vec::new(),
        }));
        let last_good: Arc<Mutex<Result<crate::tiling::TilingConfig, String>>> =
            Arc::new(Mutex::new(Err("tiling.toml has a mistake.".into())));
        let reader = last_good.clone();
        let manager = Manager::with_config(
            || Observation {
                supported: true,
                permission: true,
                displays: isolated_displays(),
                focused: Some("com.mitchellh.ghostty".into()),
                conflict: None,
            },
            || Ok(desks::Config::legacy()),
            Box::new(IsolatedFake(desktop.clone())),
        )
        .with_tiling(|| Err("tiling.toml has a mistake.".into()))
        .with_last_good_tiling(move || reader.lock().unwrap().clone());
        manager.update(|state| {
            state.requested = true;
            state.tiling_unread = true;
            true
        });
        let broken = || Err("tiling.toml has a mistake.".to_string());
        let mut config = crate::tiling::TilingConfig::default();

        // No last good copy: nothing is placed, and the status says why.
        manager.tile(&mut config, broken);
        assert!(desktop.lock().unwrap().written.is_empty());
        let status = snapshot(&manager);
        assert!(
            status["tilingError"]
                .as_str()
                .unwrap()
                .contains("won't place windows until tiling.toml is fixed")
        );
        assert!(!manager.state.lock().unwrap().tiling());
        assert_eq!(
            manager.desk_command("desk-switch", Some("2"), false),
            Err(TILING_UNREAD.into())
        );
        assert_eq!(
            manager.bench_frame(|_| Ok(1), || Ok(())),
            Err(TILING_UNREAD.into())
        );
        assert!(desktop.lock().unwrap().written.is_empty());

        // A last good copy excluding Grab-it: Ghostty tiles, Grab-it stays put.
        *last_good.lock().unwrap() = crate::tiling::TilingConfig::from_namespace(Some(&json!({
            "inner": 0,
            "outer": 0,
            "exclude": [{"bundleId": "com.grabit.app"}]
        })));
        manager.tile(&mut config, broken);
        assert!(
            snapshot(&manager)["tilingError"]
                .as_str()
                .unwrap()
                .contains("last good copy")
        );
        assert!(manager.state.lock().unwrap().tiling());
        let written = desktop.lock().unwrap().written.clone();
        assert!(written.iter().any(|m| m.id == 1), "Ghostty tiles");
        assert!(written.iter().all(|m| m.id != 2), "Grab-it never moves");
        assert_eq!(frame_in(&desktop, 2).x, 180);
    }

    #[test]
    fn a_tiling_file_that_breaks_later_keeps_the_newer_rules_over_the_last_good_copy() {
        let desktop = Arc::new(Mutex::new(IsolatedDesktopState {
            windows: vec![observed_win(
                1,
                "com.mitchellh.ghostty",
                "Ghostty",
                40,
                40,
                400,
                400,
            )],
            hidden_or_protected: Default::default(),
            focused: Some(1),
            raised: Vec::new(),
            closed: Vec::new(),
            topology: isolated_topology(),
            stale: Default::default(),
            unavailable: Default::default(),
            permission_lost: false,
            fresh_snapshot: true,
            refuse_parking: None,
            written: Vec::new(),
        }));
        let rules = |value: Value| crate::tiling::TilingConfig::from_namespace(Some(&value));
        let older = rules(json!({"inner": 0, "outer": 0}));
        let newer = rules(json!({
            "inner": 0,
            "outer": 0,
            "exclude": [{"bundleId": "com.grabit.app"}]
        }));
        let broken: Result<crate::tiling::TilingConfig, String> =
            Err("tiling.toml has a mistake.".into());
        let file = Arc::new(Mutex::new(older.clone()));
        let reader = file.clone();
        // The last good copy was never refreshed past the older rules.
        let manager = Manager::with_config(
            || Observation {
                supported: true,
                permission: true,
                displays: isolated_displays(),
                focused: Some("com.mitchellh.ghostty".into()),
                conflict: None,
            },
            || Ok(desks::Config::legacy()),
            Box::new(IsolatedFake(desktop.clone())),
        )
        .with_tiling(move || reader.lock().unwrap().clone())
        .with_last_good_tiling(move || older.clone());
        manager.update(|state| {
            state.requested = true;
            state.tiling_unread = true;
            true
        });
        let mut config = crate::tiling::TilingConfig::default();
        let read = || file.lock().unwrap().clone();

        // Read the older rules, then the newer ones excluding Grab-it.
        manager.tile(&mut config, read);
        *file.lock().unwrap() = newer;
        manager.tile(&mut config, read);

        // The file breaks before anything refreshes its last good copy.
        *file.lock().unwrap() = broken;
        desktop.lock().unwrap().windows.push(observed_win(
            2,
            "com.grabit.app",
            "Grab-it",
            180,
            120,
            360,
            260,
        ));
        desktop.lock().unwrap().written.clear();
        manager.tile(&mut config, read);
        let error = snapshot(&manager)["tilingError"]
            .as_str()
            .unwrap()
            .to_owned();
        assert!(error.contains("tiling.toml has a mistake."));
        assert!(!error.contains("last good copy"));
        assert_eq!(config.exclude.len(), 1);
        assert!(manager.reread_tiling(&mut manager.state.lock().unwrap()));
        assert_eq!(manager.state.lock().unwrap().tiling_config.exclude.len(), 1);
        manager.tile(&mut config, read);
        assert!(
            desktop.lock().unwrap().written.iter().all(|m| m.id != 2),
            "Grab-it never moves"
        );
        assert_eq!(frame_in(&desktop, 2).x, 180);
    }

    #[derive(Default)]
    struct FakeRegistrar {
        refuse: std::cell::Cell<bool>,
        refuse_only: std::cell::Cell<Option<tauri_plugin_global_shortcut::Shortcut>>,
    }

    impl shortcuts::Registrar for FakeRegistrar {
        fn register(
            &self,
            shortcut: tauri_plugin_global_shortcut::Shortcut,
            _: &std::sync::mpsc::Sender<Event>,
        ) -> Result<(), String> {
            if self.refuse.get() || self.refuse_only.get() == Some(shortcut) {
                Err("Already held.".into())
            } else {
                Ok(())
            }
        }

        fn unregister(&self, _: tauri_plugin_global_shortcut::Shortcut) -> Result<(), String> {
            Ok(())
        }
    }

    #[test]
    fn command_outcomes_and_key_registration_keep_separate_status() {
        let manager = Manager::with_config(
            || Observation {
                displays: isolated_displays(),
                ..observation()
            },
            || Ok(desks::Config::legacy()),
            Box::new(Fake(Arc::new(Mutex::new(Vec::new())))),
        );
        manager.update(|s| {
            s.requested = true;
            true
        });
        let (tx, _rx) = std::sync::mpsc::channel();
        let registrar = FakeRegistrar::default();
        registrar.refuse.set(true);
        let mut keys = KeyLoop {
            registrar: &registrar,
            tx: &tx,
            keys: shortcuts::Shortcuts::default(),
            service_error: None,
        };
        let mut config = crate::tiling::TilingConfig::from_namespace(Some(&json!({
            "shortcuts": { "direct": { "Alt+1": "workspace-switch 1" }, "service": { "J": "next" } }
        })))
        .unwrap();
        keys.sync(&manager, &config, shortcuts::Scope::All).unwrap();
        let clash = snapshot(&manager)["shortcutError"].clone();
        assert!(clash.as_str().unwrap().starts_with("Cannot register "));
        let bad_desk =
            crate::tiling::actions::DeskCommand::parse("workspace-switch Missing").unwrap();
        manager.complete_desk_key(&bad_desk);
        assert_eq!(snapshot(&manager)["keyActionError"], "Unknown Workspace.");

        for result in [Ok(()), Err("A CLI command failed.".into())] {
            let (reply, reader) = std::sync::mpsc::channel();
            manager.complete_command(result.clone(), Some(reply));
            assert_eq!(reader.recv().unwrap(), result);
            assert_eq!(snapshot(&manager)["keyActionError"], "Unknown Workspace.");
            assert_eq!(snapshot(&manager)["shortcutError"], clash);
        }
        manager.complete_command(Ok(()), None);
        assert_eq!(snapshot(&manager)["keyActionError"], Value::Null);
        assert_eq!(snapshot(&manager)["shortcutError"], clash);

        let mut bad = config.clone();
        bad.shortcuts.direct.insert(
            "J".into(),
            crate::tiling::rules::ShortcutValue::Command("next".into()),
        );
        for (action, error) in [
            (Action::Reload, "Direct shortcut J needs a modifier."),
            (Action::Service, "Cannot register "),
        ] {
            for from_cli in [true, false] {
                let result = keys.window_binding(&manager, action, &mut config, || Ok(bad.clone()));
                let reason = result.as_ref().unwrap_err().clone();
                assert!(reason.starts_with(error), "{reason}");
                if from_cli {
                    let (reply, reader) = std::sync::mpsc::channel();
                    manager.complete_command(result, Some(reply));
                    assert_eq!(reader.recv().unwrap(), Err(reason.clone()));
                    assert_eq!(snapshot(&manager)["keyActionError"], Value::Null);
                } else {
                    manager.complete_command(result, None);
                    assert_eq!(snapshot(&manager)["keyActionError"], reason);
                }
                assert_eq!(snapshot(&manager)["shortcutError"], reason);
                manager.complete_command(Ok(()), None);
                assert_eq!(snapshot(&manager)["shortcutError"], reason);
                if action == Action::Reload {
                    // The loop first sees the same bad settings and then a fixed
                    // file without any further reload command.
                    assert_eq!(
                        keys.sync(&manager, &config, shortcuts::Scope::All),
                        Err(reason.clone())
                    );
                    assert_eq!(snapshot(&manager)["shortcutError"], reason);
                    config.shortcuts.direct.remove("J");
                    keys.sync(&manager, &config, shortcuts::Scope::All).unwrap();
                    assert_eq!(snapshot(&manager)["shortcutError"], clash);
                } else {
                    // Restoring direct keys says nothing about the failed service entry.
                    keys.sync(&manager, &config, shortcuts::Scope::All).unwrap();
                    let status = snapshot(&manager);
                    let warning = status["shortcutError"].as_str().unwrap();
                    assert!(warning.starts_with(clash.as_str().unwrap()), "{warning}");
                    assert!(warning.contains(&reason), "{warning}");
                }
            }
        }
        registrar.refuse.set(false);
        keys.window_binding(&manager, Action::Service, &mut config, || unreachable!())
            .unwrap();
        keys.keys.cancel();
        keys.sync(&manager, &config, shortcuts::Scope::All).unwrap();
        assert_eq!(snapshot(&manager)["shortcutError"], Value::Null);
        assert_eq!(snapshot(&manager)["keyActionError"], Value::Null);
    }

    #[test]
    fn diagnostics_follow_key_registration_health_and_log_completed_keys() {
        let folder = tempfile::tempdir().unwrap();
        let mut manager = Manager::with_config(
            || Observation {
                displays: isolated_displays(),
                ..observation()
            },
            || Ok(desks::Config::legacy()),
            Box::new(Fake(Arc::new(Mutex::new(Vec::new())))),
        );
        manager.command_log = Some(command_log::Log::new(folder.path().into(), "0.4.0".into()));
        manager.update(|s| {
            s.requested = true;
            true
        });

        let (tx, _rx) = std::sync::mpsc::channel();
        let registrar = FakeRegistrar::default();
        let mut keys = KeyLoop {
            registrar: &registrar,
            tx: &tx,
            keys: shortcuts::Shortcuts::default(),
            service_error: None,
        };
        let mut config = crate::tiling::TilingConfig::from_namespace(Some(&json!({
            "shortcuts": {
                "direct": { "Alt+1": "workspace-switch Private" },
                "service": { "J": "next" }
            }
        })))
        .unwrap();
        let log = folder.path().join("commands.jsonl");
        keys.sync(&manager, &config, shortcuts::Scope::Off).unwrap();
        assert!(!log.exists());

        registrar.refuse.set(true);
        for _ in 0..2 {
            keys.sync(&manager, &config, shortcuts::Scope::All).unwrap();
            assert!(snapshot(&manager)["shortcutError"].is_string());
        }

        registrar.refuse.set(false);
        registrar
            .refuse_only
            .set(Some(crate::leader::shortcut::parse("Alt+2").unwrap()));
        config.shortcuts.direct.insert(
            "Alt+2".into(),
            crate::tiling::rules::ShortcutValue::Command("next".into()),
        );
        keys.sync(&manager, &config, shortcuts::Scope::All).unwrap();
        assert!(snapshot(&manager)["shortcutError"].is_string());
        config.shortcuts.direct.remove("Alt+2");
        keys.sync(&manager, &config, shortcuts::Scope::All).unwrap();
        assert_eq!(snapshot(&manager)["shortcutError"], Value::Null);

        let desk = crate::leader::shortcut::parse("Alt+1").unwrap();
        let Some(shortcuts::Binding::Desk(desk)) =
            keys.keys.key(desk.id(), true, std::time::Instant::now())
        else {
            panic!("expected the Workspace key binding");
        };
        manager.complete_desk_key(&desk);
        assert_eq!(snapshot(&manager)["keyActionError"], "Unknown Workspace.");
        let next = config.clone();
        let result = keys.window_binding(&manager, Action::Reload, &mut config, || Ok(next));
        assert!(result.is_ok());
        manager.complete_window_command(Action::Reload, result, None);
        assert_eq!(snapshot(&manager)["keyActionError"], Value::Null);

        registrar.refuse.set(true);
        let result = keys.window_binding(&manager, Action::Service, &mut config, || unreachable!());
        let error = result.as_ref().unwrap_err().clone();
        manager.complete_window_command(Action::Service, result, None);
        assert_eq!(snapshot(&manager)["shortcutError"], error);
        registrar.refuse.set(false);
        for _ in 0..2 {
            keys.sync(&manager, &config, shortcuts::Scope::All).unwrap();
            assert_eq!(snapshot(&manager)["shortcutError"], error);
        }

        let result = keys.window_binding(&manager, Action::Service, &mut config, || unreachable!());
        assert!(result.is_ok());
        manager.complete_window_command(Action::Service, result, None);
        assert_eq!(snapshot(&manager)["shortcutError"], Value::Null);
        assert_eq!(snapshot(&manager)["keyActionError"], Value::Null);
        for _ in 0..2 {
            keys.sync(&manager, &config, shortcuts::Scope::Off).unwrap();
        }

        let contents = std::fs::read_to_string(log).unwrap();
        let entries: Vec<_> = contents
            .lines()
            .map(|line| {
                let data: Value = serde_json::from_str(line).unwrap();
                json!([data["source"], data["verb"], data["result"]])
            })
            .collect();
        assert_eq!(
            entries,
            [
                json!(["manager", "key-registration", "failed"]),
                json!(["manager", "key-registration", "partial"]),
                json!(["manager", "key-registration", "registered"]),
                json!(["keyboard", "workspace-switch", "refused"]),
                json!(["keyboard", "reload", "ok"]),
                json!(["manager", "key-registration", "failed"]),
                json!(["keyboard", "service", "refused"]),
                json!(["manager", "key-registration", "partial"]),
                json!(["manager", "key-registration", "registered"]),
                json!(["keyboard", "service", "ok"]),
                json!(["manager", "key-registration", "idle"]),
            ]
        );
        assert!(!contents.contains("Unknown Workspace"));
        assert!(!contents.contains("Private"));
    }

    #[test]
    fn a_new_focused_window_opens_in_the_previous_focus_workspace() {
        let dir = tempfile::tempdir().unwrap();
        let desktop = Arc::new(Mutex::new(IsolatedDesktopState {
            windows: vec![
                observed_win(1, "test.editor", "Editor", 180, 120, 360, 260),
                observed_win(2, "test.mail", "Mail", 1100, 120, 360, 260),
            ],
            hidden_or_protected: Default::default(),
            focused: Some(1),
            raised: Vec::new(),
            closed: Vec::new(),
            topology: isolated_topology(),
            stale: Default::default(),
            unavailable: Default::default(),
            permission_lost: false,
            fresh_snapshot: true,
            refuse_parking: None,
            written: Vec::new(),
        }));
        let obs = Arc::new(Mutex::new(Observation {
            displays: isolated_displays(),
            ..observation()
        }));
        let manager = isolated_manager(desktop.clone(), obs, dir.path().join("desk-recovery.json"));
        let read = || Ok(rider_config(false));
        let mut config = Default::default();
        manager.tile(&mut config, read);
        let other_tile = frame_in(&desktop, 2);
        {
            let mut state = desktop.lock().unwrap();
            state.windows.push(observed_win(
                3,
                "test.editor",
                "Editor",
                1100,
                120,
                360,
                260,
            ));
            state.focused = Some(3);
        }
        manager.tile(&mut config, read);
        manager.tile(&mut config, read);

        let state = manager.state.lock().unwrap();
        let screens = crate::tiling::screens(&isolated_displays());
        let view = state.desks.view(&screens);
        assert_eq!(view.members[&3], "1");
        assert_eq!(state.desks.focus(), ("1", Some(3)));
        assert!(
            screens[0]
                .work_area
                .contains(frame_in(&desktop, 3).x, frame_in(&desktop, 3).y)
        );
        assert_eq!(frame_in(&desktop, 2), other_tile);
    }

    #[test]
    fn dragging_a_focused_excluded_window_joins_the_workspace_shown_on_the_destination() {
        let dir = tempfile::tempdir().unwrap();
        let desktop = Arc::new(Mutex::new(IsolatedDesktopState {
            windows: vec![observed_win(
                2,
                "com.grabit.app",
                "Grab-it",
                180,
                120,
                360,
                260,
            )],
            hidden_or_protected: Default::default(),
            focused: Some(2),
            raised: Vec::new(),
            closed: Vec::new(),
            topology: isolated_topology(),
            stale: Default::default(),
            unavailable: Default::default(),
            permission_lost: false,
            fresh_snapshot: true,
            refuse_parking: None,
            written: Vec::new(),
        }));
        let obs = Arc::new(Mutex::new(Observation {
            displays: isolated_displays(),
            ..observation()
        }));
        let manager = isolated_manager(desktop.clone(), obs, dir.path().join("desk-recovery.json"));
        let read = || {
            crate::tiling::TilingConfig::from_namespace(Some(&json!({
                "exclude": [{"bundleId":"com.grabit.app"}]
            })))
        };
        let mut config = Default::default();
        manager.tile(&mut config, read);
        manager
            .desk_command("desk-switch", Some("7"), false)
            .unwrap();
        manager
            .desk_command("desk-switch", Some("1"), false)
            .unwrap();
        let screens = crate::tiling::screens(&isolated_displays());
        assert_eq!(
            manager.state.lock().unwrap().desks.view(&screens).members[&2],
            "1"
        );
        assert_eq!(desktop.lock().unwrap().focused, Some(2));

        let dragged = crate::tiling::Rect {
            x: 1130,
            ..frame_in(&desktop, 2)
        };
        desktop.lock().unwrap().windows[0].frame = dragged;
        manager.tile(&mut config, read);
        manager.tile(&mut config, read);

        let state = manager.state.lock().unwrap();
        let view = state.desks.view(&screens);
        assert_eq!(view.members[&2], "7");
        assert_eq!(view.selected["ext"], "1");
        assert_eq!(view.selected["int"], "7");
        assert_eq!(state.desks.focus(), ("7", Some(2)));
        assert_eq!(state.desks.snapshot(&screens)[6]["lastFocusedWindow"], 2);
        assert_eq!(
            state.desks.snapshot(&screens)[0]["lastFocusedWindow"],
            Value::Null
        );
        assert_eq!(frame_in(&desktop, 2), dragged);
        assert!(desktop.lock().unwrap().written.is_empty());
        drop(state);

        // Sending back to the other display's inactive Workspace is a
        // transfer, so it must not be reassigned to the Workspace shown there.
        manager.desk_command("desk-send", Some("2"), false).unwrap();
        manager.tile(&mut config, read);
        let view = manager.state.lock().unwrap().desks.view(&screens);
        assert_eq!(view.members[&2], "2");
        assert_eq!(view.selected["ext"], "1");
    }

    #[test]
    fn excluded_windows_transfer_explicitly_and_release_safely_when_parked() {
        let dir = tempfile::tempdir().unwrap();
        let journal = dir.path().join("desk-recovery.json");
        let grabit_initial = crate::tiling::Rect {
            x: 180,
            y: 120,
            width: 360,
            height: 260,
        };
        let desktop = Arc::new(Mutex::new(IsolatedDesktopState {
            windows: vec![
                observed_win(1, "com.mitchellh.ghostty", "Ghostty", 40, 40, 400, 400),
                observed_win(2, "com.grabit.app", "Grab-it", 180, 120, 360, 260),
                observed_win(3, "com.apple.Safari", "Safari", 560, 80, 400, 400),
            ],
            hidden_or_protected: Default::default(),
            focused: Some(1),
            raised: Vec::new(),
            closed: Vec::new(),
            topology: isolated_topology(),
            stale: Default::default(),
            unavailable: Default::default(),
            permission_lost: false,
            fresh_snapshot: true,
            refuse_parking: None,
            written: Vec::new(),
        }));
        let obs = Arc::new(Mutex::new(Observation {
            supported: true,
            permission: true,
            displays: isolated_displays(),
            focused: Some("com.mitchellh.ghostty".into()),
            conflict: None,
        }));
        let tiling_state = Arc::new(Mutex::new(
            crate::tiling::TilingConfig::from_namespace(Some(&json!({
                "inner": 0,
                "outer": 0,
                "float": [{"bundleId": "com.grabit.app"}]
            })))
            .unwrap(),
        ));
        let obs_reader = obs.clone();
        let tiling_reader = tiling_state.clone();
        let manager = Manager::with_config(
            move || obs_reader.lock().unwrap().clone(),
            move || Ok(desks::Config::legacy()),
            Box::new(IsolatedFake(desktop.clone())),
        )
        .with_tiling(move || Ok(tiling_reader.lock().unwrap().clone()));
        manager.update(|state| {
            state.requested = true;
            state.isolation = Isolation::open(Ok(journal.clone()));
            true
        });
        manager.refresh();

        let mut config = tiling_state.lock().unwrap().clone();
        manager.tile(&mut config, || Ok(tiling_state.lock().unwrap().clone()));
        // Park Workspace 1 (both Ghostty 1 and floating Grab-it 2) by switching to Workspace 2.
        manager
            .desk_command("desk-switch", Some("2"), false)
            .unwrap();
        assert!(frame_in(&desktop, 1).x >= 999);
        assert!(frame_in(&desktop, 2).x >= 999);

        // Case 1: Exclude Grab-it while it is parked AND blocked (minimised/protected).
        // Nimble must report pending recovery and list it in pendingExclusionReleases without
        // dropping the journal entry or issuing a speculative move.
        desktop.lock().unwrap().hidden_or_protected.insert(2);
        desktop.lock().unwrap().written.clear();
        *tiling_state.lock().unwrap() = crate::tiling::TilingConfig::from_namespace(Some(&json!({
            "inner": 0,
            "outer": 0,
            "float": [{"bundleId": "com.grabit.app"}],
            "exclude": [{"bundleId": "com.grabit.app"}]
        })))
        .unwrap();
        manager.tile(&mut config, || Ok(tiling_state.lock().unwrap().clone()));
        assert_eq!(snapshot(&manager)["deskMode"], "recoveryPending");
        assert!(desktop.lock().unwrap().written.iter().all(|m| m.id != 2));
        let pending = snapshot(&manager)["pendingExclusionReleases"]
            .as_array()
            .unwrap()
            .clone();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0]["bundleId"], "com.grabit.app");
        assert_eq!(pending[0]["workspace"], "1");
        assert!(frame_in(&desktop, 1).x >= 999);

        // A blocked release isn't retried every tick: nothing changed, so
        // the next ticks leave the window alone and keep reporting it.
        let attempts = desktop.lock().unwrap().written.len();
        manager.tile(&mut config, || Ok(tiling_state.lock().unwrap().clone()));
        manager.tile(&mut config, || Ok(tiling_state.lock().unwrap().clone()));
        assert_eq!(desktop.lock().unwrap().written.len(), attempts);
        assert_eq!(snapshot(&manager)["deskMode"], "recoveryPending");

        // Case 2: Once Grab-it is un-minimised, Try again returns it to a verified
        // reachable frame and releases ownership of Grab-it while keeping Ghostty (1) parked.
        desktop.lock().unwrap().hidden_or_protected.remove(&2);
        manager.tile(&mut config, || Ok(tiling_state.lock().unwrap().clone()));
        assert!(
            frame_in(&desktop, 2).x >= 999,
            "still waiting for Try again"
        );
        manager.retry_exclusion_release().unwrap();
        assert!(frame_in(&desktop, 2).x < 999);
        assert_eq!(frame_in(&desktop, 2), grabit_initial);
        assert!(
            frame_in(&desktop, 1).x >= 999,
            "unrelated parked window must stay parked"
        );
        assert_eq!(
            snapshot(&manager)["pendingExclusionReleases"]
                .as_array()
                .unwrap()
                .len(),
            0
        );

        // Case 3: Excluded Grab-it participates in Workspace focus and membership.
        // Ordinary window commands and saved Bench placement still leave it alone.
        manager
            .desk_command("desk-switch", Some("1"), false)
            .unwrap();
        desktop.lock().unwrap().focused = Some(2);
        obs.lock().unwrap().focused = Some("com.grabit.app".into());
        manager.refresh();
        manager.tile(&mut config, || Ok(tiling_state.lock().unwrap().clone()));
        let active_before = snapshot(&manager)["workspaces"]
            .as_array()
            .unwrap()
            .iter()
            .find(|w| w["focused"] == true)
            .unwrap()["name"]
            .as_str()
            .unwrap()
            .to_owned();
        assert_eq!(active_before, "1");
        match manager.hook_focus() {
            hooks::Sample::Focused(focus) => {
                assert_eq!(focus.desk, "1");
                assert_eq!(focus.app, "Grab-it");
                assert_eq!(focus.bundle_id, "com.grabit.app");
            }
            _ => panic!("expected Focused hook sample for excluded app"),
        }

        desktop.lock().unwrap().written.clear();
        manager.desk_command("desk-send", Some("2"), false).unwrap();
        assert_eq!(frame_in(&desktop, 2), grabit_initial);
        assert_eq!(manager.state.lock().unwrap().desks.focus().0, "1");
        assert_ne!(desktop.lock().unwrap().focused, Some(2));
        manager
            .desk_command("desk-switch", Some("2"), false)
            .unwrap();
        assert_eq!(desktop.lock().unwrap().focused, Some(2));
        assert_eq!(frame_in(&desktop, 2), grabit_initial);
        manager
            .desk_command("desk-send-and-follow", Some("1"), false)
            .unwrap();
        assert_eq!(manager.state.lock().unwrap().desks.focus().0, "1");
        assert_eq!(desktop.lock().unwrap().focused, Some(2));

        desktop.lock().unwrap().written.clear();
        // A key handled with the loop's older settings still sees the new rule.
        let stale = crate::tiling::TilingConfig::from_namespace(Some(&json!({
            "inner": 0,
            "outer": 0,
            "float": [{"bundleId": "com.grabit.app"}]
        })))
        .unwrap();
        assert_eq!(
            manager.window_action(Action::Float, &stale),
            Err("Grab-it is excluded.".into())
        );
        assert!(desktop.lock().unwrap().written.is_empty());

        // bench_frame refuses excluded window 2 without invoking place().
        let placed = std::cell::Cell::new(false);
        let bench_err = manager
            .bench_frame(
                |_| Ok(2),
                || {
                    placed.set(true);
                    Ok(())
                },
            )
            .unwrap_err();
        assert_eq!(bench_err, "Excluded · not positioned");
        assert!(!placed.get());

        // A mixed transfer from excluded focus keeps Grab-it floating and fits
        // its frame to the destination; a subsequent tick leaves that frame alone.
        manager
            .desk_command("desk-move-all-then-switch", Some("6"), false)
            .unwrap();
        assert_eq!(
            frame_in(&desktop, 2),
            crate::tiling::Rect {
                x: 1180,
                ..grabit_initial
            }
        );
        assert_eq!(desktop.lock().unwrap().focused, Some(2));
        let screens = crate::tiling::screens(&isolated_displays());
        let view = manager.state.lock().unwrap().desks.view(&screens);
        for id in [1, 2, 3] {
            assert_eq!(view.members[&id], "6");
        }
        desktop.lock().unwrap().written.clear();
        manager.tile(&mut config, || Ok(tiling_state.lock().unwrap().clone()));
        assert!(desktop.lock().unwrap().written.iter().all(|m| m.id != 2));
        assert_eq!(frame_in(&desktop, 2).x, 1180);
        manager
            .desk_command("desk-move-all-then-switch", Some("2"), false)
            .unwrap();
        assert_eq!(frame_in(&desktop, 2), grabit_initial);

        // Case 4: Mandatory journal recovery never suppresses recovering a parked excluded window.
        // Re-park Grab-it by removing exclude, parking it on Workspace 2, then adding exclude back
        // while blocked, then unblocking and running mandatory recover(true).
        *tiling_state.lock().unwrap() = crate::tiling::TilingConfig::from_namespace(Some(&json!({
            "inner": 0,
            "outer": 0,
            "float": [{"bundleId": "com.grabit.app"}]
        })))
        .unwrap();
        manager.tile(&mut config, || Ok(tiling_state.lock().unwrap().clone()));
        manager
            .desk_command("desk-switch", Some("1"), false)
            .unwrap();
        assert!(frame_in(&desktop, 2).x >= 999);
        *tiling_state.lock().unwrap() = crate::tiling::TilingConfig::from_namespace(Some(&json!({
            "inner": 0,
            "outer": 0,
            "exclude": [{"bundleId": "com.grabit.app"}]
        })))
        .unwrap();
        manager.recover(true).unwrap();
        assert!(frame_in(&desktop, 2).x < 999);
        assert_eq!(snapshot(&manager)["deskMode"], "focus");
    }
}
