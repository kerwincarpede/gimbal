//! Text size: how large Gimbal draws the main window and the leader menu.
//!
//! Gimbal's pages are sized in CSS pixels, so the text size is applied as
//! webview zoom: 110% draws everything a tenth larger. The leader menu's
//! window grows with it (see `leader::menu::overlay_size`).
//!
//! Like the update channel, the text size belongs to this computer, not to
//! the configuration folder, so it is kept in the app's config folder as
//! `appearance.json`.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, Runtime, WebviewWindow};

/// The file in the app's config folder that keeps the text size.
const APPEARANCE_FILE: &str = "appearance.json";

/// The text size Gimbal starts at, as a percentage. Mirrored by
/// `TEXT_SCALE` in `src/app/textSize.ts`.
pub const DEFAULT_SCALE: u8 = 110;
/// The smallest and largest text sizes, and the slider's step.
pub const MIN_SCALE: u8 = 85;
pub const MAX_SCALE: u8 = 130;
pub const SCALE_STEP: u8 = 5;

/// How long a window takes to ease to a new text size.
const ZOOM_EASE: Duration = Duration::from_millis(180);
/// About one frame of a 60 Hz screen.
const ZOOM_FRAME: Duration = Duration::from_millis(16);

/// A text size step from the keyboard. Mirrored by `TextSizeStep` in
/// `src/app/textSize.ts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TextSizeStep {
    Bigger,
    Smaller,
    Reset,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AppearanceFile {
    text_scale: u8,
}

/// `scale` kept inside the range, on a step.
pub fn clamp_scale(scale: u8) -> u8 {
    let scale = scale.clamp(MIN_SCALE, MAX_SCALE);
    let from_min = scale - MIN_SCALE;
    let snapped = MIN_SCALE + (from_min + SCALE_STEP / 2) / SCALE_STEP * SCALE_STEP;
    snapped.min(MAX_SCALE)
}

/// The text size after `step` from `current`.
pub fn stepped(current: u8, step: TextSizeStep) -> u8 {
    let current = clamp_scale(current);
    match step {
        TextSizeStep::Bigger => clamp_scale(current.saturating_add(SCALE_STEP)),
        TextSizeStep::Smaller => clamp_scale(current.saturating_sub(SCALE_STEP)),
        TextSizeStep::Reset => DEFAULT_SCALE,
    }
}

/// The webview zoom for `scale` (1.0 is actual size).
pub fn zoom_for(scale: u8) -> f64 {
    f64::from(scale) / 100.0
}

/// The text size saved in `dir`. A missing or unreadable file is the default.
pub fn read_scale(dir: &Path) -> u8 {
    fs::read_to_string(dir.join(APPEARANCE_FILE))
        .ok()
        .and_then(|text| serde_json::from_str::<AppearanceFile>(&text).ok())
        .map_or(DEFAULT_SCALE, |file| clamp_scale(file.text_scale))
}

/// Saves `scale`, kept in range, in `dir`, creating the folder if needed.
/// Returns the size saved.
pub fn write_scale(dir: &Path, scale: u8) -> io::Result<u8> {
    let scale = clamp_scale(scale);
    fs::create_dir_all(dir)?;
    let text = serde_json::to_string_pretty(&AppearanceFile { text_scale: scale })?;
    fs::write(dir.join(APPEARANCE_FILE), text + "\n")?;
    Ok(scale)
}

/// The zoom each window shows, so the next ease starts from where the last
/// one got to, and which ease is the current one.
#[derive(Default, Clone, Copy)]
struct Shown {
    zoom: Option<f64>,
    generation: u64,
}

/// The text size as the app manages it.
pub struct Appearance {
    folder: Option<PathBuf>,
    scale: AtomicU8,
    shown: Mutex<HashMap<String, Shown>>,
}

impl Default for Appearance {
    fn default() -> Self {
        Self::open(None)
    }
}

impl Appearance {
    /// Reads the text size saved in `folder`.
    pub fn open(folder: Option<PathBuf>) -> Self {
        let scale = folder.as_deref().map_or(DEFAULT_SCALE, read_scale);
        Self {
            folder,
            scale: AtomicU8::new(scale),
            shown: Mutex::new(HashMap::new()),
        }
    }

    /// The text size, as a percentage.
    pub fn scale(&self) -> u8 {
        self.scale.load(Ordering::SeqCst)
    }

