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
use tauri::{AppHandle, Emitter, EventTarget, Manager};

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

#[cfg(target_os = "macos")]
const READING_EVENT: &str = "bar://system-reading";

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
                |reading, changes| {
                    let handle = app.clone();
                    let _ = app.run_on_main_thread(move || {
                        let targets = super::macos::system_reading_targets(&handle, changes);
                        if targets.is_empty() {
                            return;
                        }
                        // Each Tauri emission visits all subscribing webviews,
                        // so use one emission even when several bars match.
                        let _ =
                            handle.emit_filter(READING_EVENT, &reading, |target| match target {
                                EventTarget::Window { label }
                                | EventTarget::Webview { label }
                                | EventTarget::WebviewWindow { label }
                                | EventTarget::AnyLabel { label } => targets.contains(label),
                                _ => false,
                            });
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
    let _ = app.emit_to(label, READING_EVENT, current(app));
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
    app.state::<Arc<sampler::Sampler>>().current()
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
