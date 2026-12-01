//! Per-login placement ownership and the versioned local command interface.

#[cfg(unix)]
mod endpoint;
#[cfg(unix)]
mod install;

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
    requested: bool,
    /// Tiling holds still while ownership is kept.
    paused: bool,
    /// The loop should return tiled windows to where they were.
    restore: bool,
    tiled: usize,
    tiling_error: Option<String>,
    recipes: usize,
    revision: u64,
}

#[cfg(unix)]
impl State {
    fn ownership(&self) -> &'static str {
        if !self.observation.supported {
            "unsupported"
        } else if !self.requested {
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
        self.ownership() == "manager" && !self.paused
    }

    fn snapshot(&self) -> Value {
        let env = &self.observation;
        json!({"version":1,"revision":self.revision,"host":"running",
            "capabilities":{"management":env.supported,"tiling":env.supported,"desks":false},
            "permission":if env.supported {Some(env.permission)} else {None},
            "enabled":self.requested,"ownership":self.ownership(),"conflict":env.conflict,
            "paused":self.paused,"tiledWindows":self.tiled,"tilingError":self.tiling_error,
            "focusedApp":env.focused,"desks":[],"displays":env.displays})
    }
}

#[cfg(unix)]
struct Manager {
    state: Mutex<State>,
    changed: Condvar,
    observe: Mutex<Box<dyn Fn() -> Observation + Send>>,
    subscribers: std::sync::atomic::AtomicUsize,
}

#[cfg(unix)]
impl Manager {
    fn new(observe: impl Fn() -> Observation + Send + 'static) -> Self {
        let observation = observe();
        Self {
            state: Mutex::new(State {
                observation,
                requested: false,
                paused: false,
                restore: false,
                tiled: 0,
                tiling_error: None,
                recipes: 0,
                revision: 0,
            }),
            changed: Condvar::new(),
            observe: Mutex::new(Box::new(observe)),
            subscribers: Default::default(),
        }
    }
    fn refresh(&self) {
        // Serialise desktop reads so an older sample cannot overwrite a newer one.
        let observe = self.observe.lock().unwrap();
        let next = observe();
        self.update(|state| {
            if next == state.observation {
                return false;
            }
            state.observation = next;
            true
        });
    }
    fn recipe(&self, active: bool) {
        self.update(|state| {
            let idle = state.recipes == 0;
            if active {
                state.recipes += 1;
            } else {
                state.recipes = state.recipes.saturating_sub(1);
            }
            idle != (state.recipes == 0)
        });
    }

    /// Runs one tiling tick against the latest observation. Settings are read
    /// only while tiling or restoring.
    fn tile(
        &self,
        tiler: &mut crate::tiling::Tiler,
        settings: impl FnOnce() -> Result<crate::tiling::TilingConfig, String>,
    ) {
        use crate::tiling::{Command, TilingConfig, screens};
        let (command, displays) = {
            let mut state = self.state.lock().unwrap();
            let command = if std::mem::take(&mut state.restore) {
                Command::Restore
            } else {
                Command::Tick {
                    active: state.tiling(),
                }
            };
            (command, state.observation.displays.clone())
        };
        let (config, mut error) = if command == (Command::Tick { active: false }) {
            (TilingConfig::default(), None)
        } else {
            match settings() {
                Ok(config) => (config, None),
                Err(error) => (TilingConfig::default(), Some(error)),
            }
        };
        let tiled = match tiler.run(command, &screens(&displays), &config) {
            Ok(tiled) => Some(tiled),
            Err(failure) => {
                error = Some(failure);
                None
            }
        };
        self.update(|state| {
            let before = (state.tiled, state.tiling_error.clone());
            state.tiled = tiled.unwrap_or(state.tiled);
            state.tiling_error = error;
            before != (state.tiled, state.tiling_error.clone())
        });
    }

    fn update(&self, change: impl FnOnce(&mut State) -> bool) {
        let mut state = self.state.lock().unwrap();
        if change(&mut state) {
            state.revision += 1;
            self.changed.notify_all();
        }
    }
}

#[cfg(unix)]
static MANAGER: std::sync::OnceLock<std::sync::Arc<Manager>> = std::sync::OnceLock::new();

pub(crate) fn start(app: tauri::AppHandle) {
    #[cfg(unix)]
    std::thread::spawn(move || {
        let settings_app = app.clone();
        let settings = move || {
            use tauri::Manager as _;
            let store = settings_app.state::<crate::runtime::RuntimeState>().store();
            // Polled every second, so read without refreshing the backup.
            let document = store.peek().map_err(|error| error.to_string())?;
            crate::tiling::TilingConfig::from_namespace(document.namespaces.get("tiling"))
        };
        let observe = move || crate::workspace::manager_observation(&app);
        let manager = MANAGER
            .get_or_init(|| std::sync::Arc::new(Manager::new(observe)))
            .clone();
        if let Err(error) = endpoint::host(manager.clone()) {
            eprintln!("Nimble CLI unavailable: {error}");
            return;
        }
        let mut tiler = crate::tiling::Tiler::new(crate::tiling::system_desktop());
        loop {
            if manager
                .subscribers
                .load(std::sync::atomic::Ordering::Relaxed)
                > 0
                || manager.state.lock().unwrap().requested
            {
                manager.refresh();
            }
            manager.tile(&mut tiler, &settings);
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
    });
    #[cfg(not(unix))]
    let _ = app;
}

pub(crate) struct Recipe;
impl Drop for Recipe {
    fn drop(&mut self) {
        recipe(false);
    }
}

fn recipe(active: bool) {
    #[cfg(unix)]
    if let Some(manager) = MANAGER.get() {
        manager.recipe(active);
    }
    #[cfg(not(unix))]
    let _ = active;
}

pub(crate) fn reserve_recipe() -> Recipe {
    recipe(true);
    Recipe
}

/// Dispatches recognised CLI commands before any GUI plugins start.
pub fn dispatch() -> Option<i32> {
    let mut args = std::env::args_os().skip(1);
    let first = args.next()?;
    let command = first.to_str()?;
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
            | "install-cli"
            | "uninstall-cli"
    ) {
        return None;
    }
    if args.next().is_some() {
        eprintln!("nimble {command} takes no arguments");
        return Some(2);
    }
    #[cfg(unix)]
    let result = match command {
        "install-cli" => install::change(true),
        "uninstall-cli" => install::change(false),
        _ => endpoint::client(command),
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
        let mut tiler = crate::tiling::Tiler::new(Box::new(Fake(applied.clone())));
        let settings = || Ok(crate::tiling::TilingConfig::default());
        manager.tile(&mut tiler, settings);
        assert!(applied.lock().unwrap().is_empty());
        manager.update(|state| {
            state.requested = true;
            true
        });
        manager.tile(&mut tiler, settings);
        assert_eq!(applied.lock().unwrap().len(), 1);
        assert_eq!(snapshot(&manager)["tiledWindows"], 1);
        manager.recipe(true);
        manager.tile(&mut tiler, || Err("unused".into()));
        assert_eq!(snapshot(&manager)["tilingError"], Value::Null);
        manager.recipe(false);
        manager.tile(&mut tiler, || {
            Err("The tiling settings are not valid".into())
        });
        assert_eq!(
            snapshot(&manager)["tilingError"],
            "The tiling settings are not valid"
        );
        manager.update(|state| {
            state.restore = true;
            true
        });
        manager.tile(&mut tiler, settings);
        let last = *applied.lock().unwrap().last().unwrap();
        assert_eq!((last.frame.x, last.frame.width), (5, 50));
        assert_eq!(snapshot(&manager)["tiledWindows"], 0);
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