    /// The webview zoom for the text size.
    pub fn zoom(&self) -> f64 {
        zoom_for(self.scale())
    }

    /// Saves a new text size and returns it, kept in range.
    fn save(&self, scale: u8) -> Result<u8, String> {
        let scale = match &self.folder {
            Some(folder) => write_scale(folder, scale)
                .map_err(|err| format!("Could not save the text size: {err}"))?,
            None => clamp_scale(scale),
        };
        self.scale.store(scale, Ordering::SeqCst);
        Ok(scale)
    }

    fn shown(&self) -> MutexGuard<'_, HashMap<String, Shown>> {
        self.shown
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// The zoom the leader menu and main window are drawn at, 1.0 when the app
/// does not manage a text size (as in tests).
pub fn zoom<R: Runtime>(app: &AppHandle<R>) -> f64 {
    app.try_state::<Appearance>()
        .map_or(1.0, |state| state.zoom())
}

/// The zoom `progress` (0 to 1) of the way from `from` to `to`, easing out:
/// quick at first, settling gently on the new size.
pub fn eased_zoom(from: f64, to: f64, progress: f64) -> f64 {
    let progress = progress.clamp(0.0, 1.0);
    let eased = 1.0 - (1.0 - progress).powi(3);
    from + (to - from) * eased
}

/// Sets `window`'s zoom at once, stopping any ease under way.
fn set_zoom_now<R: Runtime>(state: &Appearance, window: &WebviewWindow<R>, zoom: f64) {
    let mut shown = state.shown();
    let entry = shown.entry(window.label().to_string()).or_default();
    entry.generation += 1;
    match window.set_zoom(zoom) {
        Ok(()) => entry.zoom = Some(zoom),
        Err(err) => eprintln!("Gimbal: could not set the text size: {err}"),
    }
}

/// Eases `window` to `zoom` from wherever it is now.
fn ease_to<R: Runtime>(app: &AppHandle<R>, window: WebviewWindow<R>, zoom: f64) {
    let state = app.state::<Appearance>();
    let (from, generation) = {
        let mut shown = state.shown();
        let entry = shown.entry(window.label().to_string()).or_default();
        entry.generation += 1;
        (entry.zoom, entry.generation)
    };
    let Some(from) = from.filter(|from| (from - zoom).abs() >= 1e-3) else {
        set_zoom_now(&state, &window, zoom);
        return;
    };
    let app = app.clone();
    // Each frame is a message to the main thread, so the steps run here.
    std::thread::spawn(move || {
        let state = app.state::<Appearance>();
        let start = Instant::now();
        loop {
            let progress = (start.elapsed().as_secs_f64() / ZOOM_EASE.as_secs_f64()).min(1.0);
            let step = eased_zoom(from, zoom, progress);
            {
                let mut shown = state.shown();
                let entry = shown.entry(window.label().to_string()).or_default();
                // A newer size took over from here.
                if entry.generation != generation {
                    return;
                }
                // Set under the lock, so an older step cannot land after a newer one.
                if let Err(err) = window.set_zoom(step) {
                    eprintln!("Gimbal: could not set the text size: {err}");
                    return;
                }
                entry.zoom = Some(step);
            }
            if progress >= 1.0 {
                return;
            }
            std::thread::sleep(ZOOM_FRAME);
        }
    });
}

/// The windows the text size applies to: the main window and the leader menu.
fn windows<R: Runtime>(app: &AppHandle<R>) -> Vec<WebviewWindow<R>> {
    [crate::background::MAIN, crate::leader::OVERLAY]
        .into_iter()
        .filter_map(|label| app.get_webview_window(label))
        .collect()
}

/// Reads the saved text size and draws the windows at it straight away.
pub fn start(app: &AppHandle) {
    let folder = app.path().app_config_dir().ok();
    app.manage(Appearance::open(folder));
    let state = app.state::<Appearance>();
    let zoom = state.zoom();
    for window in windows(app) {
        set_zoom_now(&state, &window, zoom);
    }
}

/// Saves `scale` and eases the windows to it. The leader menu's window is
/// sized for the new zoom the next time it opens.
fn apply<R: Runtime>(app: &AppHandle<R>, scale: u8) -> Result<u8, String> {
    let state = app.state::<Appearance>();
    let scale = state.save(scale)?;
    let zoom = zoom_for(scale);
    for window in windows(app) {
        ease_to(app, window, zoom);
    }
    crate::leader::menu::reglaze(app);
    Ok(scale)
}

/// The text size, as a percentage.
#[tauri::command]
pub fn text_scale(app: AppHandle) -> u8 {
    app.state::<Appearance>().scale()
}

/// Saves the text size, kept between 85% and 130% on a 5% step, and eases
/// the windows to it. Returns the size saved.
#[tauri::command]
pub fn set_text_scale(app: AppHandle, scale: u8) -> Result<u8, String> {
    apply(&app, scale)
}

/// Makes the text a step bigger, smaller or back to the default. Returns the
/// size saved.
#[tauri::command]
pub fn step_text_scale(app: AppHandle, step: TextSizeStep) -> Result<u8, String> {
    let current = app.state::<Appearance>().scale();
    apply(&app, stepped(current, step))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_text_size_is_kept_in_range_on_a_step() {
        assert_eq!(clamp_scale(0), MIN_SCALE);
        assert_eq!(clamp_scale(255), MAX_SCALE);
        assert_eq!(clamp_scale(110), 110);
        assert_eq!(clamp_scale(112), 110);
        assert_eq!(clamp_scale(113), 115);
        assert_eq!(clamp_scale(129), MAX_SCALE);
    }

    #[test]
    fn steps_stop_at_the_ends_and_reset_goes_to_the_default() {
        assert_eq!(stepped(110, TextSizeStep::Bigger), 115);
        assert_eq!(stepped(110, TextSizeStep::Smaller), 105);
        assert_eq!(stepped(MAX_SCALE, TextSizeStep::Bigger), MAX_SCALE);
        assert_eq!(stepped(MIN_SCALE, TextSizeStep::Smaller), MIN_SCALE);
        assert_eq!(stepped(85, TextSizeStep::Reset), DEFAULT_SCALE);
    }

    #[test]
    fn the_text_size_is_the_default_until_one_is_saved() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(read_scale(dir.path()), DEFAULT_SCALE);
        let nested = dir.path().join("config");
        assert_eq!(write_scale(&nested, 125).unwrap(), 125);
        assert_eq!(read_scale(&nested), 125);
        assert_eq!(write_scale(&nested, 200).unwrap(), MAX_SCALE);
        assert_eq!(read_scale(&nested), MAX_SCALE);
    }

