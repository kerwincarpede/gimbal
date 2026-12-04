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
pub(super) use reading_types::Snapshot;

#[cfg(all(test, target_os = "macos"))]
pub(super) use macos::deliver_current;
#[cfg(target_os = "macos")]
pub(super) use macos::{send_current, set_visible, start};
#[cfg(target_os = "macos")]
pub(super) use reading::{Changes, Interests};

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
pub(crate) fn set_volume(
    window: tauri::WebviewWindow,
    output_id: u32,
    percent: u8,
) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    return macos::with_bar(&window, |_| {
        let output = audio::Output::matching(output_id).map_err(|error| error.to_string())?;
        reading::set_volume(&macos::Reader(Some(output)), percent)
            .map_err(|error| error.to_string())
    })?;
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (window, output_id, percent);
        Err(UNSUPPORTED.into())
    }
}

/// Sets mute on the default output device.
#[tauri::command]
pub(crate) fn set_muted(
    window: tauri::WebviewWindow,
    output_id: u32,
    muted: bool,
) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    return macos::with_bar(&window, |_| {
        use reading::Reader as _;
        let output = audio::Output::matching(output_id).map_err(|error| error.to_string())?;
        macos::Reader(Some(output))
            .set_muted(muted)
            .map_err(|error| error.to_string())
    })?;
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (window, output_id, muted);
        Err(UNSUPPORTED.into())
    }
}
