//! When a bar steps under the macOS menu bar so the menu bar can show.
//!
//! The bar sits above the menu bar's window, which macOS keeps over the top of
//! the display even while it hides the menu bar, so clicks reach the bar. When
//! the pointer touches a display's top edge, macOS reveals the menu bar there,
//! and that display's bar steps under it until the pointer moves well below.

use super::layout::Frame;

/// How close to a display's top edge, in points, the pointer must come.
pub(super) const EDGE: f64 = 1.0;
/// How far below the top, in points, the pointer must move before the bar
/// comes back. A little more than the tallest menu bar, under a camera.
pub(super) const REVEALED: f64 = 44.0;

/// The bar that should sit under the menu bar, if any: the one on the display
/// under `pointer` once the pointer has touched its top edge, until the
/// pointer moves `REVEALED` points below it or onto another display.
/// `displays` pairs each bar's label with its display's full frame.
pub(super) fn aside<'a>(
    current: Option<&str>,
    pointer: (f64, f64),
    displays: impl IntoIterator<Item = (&'a str, Frame)>,
) -> Option<&'a str> {
    let (x, y) = pointer;
    let (label, frame) = displays.into_iter().find(|(_, frame)| {
        x >= frame.x && x <= frame.x + frame.width && y >= frame.y && y <= frame.y + frame.height
    })?;
    let depth = frame.y + frame.height - y;
    (depth <= EDGE || current == Some(label) && depth < REVEALED).then_some(label)
}

/// Where to put the pointer so macOS reveals its menu bar on a display: its
/// top edge, under the pointer's column when the pointer is on that display
/// and in the middle otherwise. Points are in AppKit's global coordinates.
pub(super) fn reveal_point(frame: Frame, pointer: (f64, f64)) -> (f64, f64) {
    let (x, y) = pointer;
    let inside =
        x >= frame.x && x <= frame.x + frame.width && y >= frame.y && y <= frame.y + frame.height;
    let x = if inside {
        x
    } else {
        frame.x + frame.width / 2.0
    };
    (x, frame.y + frame.height - EDGE / 2.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAIN: Frame = Frame {
        x: 0.0,
        y: 0.0,
        width: 2056.0,
        height: 1329.0,
    };
    const SIDE: Frame = Frame {
        x: -1280.0,
        y: 0.0,
        width: 1280.0,
        height: 800.0,
    };

    fn displays() -> [(&'static str, Frame); 2] {
        [("bar-main", MAIN), ("bar-side", SIDE)]
    }

    #[test]
    fn stays_above_while_the_pointer_is_on_the_bar() {
        assert_eq!(aside(None, (500.0, 1329.0 - 20.0), displays()), None);
        assert_eq!(aside(None, (500.0, 1329.0 - 1.5), displays()), None);
    }

    #[test]
    fn steps_aside_on_the_top_edge_of_the_pointer_display_only() {
        assert_eq!(aside(None, (500.0, 1329.0), displays()), Some("bar-main"));
        assert_eq!(aside(None, (500.0, 1328.0), displays()), Some("bar-main"));
        assert_eq!(aside(None, (-640.0, 800.0), displays()), Some("bar-side"));
    }

    #[test]
    fn stays_aside_while_the_menu_bar_shows() {
        let current = Some("bar-main");
        assert_eq!(
            aside(current, (500.0, 1329.0 - 30.0), displays()),
            Some("bar-main")
        );
        assert_eq!(
            aside(current, (500.0, 1329.0 - 43.9), displays()),
            Some("bar-main")
        );
    }

    #[test]
    fn comes_back_once_the_pointer_moves_well_below() {
        let current = Some("bar-main");
        assert_eq!(aside(current, (500.0, 1329.0 - 44.0), displays()), None);
        assert_eq!(aside(current, (500.0, 600.0), displays()), None);
    }

    #[test]
    fn comes_back_when_the_pointer_moves_to_another_display() {
        assert_eq!(aside(Some("bar-main"), (-640.0, 790.0), displays()), None);
        assert_eq!(aside(Some("bar-main"), (-5000.0, 0.0), displays()), None);
    }

    #[test]
    fn showing_the_menu_bar_steps_the_bar_aside_and_it_returns_when_the_pointer_leaves() {
        let (x, y) = reveal_point(SIDE, (-640.0, 400.0));
        assert_eq!((x, y), (-640.0, 800.0 - EDGE / 2.0));
        let aside_now = aside(None, (x, y), displays());
        assert_eq!(aside_now, Some("bar-side"));
        // The menu bar stays while the pointer is near the top, then the bar returns.
        assert_eq!(
            aside(aside_now, (x, 800.0 - 30.0), displays()),
            Some("bar-side")
        );
        assert_eq!(aside(aside_now, (x, 800.0 - REVEALED), displays()), None);
    }

    #[test]
    fn the_pointer_reaches_the_edge_of_the_display_when_it_started_elsewhere() {
        assert_eq!(
            reveal_point(MAIN, (-640.0, 400.0)),
            (1028.0, 1329.0 - EDGE / 2.0)
        );
        assert_eq!(
            reveal_point(MAIN, (500.0, 20.0)),
            (500.0, 1329.0 - EDGE / 2.0)
        );
        let (x, y) = reveal_point(MAIN, (-640.0, 400.0));
        assert_eq!(aside(None, (x, y), displays()), Some("bar-main"));
    }
}