    #[test]
    fn an_unreadable_file_is_the_default_and_an_odd_size_is_clamped() {
        let dir = tempfile::tempdir().unwrap();
        for text in ["", "not json", "{}", r#"{"textScale":"big"}"#] {
            fs::write(dir.path().join(APPEARANCE_FILE), text).unwrap();
            assert_eq!(read_scale(dir.path()), DEFAULT_SCALE, "{text}");
        }
        fs::write(dir.path().join(APPEARANCE_FILE), r#"{"textScale":40}"#).unwrap();
        assert_eq!(read_scale(dir.path()), MIN_SCALE);
    }

    #[test]
    fn the_state_saves_and_reports_the_size() {
        let dir = tempfile::tempdir().unwrap();
        let state = Appearance::open(Some(dir.path().to_path_buf()));
        assert_eq!(state.scale(), DEFAULT_SCALE);
        assert!((state.zoom() - 1.1).abs() < 1e-9);
        assert_eq!(state.save(91).unwrap(), 90);
        assert_eq!(state.scale(), 90);
        assert_eq!(Appearance::open(Some(dir.path().to_path_buf())).scale(), 90);
        assert_eq!(Appearance::default().scale(), DEFAULT_SCALE);
    }

    #[test]
    fn the_ease_starts_quick_and_lands_on_the_new_zoom() {
        assert!((eased_zoom(1.0, 1.3, 0.0) - 1.0).abs() < 1e-9);
        assert!((eased_zoom(1.0, 1.3, 1.0) - 1.3).abs() < 1e-9);
        assert!((eased_zoom(1.0, 1.3, 2.0) - 1.3).abs() < 1e-9);
        // Past halfway in value by halfway in time.
        assert!(eased_zoom(1.0, 1.3, 0.5) > 1.15);
    }

    #[test]
    fn steps_cross_the_bridge_in_camel_case() {
        assert_eq!(
            serde_json::from_value::<TextSizeStep>("bigger".into()).unwrap(),
            TextSizeStep::Bigger
        );
        assert_eq!(serde_json::to_value(TextSizeStep::Reset).unwrap(), "reset");
    }
}
