//! The bar's layouts, the space each one reserves and the narrow-display rule.

use crate::tiling::Rect;

/// The height of a bar along the top, or more where a camera needs it.
pub(super) const BAR_HEIGHT: f64 = 32.0;

/// A capsule row for these tests: 32 points tall, 4 from the top, and room
/// for their shadow. Presets pass their own row to `geometry_with_row`.
#[cfg(test)]
pub(super) const CAPSULE_ROW: f64 = 44.0;

/// Transparent room under the capsule row, so a capsule's drop shadow fades
/// out instead of ending at the window's edge. Clicks there pass through to
/// the windows beneath, and the work area reserves only the row.
pub(super) const SHADOW_BELOW: f64 = 24.0;

/// Room on each side of the camera, or of the middle, for a rail's Workspaces.
pub(super) const NOTCH_TAB_SIDE: f64 = 150.0;

/// Room in the notch tab for the widest camera.
pub(super) const NOTCH_TAB_CAMERA: f64 = 240.0;

/// The rail's width in points.
pub(super) const RAIL_WIDTH: f64 = 48.0;
/// The row under a camera that stays clear of windows.
pub(super) const CAMERA_ROW: f64 = 32.0;
/// Displays narrower than this fold their widgets into panels.
pub(super) const NARROW_BELOW: f64 = 1500.0;
/// Keep the ends of the centre wing away from the display edge and side Dock.
const WING_MARGIN: f64 = 12.0;

/// How a display draws its bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Layout {
    /// Readings in floating capsules beside a notch extension or notch tab.
    Capsules,
    CentreWing,
    Full,
    RailLeft,
    RailRight,
    /// The small window that holds a rail's Workspaces at the notch. It is
    /// never stored; a rail display gets one beside its rail.
    NotchTab,
}

impl Layout {
    /// Reads a stored name. Unknown names, and `auto`, mean the default.
    pub(super) fn parse(name: &str) -> Option<Self> {
        match name {
            // Three wings gave way to capsules; a saved choice shows them.
            "capsules" | "wings" => Some(Self::Capsules),
            "centre-wing" => Some(Self::CentreWing),
            "full" => Some(Self::Full),
            "rail-left" => Some(Self::RailLeft),
            "rail-right" => Some(Self::RailRight),
            _ => None,
        }
    }

    /// Reads a resolved name, including the notch tab, which `parse` refuses
    /// because it is never stored.
    pub(super) fn from_name(name: &str) -> Option<Self> {
        Self::parse(name).or_else(|| (name == Self::NotchTab.name()).then_some(Self::NotchTab))
    }

    /// Mirrors `BarLayout` in `src/bar/api.ts`.
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Capsules => "capsules",
            Self::CentreWing => "centre-wing",
            Self::Full => "full",
            Self::RailLeft => "rail-left",
            Self::RailRight => "rail-right",
            Self::NotchTab => "notch-tab",
        }
    }

    /// The stored choice, or capsules on every display.
    pub(super) fn resolve(stored: &str) -> Self {
        Self::parse(stored).unwrap_or(Self::Capsules)
    }

    pub(super) fn is_rail(self) -> bool {
        matches!(self, Self::RailLeft | Self::RailRight)
    }
}

/// Whether a display this wide uses the narrow arrangement.
pub(super) fn is_narrow(width: f64) -> bool {
    width < NARROW_BELOW
}

/// Whether the pointer is in the transparent shadow room under a capsule
/// row, where clicks go to the windows beneath. `closed` is the bar's window
/// and `margin` the room it keeps under its row, all in AppKit points.
pub(super) fn in_shadow_room(closed: Frame, margin: f64, pointer: (f64, f64)) -> bool {
    margin > 0.0
        && pointer.0 >= closed.x
        && pointer.0 < closed.x + closed.width
        && pointer.1 >= closed.y
        && pointer.1 < closed.y + margin
}

