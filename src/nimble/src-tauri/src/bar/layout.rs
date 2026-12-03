//! The bar's layouts, the space each one reserves and the narrow-display rule.

use crate::tiling::Rect;

/// The rail's width in points.
pub(super) const RAIL_WIDTH: f64 = 48.0;
/// The row under a camera that stays clear of windows.
pub(super) const CAMERA_ROW: f64 = 32.0;
/// Displays narrower than this fold their widgets into panels.
pub(super) const NARROW_BELOW: f64 = 1500.0;

/// How a display draws its bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Layout {
    Wings,
    Full,
    RailLeft,
    RailRight,
}

impl Layout {
    /// Reads a stored name. Unknown names, and `auto`, mean the default.
    pub(super) fn parse(name: &str) -> Option<Self> {
        match name {
            "wings" => Some(Self::Wings),
            "full" => Some(Self::Full),
            "rail-left" => Some(Self::RailLeft),
            "rail-right" => Some(Self::RailRight),
            _ => None,
        }
    }

    /// Mirrors `BarLayout` in `src/bar/api.ts`.
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Wings => "wings",
            Self::Full => "full",
            Self::RailLeft => "rail-left",
            Self::RailRight => "rail-right",
        }
    }

    /// The stored choice, or three wings on a notched display and a full bar elsewhere.
    pub(super) fn resolve(stored: &str, notched: bool) -> Self {
        Self::parse(stored).unwrap_or(if notched { Self::Wings } else { Self::Full })
    }

    pub(super) fn is_rail(self) -> bool {
        matches!(self, Self::RailLeft | Self::RailRight)
    }
}

/// Whether a display this wide uses the narrow arrangement.
pub(super) fn is_narrow(width: f64) -> bool {
    width < NARROW_BELOW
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
        assert_eq!(Layout::resolve("rail-left", true), Layout::RailLeft);
        assert_eq!(Layout::resolve("sideways", true), Layout::Wings);
        assert_eq!(Layout::resolve("auto", false), Layout::Full);
        assert_eq!(Layout::resolve("", false), Layout::Full);
        for layout in [
            Layout::Wings,
            Layout::Full,
            Layout::RailLeft,
            Layout::RailRight,
        ] {
            assert_eq!(Layout::parse(layout.name()), Some(layout));
        }
        assert!(Layout::RailRight.is_rail() && !Layout::Full.is_rail());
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
        // A Dock on the same side already narrowed the area.
        let docked = Rect {
            x: 60,
            width: 1380,
            ..AREA
        };
        assert_eq!(reserve(docked, &left).x, 60);
    }
}
