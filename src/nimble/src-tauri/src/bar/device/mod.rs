//! The clock and device controls shared by all Workspace bars.

#[cfg(target_os = "macos")]
mod audio;
#[cfg(target_os = "macos")]
mod clock;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
mod power;
#[cfg(any(test, target_os = "macos"))]
mod reading;

#[cfg(not(target_os = "macos"))]
const UNSUPPORTED: &str = "Sound controls are only available on macOS.";

mod reading_types;
use reading_types::Snapshot;

#[cfg(target_os = "macos")]
pub(super) use macos::{send_current, set_visible, start};

/// Gives the bar its initial reading without sampling on demand.
#[tauri::command]
pub(crate) fn device_reading(window: tauri::WebviewWindow) -> Result<Snapshot, String> {
    #[cfg(target_os = "macos")]
    return macos::with_bar(&window, macos::current);
    #[cfg(not(target_os = "macos"))]
    {
        let _ = window;
        Ok(Snapshot::default())
    }
}

/// Sets the default output device's volume, in whole percent.
#[tauri::command]
pub(crate) fn set_volume(window: tauri::WebviewWindow, percent: u8) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    return macos::with_bar(&window, |_| {
        reading::set_volume(&macos::Reader(audio::Output::current()), percent)
            .map_err(|error| error.to_string())
    })?;
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (window, percent);
        Err(UNSUPPORTED.into())
    }
}

/// Sets mute on the default output device.
#[tauri::command]
pub(crate) fn set_muted(window: tauri::WebviewWindow, muted: bool) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    return macos::with_bar(&window, |_| {
        use reading::Reader as _;
        macos::Reader(audio::Output::current())
            .set_muted(muted)
            .map_err(|error| error.to_string())
    })?;
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (window, muted);
        Err(UNSUPPORTED.into())
    }
}
