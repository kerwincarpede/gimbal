//! Workspace overview details computed from the manager's in-memory layout.

use crate::tiling::Rect;
use serde::Serialize;

/// Mirrors `BarOverview` in `src/bar/api.ts`.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub(crate) struct Overview {
    pub displays: Vec<OverviewDisplay>,
}

/// Mirrors `BarOverviewDisplay` in `src/bar/api.ts`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct OverviewDisplay {
    pub id: Option<String>,
    pub name: String,
    pub workspaces: Vec<OverviewWorkspace>,
}

/// Mirrors `BarOverviewWorkspace` in `src/bar/api.ts`.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OverviewWorkspace {
    pub name: String,
    pub showing: bool,
    pub windows: usize,
    pub chord: Option<String>,
    pub tiles: Vec<Tile>,
}

/// Mirrors `BarOverviewTile` in `src/bar/api.ts`. Coordinates are fractions of
/// the display's usable area, with the origin at its top left.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct Tile {
    pub id: u64,
    pub app: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Tile {
    /// Clips a projected tile to the display and drops it if fully outside.
    pub(crate) fn new(id: u64, app: String, frame: Rect, display: Rect) -> Option<Self> {
        if display.width <= 0 || display.height <= 0 {
            return None;
        }
        let fraction = |edge: i32, origin: i32, size: i32| {
            ((f64::from(edge) - f64::from(origin)) / f64::from(size)).clamp(0.0, 1.0)
        };
        let x = fraction(frame.x, display.x, display.width);
        let y = fraction(frame.y, display.y, display.height);
        let right = fraction(
            frame.x.saturating_add(frame.width),
            display.x,
            display.width,
        );
        let bottom = fraction(
            frame.y.saturating_add(frame.height),
            display.y,
            display.height,
        );
        (right > x && bottom > y).then_some(Self {
            id,
            app,
            x,
            y,
            width: right - x,
            height: bottom - y,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalises_on_a_secondary_display_and_clips_at_the_edge() {
        let display = Rect {
            x: -1920,
            y: 100,
            width: 1920,
            height: 1000,
        };
        let frame = Rect {
            x: -960,
            y: 350,
            width: 1200,
            height: 500,
        };
        let tile = Tile::new(7, "Terminal".into(), frame, display).unwrap();
        assert_eq!(
            (tile.x, tile.y, tile.width, tile.height),
            (0.5, 0.25, 0.5, 0.5)
        );
        assert_eq!(tile.app, "Terminal");
        assert!(Tile::new(7, String::new(), Rect { x: 5, ..frame }, display).is_none());
        assert!(Tile::new(7, String::new(), frame, Rect::default()).is_none());
    }
}
