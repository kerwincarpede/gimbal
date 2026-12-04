//! What the front app panel shows: the app in front, its windows with the
//! Workspace each is in, and the other apps in the current Workspace.

#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

use std::collections::BTreeMap;
use std::sync::Mutex;

use serde::Serialize;

/// The app in front. Mirrors `BarFrontApp` in `src/bar/api.ts`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FrontApp {
    pub pid: i32,
    pub name: String,
    pub bundle_id: Option<String>,
    /// A small PNG as a data URL.
    pub icon: Option<String>,
}

/// One window of the front app. Mirrors `AppWindow` in `src/bar/menus/api.ts`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct AppWindow {
    pub id: u64,
    pub title: String,
    /// The Workspace the window belongs to; `None` while management is off.
    pub workspace: Option<String>,
    pub minimized: bool,
}

/// Another app with windows in the current Workspace. Mirrors `OtherApp` in
/// `src/bar/menus/api.ts`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct OtherApp {
    pub bundle_id: String,
    pub name: String,
    pub windows: usize,
    pub icon: Option<String>,
}

/// What the panel reads while it is open. Mirrors `FrontAppDetail` in
/// `src/bar/menus/api.ts`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Detail {
    /// Whether Nimble may read other apps' windows.
    pub accessible: bool,
    pub windows: Vec<AppWindow>,
    pub others: Vec<OtherApp>,
}

/// Counts windows per app, leaving out `except` and apps without a bundle ID,
/// which cannot be brought forward. Sorted by name.
pub(super) fn count_apps(
    windows: impl IntoIterator<Item = (Option<String>, String)>,
    except: Option<&str>,
) -> Vec<(String, String, usize)> {
    let mut apps = BTreeMap::<String, (String, usize)>::new();
    for (bundle_id, name) in windows {
        let Some(bundle_id) = bundle_id else {
            continue;
        };
        if Some(bundle_id.as_str()) == except {
            continue;
        }
        apps.entry(bundle_id).or_insert((name, 0)).1 += 1;
    }
    let mut apps: Vec<_> = apps
        .into_iter()
        .map(|(bundle_id, (name, count))| (bundle_id, name, count))
        .collect();
    apps.sort_by_key(|(bundle_id, name, _)| (name.to_lowercase(), bundle_id.clone()));
    apps
}

/// The app the bar shows after a change. Nimble itself never replaces it:
/// opening a panel or clicking the bar can make Nimble the front app, and the
/// panel is there to hide, quit and list the app that was in front before. The
/// kept app is dropped once it is no longer running, so the bar never offers
/// to hide or quit an app that has gone.
pub(crate) fn shown_after(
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

/// How long to wait between looks at an app that was asked to hide or quit.
pub(super) const SETTLE_PAUSE: std::time::Duration = std::time::Duration::from_millis(50);

/// How many times to look, so the answer comes within about half a second.
const SETTLE_LOOKS: u32 = 10;

/// Whether a request to an app took effect. The app's answer is trusted when
/// it is yes; otherwise the app's own state is looked at a few times, because
/// macOS can answer no and still carry the request out a moment later.
pub(super) fn happens_soon(
    asked: bool,
    mut done: impl FnMut() -> bool,
    mut pause: impl FnMut(),
) -> bool {
    if asked {
        return true;
    }
    for _ in 0..SETTLE_LOOKS {
        if done() {
            return true;
        }
        pause();
    }
    done()
}

/// Where in `located` the window with this ID is, so its Accessibility
/// element can be found again.
pub(super) fn position_of(located: &[(Option<u64>, Option<String>)], window: u64) -> Option<usize> {
    located.iter().position(|(found, _)| *found == Some(window))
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
    fn a_no_counts_as_done_when_the_app_ends_up_hidden() {
        let mut looks = 0;
        let mut pauses = 0;
        let hidden = happens_soon(
            false,
            || {
                looks += 1;
                looks > 3
            },
            || pauses += 1,
        );
        assert!(hidden);
        assert_eq!(pauses, 3);
    }

    #[test]
    fn a_yes_is_trusted_without_looking_and_a_lasting_no_fails_after_a_short_wait() {
        assert!(happens_soon(true, || unreachable!(), || unreachable!()));
        let mut pauses = 0;
        assert!(!happens_soon(false, || false, || pauses += 1));
        assert_eq!(pauses, SETTLE_LOOKS);
    }

    #[test]
    fn a_window_is_found_again_by_its_id_among_the_located_ones() {
        let located = [
            (Some(4), Some("Code".to_owned())),
            (None, None),
            (Some(9), None),
        ];
        assert_eq!(position_of(&located, 9), Some(2));
        assert_eq!(position_of(&located, 4), Some(0));
        assert_eq!(position_of(&located, 5), None);
    }

    fn window(bundle: Option<&str>, name: &str) -> (Option<String>, String) {
        (bundle.map(str::to_owned), name.to_owned())
    }

    #[test]
    fn counts_each_other_app_once_with_its_windows_sorted_by_name() {
        let windows = [
            window(Some("com.zed"), "Zed"),
            window(Some("com.apple.Safari"), "Safari"),
            window(Some("com.front"), "Front"),
            window(Some("com.zed"), "Zed"),
            window(None, "Nameless"),
            window(Some("com.apple.Notes"), "notes"),
            window(Some("com.zed"), "Zed"),
        ];
        assert_eq!(
            count_apps(windows, Some("com.front")),
            vec![
                ("com.apple.Notes".into(), "notes".into(), 1),
                ("com.apple.Safari".into(), "Safari".into(), 1),
                ("com.zed".into(), "Zed".into(), 3),
            ]
        );
        assert!(count_apps([], None).is_empty());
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
