//! The one worker behind every display's AI usage widget. It schedules checks
//! off the main thread and emits only when a visible reading changes.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tauri::{AppHandle, Emitter, Listener, Manager};

use super::providers::{self, Error, Reading};
use super::schedule::{Job, Schedule, Trigger};
use super::state::{Changes, State, Usage};
use super::{AiUsageSettings, WIDGET};

const TICK: Duration = Duration::from_secs(60);

struct Shared {
    state: Mutex<State>,
    visible: AtomicBool,
    messages: Sender<Message>,
}

enum Message {
    Settings,
    Visible,
    Panel,
    Refresh,
    Checked(Job, Result<Reading, Error>),
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| i64::try_from(time.as_secs()).unwrap_or(i64::MAX))
}

fn settings(app: &AppHandle) -> AiUsageSettings {
    app.state::<crate::runtime::RuntimeState>()
        .setting("aiUsage")
        .and_then(|value| serde_json::from_value(value).ok())
        .unwrap_or_default()
}

fn shared(app: &AppHandle) -> Arc<Shared> {
    Arc::clone(&app.state::<Arc<Shared>>())
}

/// Starts one worker for all displays.
pub(in crate::bar) fn start(app: &AppHandle) {
    let (messages, inbox) = channel();
    let shared = Arc::new(Shared {
        state: Mutex::new(State::default()),
        visible: AtomicBool::new(false),
        messages: messages.clone(),
    });
    app.manage(Arc::clone(&shared));
    app.listen_any(crate::runtime::CONFIG_CHANGED_EVENT, move |event| {
        let payload: serde_json::Value = serde_json::from_str(event.payload()).unwrap_or_default();
        if crate::runtime::touches_settings(payload["file"].as_str()) {
            let _ = messages.send(Message::Settings);
        }
    });
    let app = app.clone();
    if let Err(error) = std::thread::Builder::new()
        .name("bar-ai-usage".into())
        .spawn(move || run(&app, &shared, &inbox))
    {
        eprintln!("Could not start the Workspace bar AI usage worker: {error}");
    }
}