/// Whether the pointer is inside a window's frame, in AppKit points.
pub(super) fn contains(frame: Frame, pointer: (f64, f64)) -> bool {
    pointer.0 >= frame.x
        && pointer.0 < frame.x + frame.width
        && pointer.1 >= frame.y
        && pointer.1 < frame.y + frame.height
}

/// The edges a bar claims, in top-left desktop coordinates.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Reservation {
    /// The bottom edge of a bar along the top, or of the row under a camera.
    pub top: Option<i32>,
    /// The right edge of a left rail.
    pub left: Option<i32>,
    /// The left edge of a right rail.
    pub right: Option<i32>,
}

/// A rectangle in AppKit points, with the origin at the bottom left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Frame {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// Where a bar's panel goes and what it reserves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Geometry {
    pub frame: Frame,
    pub reservation: Reservation,
}

/// Places a bar on one display with the Default preset's capsule row.
#[cfg(test)]
pub(super) fn geometry(
    layout: Layout,
    full: Frame,
    visible: Frame,
    notch_height: f64,
    desktop_top: f64,
) -> Geometry {
    geometry_with_row(
        layout,
        full,
        visible,
        notch_height,
        desktop_top,
        CAPSULE_ROW,
    )
}

/// Places a bar on one display. `full` is the display's frame, `visible` its
/// frame without the Dock, `desktop_top` the height of the primary display,
/// and `capsule_row` the height the active preset's capsules need.
pub(super) fn geometry_with_row(
    layout: Layout,
    full: Frame,
    visible: Frame,
    notch_height: f64,
    desktop_top: f64,
    capsule_row: f64,
) -> Geometry {
    let top = full.y + full.height;
    // The top-left distance from the display's top edge to a row's bottom.
    let below = |height: f64| (desktop_top - top + height).ceil() as i32;
    if layout.is_rail() {
        // Stay inside the visible frame so a Dock on that side stays clear.
        let x = if layout == Layout::RailLeft {
            visible.x
        } else {
            visible.x + visible.width - RAIL_WIDTH
        };
        return Geometry {
            frame: Frame {
                x,
                y: visible.y,
                width: RAIL_WIDTH,
                height: top - visible.y,
            },
            reservation: Reservation {
                top: (notch_height > 0.0).then(|| below(CAMERA_ROW.max(notch_height))),
                left: (layout == Layout::RailLeft).then(|| (x + RAIL_WIDTH).ceil() as i32),
                right: (layout == Layout::RailRight).then(|| x.floor() as i32),
            },
        };
    }
    if layout == Layout::NotchTab {
        // Centred at the top; a notched display's rail already keeps the
        // camera row clear, so only a display without one reserves the tab's row.
        let height = capsule_row.max(1.0).max(notch_height);
        let width = (2.0 * NOTCH_TAB_SIDE + NOTCH_TAB_CAMERA).min(full.width);
        return Geometry {
            frame: Frame {
                x: full.x + (full.width - width) / 2.0,
                y: top - height,
                width,
                height,
            },
            reservation: Reservation {
                top: (notch_height <= 0.0).then(|| below(height)),
                ..Reservation::default()
            },
        };
    }
    let row = if layout == Layout::Capsules {
        capsule_row.max(1.0)
    } else {
        BAR_HEIGHT
    };
    let height = row.max(notch_height);
    // Capsules cast a shadow below the row; the window holds its tail.
    let margin = if layout == Layout::Capsules {
        SHADOW_BELOW
    } else {
        0.0
    };
    Geometry {
        frame: Frame {
            x: full.x,
            y: top - height - margin,
            width: full.width,
            height: height + margin,
        },
        reservation: Reservation {
            top: Some(below(height)),
            ..Reservation::default()
        },
    }
}

/// The widest row centred at the camera (or the display's middle) that
/// stays inside the visible horizontal area and its margins.
pub(super) fn centre_wing_limit(row: Frame, visible: Frame, notch_offset: f64) -> Frame {
    let centre = row.x + row.width / 2.0 + notch_offset;
    let left = row.x.max(visible.x);
    let right = (row.x + row.width).min(visible.x + visible.width);
    let width = (2.0 * ((centre - left).min(right - centre) - WING_MARGIN))
        .floor()
        .max(1.0);
    Frame {
        x: centre - width / 2.0,
        width,
        ..row
    }
}

