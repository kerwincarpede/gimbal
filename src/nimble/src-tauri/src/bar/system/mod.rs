//! One set of system readings shared by the Workspace bars.

#[cfg(target_os = "macos")]
mod macos;
#[cfg(any(test, target_os = "macos"))]
mod processes;
#[cfg(any(test, target_os = "macos"))]
mod sampler;

use std::collections::VecDeque;

use serde::Serialize;

#[cfg(target_os = "macos")]
use std::sync::Arc;
#[cfg(target_os = "macos")]
use tauri::{AppHandle, Emitter, Manager};

/// The current sample and CPU history, oldest first. Mirrors `SystemReading`
/// in `src/bar/system/api.ts`.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Reading {
    revision: u64,
    cpu_percent: Option<u8>,
    cpu_history: VecDeque<u8>,
    memory: Option<MemoryReading>,
    /// Memory in use as a percentage of installed memory, oldest first.
    memory_history: VecDeque<u8>,
    detail: Option<Detail>,
}

/// Physical memory as shown by Activity Monitor. Mirrors `SystemMemoryReading`
/// in `src/bar/system/api.ts`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct MemoryReading {
    used_bytes: u64,
    total_bytes: u64,
    used_percent: u8,
}

/// The extra readings sampled while a System panel is open. Mirrors
/// `SystemDetail` in `src/bar/system/api.ts`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Detail {
    core_load: Vec<Option<u8>>,
    core_counts: Option<CoreCounts>,
    memory: Option<MemoryBreakdown>,
    pressure: Option<Pressure>,
    busiest_apps: Option<Vec<BusyApp>>,
    largest_apps: Option<Vec<MemoryApp>>,
    swap: Option<Swap>,
}

/// An app and the memory footprint of it and its helpers. Mirrors
/// `SystemMemoryApp` in `src/bar/system/api.ts`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct MemoryApp {
    pid: i32,
    name: String,
    bytes: u64,
}

/// Swap in use. Mirrors `SystemSwap` in `src/bar/system/api.ts`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(not(any(test, target_os = "macos")), allow(dead_code))]
#[serde(rename_all = "camelCase")]
struct Swap {
    used_bytes: u64,
    total_bytes: u64,
}

/// An app and its share of total Mac CPU capacity, in tenths of a percent.
/// Mirrors `SystemBusyApp` in `src/bar/system/api.ts`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct BusyApp {
    pid: i32,
    name: String,
    cpu_tenths: u16,
}

/// The logical cores by kind. Mirrors `SystemCoreCounts` in `src/bar/system/api.ts`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct CoreCounts {
    performance: u32,
    efficiency: u32,
}

/// The memory categories shown in the memory card, in bytes. Mirrors `SystemMemoryBreakdown`
/// in `src/bar/system/api.ts`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct MemoryBreakdown {
    apps_bytes: u64,
    wired_bytes: u64,
    compressed_bytes: u64,
    cached_bytes: u64,
}

/// The kernel's pressure level. Mirrors `SystemPressure` in `src/bar/system/api.ts`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(not(any(test, target_os = "macos")), allow(dead_code))]
#[serde(rename_all = "camelCase")]
enum Pressure {
    Normal,
    Warning,
    Critical,
}

/// Starts one worker for all displays. It sleeps until a bar is visible.
#[cfg(target_os = "macos")]
pub(super) fn start(app: &AppHandle) {
    let sampler = Arc::new(sampler::Sampler::default());
    app.manage(Arc::clone(&sampler));
    let app = app.clone();
    if let Err(error) = std::thread::Builder::new()
        .name("bar-system".into())
        .spawn(move || {
            let mut reader = macos::Reader::default();
            sampler.run(
                |detail_open| reader.read(detail_open),
                |changes| {
                    let handle = app.clone();
                    let _ = app.run_on_main_thread(move || {
                        let targets = super::macos::system_reading_targets(&handle, changes);
                        if targets.is_empty() {
                            return;
                        }
                        let mut reading = current(&handle);
                        for (label, _) in targets.iter().filter(|(_, open)| *open) {
                            send_reading(&handle, label, &reading);
                        }
                        reading.detail = None;
                        for (label, _) in targets.iter().filter(|(_, open)| !open) {
                            send_reading(&handle, label, &reading);
                        }
                    });
                },
            );
        })
    {
        eprintln!("Could not start the Workspace bar system sampler: {error}");
    }
}

