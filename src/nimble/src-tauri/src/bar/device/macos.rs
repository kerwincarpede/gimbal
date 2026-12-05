//! A single main-run-loop observer, attached only while a bar is visible.

use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

use core_foundation::{
    base::TCFType,
    date::CFAbsoluteTimeGetCurrent,
    runloop::{
        CFRunLoop, CFRunLoopSource, CFRunLoopSourceInvalidate, CFRunLoopTimer,
        CFRunLoopTimerContext, CFRunLoopTimerRef, CFRunLoopTimerSetNextFireDate,
        kCFRunLoopCommonModes,
    },
};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

use super::{
    audio::{Listener, Output},
    awake::{Awake, AwakeError},
    clock,
    history::{BatteryHistory, BatterySample},
    power,
    reading::{self, Changes, Refresh},
    reading_types::{Audio, Battery, Clock, DisplayAwake, Snapshot},
};

#[derive(Default)]
struct State(Mutex<DeviceState>);

#[derive(Default)]
struct DeviceState {
    reading: Snapshot,
    awake: DisplayAwakeState,
    awake_stop_chord: Option<String>,
    history: BatteryHistory,
}

impl DeviceState {
    fn sync_display_awake(&mut self) -> Changes {
        let awake = self.awake.since_ms().map(|since_ms| DisplayAwake {
            since_ms,
            stop_chord: self.awake_stop_chord.clone(),
        });
        self.reading.set_display_awake(awake)
    }
}

type DisplayAwakeState = Awake<power::DisplayAssertion>;

thread_local! {
    static SESSION: RefCell<Option<Session>> = const { RefCell::new(None) };
    static GENERATION: Cell<u64> = const { Cell::new(0) };
}

struct Session {
    app: AppHandle,
    generation: u64,
    _default_output: Option<Listener>,
    output: Option<Output>,
    output_listeners: Vec<Listener>,
    power: Option<CFRunLoopSource>,
    timer: CFRunLoopTimer,
}

impl Session {
    fn attach(app: AppHandle) -> Self {
        let generation = GENERATION.get() + 1;
        GENERATION.set(generation);
        let run_loop = CFRunLoop::get_main();
        let power = power::notification_source(power_changed);
        let mut context = CFRunLoopTimerContext {
            version: 0,
            info: std::ptr::null_mut(),
            retain: None,
            release: None,
            copyDescription: None,
        };
        let timer = CFRunLoopTimer::new(next_minute(), 60.0, 0, 0, minute_changed, &mut context);
        // SAFETY: Both are owned here and scheduled on the main run loop only.
        unsafe {
            run_loop.add_timer(&timer, kCFRunLoopCommonModes);
            if let Some(source) = &power {
                run_loop.add_source(source, kCFRunLoopCommonModes);
            }
        }
        let mut session = Self {
            app,
            generation,
            _default_output: Listener::default_output(move || audio_changed(generation)),
            output: None,
            output_listeners: Vec::new(),
            power,
            timer,
        };
        session.watch_output();
        session
    }

