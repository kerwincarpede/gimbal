//! Leader menus: each leader's trigger opens an overlay, and keys walk that
//! leader's menu tree to an action.
//!
//! The leaders live in the `leader` configuration namespace. The overlay
//! only sends the keys pressed; the backend finds the stored action itself,
//! so the page can never run a command it made up. Requests arrive through
//! the one `leader_request` command; add a [`LeaderRequest`] variant for a
//! new operation instead of a new command.

pub mod hyper;
pub mod input;
pub mod menu;
pub mod model;
pub mod panel;
pub mod portal;
pub mod shortcut;
pub mod toggle;

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Listener, Manager, Runtime, WebviewWindow};
use tauri_plugin_global_shortcut::Shortcut;

use crate::runtime::action::Platform;
use crate::runtime::executor::RunOutcome;
use crate::runtime::{self, RuntimeState};
use model::{Leader, LeaderConfig, LeaderTrigger, MenuItem};

/// The overlay window's label, which `capabilities/overlay.json` names.
pub const OVERLAY: &str = "overlay";
/// The event the overlay listens for to open an assigned menu.
pub const ACTIVATE_EVENT: &str = "leader://activate";
/// Shortcut registrations or native capture availability changed.
pub const TRIGGER_STATUS_EVENT: &str = "leader://trigger-status";
/// The event that shows an action's failure in the overlay.
pub const ERROR_EVENT: &str = "leader://error";
/// The argument that opens the first leader when Nimble is launched again,
/// for a desktop shortcut where no global shortcut can be registered.
pub const ACTIVATE_ARG: &str = "--leader";

/// The leader the overlay opens, the revision it was read at and the
/// submenu path inside it, normally the root. Mirrored by `Activation` in
/// `src/leader/types.ts`. The revision prevents stale key paths executing.
#[derive(Debug, Clone, Serialize)]
struct Activation {
    leader: Leader,
    revision: String,
    path: Vec<String>,
}

/// The configuration as read at one revision.
#[derive(Debug, Clone)]
struct Snapshot {
    config: LeaderConfig,
    revision: String,
}

impl Snapshot {
    /// What the overlay shows for a binding's path: the first entry names
    /// the leader and the rest a submenu inside it. Nothing for a leader or
    /// submenu that is gone.
    fn opening(&self, path: &[String]) -> Option<Activation> {
        let (id, rest) = path.split_first()?;
        let leader = self.config.leader(id)?;
        model::menu_at(&leader.items, rest)?;
        Some(Activation {
            leader: leader.clone(),
            revision: self.revision.clone(),
            path: rest.to_vec(),
        })
    }

    /// A Hyper chord runs a leaf directly; roots and submenus still open.
    fn shortcut_item(&self, path: &[String]) -> Option<MenuItem> {
        let (id, keys) = path.split_first()?;
        if self.config.leader(id)?.trigger.mode != model::TriggerMode::Hyper {
            return None;
        }
        self.find_item(id, keys, None).ok()
    }

    /// The menu keys each trigger's menu offers, by the path it opens, so
    /// they can be pressed while the trigger is held.
    fn chords(&self, triggers: &[LeaderTrigger]) -> HashMap<Vec<String>, HashSet<String>> {
        triggers
            .iter()
            .filter_map(|trigger| {
                let (id, rest) = trigger.path.split_first()?;
                let items = model::menu_at(&self.config.leader(id)?.items, rest)?;
                let keys = items.iter().map(|item| item.key().to_owned()).collect();
                Some((trigger.path.clone(), keys))
            })
            .collect()
    }

    /// The path that opens the first leader's root, if there is a leader.
    fn first(&self) -> Option<Vec<String>> {
        Some(vec![self.config.leaders.first()?.id.clone()])
    }

    /// The item `keys` lead to in the named leader, refusing a stale
    /// revision or a leader that is gone.
    fn find_item(
        &self,
        leader_id: &str,
        keys: &[String],
        revision: Option<&str>,
    ) -> Result<MenuItem, String> {
        if revision.is_some_and(|revision| revision != self.revision) {
            return Err("The leader menu changed. Reopen it before running an action.".into());
        }
        let leader = self
            .config
            .leader(leader_id)
            .ok_or("That leader changed. Open it again.")?;
        model::find_leaf(&leader.items, keys)
            .cloned()
            .ok_or_else(|| "That key does not lead to an action.".into())
    }

    /// The path that opens a saved leader for "Try it" in the editor.
    fn try_path(&self, leader_id: &str) -> Result<Vec<String>, String> {
        self.config
            .leader(leader_id)
            .map(|leader| vec![leader.id.clone()])
            .ok_or_else(|| "Save this leader before trying it.".into())
    }
}

#[derive(Default)]
struct Bindings {
    live: Option<Snapshot>,
    registered: Vec<Shortcut>,
    targets: HashMap<u32, Vec<String>>,
    error: Option<String>,
    recording: Option<u64>,
    lease: u64,
    hyper_shift: bool,
}

/// The currently configured shortcuts and native capture.
#[derive(Default)]
pub struct LeaderState {
    native: input::NativeInput,
    /// Installed at startup so generic input adapters share the same executor.
    shortcut_runner: std::sync::OnceLock<Box<dyn Fn(MenuItem) + Send + Sync>>,
    /// Caps Lock as Hyper on this computer.
    hyper: Mutex<hyper::HyperState>,
    /// How the menu looks and where it opens on this computer.
    menu: Mutex<menu::MenuState>,
    bindings: Mutex<Bindings>,
    /// Serialises save, import/watch refresh and recording without holding the
    /// binding lock while the shortcut plugin calls into the main thread.
    update: Mutex<()>,
    /// When the overlay last reopened to report a result, if it has not
    /// opened as a menu since.
    reported: Mutex<Option<Instant>>,
}

/// How long a reopened report ignores losing focus. Hiding the menu before
/// a run, or a click on Nimble's own window during it, can deliver a focus
/// change after the report is shown; without this the report closes at once.
pub const REPORT_GRACE: Duration = Duration::from_millis(1000);

/// Whether a focus loss at `now` belongs to the report shown at `reported`
/// rather than to the user clicking away from it.
fn within_grace(reported: Option<Instant>, now: Instant) -> bool {
    reported.is_some_and(|shown| now.saturating_duration_since(shown) < REPORT_GRACE)
}