/// Wakes the worker on show and parks it when the last visible bar is hidden.
#[cfg(target_os = "macos")]
pub(super) fn set_visible(app: &AppHandle, visible: bool) {
    app.state::<Arc<sampler::Sampler>>().set_visible(visible);
}

/// Checks whether a returning bar has a reading to catch up on.
#[cfg(target_os = "macos")]
pub(super) fn needs_catch_up(before: Option<&super::Display>, after: &super::Display) -> bool {
    (before.is_none_or(|display| !shows_cpu(display)) && shows_cpu(after))
        || (before.is_none_or(|display| !shows_memory(display)) && shows_memory(after))
}

/// Enables extra sampling only while the panel host has a System panel open.
#[cfg(target_os = "macos")]
pub(super) fn set_detail_open(app: &AppHandle, open: bool) {
    app.state::<Arc<sampler::Sampler>>().set_detail_open(open);
}

/// Sends the same current headlines and history to a newly opened panel,
/// even if that display's widgets were disabled or unchanged.
#[cfg(target_os = "macos")]
pub(super) fn catch_up_panel(app: &AppHandle, label: &str) {
    send_reading(app, label, &current(app));
}

/// Brings a reused webview or newly enabled widget up to date.
#[cfg(target_os = "macos")]
pub(super) fn send_current(app: &AppHandle, label: &str) {
    let mut reading = current(app);
    reading.detail = None;
    send_reading(app, label, &reading);
}

#[cfg(target_os = "macos")]
fn send_reading(app: &AppHandle, label: &str, reading: &Reading) {
    // Tauri skips webviews without a listener for this event name. Filtering
    // listeners by label alone can still evaluate JavaScript in those webviews.
    let event = format!("bar://system-reading/{label}");
    let _ = app.emit_to(label, &event, reading);
}

#[cfg(target_os = "macos")]
impl Changes {
    pub(super) fn affects(self, display: &super::Display) -> bool {
        (self.cpu && shows_cpu(display)) || (self.memory && shows_memory(display))
    }
}

// Like widgetGroups in src/bar/widgets.ts, the first saved choice wins and
// the CPU and memory widgets default to enabled.
#[cfg(target_os = "macos")]
fn enabled(display: &super::Display, id: &str) -> bool {
    display
        .widgets
        .iter()
        .find(|widget| widget.id == id)
        .is_none_or(|widget| widget.enabled)
}

#[cfg(target_os = "macos")]
fn shows_cpu(display: &super::Display) -> bool {
    enabled(display, "cpu")
}

#[cfg(target_os = "macos")]
fn shows_memory(display: &super::Display) -> bool {
    !display.narrow && enabled(display, "memory")
}

#[cfg(target_os = "macos")]
fn current(app: &AppHandle) -> Reading {
    app.state::<Arc<sampler::Sampler>>().current(macos::now())
}

/// Gives a newly mounted bar its cached readings without sampling on demand.
#[tauri::command]
pub(crate) fn system_reading(window: tauri::WebviewWindow) -> Result<Reading, String> {
    #[cfg(target_os = "macos")]
    {
        if !window.label().starts_with("bar-") {
            return Err("This window has no Workspace bar.".into());
        }
        let app = window.app_handle();
        let mut reading = current(app);
        if !super::macos::has_system_detail(app, window.label()) {
            reading.detail = None;
        }
        Ok(reading)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = window;
        Ok(Reading::default())
    }
}

/// Opens Activity Monitor from a bar's System panel on macOS.
#[tauri::command]
pub(crate) async fn open_activity_monitor(window: tauri::WebviewWindow) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        use crate::runtime::{
            action::{AppId, Platform, Target},
            executor::{Launcher, SystemLauncher, opener},
        };

        if !super::macos::has_system_detail(window.app_handle(), window.label()) {
            return Err("Open the CPU or Memory panel to launch Activity Monitor.".into());
        }
        tauri::async_runtime::spawn_blocking(|| {
            let target = Target::App {
                app: AppId::BundleId {
                    id: "com.apple.ActivityMonitor".into(),
                },
            };
            let (program, args) =
                opener(Platform::Macos, &target).ok_or("Could not open Activity Monitor.")?;
            SystemLauncher.spawn_detached(&program, &args)
        })
        .await
        .map_err(|error| error.to_string())?
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = window;
        Ok(())
    }
}

#[cfg(target_os = "macos")]
pub(super) use sampler::Changes;
