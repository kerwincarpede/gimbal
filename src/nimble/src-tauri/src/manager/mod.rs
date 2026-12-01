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

    fn snapshot(&self) -> Value {
        let env = &self.observation;
        json!({"version":1,"revision":self.revision,"host":"running",
            "capabilities":{"management":env.supported,"tiling":false,"desks":false},
            "permission":if env.supported {Some(env.permission)} else {None},
            "enabled":self.requested,"ownership":self.ownership(),"conflict":env.conflict,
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
        let observe = move || crate::workspace::manager_observation(&app);
        let manager = MANAGER
            .get_or_init(|| std::sync::Arc::new(Manager::new(observe)))
            .clone();
        if let Err(error) = endpoint::host(manager.clone()) {
            eprintln!("Nimble CLI unavailable: {error}");
            return;
        }
        loop {
            if manager
                .subscribers
                .load(std::sync::atomic::Ordering::Relaxed)
                > 0
                || manager.state.lock().unwrap().requested
            {
                manager.refresh();
            }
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
        manager.update(|s| {
            let idle = s.recipes == 0;
            if active {
                s.recipes += 1
            } else {
                s.recipes = s.recipes.saturating_sub(1)
            }
            idle != (s.recipes == 0)
        });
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