    fn watch_output(&mut self) {
        let output = Output::current();
        if self.output != output {
            self.output_listeners.clear();
            let generation = self.generation;
            if let Some(output) = output {
                self.output_listeners = output.listen(move || audio_changed(generation));
            }
            self.output = output;
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // SAFETY: These are the live timer and source attached on this run loop.
        unsafe {
            CFRunLoop::get_main().remove_timer(&self.timer, kCFRunLoopCommonModes);
            if let Some(source) = &self.power {
                CFRunLoopSourceInvalidate(source.as_concrete_TypeRef());
            }
        }
    }
}

/// Makes cached device readings available even before the first bar appears.
pub(in crate::bar) fn start(app: &AppHandle) {
    app.manage(State::default());
}

/// Attaches all device observers on first show, and removes them on last hide.
pub(in crate::bar) fn set_visible(app: &AppHandle, visible: bool) {
    if visible {
        SESSION.set(Some(Session::attach(app.clone())));
        refresh(Refresh::All, None);
    } else {
        SESSION.set(None);
    }
}

pub(super) fn current(app: &AppHandle) -> Snapshot {
    app.state::<State>().0.lock().unwrap().reading.clone()
}

pub(super) fn toggle_display_awake(app: &AppHandle) -> Result<(), AwakeError> {
    change_display_awake(app, |awake| {
        let elapsed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        awake.toggle(
            elapsed.as_millis().try_into().unwrap_or(u64::MAX),
            power::DisplayAssertion::acquire,
        )
    })
}

pub(super) fn stop_display_awake(app: &AppHandle) -> Result<(), AwakeError> {
    change_display_awake(app, Awake::stop)
}

pub(super) fn set_awake_stop_chord(app: &AppHandle, chord: Option<String>) {
    let _ = update::<std::convert::Infallible>(app, |state| {
        state.awake_stop_chord = chord;
        Ok(state.sync_display_awake())
    });
}

pub(super) fn shutdown(app: &AppHandle) {
    if let Err(error) = change_display_awake(app, Awake::shutdown) {
        eprintln!("{error}");
    }
}

fn change_display_awake(
    app: &AppHandle,
    change: impl FnOnce(&mut DisplayAwakeState) -> Result<(), AwakeError>,
) -> Result<(), AwakeError> {
    update(app, |state| {
        change(&mut state.awake)?;
        Ok(state.sync_display_awake())
    })
    .map(drop)
}

pub(super) fn with_bar<T>(
    window: &WebviewWindow,
    task: impl FnOnce(&AppHandle) -> Result<T, String>,
) -> Result<T, String> {
    if super::super::macos::snapshot(window.app_handle(), window.label()).is_none() {
        return Err("This window has no Workspace bar.".into());
    }
    task(window.app_handle())
}

/// Orders a write and its readback with the shared observer's revisions.
pub(super) async fn change_audio(
    window: &WebviewWindow,
    output_id: u32,
    change: impl FnOnce(&Reader) -> Result<(), reading::DeviceError> + Send + 'static,
) -> Result<Snapshot, String> {
    let (reply, mut response) = tauri::async_runtime::channel(1);
    let bar = window.clone();
    window
        .run_on_main_thread(move || {
            let result = with_bar(&bar, |app| {
                let output = Output::matching(output_id).map_err(|error| error.to_string())?;
                change(&Reader(Some(output))).map_err(|error| error.to_string())?;
                // Read what CoreAudio reports, not the requested value. This also
                // returns the current revision for no-ops that emit no event.
                Ok(read_and_publish(
                    app,
                    &Reader(Output::current()),
                    Refresh::Audio,
                ))
            });
            let _ = reply.try_send(result);
        })
        .map_err(|error| error.to_string())?;
    response
        .recv()
        .await
        .ok_or_else(|| "The sound control closed.".to_string())?
}

/// Brings a reused webview up to date after changes on the other displays.
pub(in crate::bar) fn send_current(app: &AppHandle, label: &str) {
    deliver_current(
        label,
        || current(app),
        |label, reading| send(app, label, reading),
    );
}

pub(in crate::bar) fn deliver_current(
    label: &str,
    read: impl FnOnce() -> Snapshot,
    send: impl FnOnce(&str, &Snapshot),
) {
    send(label, &read());
}

fn send(app: &AppHandle, label: &str, reading: &Snapshot) {
    let _ = app.emit_to(label, &format!("bar://device-reading/{label}"), reading);
}

fn refresh(change: Refresh, generation: Option<u64>) {
    let source = SESSION.with_borrow_mut(|session| {
        let session = session.as_mut()?;
        if generation.is_some_and(|generation| generation != session.generation) {
            return None;
        }
        if matches!(change, Refresh::Audio) {
            session.watch_output();
        }
        Some((session.app.clone(), Reader(session.output)))
    });
    let Some((app, reader)) = source else {
        return;
    };
    read_and_publish(&app, &reader, change);
}

fn read_and_publish(app: &AppHandle, reader: &Reader, change: Refresh) -> Snapshot {
    let Ok(reading) =
        update::<std::convert::Infallible>(app, |state| Ok(state.reading.refresh(reader, change)));
    reading
}

/// Applies a change under the lock, publishes it, and returns the new reading.
fn update<E>(
    app: &AppHandle,
    change: impl FnOnce(&mut DeviceState) -> Result<Changes, E>,
) -> Result<Snapshot, E> {
    let (changes, reading) = {
        let state = app.state::<State>();
        let mut state = state.0.lock().unwrap();
        let changes = change(&mut state)?;
        record_battery(&mut state);
        (changes, state.reading.clone())
    };
    if changes.any() {
        for label in super::super::macos::device_reading_targets(app, &changes) {
            send(app, &label, &reading);
        }
    }
    Ok(reading)
}

/// The current charge as a history sample.
fn battery_sample(state: &DeviceState) -> Option<BatterySample> {
    let battery = state.reading.sample.battery.as_ref()?;
    let at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs() as i64);
    Some(BatterySample {
        at,
        percent: battery.percent,
        charging: matches!(battery.power, super::reading_types::Power::Charging { .. }),
    })
}

/// Keeps the current charge in the Battery panel's history.
fn record_battery(state: &mut DeviceState) {
    if let Some(sample) = battery_sample(state) {
        state.history.record(sample);
    }
}

/// The Battery panel's history, ending with the current charge.
pub(super) fn battery_history(app: &AppHandle) -> Vec<BatterySample> {
    let state = app.state::<State>();
    let mut state = state.0.lock().unwrap();
    record_battery(&mut state);
    let current = battery_sample(&state);
    state.history.with_current(current)
}

extern "C" fn power_changed(_: *mut c_void) {
    refresh(Refresh::Battery, None);
}

fn audio_changed(generation: u64) {
    // CoreAudio can already have enqueued a callback when a listener is removed.
    refresh(Refresh::Audio, Some(generation));
}

extern "C" fn minute_changed(timer: CFRunLoopTimerRef, _: *mut c_void) {
    refresh(Refresh::Clock, None);
    // SAFETY: The run loop passes its live repeating timer. Re-align after sleep
    // or a manual clock change rather than accumulating time spent in callbacks.
    unsafe { CFRunLoopTimerSetNextFireDate(timer, next_minute()) };
}

fn next_minute() -> f64 {
    (now() / 60.0).floor() * 60.0 + 60.0
}

pub(super) struct Reader(pub Option<Output>);

impl reading::Reader for Reader {
    fn clock(&self) -> Option<Clock> {
        clock::read(now())
    }

    fn battery(&self) -> Option<Battery> {
        power::battery()
    }

    fn audio(&self) -> Option<Audio> {
        self.0.map(Output::read)
    }

    fn write_volume(&self, scalar: f32) -> Result<(), reading::DeviceError> {
        self.0
            .ok_or(reading::DeviceError::NoOutput)?
            .set_volume(scalar)
    }

    fn set_muted(&self, muted: bool) -> Result<(), reading::DeviceError> {
        self.0
            .ok_or(reading::DeviceError::NoOutput)?
            .set_muted(muted)
    }
}

fn now() -> f64 {
    // SAFETY: This CoreFoundation clock has no arguments or preconditions.
    unsafe { CFAbsoluteTimeGetCurrent() }
}
