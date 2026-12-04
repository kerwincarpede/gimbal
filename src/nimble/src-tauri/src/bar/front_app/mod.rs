//! The app in front, which the bar shows with its icon and name.

#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

#[cfg(target_os = "macos")]
mod macos;

use std::collections::BTreeMap;
use std::sync::Mutex;

use serde::Serialize;

#[cfg(target_os = "macos")]
pub(in crate::bar) use macos::{current_front_app, is_running};

/// The app in front. Mirrors `BarFrontApp` in `src/bar/api.ts`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct FrontApp {
    pub pid: i32,
    pub name: String,
    pub bundle_id: Option<String>,
    /// A small PNG as a data URL.
    pub icon: Option<String>,
}

/// The app the bar shows after a change. Nimble itself never replaces it:
/// clicking the bar or opening one of its panels can make Nimble the front
/// app, and the bar keeps showing the app that was in front before. The kept
/// app is dropped once it is no longer running, so the bar never shows an app
/// that has gone.
pub(super) fn shown_after(
    previous: &Option<FrontApp>,
    current: Option<FrontApp>,
    own_pid: i32,
    running: impl Fn(i32) -> bool,
) -> Option<FrontApp> {
    match current {
        Some(app) if app.pid == own_pid => previous.clone().filter(|app| running(app.pid)),
        other => other,
    }
}

/// Each app's icon by bundle ID, read once. `None` is kept too, so an app
/// without an icon is not asked again.
static ICONS: Mutex<BTreeMap<String, Option<String>>> = Mutex::new(BTreeMap::new());

/// The app's icon as a data URL. `read` runs only the first time.
pub(super) fn cached_icon(
    bundle_id: &str,
    read: impl FnOnce() -> Option<Vec<u8>>,
) -> Option<String> {
    if let Some(known) = ICONS.lock().unwrap().get(bundle_id) {
        return known.clone();
    }
    let icon = read().map(|png| data_url(&png));
    ICONS
        .lock()
        .unwrap()
        .insert(bundle_id.to_owned(), icon.clone());
    icon
}

/// A PNG as a `data:` URL the page can use as an image source.
pub(super) fn data_url(png: &[u8]) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut url = String::from("data:image/png;base64,");
    for chunk in png.chunks(3) {
        let bits = chunk.iter().enumerate().fold(0u32, |bits, (index, byte)| {
            bits | (u32::from(*byte) << (16 - 8 * index))
        });
        for place in 0..4 {
            if place <= chunk.len() {
                url.push(DIGITS[((bits >> (18 - 6 * place)) & 0x3f) as usize] as char);
            } else {
                url.push('=');
            }
        }
    }
    url
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(pid: i32, name: &str) -> FrontApp {
        FrontApp {
            pid,
            name: name.into(),
            bundle_id: None,
            icon: None,
        }
    }

    #[test]
    fn nimble_never_replaces_the_app_that_was_in_front() {
        let calculator = Some(app(7, "Calculator"));
        let alive = |_| true;
        assert_eq!(
            shown_after(&calculator, Some(app(1, "Nimble")), 1, alive),
            calculator
        );
        assert_eq!(shown_after(&None, Some(app(1, "Nimble")), 1, alive), None);
        assert_eq!(
            shown_after(&calculator, Some(app(9, "Notes")), 1, alive),
            Some(app(9, "Notes"))
        );
        assert_eq!(shown_after(&calculator, None, 1, alive), None);
    }

    #[test]
    fn the_kept_app_is_dropped_once_it_quits_while_nimble_is_in_front() {
        let notes = Some(app(7, "Notes"));
        let nimble = || Some(app(1, "Nimble"));
        assert_eq!(shown_after(&notes, nimble(), 1, |pid| pid == 7), notes);
        assert_eq!(shown_after(&notes, nimble(), 1, |_| false), None);
        // An app that is in front is trusted, whatever the check says.
        assert_eq!(
            shown_after(&notes, Some(app(9, "Safari")), 1, |_| false),
            Some(app(9, "Safari"))
        );
    }

    #[test]
    fn encodes_base64_with_and_without_padding() {
        assert_eq!(data_url(b""), "data:image/png;base64,");
        assert_eq!(data_url(b"f"), "data:image/png;base64,Zg==");
        assert_eq!(data_url(b"fo"), "data:image/png;base64,Zm8=");
        assert_eq!(data_url(b"foo"), "data:image/png;base64,Zm9v");
        assert_eq!(data_url(b"foobar"), "data:image/png;base64,Zm9vYmFy");
        assert_eq!(data_url(&[0xfb, 0xff]), "data:image/png;base64,+/8=");
    }

    #[test]
    fn reads_an_icon_once_even_when_there_is_none() {
        let mut reads = 0;
        let mut read = |png: Option<&[u8]>| {
            cached_icon("com.example.cached-once", || {
                reads += 1;
                png.map(<[u8]>::to_vec)
            })
        };
        assert_eq!(
            read(Some(b"foo")).as_deref(),
            Some("data:image/png;base64,Zm9v")
        );
        assert_eq!(read(None).as_deref(), Some("data:image/png;base64,Zm9v"));
        let mut none_reads = 0;
        for _ in 0..2 {
            assert_eq!(
                cached_icon("com.example.no-icon", || {
                    none_reads += 1;
                    None
                }),
                None
            );
        }
        assert_eq!((reads, none_reads), (1, 1));
    }
}