/// The overlay lost focus: close the menu, unless a report has just opened.
pub fn on_blur<R: Runtime>(app: &AppHandle<R>) {
    let reported = *lock(&app.state::<LeaderState>().reported);
    if !within_grace(reported, Instant::now()) {
        dismiss(app);
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

/// Reads the `leader` namespace, migrating one saved before several
/// leaders with this platform's default trigger.
pub fn read_config(namespace: Option<&Value>) -> Result<LeaderConfig, String> {
    LeaderConfig::from_namespace(namespace, model::default_trigger())
}

/// The configuration as the editor loads it: migrated exactly as the
/// overlay and bindings read it, so the page never parses older shapes.
///
/// Mirrored by `LoadedConfig` in `src/leader/types.ts`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Loaded {
    config: LeaderConfig,
    revision: String,
    /// Set when the file was unreadable and the last good copy was used.
    recovered_from: Option<String>,
}

fn load_saved<R: Runtime>(app: &AppHandle<R>) -> Result<Loaded, String> {
    let snapshot = app
        .state::<RuntimeState>()
        .store()
        .load()
        .map_err(|e| e.to_string())?;
    Ok(Loaded {
        config: read_config(snapshot.document.namespaces.get("leader"))?,
        revision: snapshot.revision,
        recovered_from: snapshot.recovered_from,
    })
}

fn load_config<R: Runtime>(app: &AppHandle<R>) -> Result<Snapshot, String> {
    let loaded = load_saved(app)?;
    Ok(Snapshot {
        config: loaded.config,
        revision: loaded.revision,
    })
}

/// Opens the first leader's root menu, for desktop shortcuts and tray
/// actions. With no leaders it does nothing.
pub fn activate<R: Runtime>(app: &AppHandle<R>) {
    let state = app.state::<LeaderState>();
    let bindings = lock(&state.bindings);
    if bindings.recording.is_some() {
        return;
    }
    let live = bindings.live.clone();
    drop(bindings);
    if let Some(live) = live {
        present_first(app, live);
    } else {
        // A desktop shortcut can be the first launch, before startup has
        // loaded the configuration on the blocking worker.
        let app = app.clone();
        tauri::async_runtime::spawn_blocking(move || {
            if let Ok(live) = load_config(&app) {
                present_first(&app, live);
            }
        });
    }
}

impl LeaderState {
    fn with_committed_bindings<T>(&self, select: impl FnOnce(&Bindings) -> Option<T>) -> Option<T> {
        // A registration update can be waiting on the main thread or hook.
        // Drop activations during the update instead of blocking either one.
        let _update = self.update.try_lock().ok()?;
        let bindings = lock(&self.bindings);
        if bindings.recording.is_some() {
            return None;
        }
        select(&bindings)
    }
}

fn activate_native<R: Runtime>(app: &AppHandle<R>, path: &[String], generation: u64) {
    let state = app.state::<LeaderState>();
    let live = state.with_committed_bindings(|bindings| {
        // An OS edge may have queued this callback just before a swap or
        // rollback. Its path belongs only to the native generation it saw.
        bindings
            .live
            .as_ref()
            .filter(|_| state.native.is_current(generation))
            .cloned()
    });
    if let Some(live) = live {
        present_menu(app, live, path);
    }
}

/// A menu key pressed while a native trigger was held: picks `key` in the
/// menu at `path` as if typed into it, without showing the menu first. A
/// submenu opens there; an action or workspace runs, reporting a problem in
/// the overlay.
fn choose_native(app: &AppHandle, path: Vec<String>, key: String, generation: u64) {
    let state = app.state::<LeaderState>();
    let live = state.with_committed_bindings(|bindings| {
        bindings
            .live
            .as_ref()
            .filter(|_| state.native.is_current(generation))
            .cloned()
    });
    let Some(live) = live else {
        return;
    };
    let Some((leader_id, rest)) = path.split_first() else {
        return;
    };
    let mut keys = rest.to_vec();
    keys.push(key);
    match live.find_item(leader_id, &keys, None) {
        Ok(MenuItem::Submenu { .. }) => {
            let mut opening = path.clone();
            opening.extend(keys.into_iter().skip(rest.len()));
            let handle = app.clone();
            let _ = app.run_on_main_thread(move || present_menu(&handle, live, &opening));
        }
        Ok(item) => {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                // The menu never opened, so there is nothing to close, and
                // closing would end the hold before the next key.
                if let Err(error) = run_item(&app, item, false).await {
                    show_error(&app, &error);
                }
            });
        }
        Err(_) => {}
    }
}

/// Runs an action or workspace item, first closing the menu when
/// `close_menu` says it is open. A refusal comes back before anything runs,
/// while an open overlay still shows; a failure after that is shown in the
/// overlay as well as returned.
async fn run_item(app: &AppHandle, item: MenuItem, close_menu: bool) -> Result<Value, String> {
    let action = match item {
        MenuItem::Action { action, .. } => *action,
        MenuItem::Workspace {
            profile_id, mode, ..
        } => return run_workspace(app, &profile_id, mode, close_menu).await,
        MenuItem::Bench(item) => return run_bench(app, item.run, close_menu).await,
        MenuItem::Submenu { .. } => {
            return Err("That key does not lead to an action.".into());
        }
    };
    runtime::executor::preflight(&action, Platform::current()).map_err(|e| e.to_string())?;
    if close_menu {
        let handle = app.clone();
        tauri::async_runtime::spawn_blocking(move || dismiss_and_wait(&handle))
            .await
            .map_err(|e| e.to_string())?;
    }
    if menu::settings(app).toggle_apps && toggle::hide_if_frontmost(&action, Platform::current()) {
        return Ok(json!(RunOutcome::HandedOff));
    }
    match runtime::run_stored(action).await {
        Ok(outcome) => {
            if let Some(error) = command_failure(&outcome) {
                show_error(app, &error);
            }
            Ok(json!(outcome))
        }
        Err(error) => {
            show_error(app, &error);
            Err(error)
        }
    }
}

fn activate_shortcut<R: Runtime>(app: &AppHandle<R>, id: u32) {
    let state = app.state::<LeaderState>();
    let activation = state.with_committed_bindings(|bindings| {
        Some((bindings.live.clone()?, bindings.targets.get(&id)?.clone()))
    });
    if let Some((live, path)) = activation {
        present_menu(app, live, &path);
    }
}

#[cfg(target_os = "macos")]
fn activate_secure_path<R: Runtime>(app: &AppHandle<R>, path: &[String]) {
    let state = app.state::<LeaderState>();
    let live = state.with_committed_bindings(|bindings| bindings.live.clone());
    if let Some(live) = live {
        present_menu(app, live, path);
    }
}

fn sync_secure_input<R: Runtime>(app: &AppHandle<R>, runtime: Option<input::HyperRuntime>) {
    let state = app.state::<LeaderState>();
    let (triggers, recording) = {
        let bindings = lock(&state.bindings);
        let (triggers, _) = live_triggers(
            bindings.live.as_ref(),
            bindings.error.as_deref(),
            runtime.is_none_or(|rt| rt.include_shift),
        );
        (triggers, bindings.recording.is_some())
    };
    let entries = match runtime {
        Some(rt) if rt.secure_input && !recording => {
            shortcut::secure_hyper_bindings(&triggers, rt.include_shift)
        }
        _ => Vec::new(),
    };
    shortcut::sync_secure_hotkeys(app, entries);
}

fn present_first<R: Runtime>(app: &AppHandle<R>, live: Snapshot) {
    if let Some(path) = live.first() {
        present_menu(app, live, &path);
    }
}

/// Opens the menu a binding's path names: a leader's ID, then any submenu.
fn present_menu<R: Runtime>(app: &AppHandle<R>, live: Snapshot, path: &[String]) {
    if let Some(item) = live.shortcut_item(path) {
        if let Some(run) = app.state::<LeaderState>().shortcut_runner.get() {
            run(item);
        }
        return;
    }
    if let Some(overlay) = app.get_webview_window(OVERLAY)
        && let Some(activation) = live.opening(path)
    {
        *lock(&app.state::<LeaderState>().reported) = None;
        app.state::<LeaderState>().native.menu(true);
        let _ = overlay.emit(ACTIVATE_EVENT, activation);
        // Out of sight until the overlay asks to be seen.
        panel::reveal(&overlay, false);
        present(&overlay);
    }
}

