//! The one worker behind every display's AI usage widget. It sleeps until a
//! bar is visible, reads the file when its folder changes, and works ages and
//! pace out again once a minute. A bar only hears about a change to a value it shows.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use notify_debouncer_mini::notify::{RecommendedWatcher, RecursiveMode};
use notify_debouncer_mini::{DebounceEventResult, Debouncer, new_debouncer};
use tauri::{AppHandle, Emitter, Listener, Manager};

use super::state::{Changes, Refresh, State, Usage};
use super::{AiUsageSettings, WIDGET, file};
use crate::runtime::config;

/// The file's name inside `~/.config/nimble/widgets/`.
const FILE_NAME: &str = "ai-usage.json";
/// How often ages and pace are worked out again while a bar is shown.
const TICK: Duration = Duration::from_secs(60);
/// How long file changes settle before one read.
const SETTLE: Duration = Duration::from_millis(250);

enum Message {
    /// The file or its folder may have changed.
    File,
    /// `settings.toml` changed.
    Settings,
    /// The first bar appeared or the last one went away.
    Visible(bool),
    /// The Refresh command ended.
    Refreshed(Result<(), String>),
}

struct Shared {
    state: Mutex<State>,
    messages: Sender<Message>,
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| i64::try_from(time.as_secs()).unwrap_or(i64::MAX))
}

/// `~/.config/nimble/widgets/ai-usage.json`, wherever Nimble's own configuration lives.
fn file_path() -> Option<PathBuf> {
    config::home_folder().map(|home| {
        config::default_folder(&home)
            .join("widgets")
            .join(FILE_NAME)
    })
}

fn read(path: Option<&Path>) -> Option<file::File> {
    file::parse(&std::fs::read(path?).ok()?)
}

fn ai_usage_settings(app: &AppHandle) -> AiUsageSettings {
    app.state::<crate::runtime::RuntimeState>()
        .setting("aiUsage")
        .and_then(|value| serde_json::from_value::<AiUsageSettings>(value).ok())
        .unwrap_or_default()
}

fn refresh_command(app: &AppHandle) -> Option<String> {
    ai_usage_settings(app)
        .refresh_command
        .map(|command| command.trim().to_owned())
        .filter(|command| !command.is_empty())
}

fn shared(app: &AppHandle) -> Arc<Shared> {
    Arc::clone(&app.state::<Arc<Shared>>())
}

/// Starts one worker for all displays.
pub(in crate::bar) fn start(app: &AppHandle) {
    let (messages, inbox) = channel();
    let path = file_path();
    let shared = Arc::new(Shared {
        state: Mutex::new(State::new(
            path.as_ref().map(|path| path.display().to_string()),
        )),
        messages: messages.clone(),
    });
    app.manage(Arc::clone(&shared));
    let handle = app.clone();
    app.listen_any(crate::runtime::CONFIG_CHANGED_EVENT, move |event| {
        let payload: serde_json::Value = serde_json::from_str(event.payload()).unwrap_or_default();
        if crate::runtime::touches_settings(payload["file"].as_str()) {
            let _ = messages.send(Message::Settings);
        }
    });
    let app = handle;
    if let Err(error) = std::thread::Builder::new()
        .name("bar-ai-usage".into())
        .spawn(move || run(&app, &shared, &inbox, path))
    {
        eprintln!("Could not start the Workspace bar AI usage worker: {error}");
    }
}

fn run(app: &AppHandle, shared: &Shared, inbox: &Receiver<Message>, path: Option<PathBuf>) {
    let mut visible = false;
    let mut watcher: Option<Debouncer<RecommendedWatcher>> = None;
    loop {
        let message = if visible {
            inbox.recv_timeout(TICK)
        } else {
            inbox.recv().map_err(|_| RecvTimeoutError::Disconnected)
        };
        let mut reload = false;
        let mut changes = Changes::default();
        match message {
            Ok(Message::Visible(now_visible)) => {
                visible = now_visible;
                reload = visible;
                if visible {
                    changes = settings_changes(app, shared);
                }
            }
            Ok(Message::File) => reload = visible,
            Ok(Message::Settings) => changes = settings_changes(app, shared),
            Ok(Message::Refreshed(result)) => {
                let mut state = shared.state.lock().unwrap();
                let refresh = Refresh {
                    running: false,
                    error: result.err(),
                    ..state.refresh().clone()
                };
                changes = state.set_refresh(refresh);
                reload = visible;
            }
            Err(RecvTimeoutError::Timeout) => {
                // The folder may have appeared since the last try.
                reload = watcher.is_none();
                changes = shared.state.lock().unwrap().recompute(now());
            }
            Err(RecvTimeoutError::Disconnected) => return,
        }
        if visible && watcher.is_none() {
            watcher = watch(path.as_deref(), &shared.messages);
        } else if !visible {
            // A hidden bar needs no watcher; it reads once when it returns.
            watcher = None;
        }
        if reload {
            let file = read(path.as_deref());
            let more = shared.state.lock().unwrap().set_file(file, now());
            changes = Changes {
                summary: changes.summary || more.summary,
                detail: changes.detail || more.detail,
            };
        }
        if visible && changes.any() {
            deliver(app, changes);
        }
    }
}

