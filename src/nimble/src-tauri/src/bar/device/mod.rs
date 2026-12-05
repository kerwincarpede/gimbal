//! The clock and device controls shared by all Workspace bars.

#[cfg(target_os = "macos")]
mod audio;
#[cfg(any(test, target_os = "macos"))]
mod awake;
#[cfg(target_os = "macos")]
mod clock;
mod history;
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
use reading_types::{BatteryHealth, OutputChoice};

#[cfg(all(test, target_os = "macos"))]
pub(super) use macos::deliver_current;
#[cfg(target_os = "macos")]
pub(super) use macos::{send_current, set_visible, start};
#[cfg(target_os = "macos")]
pub(super) use reading::{Changes, Interests};

/// The CLI and key command have the same platform limitation as the bar.
pub(crate) const DISPLAY_AWAKE_UNSUPPORTED: &str = "Keeping the display awake requires macOS.";

/// Toggles display awake for keys and the CLI, even when the bar is off.
#[cfg(unix)]
pub(crate) fn toggle_display_awake(app: &tauri::AppHandle) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    return macos::toggle_display_awake(app).map_err(|error| error.to_string());
    #[cfg(not(target_os = "macos"))]
    {
        let _ = app;
        Err(DISPLAY_AWAKE_UNSUPPORTED.into())
    }
}

/// Updates the panel's stop hint as the manager registers or releases the key.
#[cfg(target_os = "macos")]
pub(crate) fn set_awake_stop_chord(app: &tauri::AppHandle, chord: Option<String>) {
    macos::set_awake_stop_chord(app, chord);
}

/// Releases the display-sleep assertion when Nimble exits, even with no bars shown.
pub(crate) fn shutdown(app: &tauri::AppHandle) {
    #[cfg(target_os = "macos")]
    macos::shutdown(app);
    #[cfg(not(target_os = "macos"))]
    let _ = app;
}

/// Lets someone click the cup to stop keeping the display awake. Starting
/// display awake is reserved for the key and CLI command.
#[tauri::command]
pub(crate) fn set_display_awake(window: tauri::WebviewWindow, enabled: bool) -> Result<(), String> {
    if enabled {
        return Err("The Workspace bar can only turn display awake off.".into());
    }
    #[cfg(target_os = "macos")]
    return macos::with_bar(&window, |app| {
        macos::stop_display_awake(app).map_err(|error| error.to_string())
    });
    #[cfg(not(target_os = "macos"))]
    {
        let _ = window;
        Err(DISPLAY_AWAKE_UNSUPPORTED.into())
    }
}

/// Gives the bar its initial reading without sampling on demand.
#[tauri::command]
pub(crate) fn device_reading(window: tauri::WebviewWindow) -> Result<Snapshot, String> {
    #[cfg(target_os = "macos")]
    return macos::with_bar(&window, |app| Ok(macos::current(app)));
    #[cfg(not(target_os = "macos"))]
    {
        let _ = window;
        Ok(Snapshot::default())
    }
}

/// Sets the default output's volume in whole percent and returns the native reading.
#[tauri::command]
pub(crate) async fn set_volume(
    window: tauri::WebviewWindow,
    output_id: u32,
    percent: u8,
) -> Result<Snapshot, String> {
    #[cfg(target_os = "macos")]
    return macos::change_audio(&window, output_id, move |reader| {
        reading::set_volume(reader, percent)
    })
    .await;
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (window, output_id, percent);
        Err(UNSUPPORTED.into())
    }
}

/// Sets mute on the default output and returns the native reading.
#[tauri::command]
pub(crate) async fn set_muted(
    window: tauri::WebviewWindow,
    output_id: u32,
    muted: bool,
) -> Result<Snapshot, String> {
    #[cfg(target_os = "macos")]
    return macos::change_audio(&window, output_id, move |reader| {
        use reading::Reader as _;
        reader.set_muted(muted)
    })
    .await;
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (window, output_id, muted);
        Err(UNSUPPORTED.into())
    }
}

/// Lists the sound outputs for the Volume panel's picker.
#[tauri::command]
pub(crate) fn audio_outputs(window: tauri::WebviewWindow) -> Result<Vec<OutputChoice>, String> {
    #[cfg(target_os = "macos")]
    return macos::with_bar(&window, |_| Ok(audio::outputs()));
    #[cfg(not(target_os = "macos"))]
    {
        let _ = window;
        Err(UNSUPPORTED.into())
    }
}

/// Makes another output the default. The new output's reading follows as an event.
#[tauri::command]
pub(crate) fn set_audio_output(window: tauri::WebviewWindow, output_id: u32) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    return macos::with_bar(&window, |_| {
        audio::set_default_output(output_id).map_err(|error| error.to_string())
    });
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (window, output_id);
        Err(UNSUPPORTED.into())
    }
}

/// The last 12 hours of battery charge, sampled every 30 minutes, for the Battery panel.
#[tauri::command]
pub(crate) fn battery_history(
    window: tauri::WebviewWindow,
) -> Result<Vec<history::BatterySample>, String> {
    #[cfg(target_os = "macos")]
    return macos::with_bar(&window, |app| Ok(macos::battery_history(app)));
    #[cfg(not(target_os = "macos"))]
    {
        let _ = window;
        Ok(Vec::new())
    }
}

/// Reads the battery's cycle count, capacity and condition for an opening Battery panel.
#[tauri::command]
pub(crate) fn battery_health(
    window: tauri::WebviewWindow,
) -> Result<Option<BatteryHealth>, String> {
    #[cfg(target_os = "macos")]
    return macos::with_bar(&window, |_| Ok(power::battery_health()));
    #[cfg(not(target_os = "macos"))]
    {
        let _ = window;
        Ok(None)
    }
}