/// Fits the measured content without moving the wing's centre or top edge.
pub(super) fn fit_wing(limit: Frame, width: f64) -> Frame {
    let width = width.ceil().clamp(1.0, limit.width);
    Frame {
        x: limit.x + (limit.width - width) / 2.0,
        width,
        ..limit
    }
}

/// Clips the visible area to what a bar leaves free.
pub(super) fn reserve(visible: Rect, reservation: &Reservation) -> Rect {
    let mut area = visible;
    if let Some(bottom) = reservation.top {
        area = reserve_top(area, bottom);
    }
    if let Some(edge) = reservation.left {
        let inset = edge.saturating_sub(area.x).clamp(0, area.width.max(0));
        area.x += inset;
        area.width -= inset;
    }
    if let Some(edge) = reservation.right {
        let end = area.x.saturating_add(area.width);
        let inset = end.saturating_sub(edge).clamp(0, area.width.max(0));
        area.width -= inset;
    }
    area
}

pub(super) fn reserve_top(mut visible: Rect, bottom: i32) -> Rect {
    // AppKit may already exclude part or all of the row, including the
    // camera's cutout. Reserve only the portion inside its visible frame.
    let inset = bottom
        .saturating_sub(visible.y)
        .clamp(0, visible.height.max(0));
    visible.y += inset;
    visible.height -= inset;
    visible
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Rect = Rect {
        x: 0,
        y: 38,
        width: 1440,
        height: 862,
    };

    #[test]
    fn unknown_layouts_fall_back_to_the_display_default() {
        assert_eq!(Layout::resolve("rail-left"), Layout::RailLeft);
        assert_eq!(Layout::resolve("sideways"), Layout::Capsules);
        assert_eq!(Layout::resolve("auto"), Layout::Capsules);
        assert_eq!(Layout::resolve(""), Layout::Capsules);
        assert_eq!(Layout::resolve("wings"), Layout::Capsules);
        assert_eq!(Layout::resolve("full"), Layout::Full);
        for layout in [
            Layout::Capsules,
            Layout::CentreWing,
            Layout::Full,
            Layout::RailLeft,
            Layout::RailRight,
        ] {
            assert_eq!(Layout::parse(layout.name()), Some(layout));
        }
        assert!(Layout::RailRight.is_rail() && !Layout::Full.is_rail());
    }

    #[test]
    fn a_rail_keeps_its_workspaces_in_a_notch_tab_at_the_top() {
        let notched = geometry_with_row(Layout::NotchTab, MACBOOK, MACBOOK, 38.0, 982.0, 44.0);
        assert_eq!(notched.frame, frame(756.0 - 270.0, 938.0, 540.0, 44.0));
        assert_eq!(notched.reservation, Reservation::default());
        let external = geometry_with_row(Layout::NotchTab, MACBOOK, MACBOOK, 0.0, 982.0, 40.0);
        assert_eq!(external.reservation.top, Some(40));
        assert_eq!(Layout::parse("notch-tab"), None);
        assert_eq!(Layout::from_name("notch-tab"), Some(Layout::NotchTab));
        assert_eq!(Layout::from_name("rail-left"), Some(Layout::RailLeft));
    }

    #[test]
    fn narrow_starts_at_fifteen_hundred_points() {
        assert!(is_narrow(1440.0));
        assert!(!is_narrow(1500.0));
    }

    #[test]
    fn reserve_only_the_part_of_the_bar_inside_the_work_area() {
        let work_area = Rect {
            x: -1440,
            y: 50,
            width: 1440,
            height: 850,
        };
        assert_eq!(reserve_top(work_area, 44), work_area);
        assert_eq!(
            reserve_top(work_area, 60),
            Rect {
                y: 60,
                height: 840,
                ..work_area
            },
        );
        assert_eq!(
            reserve_top(work_area, 1000),
            Rect {
                y: 900,
                height: 0,
                ..work_area
            },
        );
    }

    #[test]
    fn rails_take_their_edge_and_the_camera_row() {
        let left = Reservation {
            top: Some(32),
            left: Some(48),
            right: None,
        };
        assert_eq!(
            reserve(AREA, &left),
            Rect {
                x: 48,
                width: 1392,
                ..AREA
            }
        );
        let right = Reservation {
            top: Some(70),
            left: None,
            right: Some(1392),
        };
        assert_eq!(
            reserve(AREA, &right),
            Rect {
                y: 70,
                height: 830,
                width: 1392,
                ..AREA
            }
        );
        assert_eq!(reserve(AREA, &Reservation::default()), AREA);
    }

    fn frame(x: f64, y: f64, width: f64, height: f64) -> Frame {
        Frame {
            x,
            y,
            width,
            height,
        }
    }

    // A 1512 by 982 notched display, primary, 982 points tall.
    const MACBOOK: Frame = Frame {
        x: 0.0,
        y: 0.0,
        width: 1512.0,
        height: 982.0,
    };

    #[test]
    fn a_left_rail_starts_after_a_dock_on_the_left() {
        let visible = frame(70.0, 0.0, 1442.0, 950.0);
        let placed = geometry(Layout::RailLeft, MACBOOK, visible, 0.0, 982.0);
        assert_eq!(placed.frame, frame(70.0, 0.0, 48.0, 982.0));
        assert_eq!(
            placed.reservation,
            Reservation {
                top: None,
                left: Some(118),
                right: None
            }
        );
        // The same Dock does not move a rail on the other side.
        let right = geometry(Layout::RailRight, MACBOOK, visible, 0.0, 982.0);
        assert_eq!(right.frame, frame(1464.0, 0.0, 48.0, 982.0));
        assert_eq!(right.reservation.right, Some(1464));
    }

    #[test]
    fn a_right_rail_ends_before_a_dock_on_the_right_and_a_bottom_dock_shortens_it() {
        let visible = frame(0.0, 0.0, 1442.0, 950.0);
        let placed = geometry(Layout::RailRight, MACBOOK, visible, 0.0, 982.0);
        assert_eq!(placed.frame, frame(1394.0, 0.0, 48.0, 982.0));
        assert_eq!(placed.reservation.right, Some(1394));
        let bottom = frame(0.0, 60.0, 1512.0, 890.0);
        let placed = geometry(Layout::RailLeft, MACBOOK, bottom, 0.0, 982.0);
        assert_eq!(placed.frame, frame(0.0, 60.0, 48.0, 922.0));
        assert_eq!(placed.reservation.left, Some(48));
    }

    #[test]
    fn only_a_display_with_a_camera_reserves_the_row_under_it() {
        let plain = geometry(Layout::RailLeft, MACBOOK, MACBOOK, 0.0, 982.0);
        assert_eq!(plain.reservation.top, None);
        let notched = geometry(Layout::RailLeft, MACBOOK, MACBOOK, 38.0, 982.0);
        assert_eq!(notched.reservation.top, Some(38));
        let short = geometry(Layout::RailRight, MACBOOK, MACBOOK, 20.0, 982.0);
        assert_eq!(short.reservation.top, Some(32));
    }

    #[test]
    fn a_secondary_display_uses_its_own_origin_and_the_primary_height() {
        // An external display to the right of and above a 982 point primary.
        let external = frame(1512.0, 500.0, 2560.0, 1440.0);
        let visible = frame(1512.0, 500.0, 2560.0, 1410.0);
        let left = geometry(Layout::RailLeft, external, visible, 0.0, 982.0);
        assert_eq!(left.frame, frame(1512.0, 500.0, 48.0, 1440.0));
        assert_eq!(left.reservation.left, Some(1560));
        let right = geometry(Layout::RailRight, external, visible, 0.0, 982.0);
        assert_eq!(right.frame.x, 4024.0);
        assert_eq!(right.reservation.right, Some(4024));
        // Its top edge is 958 points above the primary's: 982 - 1940 + 32.
        let bar = geometry(Layout::Full, external, visible, 0.0, 982.0);
        assert_eq!(bar.frame, frame(1512.0, 1908.0, 2560.0, 32.0));
        assert_eq!(bar.reservation.top, Some(-926));
    }

    #[test]
    fn the_centre_wing_fits_the_content_around_the_camera() {
        let visible = frame(70.0, 0.0, 1442.0, 944.0);
        let bar = geometry(Layout::CentreWing, MACBOOK, visible, 38.0, 982.0);
        let limit = centre_wing_limit(bar.frame, visible, 8.0);
        assert_eq!(limit, frame(82.0, 944.0, 1364.0, 38.0));
        assert_eq!(fit_wing(limit, 621.3), frame(453.0, 944.0, 622.0, 38.0));
        assert_eq!(fit_wing(limit, 2000.0), limit);
        assert_eq!(bar.reservation.top, Some(38));
    }

    #[test]
    fn the_external_wing_stays_at_its_displays_centre() {
        let external = frame(1512.0, 500.0, 2560.0, 1440.0);
        let visible = frame(1512.0, 560.0, 2560.0, 1350.0);
        let bar = geometry(Layout::CentreWing, external, visible, 0.0, 982.0);
        let limit = centre_wing_limit(bar.frame, visible, 0.0);
        assert_eq!(limit, frame(1524.0, 1908.0, 2536.0, 32.0));
        assert_eq!(fit_wing(limit, 500.0), frame(2542.0, 1908.0, 500.0, 32.0));
        assert_eq!(bar.reservation.top, Some(-926));
    }

    #[test]
    fn clicks_pass_through_only_the_shadow_room_under_the_row() {
        let window = frame(0.0, 914.0, 1512.0, 68.0);
        assert!(in_shadow_room(window, SHADOW_BELOW, (100.0, 920.0)));
        assert!(!in_shadow_room(window, SHADOW_BELOW, (100.0, 940.0)));
        assert!(!in_shadow_room(window, SHADOW_BELOW, (1600.0, 920.0)));
        assert!(!in_shadow_room(window, 0.0, (100.0, 920.0)));
    }

    #[test]
    fn the_pointer_is_inside_a_window_up_to_its_far_edges() {
        let window = frame(0.0, 914.0, 1512.0, 68.0);
        assert!(contains(window, (0.0, 914.0)));
        assert!(contains(window, (1511.0, 981.0)));
        assert!(!contains(window, (1512.0, 920.0)));
        assert!(!contains(window, (100.0, 913.0)));
    }

    #[test]
    fn top_bars_cover_the_width_and_grow_to_the_camera() {
        let capsules = geometry(Layout::Capsules, MACBOOK, MACBOOK, 38.0, 982.0);
        // The window keeps shadow room under the row; only the row is reserved.
        assert_eq!(
            capsules.frame,
            frame(0.0, 938.0 - SHADOW_BELOW, 1512.0, 44.0 + SHADOW_BELOW)
        );
        assert_eq!(capsules.reservation.top, Some(44));
        let external = geometry(Layout::Capsules, MACBOOK, MACBOOK, 0.0, 982.0);
        assert_eq!(external.frame.height, CAPSULE_ROW + SHADOW_BELOW);
        // A preset with 36-point capsules 12 points from the top gets a 48-point row.
        let tall = geometry_with_row(Layout::Capsules, MACBOOK, MACBOOK, 38.0, 982.0, 48.0);
        assert_eq!(tall.frame.height, 48.0 + SHADOW_BELOW);
        assert_eq!(tall.reservation.top, Some(48));
        let full = geometry_with_row(Layout::Full, MACBOOK, MACBOOK, 0.0, 982.0, 48.0);
        assert_eq!(full.frame.height, BAR_HEIGHT);
        let full = geometry(Layout::Full, MACBOOK, MACBOOK, 0.0, 982.0);
        assert_eq!(full.frame.height, 32.0);
        assert_eq!(
            full.reservation,
            Reservation {
                top: Some(32),
                left: None,
                right: None
            }
        );
    }
}
