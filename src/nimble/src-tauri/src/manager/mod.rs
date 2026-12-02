//! Per-login placement ownership and the versioned local command interface.

pub(crate) mod desk_config;
#[cfg(unix)]
mod desks;

/// This computer's override naming the display each desk prefers, by desk
/// name. Displays differ between computers, so they live in computers.toml.
pub const DESK_DISPLAYS: &str = "deskDisplays";

/// The JSON Schema of the `desks` namespace, the same on every system.
pub fn desks_schema() -> schemars::Schema {
    schemars::schema_for!(desk_config::Config)
}

/// Whether `value` is a readable `desks` namespace, for Edit as code.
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
use desk_config::Mode;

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
    desks: desks::Desks,
    desk_error: Option<String>,
    isolation: Isolation,
    isolation_reason: Option<String>,
    isolation_visibility: Option<&'static str>,
    observed_topology: Option<Topology>,
    isolation_recovery_error: Option<String>,
    recovery_error: Option<String>,
    login_management_reason: Option<String>,
    tiled: usize,
    tiling_error: Option<String>,
    shortcut_error: Option<String>,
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

    /// Whether windows should be tiled this tick.
    fn tiling(&self) -> bool {
        self.ownership() == "manager" && !self.paused && !self.isolation.needs_recovery()
    }

    fn snapshot(&self) -> Value {
        let env = &self.observation;
        let requested = if self.desks.config.mode == Mode::Isolated {
            "isolated"
        } else {
            "focus"
        };
        let mode = if self.isolation.needs_recovery() {
            "recoveryPending"
        } else if requested == "isolated" && self.isolation_reason.is_none() && self.tiling() {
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
            "shortcutError":self.shortcut_error,"paused":self.paused,"tiledWindows":self.tiled,"tilingError":self.tiling_error,
            "recoveryError":self.isolation_recovery_error.as_ref().or(self.recovery_error.as_ref()),
            "deskMode":mode,"deskRequestedMode":requested,"deskFallbackReason":self.isolation_reason,
            "workspaceMode":mode,"workspaceRequestedMode":requested,"workspaceFallbackReason":self.isolation_reason,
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
struct Manager {
    state: Mutex<State>,
    changed: Condvar,
    observe: Mutex<Box<dyn Fn() -> Observation + Send>>,
    read_desks: Box<dyn Fn() -> Result<desks::Config, String> + Send + Sync>,
    run_bench: BenchRunner,
    events: std::sync::OnceLock<std::sync::mpsc::Sender<Event>>,
    subscribers: std::sync::atomic::AtomicUsize,
    tiler: Mutex<crate::tiling::Tiler>,
}

#[cfg(unix)]
impl Manager {
    #[cfg(test)]
    fn new(observe: impl Fn() -> Observation + Send + 'static) -> Self {
        Self::with_config(
            observe,
            || Ok(desks::Config::default()),
            Box::new(TestDesktop),
        )
    }

    fn with_config(
        observe: impl Fn() -> Observation + Send + 'static,
        read_desks: impl Fn() -> Result<desks::Config, String> + Send + Sync + 'static,
        desktop: Box<dyn crate::tiling::Desktop>,
    ) -> Self {
        let observation = observe();
        Self {
            state: Mutex::new(State {
                observation,
                focused_window_app: None,
                requested: false,
                quitting: false,
                paused: false,
                desks: Default::default(),
                desk_error: None,
                isolation: Isolation::default(),
                isolation_reason: None,
                isolation_visibility: Some("Waiting for a fresh Workspace visibility sample."),
                observed_topology: None,
                isolation_recovery_error: None,
                recovery_error: None,
                login_management_reason: None,
                tiled: 0,
                tiling_error: None,
                shortcut_error: None,
                recipes: 0,
                #[cfg(test)]
                recipe_starts: 0,
                revision: 0,
            }),
            changed: Condvar::new(),
            observe: Mutex::new(Box::new(observe)),
            read_desks: Box::new(read_desks),
            run_bench: Box::new(
                |_, _| Err("Bench actions are unavailable in this session.".into()),
            ),
            subscribers: Default::default(),
            events: Default::default(),
            tiler: Mutex::new(crate::tiling::Tiler::new(desktop)),
        }
    }

    fn with_bench(
        mut self,
        run_bench: impl Fn(&str, Option<&str>) -> Result<(), String> + Send + Sync + 'static,
    ) -> Self {
        self.run_bench = Box::new(run_bench);
        self
    }

    fn bench_command(&self, command: &str, target: Option<&str>) -> Result<(), String> {
        (self.run_bench)(command, target)
    }
    /// Restore journalled windows only while no other process owns placement.
    fn recover_isolation(
        state: &mut State,
        tiler: &mut Tiler,
        screens: &[Screen],
    ) -> Result<(), String> {
        let result = if !state.isolation.has_entries() {
            Ok(())
        } else if !state.observation.permission {
            Err("Workspace recovery needs Accessibility permission.".into())
        } else if state.observation.conflict.is_some() || state.recipes > 0 {
            Err("Workspace recovery is waiting for exclusive placement access.".into())
        } else {
            state.isolation_visibility = Some("Waiting for a fresh Workspace visibility sample.");
            state
                .isolation
                .recover(tiler.desktop(), screens, state.observed_topology.as_ref())
        };
        tiler.set_parked(&state.isolation);
        state.isolation_recovery_error = result.as_ref().err().cloned();
        result
    }

    /// Recheck native bounds and give recovery priority over any normal moves.
    fn check_isolation(
        state: &mut State,
        tiler: &mut Tiler,
        screens: &[Screen],
    ) -> Option<Topology> {
        let requested = state.desks.config.mode == Mode::Isolated;
        let active = state.ownership() == "manager" && !state.paused && state.desk_error.is_none();
        let topology = (requested && active).then(|| tiler.desktop().isolation_topology());
        state
            .isolation
            .check_topology(topology.as_ref().and_then(|result| result.as_ref().ok()));
        if !requested || !active {
            state.isolation.require_recovery();
        }
        if state.isolation.needs_recovery() {
            let _ = Self::recover_isolation(state, tiler, screens);
        }
        let (topology, reason) = match topology {
            Some(Ok(topology)) if state.observed_topology.as_ref() != Some(&topology) => (
                None,
                Some("Waiting for a fresh display arrangement.".into()),
            ),
            Some(Ok(topology)) => match state.isolation.admission(&topology, screens) {
                Ok(()) if tiler.ready_for_isolation() => (
                    Some(topology),
                    state.isolation_visibility.map(str::to_owned),
                ),
                Ok(()) => (
                    None,
                    Some("Waiting for the window manager's first placement sample.".into()),
                ),
                Err(reason) => (None, Some(reason)),
            },
            Some(Err(error)) => (None, Some(error)),
            None if requested => (
                None,
                Some(
                    "Isolated Workspaces need active placement ownership and valid Workspace settings."
                        .into(),
                ),
            ),
            None => (None, None),
        };
        if topology.is_none() {
            state.isolation_visibility = Some("Waiting for a fresh Workspace visibility sample.");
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
        let view = state.desks.view(screens);
        state.isolation_visibility = if !tiler.desktop().fresh_isolation_snapshot() {
            Some("The Workspace’s Accessibility sample is incomplete.")
        } else if state.isolation.visible_inactive_windows(
            topology,
            &view,
            &tiler.isolation_candidates(),
        ) {
            Some(
                "An inactive Workspace has a visible window. Switch to its Workspace to reconcile.",
            )
        } else {
            None
        };
        state.isolation_reason = state.isolation_visibility.map(str::to_owned);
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
        let track_topology = config
            .as_ref()
            .is_ok_and(|config| config.mode == Mode::Isolated)
            || self.state.lock().unwrap().isolation.has_entries();
        let native_topology = || {
            self.tiler
                .lock()
                .unwrap()
                .desktop()
                .recovery_topology()
                .ok()
        };
        let before = track_topology.then(native_topology).flatten();
        let next = observe();
        let observed_topology =
            before.filter(|topology| native_topology().as_ref() == Some(topology));
        self.update(|state| {
            let mut changed = next != state.observation;
            let new_topology = next.displays != state.observation.displays;
            state.observation = next;
            state.observed_topology = observed_topology;
            match config {
                Ok(config) => {
                    let changed_config = config != state.desks.config || state.desk_error.is_some();
                    changed |= changed_config;
                    if changed_config {
                        state.isolation.reset_gate();
                    }
                    state.desks.config = config;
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
            let before = (
                state.isolation.needs_recovery(),
                state.isolation_reason.clone(),
                state.isolation_recovery_error.clone(),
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
                    )
        });
    }
    #[cfg(any(test, target_os = "macos"))]
    fn resume_at_login(
        &self,
        login_launch: bool,
        start_at_login: Result<bool, String>,
        opted_in: bool,
    ) {
        if !login_launch {
            return;
        }
        // Refresh also attempts journal recovery while placement is still off.
        self.refresh();
        self.update(|state| {
            let reason = match start_at_login {
                Err(error) => Some(format!("Could not check Start at login: {error}")),
                Ok(false) => Some("Start at login is off.".into()),
                Ok(true) if !opted_in => Some("Resume window management at login is off.".into()),
                Ok(true) if state.isolation.needs_recovery() => {
                    Some("Workspace recovery was pending at login.".into())
                }
                Ok(true) if !state.observation.supported || !state.observation.permission => {
                    Some("Window management needs Accessibility permission.".into())
                }
                Ok(true) => {
                    if let Some(app) = &state.observation.conflict {
                        Some(format!(
                            "Another window manager was running at login: {app}."
                        ))
                    } else if state.recipes > 0 {
                        Some("A Bench was running at login.".into())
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

    fn desk_command(&self, command: &str, target: Option<&str>) -> Result<(), String> {
        self.desk_action(command, target, false, |_| Ok(None))
    }

    /// Bench sends share desk-send's transfer and rollback, without raising or
    /// focusing windows. A landing selection uses desk-switch's focus history.
    fn desk_action(
        &self,
        command: &str,
        target: Option<&str>,
        bench: bool,
        identify: impl FnOnce(
            &mut crate::tiling::Tiler,
        ) -> Result<Option<crate::tiling::WindowId>, String>,
    ) -> Result<(), String> {
        let mut state = self.state.lock().unwrap();
        if state.ownership() != "manager" {
            return Err(state.ownership().into());
        }
        if bench && state.paused {
            return Err("Window management is paused.".into());
        }
        let screens = crate::tiling::screens(&state.observation.displays);
        let mut tiler = self.tiler.lock().unwrap();
        let topology = Self::check_isolation(&mut state, &mut tiler, &screens);
        if state.isolation.needs_recovery() {
            return Err("Restore the pending Workspace windows before changing Workspaces.".into());
        }
        tiler.set_overlay(&state.desks.config.overlay);
        for (id, desk) in tiler.take_reassigned() {
            state.desks.assign(id, &desk);
        }
        let sent = identify(&mut tiler)?;
        if sent.is_some_and(|id| state.isolation.parked_frame(id).is_some()) {
            return Err("Bring back the parked bench window before sending it.".into());
        }
        let mut desks = state.desks.clone();
        let focused = match tiler.sample() {
            Ok(focused) => focused,
            Err(error) => {
                if topology.is_some() {
                    state.isolation.decline(error.clone());
                    state.isolation_reason = Some(error.clone());
                    state.revision += 1;
                    self.changed.notify_all();
                }
                return Err(error);
            }
        };
        desks.prune(tiler.known_ids());
        desks.observe_with_mode(&tiler.observed, focused, &screens, topology.is_some());
        let switch = desks.switch(command, target, &tiler.observed, sent.or(focused), &screens)?;
        if let Some(topology) = &topology {
            let view = desks.view(&screens);
            let candidates = tiler.isolation_candidates();
            if sent.is_some_and(|id| !candidates.iter().any(|window| window.id == id)) {
                return Err(
                    "The bench window is ineligible for isolated Workspace placement.".into(),
                );
            }
            let result = state.isolation.switch(
                tiler.desktop(),
                crate::tiling::isolation::Switch {
                    topology: topology.clone(),
                    screens: &screens,
                    view: &view,
                    windows: &candidates,
                    display: &switch.display,
                    transfers: &switch.moves,
                },
            );
            tiler.set_parked(&state.isolation);
            if let Err(error) = result {
                state.isolation.decline(error.clone());
                state.isolation_reason = Some(error.clone());
                state.revision += 1;
                self.changed.notify_all();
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
            match tiler.retile(&screens) {
                Ok(()) => state.tiled = tiler.tiled(),
                Err(error) if topology.is_some() => {
                    tiler.set_desks(state.desks.view(&screens));
                    state.isolation.decline(error.clone());
                    state.isolation_reason = Some(error.clone());
                    state.revision += 1;
                    self.changed.notify_all();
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
        state.revision += 1;
        self.changed.notify_all();
        // Run the hooks for the new desk now, not at the next tick. A bench
        // sends many windows without changing focus, so the tick is enough.
        if !bench && let Some(tx) = self.events.get() {
            let _ = tx.send(Event::Wake);
        }
        Ok(())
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
        let screens = crate::tiling::screens(&state.observation.displays);
        let mut tiler = self.tiler.lock().unwrap();
        for (id, desk) in tiler.take_reassigned() {
            state.desks.assign(id, &desk);
        }
        let topology = Self::check_isolation(&mut state, &mut tiler, &screens);
        if state.isolation.needs_recovery() {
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
        if !screens.is_empty()
            && let Ok(focused) = tiler.sample()
        {
            state.desks.prune(tiler.known_ids());
            state
                .desks
                .observe_with_mode(&tiler.observed, focused, &screens, topology.is_some());
        }
        let result = place();
        if let Some(id) = id {
            // Even a partially refused placement may have moved the window.
            tiler.acknowledge_placement(id);
        }
        state.revision += 1;
        self.changed.notify_all();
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
        // Held with the state lock, so no tick or desk command can place a
        // window between this check and the restore.
        let mut tiler = self.tiler.lock().unwrap();
        let journalled = state.isolation.has_entries();
        let restrict_sweep =
            journalled || state.isolation.used() || state.desks.config.mode == Mode::Isolated;
        if !sweep && !tiler.has_placements() && !journalled {
            state.revision += 1;
            self.changed.notify_all();
            return Ok(());
        }
        let result = (|| {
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
            let config = crate::tiling::TilingConfig::default();
            tiler.set_overlay(&state.desks.config.overlay);
            if sweep && !restrict_sweep {
                tiler.collect_stranded(&screens)?;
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
        self.changed.notify_all();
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
        let tile = |state: &mut State, tiler: &mut Tiler| {
            let (next, changed) = Self::tile_state(state, tiler, config, settings);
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
    ) -> (hooks::Sample, bool) {
        use crate::tiling::{Command, screens};
        let mut error = None;
        if state.ownership() == "manager" {
            match settings() {
                Ok(next) => {
                    // Hooks never move a window, so editing them keeps
                    // the isolation gate.
                    let mut layout = config.clone();
                    layout.hooks = next.hooks.clone();
                    if layout != next {
                        state.isolation.reset_gate();
                    }
                    *config = next;
                }
                Err(failure) => error = Some(failure),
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
        );
        let topology = Self::check_isolation(state, tiler, &screens);
        let overlay = &state.desks.config.overlay;
        tiler.set_overlay(overlay);
        tiler.set_desks(state.desks.view(&screens));
        let config = effective(config, overlay, &screens);
        let command = Command::Tick {
            active: state.tiling(),
        };
        let result = tiler.run(command, &screens, &config).and_then(|tiled| {
            if state.ownership() == "manager" && !state.isolation.needs_recovery() {
                let focus = if state.paused {
                    tiler.sample()?
                } else {
                    tiler.focused()
                };
                state.desks.prune(tiler.known_ids());
                state
                    .desks
                    .observe_with_mode(&tiler.observed, focus, &screens, topology.is_some());
                for (id, desk) in tiler.take_reassigned() {
                    state.desks.assign(id, &desk);
                }
                if !state.paused {
                    let mut moves = state.desks.follow(&screens, &tiler.observed);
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
            );
        (Self::hook_sample(state, tiler), changed)
    }

    fn update(&self, change: impl FnOnce(&mut State) -> bool) {
        let mut state = self.state.lock().unwrap();
        if change(&mut state) {
            state.revision += 1;
            self.changed.notify_all();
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
    if !overlay.is_empty() {
        config.float.push(crate::tiling::rules::FloatRule {
            app_name: Some(overlay.to_owned()),
            bundle_id: Some(overlay.to_owned()),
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
            let displays = runtime.own_setting(DESK_DISPLAYS);
            Ok(desks::Config::parse(value.as_ref())?.with_displays(displays.as_ref()))
        };
        let observe_app = app.clone();
        let observe = move || crate::workspace::manager_observation(&observe_app);
        let bench_app = app.clone();
        let run_bench = move |command: &str, target: Option<&str>| {
            crate::workspace::run_cli(&bench_app, command, target)
        };
        let manager = Manager::with_config(observe, read_desks, crate::tiling::system_desktop())
            .with_bench(run_bench);
        #[cfg(target_os = "macos")]
        {
            use tauri::Manager as _;
            let path = app
                .path()
                .app_local_data_dir()
                .map(|folder| folder.join("desk-recovery.json"))
                .map_err(|error| error.to_string());
            manager.state.lock().unwrap().isolation = Isolation::open(path);
        }
        let manager = {
            let early_recipes = EARLY_RECIPES.lock().unwrap();
            manager.state.lock().unwrap().recipes = *early_recipes;
            MANAGER.get_or_init(|| std::sync::Arc::new(manager)).clone()
        };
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
                manager.resume_at_login(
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
fn run_loop(
    app: &tauri::AppHandle,
    manager: &Manager,
    settings: impl Fn() -> Result<crate::tiling::TilingConfig, String>,
    tx: std::sync::mpsc::Sender<Event>,
    rx: std::sync::mpsc::Receiver<Event>,
) {
    use crate::tiling::{TilingConfig, screens};
    use std::time::{Duration, Instant};
    let mut config = TilingConfig::default();
    let mut keys = shortcuts::Shortcuts::default();
    let mut hooks = hooks::Hooks::default();
    let mut tick = Instant::now();
    let mut registration_failed = false;
    let report = |error: Option<String>| {
        manager.update(|s| {
            if s.shortcut_error == error {
                return false;
            }
            s.shortcut_error = error;
            true
        })
    };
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
            tick = Instant::now() + Duration::from_secs(1);
        }
        let active = manager.state.lock().unwrap().tiling();
        if let Err(e) = keys.sync(app, &tx, &config.shortcuts, active) {
            // A failed one-shot registration must release all temporary keys.
            keys.cancel();
            let _ = keys.sync(app, &tx, &config.shortcuts, false);
            report(Some(e));
            registration_failed = true;
        } else if std::mem::take(&mut registration_failed) {
            report(None);
        }
        let until = keys.repeat_at().map_or(tick, |at| tick.min(at));
        let event = rx.recv_timeout(until.saturating_duration_since(Instant::now()));
        use shortcuts::Binding;
        let (binding, response) = match event {
            Ok(Event::Command(action, response)) => (Some(Binding::Window(action)), Some(response)),
            Ok(Event::Key(id, pressed)) => (keys.key(id, pressed, Instant::now()), None),
            Ok(Event::Wake) => {
                tick = Instant::now();
                continue;
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                (keys.repeat(Instant::now()).map(Binding::Window), None)
            }
            Err(_) => return,
        };
        let action = match binding {
            Some(Binding::Window(action)) => action,
            // A key queued just before a pause does nothing once paused.
            Some(Binding::Desk(desk)) => {
                let result = if manager.state.lock().unwrap().tiling() {
                    manager.desk_command(desk.command, desk.desk.as_deref())
                } else {
                    Err("Enable and resume the window manager first.".into())
                };
                report(result.err());
                continue;
            }
            Some(Binding::Run(script)) => {
                if manager.state.lock().unwrap().tiling() {
                    hooks::run_detached(script);
                }
                continue;
            }
            Some(Binding::Escape) | None => continue,
        };
        let result = (|| {
            let state = manager.state.lock().unwrap();
            if !state.tiling() {
                return Err("Enable and resume the window manager first.".into());
            }
            let displays = screens(&state.observation.displays);
            match action {
                Action::Reload => {
                    let next = settings()?;
                    keys.cancel();
                    drop(state);
                    keys.sync(app, &tx, &next.shortcuts, true)?;
                    config = next;
                    tick = Instant::now();
                    Ok(())
                }
                Action::Service => {
                    drop(state);
                    keys.service();
                    if let Err(err) = keys.sync(app, &tx, &config.shortcuts, true) {
                        keys.cancel();
                        return Err(err);
                    }
                    Ok(())
                }
                _ => {
                    let overlay = &state.desks.config.overlay;
                    let mut tiler = manager.tiler.lock().unwrap();
                    tiler.set_overlay(overlay);
                    tiler.action(action, &displays, &effective(&config, overlay, &displays))
                }
            }
        })();
        report(result.as_ref().err().cloned());
        if let Some(response) = response {
            let _ = response.send(result);
        }
    }
}

pub(crate) struct Recipe;
impl Drop for Recipe {
    fn drop(&mut self) {
        recipe(false);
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
        let logical = captured_frame(element, tiler.capture_elements(), |id| {
            state.isolation.parked_frame(id)
        });
        let assignment = if state.ownership() != "manager" || state.paused {
            Err("Enable and unpause window management to capture workspaces and order.".into())
        } else if state.isolation.needs_recovery() {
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

/// Dispatches recognised CLI commands before any GUI plugins start.
pub fn dispatch() -> Option<i32> {
    let mut args = std::env::args_os().skip(1);
    let first = args.next()?;
    let command = first.to_str()?;
    if matches!(command, "focus" | "move" | "resize" | "join") || Action::parse(command).is_some() {
        let mut words = vec![command.to_owned()];
        words.extend(args.map(|arg| arg.to_string_lossy().into_owned()));
        let text = words.join(" ");
        if Action::parse(&text).is_none() {
            eprintln!("Unknown window command: {text}");
            return Some(2);
        }
        #[cfg(unix)]
        let result = endpoint::client(&text, None);
        #[cfg(not(unix))]
        let result: Result<(), String> =
            Err("Window management is unsupported in this session.".into());
        return Some(match result {
            Ok(()) => 0,
            Err(error) => {
                eprintln!("{error}");
                1
            }
        });
    }
    use crate::tiling::actions::{desk_needs_name, desk_verb};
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
    ) && desk_verb(command).is_none()
    {
        return None;
    }
    let needs_target = command == "bench-switch" || desk_needs_name(command);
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
        _ => endpoint::client(command, target),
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
    fn login_management_requires_the_login_launch_and_both_preferences() {
        let manual = Manager::new(observation);
        manual.resume_at_login(false, Ok(true), true);
        assert_eq!(snapshot(&manual)["ownership"], "disabled");
        assert!(snapshot(&manual).get("loginManagementReason").is_none());

        let login_disabled = Manager::new(observation);
        login_disabled.resume_at_login(true, Ok(false), true);
        assert_eq!(snapshot(&login_disabled)["ownership"], "disabled");
        assert_eq!(
            snapshot(&login_disabled)["loginManagementReason"],
            "Start at login is off."
        );

        let resume_disabled = Manager::new(observation);
        resume_disabled.resume_at_login(true, Ok(true), false);
        assert_eq!(snapshot(&resume_disabled)["ownership"], "disabled");
        assert_eq!(
            snapshot(&resume_disabled)["loginManagementReason"],
            "Resume window management at login is off."
        );

        let opted_in = Manager::new(observation);
        opted_in.resume_at_login(true, Ok(true), true);
        assert_eq!(snapshot(&opted_in)["ownership"], "manager");
        assert_eq!(snapshot(&opted_in)["deskMode"], "focus");
    }

    #[test]
    fn blocked_login_management_does_not_retry_after_permission_returns() {
        let observed = Arc::new(Mutex::new(Observation {
            permission: false,
            ..observation()
        }));
        let obs = observed.clone();
        let manager = Manager::new(move || obs.lock().unwrap().clone());
        manager.resume_at_login(true, Ok(true), true);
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
        competitor.resume_at_login(true, Ok(true), true);
        assert_eq!(snapshot(&competitor)["ownership"], "disabled");
        assert!(
            snapshot(&competitor)["loginManagementReason"]
                .as_str()
                .unwrap()
                .contains("AeroSpace")
        );

        let active_recipe = Manager::new(observation);
        active_recipe.recipe(true);
        active_recipe.resume_at_login(true, Ok(true), true);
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

        manager.resume_at_login(true, Ok(true), true);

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
            "Workspace recovery was pending at login."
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
        assert_eq!(config.inner, 32);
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
        assert_eq!(effective.inner_for("a", "DELL U2720Q"), 3);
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
            .desk_command("desk-send-and-follow", Some("7"))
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
        manager.desk_command("desk-switch", Some("7")).unwrap();
        // A switch wakes the loop, so the hooks see it at once.
        assert!(matches!(events.try_recv(), Ok(Event::Wake)));
        manager
            .desk_command("desk-send-and-follow", Some("2"))
            .unwrap();
        assert_eq!(*focused.lock().unwrap(), 2);

        for (desk, window) in [("1", 1), ("2", 2)].into_iter().cycle().take(10) {
            manager.desk_command("desk-switch", Some(desk)).unwrap();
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
        assert!(manager.desk_command("desk-switch", Some("Absent")).is_err());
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
        manager.desk_command("desk-send", Some("2")).unwrap();
        assert_eq!(*focused.lock().unwrap(), 2);
        assert_eq!(active(&manager), ["1", "6"]);
        assert_eq!(frame(1), sent);
        assert_eq!((frame(2).x, frame(2).width), (0, 1000));
        assert_eq!(snapshot(&manager)["tiledWindows"], 2);

        // Sending and following merges the window into desk 6's tree.
        manager
            .desk_command("desk-send-and-follow", Some("6"))
            .unwrap();
        assert_eq!(*focused.lock().unwrap(), 2);
        assert_eq!((frame(3).x, frame(3).width), (1000, 400));
        assert_eq!((frame(2).x, frame(2).width), (1400, 400));

        // Switching to desk 2 tiles the window sent there and focuses it.
        manager.desk_command("desk-switch", Some("2")).unwrap();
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
        manager.desk_command("desk-send", Some("2")).unwrap();
        assert_eq!(*focused.lock().unwrap(), 1);
        // Desk 1 keeps windows 1 and 3; 3 rises under the focused window 1.
        assert_eq!(*raised.lock().unwrap(), [3]);
        manager.desk_command("desk-switch", Some("2")).unwrap();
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
            .desk_command("desk-send-and-follow", Some("7"))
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
}