fn run(app: &AppHandle, shared: &Shared, inbox: &Receiver<Message>) {
    let mut schedule = Schedule::default();
    let mut interval = Duration::ZERO;
    let mut has_providers = false;
    let mut next_tick = Instant::now() + TICK;
    let mut message = Ok(Message::Settings);
    shared.state.lock().unwrap().restore(load_saved(app));
    loop {
        let now = Instant::now();
        let unix = unix_now();
        let mut changes = Changes::default();
        let trigger = match message {
            Ok(Message::Settings) => {
                let settings = settings(app);
                has_providers = !settings.providers.is_empty();
                interval = Duration::from_secs(u64::from(settings.interval_minutes) * 60);
                schedule.configure(&settings.providers);
                let mut state = shared.state.lock().unwrap();
                changes.include(state.configure(&settings, unix));
                // A reading saved before a restart counts as checked then.
                for &id in &settings.providers {
                    if let Some(at) = state.checked_at(id.id())
                        && let Ok(age) = u64::try_from(unix - at)
                        && let Some(checked) = now.checked_sub(Duration::from_secs(age))
                    {
                        schedule.checked_before(id, checked);
                    }
                }
                drop(state);
                Trigger::Interval
            }
            Ok(Message::Panel) => Trigger::Panel,
            Ok(Message::Refresh) => Trigger::Refresh,
            Ok(Message::Checked(job, result)) => {
                let limited = matches!(result, Err(Error::RateLimited));
                let succeeded = result.is_ok();
                if schedule.finish(job, limited, now) {
                    let retry = schedule.resting_until(job.0).map(|until| {
                        unix + until.saturating_duration_since(now).as_secs().cast_signed()
                    });
                    let mut state = shared.state.lock().unwrap();
                    changes.include(state.checked(job.0, result, unix));
                    changes.include(state.set_retry(job.0, retry, unix));
                    if succeeded {
                        save(app, &state.saved());
                    }
                }
                Trigger::Interval
            }
            Ok(Message::Visible) | Err(RecvTimeoutError::Timeout) => Trigger::Interval,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let visible = shared.visible.load(Ordering::Relaxed);
        if visible && now >= next_tick {
            changes.include(shared.state.lock().unwrap().recompute(unix));
            next_tick = now + TICK;
        }
        for job in schedule.start(trigger, visible, interval, now) {
            start_check(shared, job);
        }
        changes.include(shared.state.lock().unwrap().set_running(schedule.running()));
        if changes.any() {
            deliver(app, changes);
        }
        message = if visible && has_providers {
            let deadline = schedule
                .next(interval, now)
                .map_or(next_tick, |at| at.min(next_tick));
            inbox.recv_timeout(deadline.saturating_duration_since(Instant::now()))
        } else {
            inbox.recv().map_err(|_| RecvTimeoutError::Disconnected)
        };
    }
}

/// Where the last good readings are kept between runs: percentages, reset
/// times and plan names only, never a credential.
fn saved_path(app: &AppHandle) -> std::path::PathBuf {
    app.state::<crate::runtime::RuntimeState>()
        .data_folder()
        .join("ai-usage.json")
}

fn load_saved(app: &AppHandle) -> super::model::Readings {
    std::fs::read(saved_path(app))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// Saves the readings through a temporary file, so a crash never leaves half a file.
fn save(app: &AppHandle, readings: &super::model::Readings) {
    let path = saved_path(app);
    let temporary = path.with_extension("json.tmp");
    let Ok(bytes) = serde_json::to_vec(readings) else {
        return;
    };
    if std::fs::write(&temporary, bytes).is_ok() {
        let _ = std::fs::rename(&temporary, &path);
    }
}

/// The longest a provider check may run before the panel stops waiting for it.
const CHECK_LIMIT: Duration = Duration::from_secs(45);

/// Waits for a check's answer for at most `limit`. A check that never answers
/// is reported as timed out, so the schedule can clear it and run again; a
/// check whose thread vanished without answering is unavailable.
fn wait_for_check(
    finished: &Receiver<Result<Reading, Error>>,
    limit: Duration,
) -> Result<Reading, Error> {
    match finished.recv_timeout(limit) {
        Ok(result) => result,
        Err(RecvTimeoutError::Timeout) => Err(Error::TimedOut),
        Err(RecvTimeoutError::Disconnected) => Err(Error::Unavailable),
    }
}

fn start_check(shared: &Shared, job: Job) {
    let sender = shared.messages.clone();
    if std::thread::Builder::new()
        .name(format!("bar-ai-{}", job.0.id()))
        .spawn(move || {
            // A hung check must still end, or Refresh would read "Checking…"
            // for good. The check runs on its own thread, which is left to
            // finish by itself after the limit. A panic is not caught: the
            // release build aborts on panic, so a check must not panic.
            let (done, finished) = channel();
            let id = job.0;
            let _ = std::thread::Builder::new()
                .name(format!("bar-ai-{}-check", id.id()))
                .spawn(move || {
                    let _ = done.send(providers::check(id));
                });
            let result = wait_for_check(&finished, CHECK_LIMIT);
            let _ = sender.send(Message::Checked(job, result));
        })
        .is_err()
    {
        let _ = shared
            .messages
            .send(Message::Checked(job, Err(Error::Unavailable)));
    }
}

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
    let event = format!("bar://ai-usage/{label}");
    let _ = app.emit_to(label, &event, usage);
}

/// Wakes or parks the interval timer as displays start or stop showing the widget.
pub(in crate::bar) fn set_visible(app: &AppHandle, visible: bool) {
    let shared = shared(app);
    if shared.visible.swap(visible, Ordering::Relaxed) != visible {
        let _ = shared.messages.send(Message::Visible);
    }
}

/// Whether the user added any provider to check.
pub(in crate::bar) fn configured(app: &AppHandle) -> bool {
    !settings(app).providers.is_empty()
}

/// Whether a display shows the opt-in AI usage widget.
pub(in crate::bar) fn shows_widget(display: &crate::bar::Display) -> bool {
    display
        .widgets
        .iter()
        .any(|widget| widget.id == WIDGET && widget.enabled)
}

/// Whether a returned bar or a newly enabled widget has a ring to catch up on.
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

/// The cached state with every provider's readings, without checking anything.
pub(super) fn current_with_providers(app: &AppHandle) -> Usage {
    shared(app).state.lock().unwrap().usage(true)
}

/// Sends a bar its cached state.
pub(in crate::bar) fn send_current(app: &AppHandle, label: &str) {
    send(app, label, &current(app, label));
}

/// Gives a newly opened panel its readings and checks providers outside the cooldown.
pub(in crate::bar) fn catch_up_panel(app: &AppHandle, label: &str) {
    send_current(app, label);
    let _ = shared(app).messages.send(Message::Panel);
}

/// Queues a manual check without waiting for credentials or network calls.
pub(super) fn refresh(app: &AppHandle) -> Result<(), String> {
    shared(app)
        .messages
        .send(Message::Refresh)
        .map_err(|_| "Could not start the AI usage check.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bar::ai_usage::ProviderId;

    #[test]
    fn a_check_that_never_answers_times_out_and_frees_its_provider() {
        // The sender stays alive and silent, as a hung check does.
        let (_hung, finished) = channel::<Result<Reading, Error>>();
        let result = wait_for_check(&finished, Duration::from_millis(10));
        assert!(matches!(result, Err(Error::TimedOut)));

        let mut schedule = Schedule::default();
        schedule.configure(&[ProviderId::Claude]);
        let now = Instant::now();
        let jobs = schedule.start(Trigger::Refresh, true, Duration::from_secs(300), now);
        assert_eq!(jobs.len(), 1);
        assert!(schedule.running());
        // The timed-out result finishes the job, so Refresh stops reading "Checking…".
        assert!(schedule.finish(jobs[0], false, now));
        assert!(!schedule.running());
    }

    #[test]
    fn a_check_that_vanishes_is_unavailable_and_an_answer_passes_through() {
        let (gone, finished) = channel::<Result<Reading, Error>>();
        drop(gone);
        assert!(matches!(
            wait_for_check(&finished, Duration::from_secs(1)),
            Err(Error::Unavailable)
        ));
        let (answer, finished) = channel::<Result<Reading, Error>>();
        answer.send(Err(Error::SignIn)).unwrap();
        assert!(matches!(
            wait_for_check(&finished, Duration::from_secs(1)),
            Err(Error::SignIn)
        ));
    }
}