/// Whether the overlay has been shown in this process. GTK may not know
/// the window's size before its first showing, so it is placed again once
/// it is shown.
#[cfg(target_os = "linux")]
static PRESENTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Shows the overlay where the menu settings say and gives it keyboard
/// focus, the first time in a new process as well as every later one. Each
/// showing is placed again, since the pointer moves and the window manager
/// may put a re-mapped window where it likes.
fn present<R: Runtime>(overlay: &WebviewWindow<R>) {
    let app = overlay.app_handle().clone();
    #[cfg(target_os = "linux")]
    {
        // The overlay is created unfocused so startup never takes focus,
        // which on GTK leaves it unable to take focus until it is first
        // drawn: the first activation would map it without focus.
        let _ = overlay.set_focusable(true);
        let first = !PRESENTED.swap(true, std::sync::atomic::Ordering::SeqCst);
        if !first {
            menu::place(&app, overlay);
        }
        let _ = overlay.show();
        // Showing is queued on GTK, and focusing a window that is not yet
        // shown does nothing, so focus once it is.
        let window = overlay.clone();
        std::thread::spawn(move || {
            let shown = wait_for(
                || window.is_visible().unwrap_or(false),
                Duration::from_millis(500),
                Duration::from_millis(10),
            );
            if shown {
                menu::place(&app, &window);
                let _ = window.set_focus();
            }
        });
    }
    #[cfg(not(target_os = "linux"))]
    {
        menu::place(&app, overlay);
        // Showing a panel makes it key without activating Nimble; focusing
        // a window activates the app.
        let _ = overlay.show();
        if !panel::is_panel() {
            let _ = overlay.set_focus();
        }
    }
}

/// Checks `ready` every `every` until it holds or `limit` passes, and says
/// whether it held.
pub fn wait_for(ready: impl Fn() -> bool, limit: Duration, every: Duration) -> bool {
    let deadline = Instant::now() + limit;
    loop {
        if ready() {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(every);
    }
}

/// Closes the menu and gives focus back to the app the user was in.
pub fn dismiss<R: Runtime>(app: &AppHandle<R>) {
    // Any still-deferred press was never delivered. The hooks suppress
    // its matching release, while ordinary keyboard input keeps passing.
    app.state::<LeaderState>().native.menu(false);
    if let Some(overlay) = app.get_webview_window(OVERLAY) {
        let _ = overlay.hide();
    }
    #[cfg(target_os = "macos")]
    if !panel::is_panel() {
        // Hiding the app hands focus back to the previous one, unless the
        // main window is in use. A panel never took focus from it.
        let main_visible = app
            .get_webview_window("main")
            .and_then(|w| w.is_visible().ok())
            .unwrap_or(false);
        if !main_visible {
            let _ = app.hide();
        }
    }
}

/// The longest an action waits for the closing menu to go.
const CLOSE_LIMIT: Duration = Duration::from_millis(500);
/// Time after the menu has gone for keyboard focus to return to the window
/// under it, and for a window manager that follows focus, such as
/// AeroSpace, to see that, before the action moves focus itself.
const CLOSE_SETTLE: Duration = Duration::from_millis(50);

/// Closes the menu and waits until it has gone. Hiding is asynchronous;
/// an action started while the menu still has the keyboard (switching a
/// window manager's workspace, bringing an app forward) is undone when
/// the keyboard returns from it. Blocks, so call it off the async workers.
fn dismiss_and_wait<R: Runtime>(app: &AppHandle<R>) {
    dismiss(app);
    if let Some(overlay) = app.get_webview_window(OVERLAY) {
        wait_for(
            || !overlay.is_visible().unwrap_or(false),
            CLOSE_LIMIT,
            Duration::from_millis(5),
        );
    }
    std::thread::sleep(CLOSE_SETTLE);
}

/// Watches the saved trigger configuration and starts native capture.
pub fn start(app: &AppHandle) {
    let handle = app.clone();
    let _ = app
        .state::<LeaderState>()
        .shortcut_runner
        .set(Box::new(move |item| {
            let app = handle.clone();
            tauri::async_runtime::spawn(async move {
                if let Err(error) = run_item(&app, item, false).await {
                    show_error(&app, &error);
                }
            });
        }));
    if let Some(overlay) = app.get_webview_window(OVERLAY) {
        panel::convert(&overlay);
    }
    refresh_saved(app);
    let handle = app.clone();
    app.listen(runtime::CONFIG_CHANGED_EVENT, move |_| {
        refresh_saved(&handle)
    });
    // Register the capture listener before starting native capture so an early
    // capability notification can never be missed.
    let handle = app.clone();
    app.listen(TRIGGER_STATUS_EVENT, move |_| {
        let app = handle.clone();
        tauri::async_runtime::spawn_blocking(move || hyper::sync(&app));
    });
    input::start(app);
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || hyper::start(&handle));
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || menu::start(&handle));
}

fn refresh_saved<R: Runtime>(app: &AppHandle<R>) {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<LeaderState>();
        let _update = lock(&state.update);
        match load_config(&app) {
            Ok(live) => {
                let include_shift = hyper::status(&app).include_shift;
                let unchanged = {
                    let bindings = lock(&state.bindings);
                    bindings.hyper_shift == include_shift
                        && bindings.live.as_ref().is_some_and(|previous| {
                            previous.revision == live.revision && previous.config == live.config
                        })
                };
                if unchanged {
                    return;
                }
                let validation = live.config.validate_bindings();
                let triggers = if validation.is_ok() {
                    live.config.bindings(include_shift)
                } else {
                    Vec::new()
                };
                let registration = replace_triggers(&app, &triggers);
                if registration.is_err() {
                    let _ = set_shortcuts(&app, &[]);
                    state.native.configure(&[]);
                }
                let triggers = if registration.is_ok() {
                    triggers
                } else {
                    Vec::new()
                };
                install_config(
                    &app,
                    live,
                    &triggers,
                    validation.err().or_else(|| registration.err()),
                    include_shift,
                );
            }
            Err(error) => {
                let _ = install_shortcuts(&app, &[]);
                let mut bindings = lock(&state.bindings);
                bindings.live = None;
                bindings.targets.clear();
                bindings.error = Some(error);
                state.native.configure(&[]);
                portal::start(&app, &[]);
                let _ = app.emit(TRIGGER_STATUS_EVENT, ());
            }
        }
    });
}

fn install_shortcuts<R: Runtime>(
    app: &AppHandle<R>,
    triggers: &[LeaderTrigger],
) -> Result<(), String> {
    let requested: Vec<_> = shortcut::bindings(triggers)?
        .into_iter()
        .map(|(key, _)| key)
        .collect();
    set_shortcuts(app, &requested)
}

fn set_shortcuts<R: Runtime>(app: &AppHandle<R>, requested: &[Shortcut]) -> Result<(), String> {
    let state = app.state::<LeaderState>();
    let bindings = lock(&state.bindings);
    if input::session() == input::Session::Wayland || bindings.recording.is_some() {
        return Ok(());
    }
    let old = bindings.registered.clone();
    drop(bindings);
    shortcut::replace(app, &old, requested)?;
    lock(&state.bindings).registered = requested.to_vec();
    Ok(())
}

fn replace_triggers<R: Runtime>(
    app: &AppHandle<R>,
    triggers: &[LeaderTrigger],
) -> Result<(), String> {
    let state = app.state::<LeaderState>();
    let (old_shortcuts, recording) = {
        let bindings = lock(&state.bindings);
        (bindings.registered.clone(), bindings.recording.is_some())
    };
    if recording || input::session() != input::Session::X11 {
        install_shortcuts(app, triggers)?;
        state.native.configure(triggers);
        return Ok(());
    }
    let old_native = state.native.triggers();
    let requested = shortcut::bindings(triggers)?;
    let retained: Vec<_> = old_shortcuts
        .iter()
        .copied()
        .filter(|key| requested.iter().any(|(new, _)| key == new))
        .collect();
    // Release obsolete shortcut grabs before installing native bindings,
    // and wait for the native backend to release its obsolete grabs before
    // registering new shortcuts. Both X11 clients can own the same key in
    // different configurations, but they cannot own it at the same time.
    set_shortcuts(app, &retained)?;
    if let Err(error) = state
        .native
        .apply(triggers)
        .and_then(|()| install_shortcuts(app, triggers))
    {
        let _ = state.native.apply(&old_native);
        let _ = set_shortcuts(app, &old_shortcuts);
        return Err(error);
    }
    Ok(())
}