fn settings_changes(app: &AppHandle, shared: &Shared) -> Changes {
    let configured = refresh_command(app).is_some();
    let display = ai_usage_settings(app).display.unwrap_or_default();
    let mut state = shared.state.lock().unwrap();
    let refresh = Refresh {
        configured,
        ..state.refresh().clone()
    };
    let changes = state.set_refresh(refresh);
    let shown = state.set_display(display);
    Changes {
        summary: changes.summary || shown.summary,
        detail: changes.detail || shown.detail,
    }
}

/// Watches the folder, not the file: scripts replace it by renaming. A
/// missing folder or a watcher that fails leaves the minute tick to retry.
fn watch(path: Option<&Path>, messages: &Sender<Message>) -> Option<Debouncer<RecommendedWatcher>> {
    let path = path?;
    let folder = path.parent()?;
    if !folder.is_dir() {
        return None;
    }
    let messages = messages.clone();
    let mut debouncer = new_debouncer(SETTLE, move |result: DebounceEventResult| {
        if result.is_ok() {
            let _ = messages.send(Message::File);
        }
    })
    .ok()?;
    debouncer
        .watcher()
        .watch(folder, RecursiveMode::NonRecursive)
        .ok()?;
    Some(debouncer)
}

/// Sends the change to the bars that show it, on the main thread, where the
/// bars' state lives.
fn deliver(app: &AppHandle, changes: Changes) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let targets = crate::bar::macos::ai_usage_targets(&handle, changes);
        if targets.is_empty() {
            return;
        }
        let shared = shared(&handle);
        let state = shared.state.lock().unwrap();
        for (label, detail) in targets {
            send(&handle, &label, &state.usage(detail));
        }
    });
}

fn send(app: &AppHandle, label: &str, usage: &Usage) {
    // Tauri skips webviews with no listener for this event name.
    let event = format!("bar://ai-usage/{label}");
    let _ = app.emit_to(label, &event, usage);
}

/// Wakes the worker on show and parks it when the last visible bar is hidden.
pub(in crate::bar) fn set_visible(app: &AppHandle, visible: bool) {
    let _ = shared(app).messages.send(Message::Visible(visible));
}

/// Whether a display shows the AI usage widget. Unlike CPU and memory, it is
/// off until turned on, because it needs your own script.
pub(in crate::bar) fn shows_widget(display: &crate::bar::Display) -> bool {
    display
        .widgets
        .iter()
        .find(|widget| widget.id == WIDGET)
        .is_some_and(|widget| widget.enabled)
}

/// Whether a bar coming back, or newly showing the widget, has a ring to catch up on.
pub(in crate::bar) fn needs_catch_up(
    before: Option<&crate::bar::Display>,
    after: &crate::bar::Display,
) -> bool {
    before.is_none_or(|display| !shows_widget(display)) && shows_widget(after)
}

/// The cached state for a bar, with providers only when its panel is open.
pub(super) fn current(app: &AppHandle, label: &str) -> Usage {
    let detail = crate::bar::macos::has_detail(app, label, crate::bar::panels::PanelId::AiUsage);
    shared(app).state.lock().unwrap().usage(detail)
}

/// Sends a bar the cached state, without reading anything.
pub(in crate::bar) fn send_current(app: &AppHandle, label: &str) {
    send(app, label, &current(app, label));
}

/// Gives a panel that just opened the providers.
pub(in crate::bar) fn catch_up_panel(app: &AppHandle, label: &str) {
    send_current(app, label);
}

/// Runs the configured Refresh command once, off every thread that matters.
pub(super) fn refresh(app: &AppHandle) -> Result<(), String> {
    let Some(command) = refresh_command(app) else {
        return Err("Set a refresh command in Settings.".into());
    };
    let shared = shared(app);
    {
        let mut state = shared.state.lock().unwrap();
        if state.refresh().running {
            return Ok(());
        }
        let refresh = Refresh {
            configured: true,
            running: true,
            error: None,
        };
        let changes = state.set_refresh(refresh);
        drop(state);
        deliver(app, changes);
    }
    let messages = shared.messages.clone();
    let started = crate::manager::run_detached_reporting(command, move |result| {
        let _ = messages.send(Message::Refreshed(result));
    });
    if let Err(error) = &started {
        let _ = shared.messages.send(Message::Refreshed(Err(format!(
            "Could not start the command: {error}"
        ))));
    }
    started.map_err(|error| format!("Could not start the command: {error}"))
}
