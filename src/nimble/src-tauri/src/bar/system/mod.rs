//! One set of system readings shared by the Workspace bars.

#[cfg(target_os = "macos")]
mod macos;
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
                || reader.read(),
                |changes| {
                    let handle = app.clone();
                    let _ = app.run_on_main_thread(move || {
                        let targets = super::macos::system_reading_targets(&handle, changes);
                        if targets.is_empty() {
                            return;
                        }
                        let reading = current(&handle);
                        for label in targets {
                            send_reading(&handle, &label, &reading);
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

/// Brings a reused webview or newly enabled widget up to date.
#[cfg(target_os = "macos")]
pub(super) fn send_current(app: &AppHandle, label: &str) {
    send_reading(app, label, &current(app));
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
        Ok(current(window.app_handle()))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = window;
        Ok(Reading::default())
    }
}

#[cfg(target_os = "macos")]
pub(super) use sampler::Changes;