fn install_config<R: Runtime>(
    app: &AppHandle<R>,
    live: Snapshot,
    triggers: &[LeaderTrigger],
    error: Option<String>,
    include_shift: bool,
) {
    let state = app.state::<LeaderState>();
    let targets = shortcut::bindings(triggers)
        .unwrap_or_default()
        .into_iter()
        .map(|(key, trigger)| (key.id(), trigger.path.clone()))
        .collect();
    state.native.set_chords(live.chords(triggers));
    {
        let mut bindings = lock(&state.bindings);
        bindings.live = Some(live);
        bindings.hyper_shift = include_shift;
        bindings.targets = targets;
        bindings.error = error;
    }
    portal::start(app, triggers);
    sync_secure_input(app, hyper::active_runtime(app));
    let _ = app.emit(TRIGGER_STATUS_EVENT, ());
}

fn live_triggers(
    live: Option<&Snapshot>,
    existing_error: Option<&str>,
    include_shift: bool,
) -> (Vec<LeaderTrigger>, Option<String>) {
    match live {
        Some(live) => match live.config.validate_bindings() {
            Ok(()) => (live.config.bindings(include_shift), None),
            Err(error) => (Vec::new(), Some(error)),
        },
        None => (Vec::new(), existing_error.map(str::to_owned)),
    }
}

/// Whether leaders.toml changed between `based_on` and `on_disk`. Other
/// files changing, such as settings.toml after a keyboard pick, is no
/// conflict for a leader save.
fn leaders_changed(on_disk: &str, based_on: &str) -> bool {
    runtime::config::revision_part(on_disk, "leaders")
        != runtime::config::revision_part(based_on, "leaders")
}

fn save_config<R: Runtime>(
    app: &AppHandle<R>,
    config: LeaderConfig,
    based_on: &str,
) -> Result<Value, String> {
    config.validate()?;
    let value = serde_json::to_value(&config).map_err(|e| e.to_string())?;
    let state = app.state::<LeaderState>();
    let _update = lock(&state.update);
    let store = app.state::<RuntimeState>().store();
    // Only leaders.toml matters: a settings or workspace save made since
    // the page loaded is not a conflict.
    let revision = store.current_revision().map_err(|e| e.to_string())?;
    if leaders_changed(&revision, based_on) {
        return Err(runtime::config::ConfigError::Conflict { on_disk: revision }.to_string());
    }
    let include_shift = hyper::status(app).include_shift;
    let triggers = config.bindings(include_shift);
    let (old, old_error, was_recording) = {
        let mut bindings = lock(&state.bindings);
        let (old, old_error) = live_triggers(
            bindings.live.as_ref(),
            bindings.error.as_deref(),
            include_shift,
        );
        for trigger in &triggers {
            if !old.iter().any(|previous| {
                previous.path == trigger.path
                    && previous.key == trigger.key
                    && previous.mode == trigger.mode
            }) && let Some(problem) = hyper::trigger_problem(&state, trigger)
            {
                return Err(problem);
            }
        }
        let was_recording = bindings.recording.take().is_some();
        (old, old_error, was_recording)
    };
    if was_recording {
        // End any racing trigger-recording session before verifying and
        // installing the saved triggers so conflicts cannot bypass checks.
        state.native.pause(false);
    }
    if let Err(error) = replace_triggers(app, &triggers) {
        if was_recording {
            let restore = replace_triggers(app, &old);
            lock(&state.bindings).error = old_error.or_else(|| restore.err());
            let _ = app.emit(TRIGGER_STATUS_EVENT, ());
        }
        return Err(error);
    }
    let saved = store.save_namespace("leader", value, based_on);
    let revision = match saved {
        Ok(revision) => revision,
        Err(error) => {
            let restore = replace_triggers(app, &old);
            if was_recording {
                lock(&state.bindings).error = old_error.or_else(|| restore.err());
                let _ = app.emit(TRIGGER_STATUS_EVENT, ());
            }
            return Err(error.to_string());
        }
    };
    install_config(
        app,
        Snapshot {
            config,
            revision: revision.clone(),
        },
        &triggers,
        None,
        include_shift,
    );
    // The workspace page keeps its own copy of the file's revision.
    runtime::announce_change(app, &revision);
    Ok(json!({ "revision": revision }))
}

fn stop_recording<R: Runtime>(app: &AppHandle<R>, lease: Option<u64>) -> Result<(), String> {
    let state = app.state::<LeaderState>();
    let _update = lock(&state.update);
    let include_shift = hyper::status(app).include_shift;
    let (triggers, validation_error) = {
        let mut bindings = lock(&state.bindings);
        if bindings.recording.is_none() || (lease.is_some() && lease != bindings.recording) {
            return Ok(());
        }
        bindings.recording = None;
        live_triggers(
            bindings.live.as_ref(),
            bindings.error.as_deref(),
            include_shift,
        )
    };
    state.native.pause(false);
    let update = replace_triggers(app, &triggers);
    sync_secure_input(app, hyper::active_runtime(app));
    lock(&state.bindings).error = validation_error.or_else(|| update.clone().err());
    let _ = app.emit(TRIGGER_STATUS_EVENT, ());
    update
}

fn record<R: Runtime>(app: &AppHandle<R>, enabled: bool) -> Result<(), String> {
    if !enabled {
        return stop_recording(app, None);
    }
    let state = app.state::<LeaderState>();
    let _update = lock(&state.update);
    let old = lock(&state.bindings).registered.clone();
    shortcut::replace(app, &old, &[])?;
    let lease = {
        let mut bindings = lock(&state.bindings);
        bindings.registered.clear();
        bindings.lease = bindings.lease.wrapping_add(1);
        let lease = bindings.lease;
        bindings.recording = Some(lease);
        lease
    };
    state.native.pause(true);
    sync_secure_input(app, None);
    // The page also stops capture on blur and Escape. This lease keeps
    // shortcuts from staying paused if the page closes or fails to reply.
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(16));
        let _ = stop_recording(&app, Some(lease));
    });
    Ok(())
}

/// Shows an action's failure where the user is looking: in the overlay.
///
/// A result can arrive while the menu's own hide is still queued, so the
/// report waits for that hide, then ignores the focus loss it may still
/// deliver for [`REPORT_GRACE`]. If it has no focus when the grace ends, it
/// closes rather than taking focus back. Off the caller's thread, which may
/// be an async worker.
fn show_error<R: Runtime>(app: &AppHandle<R>, message: &str) {
    let Some(overlay) = app.get_webview_window(OVERLAY) else {
        return;
    };
    let app = app.clone();
    let message = message.to_owned();
    std::thread::spawn(move || {
        wait_for(
            || !overlay.is_visible().unwrap_or(false),
            Duration::from_millis(500),
            Duration::from_millis(10),
        );
        *lock(&app.state::<LeaderState>().reported) = Some(Instant::now());
        let _ = overlay.emit(ERROR_EVENT, &message);
        panel::reveal(&overlay, true);
        present(&overlay);
        std::thread::sleep(REPORT_GRACE);
        let still_reporting = lock(&app.state::<LeaderState>().reported).is_some();
        if still_reporting
            && closes_after_grace(
                overlay.is_visible().unwrap_or(false),
                overlay.is_focused().unwrap_or(false),
            )
        {
            dismiss(&app);
        }
    });
}

