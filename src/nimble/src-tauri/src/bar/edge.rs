use super::layout::Frame;

pub(super) const EDGE: f64 = 1.0;
pub(super) const REVEALED: f64 = 44.0;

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

pub(super) fn menu_bar_showing(menu_bars: &[Frame], display: Frame, primary_height: f64) -> bool {
    let top = primary_height - (display.y + display.height);
    menu_bars.iter().any(|bar| {
        bar.x < display.x + display.width
            && bar.x + bar.width > display.x
            && bar.y + bar.height > top + 0.5
            && bar.y < top + display.height
    })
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
    fn a_menu_bar_shows_until_it_has_slid_above_its_display() {
        let bar = |y: f64| Frame {
            x: 0.0,
            y,
            width: 2056.0,
            height: 39.0,
        };
        assert!(menu_bar_showing(&[bar(0.0)], MAIN, 1329.0));
        assert!(menu_bar_showing(&[bar(-20.0)], MAIN, 1329.0));
        assert!(!menu_bar_showing(&[bar(-39.0)], MAIN, 1329.0));
        assert!(!menu_bar_showing(&[], MAIN, 1329.0));
        let side = Frame {
            x: -1280.0,
            y: 529.0,
            width: 1280.0,
            height: 30.0,
        };
        assert!(menu_bar_showing(&[side], SIDE, 1329.0));
        assert!(!menu_bar_showing(&[bar(0.0)], SIDE, 1329.0));
    }

    #[test]
    fn comes_back_when_the_pointer_moves_to_another_display() {
        assert_eq!(aside(Some("bar-main"), (-640.0, 790.0), displays()), None);
        assert_eq!(aside(Some("bar-main"), (-5000.0, 0.0), displays()), None);
    }
}