/// Whether a report still showing when its grace ends should close. One
/// without focus closes: the user moved to another window, on purpose or
/// because the report never got focus, and Nimble never takes focus back.
fn closes_after_grace(visible: bool, focused: bool) -> bool {
    visible && !focused
}

/// Native and shortcut availability, mirrored by `LeaderStatus` in `src/leader/types.ts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LeaderStatus {
    pub default_trigger: Option<LeaderTrigger>,
    pub error: Option<String>,
    pub suggestions: Vec<String>,
    pub native_input: bool,
    pub native_error: Option<String>,
    pub portal: portal::PortalStatus,
    pub hyper: hyper::HyperStatus,
}

/// One request to the leader feature.
///
/// Mirrored by `LeaderRequest` in `src/leader/api.ts`.
#[derive(Debug, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum LeaderRequest {
    Status,
    /// Reads every leader, migrated from an older file if need be.
    Load,
    /// Checks a menu tree before it is saved.
    Validate {
        items: Vec<MenuItem>,
    },
    /// Saves every leader with shared conflict handling.
    SaveConfig {
        config: LeaderConfig,
        based_on: String,
    },
    /// Suspends global captures while the editor records a key.
    RecordTrigger {
        enabled: bool,
    },
    /// Updates the Hyper key settings on this computer.
    SetHyper {
        #[serde(flatten)]
        config: hyper::HyperConfig,
    },
    /// Reads how the menu looks and where it opens on this computer.
    MenuSettings,
    /// Saves how the menu looks and where it opens on this computer.
    SetMenuSettings {
        settings: menu::MenuSettings,
    },
    /// Runs the stored action the keys lead to in one leader.
    Run {
        leader_id: String,
        keys: Vec<String>,
        revision: Option<String>,
    },
    /// Closes the overlay.
    Dismiss,
    /// Brings the open overlay into sight: its hints are due, or a key
    /// needs an answer. Until then a menu takes keys out of sight.
    Reveal,
    /// Opens the overlay on the first leader, as a desktop shortcut does.
    Activate,
    /// Opens the overlay on a saved leader's root, for "Try it" in the editor.
    Open {
        leader_id: String,
    },
}

fn status<R: Runtime>(app: &AppHandle<R>) -> LeaderStatus {
    let state = app.state::<LeaderState>();
    let native = state.native.capability();
    LeaderStatus {
        default_trigger: model::default_trigger(),
        error: lock(&state.bindings).error.clone(),
        suggestions: shortcut::suggestions()
            .into_iter()
            .map(String::from)
            .collect(),
        native_input: native.available,
        native_error: native.error,
        portal: portal::status(),
        hyper: hyper::status(app),
    }
}

fn command_failure(outcome: &RunOutcome) -> Option<String> {
    match outcome {
        RunOutcome::TimedOut => Some("The command timed out.".into()),
        RunOutcome::Exited {
            code,
            stdout,
            stderr,
            truncated,
        } if *code != Some(0) => {
            let message = code.map_or_else(
                || "The command was stopped.".into(),
                |code| format!("The command exited with code {code}."),
            );
            let detail = if stderr.trim().is_empty() {
                stdout.trim()
            } else {
                stderr.trim()
            };
            let mut excerpt = detail.chars();
            let body: String = excerpt.by_ref().take(600).collect();
            let suffix = if *truncated || excerpt.next().is_some() {
                " (Output shortened.)"
            } else {
                ""
            };
            Some(if body.is_empty() {
                format!("{message}{suffix}")
            } else {
                format!("{message}\n{body}{suffix}")
            })
        }
        _ => None,
    }
}

/// Starts a workspace profile through the workspace feature's own path, so
/// a leader gets the same progress, cancellation, duplicate-run guard and
/// layout results as the workspace page. A refusal (removed profile, run
/// already active, no layout to restore) comes back while the overlay is
/// open; otherwise the overlay closes before anything launches, so focus
/// returns to the window the user was in, and a partial result reopens it
/// with the reason.
async fn run_workspace(
    app: &AppHandle,
    profile_id: &str,
    mode: model::WorkspaceMode,
    close_menu: bool,
) -> Result<Value, String> {
    let overlay = app.clone();
    let report = app.clone();
    let mode = match mode {
        model::WorkspaceMode::Activate => crate::workspace::SavedMode::Activate,
        model::WorkspaceMode::Switch => crate::workspace::SavedMode::Switch,
        model::WorkspaceMode::Restore => crate::workspace::SavedMode::Restore,
    };
    crate::workspace::run_saved(
        app,
        profile_id,
        mode,
        move || {
            if close_menu {
                dismiss(&overlay);
            }
        },
        move |shortfall| {
            if let Some(message) = shortfall {
                show_error(&report, &message);
            }
        },
    )
    .await
}

async fn run_bench(
    app: &AppHandle,
    run: model::BenchRun,
    close_menu: bool,
) -> Result<Value, String> {
    let overlay = app.clone();
    let report = app.clone();
    let action = match run {
        model::BenchRun::Back => crate::workspace::BenchAction::Back,
        model::BenchRun::Reapply => crate::workspace::BenchAction::Reapply,
    };
    crate::workspace::run_bench(
        app,
        action,
        move || {
            if close_menu {
                dismiss(&overlay);
            }
        },
        move |shortfall| {
            if let Some(message) = shortfall {
                show_error(&report, &message);
            }
        },
    )
    .await
}

/// Handles one [`LeaderRequest`].
#[tauri::command]
pub async fn leader_request(app: AppHandle, request: LeaderRequest) -> Result<Value, String> {
    match request {
        LeaderRequest::Status => serde_json::to_value(status(&app)).map_err(|e| e.to_string()),
        LeaderRequest::Load => {
            let handle = app.clone();
            let loaded = tauri::async_runtime::spawn_blocking(move || load_saved(&handle))
                .await
                .map_err(|e| e.to_string())??;
            serde_json::to_value(loaded).map_err(|e| e.to_string())
        }
        LeaderRequest::Validate { items } => model::validate(&items).map(|()| Value::Null),
        LeaderRequest::SaveConfig { config, based_on } => {
            let handle = app.clone();
            tauri::async_runtime::spawn_blocking(move || save_config(&handle, config, &based_on))
                .await
                .map_err(|e| e.to_string())?
        }
        LeaderRequest::SetHyper { config } => {
            let handle = app.clone();
            let status =
                tauri::async_runtime::spawn_blocking(move || hyper::set_config(&handle, config))
                    .await
                    .map_err(|e| e.to_string())??;
            serde_json::to_value(status).map_err(|e| e.to_string())
        }
        LeaderRequest::MenuSettings => {
            serde_json::to_value(menu::settings(&app)).map_err(|e| e.to_string())
        }
        LeaderRequest::SetMenuSettings { settings } => {
            let handle = app.clone();
            let saved = tauri::async_runtime::spawn_blocking(move || menu::set(&handle, settings))
                .await
                .map_err(|e| e.to_string())??;
            serde_json::to_value(saved).map_err(|e| e.to_string())
        }
        LeaderRequest::RecordTrigger { enabled } => {
            let handle = app.clone();
            tauri::async_runtime::spawn_blocking(move || record(&handle, enabled))
                .await
                .map_err(|e| e.to_string())??;
            Ok(Value::Null)
        }
        LeaderRequest::Run {
            leader_id,
            keys,
            revision,
        } => {
            let live = fresh(&app).await?;
            let item = live.find_item(&leader_id, &keys, revision.as_deref())?;
            run_item(&app, item, true).await
        }
        LeaderRequest::Dismiss => {
            dismiss(&app);
            Ok(Value::Null)
        }
        LeaderRequest::Reveal => {
            if let Some(overlay) = app.get_webview_window(OVERLAY) {
                panel::reveal(&overlay, true);
            }
            Ok(Value::Null)
        }
        LeaderRequest::Activate => {
            activate(&app);
            Ok(Value::Null)
        }
        LeaderRequest::Open { leader_id } => {
            let live = fresh(&app).await?;
            let path = live.try_path(&leader_id)?;
            present_menu(&app, live, &path);
            Ok(Value::Null)
        }
    }
}

/// Reads the saved configuration off the async worker.
async fn fresh(app: &AppHandle) -> Result<Snapshot, String> {
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || load_config(&handle))
        .await
        .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_leader_save_conflicts_only_with_leaders_toml_changes() {
        use crate::runtime::config::ConfigStore;
        let dir = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(dir.path());
        let loaded = store
            .save_namespace("leader", serde_json::json!({"leaders": []}), "none")
            .unwrap();
        crate::runtime::settings::save(&store, "mac", "textScale", serde_json::json!(120)).unwrap();
        crate::runtime::settings::save_override(
            &store,
            "mac",
            "keyboard",
            serde_json::json!("iso"),
        )
        .unwrap();
        let on_disk = store.current_revision().unwrap();
        assert_ne!(on_disk, loaded);
        assert!(!super::leaders_changed(&on_disk, &loaded));
        std::fs::write(dir.path().join("leaders.toml"), "version = 1\n").unwrap();
        assert!(super::leaders_changed(
            &store.current_revision().unwrap(),
            &loaded
        ));
    }

    use super::*;

    fn leader(id: &str, key: &str, mode: model::TriggerMode, items: Vec<MenuItem>) -> Leader {
        Leader {
            id: id.into(),
            name: id.to_uppercase(),
            description: None,
            trigger: model::Trigger {
                key: key.into(),
                mode,
                hold_ms: model::DEFAULT_HOLD_MS,
            },
            help_mode: model::HelpMode::Delayed,
            help_delay_ms: 2000,
            items,
        }
    }

    fn workspace_item(key: &str, profile_id: &str) -> MenuItem {
        MenuItem::Workspace {
            auto_label: None,
            key: key.into(),
            label: "Work".into(),
            profile_id: profile_id.into(),
            mode: model::WorkspaceMode::Restore,
        }
    }

    fn two_leaders() -> Snapshot {
        Snapshot {
            config: LeaderConfig {
                leaders: vec![
                    leader(
                        "main",
                        "Control+Alt+Space",
                        model::TriggerMode::Shortcut,
                        vec![MenuItem::Submenu {
                            auto_label: None,
                            key: "p".into(),
                            label: "Profiles".into(),
                            items: vec![workspace_item("w", "work")],
                        }],
                    ),
                    leader(
                        "apps",
                        "",
                        model::TriggerMode::Tap,
                        vec![workspace_item("h", "home")],
                    ),
                ],
            },
            revision: "rev-1".into(),
        }
    }

    #[test]
    fn hyper_chords_run_leaves_directly_but_open_submenus() {
        let mut live = two_leaders();
        live.config.leaders[0].trigger.mode = model::TriggerMode::Hyper;
        live.config.leaders[0]
            .items
            .push(workspace_item("w", "work"));
        assert!(live.shortcut_item(&["main".into(), "w".into()]).is_some());
        assert!(live.opening(&["main".into(), "w".into()]).is_none());
        assert!(live.shortcut_item(&["main".into(), "p".into()]).is_none());
        assert!(live.opening(&["main".into(), "p".into()]).is_some());
        assert!(live.shortcut_item(&["main".into()]).is_none());
        assert!(live.shortcut_item(&["apps".into(), "h".into()]).is_none());
        assert!(live.shortcut_item(&["gone".into(), "w".into()]).is_none());
        assert!(live.shortcut_item(&[]).is_none());
    }

    #[test]
    fn a_binding_path_opens_its_leader_and_names_it_in_the_payload() {
        let live = two_leaders();
        let activation = live.opening(&["apps".into()]).unwrap();
        assert_eq!(
            serde_json::to_value(&activation).unwrap(),
            json!({
                "leader": {
                    "id": "apps",
                    "name": "APPS",
                    "trigger": { "key": "", "mode": "tap", "holdMs": 300 },
                    "helpMode": "delayed",
                    "helpDelayMs": 2000,
                    "items": [{
                        "type": "workspace",
                        "key": "h",
                        "label": "Work",
                        "profileId": "home",
                        "mode": "restore",
                    }],
                },
                "revision": "rev-1",
                "path": [],
            })
        );
        let nested = live.opening(&["main".into(), "p".into()]).unwrap();
        assert_eq!(nested.leader.id, "main");
        assert_eq!(nested.path, ["p"]);
        assert!(live.opening(&[]).is_none());
        assert!(live.opening(&["gone".into()]).is_none());
        assert!(live.opening(&["main".into(), "x".into()]).is_none());
    }

    #[test]
    fn a_load_returns_the_migrated_config_with_its_revision() {
        let loaded = Loaded {
            config: LeaderConfig::from_namespace(
                Some(&json!({ "rootShortcut": "Control+Alt+Space" })),
                None,
            )
            .unwrap(),
            revision: "rev-1".into(),
            recovered_from: None,
        };
        assert_eq!(
            serde_json::to_value(&loaded).unwrap(),
            json!({
                "config": { "leaders": [{
                    "id": "leader-1",
                    "name": "Main",
                    "trigger": { "key": "Control+Alt+Space", "mode": "shortcut", "holdMs": 300 },
                    "helpMode": "delayed",
                    "helpDelayMs": 2000,
                    "items": [],
                }] },
                "revision": "rev-1",
                "recoveredFrom": null,
            })
        );
    }

    #[test]
    fn activation_opens_the_first_leader_or_nothing() {
        assert_eq!(two_leaders().first(), Some(vec!["main".to_string()]));
        let empty = Snapshot {
            config: LeaderConfig::default(),
            revision: "rev".into(),
        };
        assert_eq!(empty.first(), None);
    }

    #[test]
    fn runs_resolve_keys_inside_the_named_leader() {
        let live = two_leaders();
        let keys = |k: &[&str]| k.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            live.find_item("main", &keys(&["p", "w"]), Some("rev-1")),
            Ok(workspace_item("w", "work"))
        );
        assert_eq!(
            live.find_item("apps", &keys(&["h"]), None),
            Ok(workspace_item("h", "home"))
        );
        // Keys from one leader do not reach into another.
        assert_eq!(
            live.find_item("apps", &keys(&["p", "w"]), None)
                .unwrap_err(),
            "That key does not lead to an action."
        );
        assert_eq!(
            live.find_item("main", &keys(&["p"]), None).unwrap_err(),
            "That key does not lead to an action."
        );
        assert_eq!(
            live.find_item("gone", &keys(&["h"]), None).unwrap_err(),
            "That leader changed. Open it again."
        );
        assert!(
            live.find_item("main", &keys(&["p", "w"]), Some("rev-0"))
                .unwrap_err()
                .contains("Reopen it")
        );
    }

    #[test]
    fn trying_a_leader_needs_it_saved() {
        let live = two_leaders();
        assert_eq!(live.try_path("apps"), Ok(vec!["apps".to_string()]));
        assert_eq!(
            live.try_path("draft").unwrap_err(),
            "Save this leader before trying it."
        );
    }

    #[test]
    fn triggers_only_see_committed_activation_bindings() {
        let state = LeaderState::default();
        let snapshot = |revision: &str| Snapshot {
            config: LeaderConfig::default(),
            revision: revision.to_string(),
        };
        lock(&state.bindings).live = Some(snapshot("old"));
        let current = || {
            state.with_committed_bindings(|bindings| Some(bindings.live.as_ref()?.revision.clone()))
        };
        assert_eq!(current().as_deref(), Some("old"));
        {
            let _update = lock(&state.update);
            assert_eq!(current(), None);
            lock(&state.bindings).live = Some(snapshot("saved"));
            assert_eq!(current(), None);
        }
        assert_eq!(current().as_deref(), Some("saved"));
    }

    #[test]
    fn requests_parse_from_the_page() {
        let request: LeaderRequest = serde_json::from_value(json!({
            "kind": "run",
            "leaderId": "leader-2",
            "keys": ["o", "b"],
            "revision": "rev-1"
        }))
        .unwrap();
        assert!(
            matches!(request, LeaderRequest::Run { leader_id, keys, revision } if leader_id == "leader-2" && keys == ["o", "b"] && revision.as_deref() == Some("rev-1"))
        );
        let unrevised: LeaderRequest =
            serde_json::from_value(json!({ "kind": "run", "leaderId": "a", "keys": [] })).unwrap();
        assert!(matches!(
            unrevised,
            LeaderRequest::Run { revision: None, .. }
        ));
        // A run must name its leader.
        assert!(
            serde_json::from_value::<LeaderRequest>(json!({ "kind": "run", "keys": ["o"] }))
                .is_err()
        );
        let open: LeaderRequest =
            serde_json::from_value(json!({ "kind": "open", "leaderId": "leader-1" })).unwrap();
        assert!(matches!(open, LeaderRequest::Open { leader_id } if leader_id == "leader-1"));
        assert!(serde_json::from_value::<LeaderRequest>(json!({ "kind": "open" })).is_err());
        let save: LeaderRequest = serde_json::from_value(json!({
            "kind": "saveConfig",
            "config": { "leaders": [leader("a", "Tab", model::TriggerMode::Hold, vec![])] },
            "basedOn": "rev-1"
        }))
        .unwrap();
        assert!(
            matches!(save, LeaderRequest::SaveConfig { config, based_on } if based_on == "rev-1" && config.leaders[0].id == "a")
        );
        assert!(matches!(
            serde_json::from_value::<LeaderRequest>(json!({ "kind": "load" })),
            Ok(LeaderRequest::Load)
        ));
        let settings: LeaderRequest = serde_json::from_value(json!({
            "kind": "setMenuSettings",
            "settings": { "place": "topRight", "screen": "main", "seeThrough": 40, "roundness": 12, "motion": "calm" }
        }))
        .unwrap();
        assert!(
            matches!(settings, LeaderRequest::SetMenuSettings { settings } if settings.place == menu::Place::TopRight && settings.motion == menu::Motion::Calm)
        );
        for kind in ["status", "dismiss", "reveal", "activate", "menuSettings"] {
            assert!(serde_json::from_value::<LeaderRequest>(json!({ "kind": kind })).is_ok());
        }
        assert!(matches!(
            serde_json::from_value::<LeaderRequest>(json!({ "kind": "validate", "items": [] })),
            Ok(LeaderRequest::Validate { items }) if items.is_empty()
        ));
        let record: LeaderRequest =
            serde_json::from_value(json!({ "kind": "recordTrigger", "enabled": true })).unwrap();
        assert!(matches!(
            record,
            LeaderRequest::RecordTrigger { enabled: true }
        ));
        let hyper_minimal: LeaderRequest =
            serde_json::from_value(json!({ "kind": "setHyper", "enabled": true })).unwrap();
        assert!(matches!(
            hyper_minimal,
            LeaderRequest::SetHyper { config }
                if config.enabled
                    && config.key == hyper::HyperKey::CapsLock
                    && config.quick_press == hyper::QuickPress::None
                    && config.include_shift
                    && !config.secure_input
        ));
        let hyper_full: LeaderRequest = serde_json::from_value(json!({
            "kind": "setHyper",
            "enabled": true,
            "key": "rightOption",
            "quickPress": "escape",
            "includeShift": false,
            "secureInput": true
        }))
        .unwrap();
        assert!(matches!(
            hyper_full,
            LeaderRequest::SetHyper { config }
                if config.enabled
                    && config.key == hyper::HyperKey::RightOption
                    && config.quick_press == hyper::QuickPress::Escape
                    && !config.include_shift
                    && config.secure_input
        ));
        assert!(
            serde_json::from_value::<LeaderRequest>(json!({ "kind": "exec", "cmd": "rm" }))
                .is_err()
        );
    }

    #[test]
    fn command_failures_bound_output_and_report_exit_causes() {
        assert_eq!(command_failure(&RunOutcome::HandedOff), None);
        assert_eq!(
            command_failure(&RunOutcome::Exited {
                code: Some(0),
                stdout: "ok".into(),
                stderr: String::new(),
                truncated: false,
            }),
            None
        );
        assert_eq!(
            command_failure(&RunOutcome::TimedOut).as_deref(),
            Some("The command timed out.")
        );
        assert_eq!(
            command_failure(&RunOutcome::Exited {
                code: Some(2),
                stdout: "stdout detail".into(),
                stderr: "   ".into(),
                truncated: false,
            })
            .as_deref(),
            Some("The command exited with code 2.\nstdout detail")
        );
        assert_eq!(
            command_failure(&RunOutcome::Exited {
                code: None,
                stdout: String::new(),
                stderr: String::new(),
                truncated: true,
            })
            .as_deref(),
            Some("The command was stopped. (Output shortened.)")
        );
        let huge = "x".repeat(800);
        let message = command_failure(&RunOutcome::Exited {
            code: Some(1),
            stdout: String::new(),
            stderr: huge,
            truncated: false,
        })
        .unwrap();
        assert!(message.starts_with("The command exited with code 1.\n"));
        assert!(message.ends_with(" (Output shortened.)"));
        assert_eq!(
            message.split_once('\n').unwrap().1,
            format!("{} (Output shortened.)", "x".repeat(600))
        );
    }

    #[test]
    fn imported_commands_run_and_editing_conflicts_are_refused() {
        use crate::runtime::action::{Action, CommandMode, CommandSpec, PlatformTargets, Target};
        use crate::runtime::config::{ConfigError, ConfigStore};
        use crate::runtime::executor::{self, Launcher};

        struct NoopLauncher;
        impl Launcher for NoopLauncher {
            fn spawn_detached(&self, _program: &str, _args: &[String]) -> Result<(), String> {
                Ok(())
            }
        }
        // Verify URL handoff works cross-platform and keeps Launcher used on every OS.
        let raycast = Action {
            id: "rc".into(),
            label: "Raycast".into(),
            targets: PlatformTargets {
                macos: Target::Url {
                    url: "raycast://extensions/a/b?arguments=%7B%7D".into(),
                },
                windows: Target::Url {
                    url: "raycast://extensions/a/b?arguments=%7B%7D".into(),
                },
                linux: Target::Url {
                    url: "raycast://extensions/a/b?arguments=%7B%7D".into(),
                },
            },
        };
        assert_eq!(
            executor::run(&raycast, Platform::current(), &NoopLauncher),
            Ok(RunOutcome::HandedOff)
        );

        let dir = tempfile::tempdir().unwrap();
        let export_dir = tempfile::tempdir().unwrap();
        let export_file = export_dir.path().join("export.json");

        let store = ConfigStore::new(dir.path().to_path_buf());
        let first = store.load().unwrap();
        let command = CommandSpec {
            mode: CommandMode::Shell {
                script: "printf '1234567890' >&2; exit 4".into(),
            },
            cwd: None,
            env: vec![],
            timeout_ms: 5000,
            max_output_bytes: 5,
        };
        let config = LeaderConfig {
            leaders: vec![leader(
                "ops-leader",
                "Tab",
                model::TriggerMode::Hold,
                vec![MenuItem::Submenu {
                    auto_label: None,
                    key: "ops".into(),
                    label: "Ops".into(),
                    items: vec![MenuItem::Action {
                        auto_label: None,
                        key: "r".into(),
                        action: Box::new(Action {
                            id: "run-op".into(),
                            label: "Run op".into(),
                            targets: PlatformTargets {
                                macos: Target::Command {
                                    command: command.clone(),
                                },
                                windows: Target::Command {
                                    command: command.clone(),
                                },
                                linux: Target::Command {
                                    command: command.clone(),
                                },
                            },
                        }),
                    }],
                }],
            )],
        };

        let saved_rev = store
            .save_namespace(
                "leader",
                serde_json::to_value(&config).unwrap(),
                &first.revision,
            )
            .unwrap();
        // A save against a stale revision fails with a conflict.
        assert!(matches!(
            store.save_namespace(
                "leader",
                serde_json::to_value(&config).unwrap(),
                &first.revision
            ),
            Err(ConfigError::Conflict { .. })
        ));

        // Export and re-import into a fresh config store; imported commands can run.
        store.export(&export_file).unwrap();
        let target_dir = tempfile::tempdir().unwrap();
        let imported_store = ConfigStore::new(target_dir.path().to_path_buf());
        let initial_rev = imported_store.load().unwrap().revision;
        imported_store.import(&export_file, &initial_rev).unwrap();
        let imported = imported_store.load().unwrap();
        assert_eq!(imported.revision, saved_rev);
        assert_ne!(imported.revision, initial_rev);
        let parsed = read_config(imported.document.namespaces.get("leader")).unwrap();
        let ops = parsed.leader("ops-leader").unwrap();
        let action = model::find_action(&ops.items, &["ops".into(), "r".into()]).unwrap();

        assert_eq!(action.targets.linux, Target::Command { command });
        assert!(executor::preflight(action, Platform::current()).is_ok());

        #[cfg(unix)]
        {
            let outcome = executor::run(action, Platform::Linux, &NoopLauncher).unwrap();
            let summary = command_failure(&outcome).unwrap();
            assert!(summary.contains("exited with code 4"));
            assert!(summary.contains("12345"));
            assert!(summary.contains("(Output shortened.)"));
        }
    }

    #[test]
    fn a_trigger_reaches_a_stored_workspace_item_after_export_and_import() {
        use crate::runtime::config::ConfigStore;

        let config = two_leaders().config;
        assert!(config.validate().is_ok());

        let dir = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(dir.path().to_path_buf());
        let first = store.load().unwrap();
        store
            .save_namespace(
                "leader",
                serde_json::to_value(&config).unwrap(),
                &first.revision,
            )
            .unwrap();
        let export = dir.path().join("export.json");
        store.export(&export).unwrap();
        let other = tempfile::tempdir().unwrap();
        let imported = ConfigStore::new(other.path().to_path_buf());
        let base = imported.load().unwrap().revision;
        imported.import(&export, &base).unwrap();
        let parsed =
            read_config(imported.load().unwrap().document.namespaces.get("leader")).unwrap();

        // The bound leader's trigger opens its root, where its keys reach
        // the item, which carries only the stored profile ID.
        assert_eq!(parsed, config);
        let bindings = parsed.bindings(true);
        assert_eq!(bindings.len(), 1);
        let live = Snapshot {
            config: parsed,
            revision: "rev".into(),
        };
        let opened = live.opening(&bindings[0].path).unwrap();
        assert_eq!(opened.leader.id, "main");
        assert!(opened.path.is_empty());
        let keys = ["p".to_string(), "w".to_string()];
        assert!(matches!(
            model::find_leaf(&opened.leader.items, &keys),
            Some(MenuItem::Workspace { profile_id, mode: model::WorkspaceMode::Restore, .. })
                if profile_id == "work"
        ));
        assert!(model::find_action(&opened.leader.items, &keys).is_none());
    }

    #[test]
    fn a_report_ignores_focus_loss_only_briefly_and_menus_never_do() {
        let now = Instant::now();
        assert!(!within_grace(None, now));
        assert!(within_grace(Some(now), now));
        assert!(within_grace(
            Some(now),
            now + REPORT_GRACE - Duration::from_millis(1)
        ));
        assert!(!within_grace(Some(now), now + REPORT_GRACE));
        // A clock that reads earlier than the report still counts as within.
        assert!(within_grace(Some(now + Duration::from_millis(5)), now));
    }

    #[test]
    fn a_report_left_without_focus_closes_and_never_refocuses() {
        // The user clicked back into another app during the grace: close.
        assert!(closes_after_grace(true, false));
        // Still focused: the user is reading it, so it stays.
        assert!(!closes_after_grace(true, true));
        // Already closed by Escape or a later blur: nothing to do.
        assert!(!closes_after_grace(false, false));
        assert!(!closes_after_grace(false, true));
    }

    #[test]
    fn focus_waits_until_the_overlay_is_shown() {
        let checks = std::cell::Cell::new(0);
        let shown = wait_for(
            || {
                checks.set(checks.get() + 1);
                checks.get() >= 3
            },
            Duration::from_secs(2),
            Duration::from_millis(1),
        );
        assert!(shown);
        assert_eq!(checks.get(), 3);
        assert!(!wait_for(
            || false,
            Duration::from_millis(20),
            Duration::from_millis(5)
        ));
    }

    #[test]
    fn a_missing_namespace_is_the_platform_default() {
        let config = read_config(None).unwrap();
        assert_eq!(config.leaders.len(), usize::from(cfg!(target_os = "macos")));
        assert_eq!(
            config.bindings(true),
            model::default_trigger()
                .map(|trigger| LeaderTrigger {
                    path: vec!["leader-1".into()],
                    ..trigger
                })
                .into_iter()
                .collect::<Vec<_>>()
        );
        assert!(read_config(Some(&json!({ "items": 3 }))).is_err());
    }

    #[test]
    fn live_triggers_guards_invalid_configs_and_preserves_errors() {
        let valid = two_leaders();
        let (triggers, error) = live_triggers(Some(&valid), Some("stale error"), true);
        assert_eq!(triggers.len(), 1);
        assert_eq!(error, None);

        let invalid = Snapshot {
            config: LeaderConfig {
                leaders: vec![
                    leader("a", "Tab", model::TriggerMode::Hold, vec![]),
                    leader("b", "Tab", model::TriggerMode::Tap, vec![]),
                ],
            },
            revision: "r2".into(),
        };
        let (triggers, error) = live_triggers(Some(&invalid), None, true);
        assert!(triggers.is_empty());
        assert_eq!(error.as_deref(), Some("Two leaders use Tab."));

        let (triggers, error) = live_triggers(None, Some("failed to parse leader config"), true);
        assert!(triggers.is_empty());
        assert_eq!(error.as_deref(), Some("failed to parse leader config"));
    }
}
