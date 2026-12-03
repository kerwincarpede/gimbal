//! The tiling tree: weighted tiles and accordions, split deterministically.

use serde::{Deserialize, Serialize};

/// A window's identity for this login session. Never a title, so windows
/// that share one stay distinct.
pub type WindowId = u64;

/// A rectangle in desktop points, top-left origin, as Accessibility reports.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Rect {
    /// Whether two frames match within `tolerance` points on every edge.
    pub fn near(self, other: Self, tolerance: i32) -> bool {
        (self.x - other.x).abs() <= tolerance
            && (self.y - other.y).abs() <= tolerance
            && (self.width - other.width).abs() <= tolerance
            && (self.height - other.height).abs() <= tolerance
    }

    /// Whether the point lies inside, counting the left and top edges.
    pub fn contains(self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.width && y < self.y + self.height
    }

    /// The centre, which decides the display a window belongs to.
    pub fn centre(self) -> (i32, i32) {
        (self.x + self.width / 2, self.y + self.height / 2)
    }
}

/// The space between tiles on each axis, in points.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InnerGaps {
    pub horizontal: i32,
    pub vertical: i32,
}

impl InnerGaps {
    /// The same gap between side-by-side and stacked tiles.
    pub const fn all(gap: i32) -> Self {
        Self {
            horizontal: gap,
            vertical: gap,
        }
    }
}

/// Which way a container lays out its children.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Orientation {
    Horizontal,
    Vertical,
}

impl Orientation {
    /// The orientation a display's root takes: side by side on a landscape
    /// area, stacked on a portrait one.
    pub fn automatic(area: Rect) -> Self {
        if area.width >= area.height {
            Self::Horizontal
        } else {
            Self::Vertical
        }
    }

    pub(super) fn opposite(self) -> Self {
        match self {
            Self::Horizontal => Self::Vertical,
            Self::Vertical => Self::Horizontal,
        }
    }
}

/// How a container shares its area between children.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    /// Side by side, sized by weight.
    #[default]
    Tiles,
    /// Overlapping, each offset by the accordion padding.
    Accordion,
}

/// A tree node: one window, or a container of more nodes.
#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Window(WindowId),
    Container(Container),
}

/// A child and its share of the parent's length.
#[derive(Clone, Debug, PartialEq)]
pub struct Child {
    pub node: Node,
    pub weight: f64,
}

/// A group of nodes. `orientation` is `None` for a display's root, which
/// follows the display's shape.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Container {
    pub orientation: Option<Orientation>,
    pub mode: Mode,
    pub children: Vec<Child>,
}

impl Container {
    /// Every window in layout order.
    pub fn windows(&self) -> Vec<WindowId> {
        let mut out = Vec::new();
        collect(self, &mut out);
        out
    }

    /// Adds a window at the end of the root, with the average weight so the
    /// newcomer takes an equal share.
    pub fn insert(&mut self, id: WindowId) {
        let weight = if self.children.is_empty() {
            1.0
        } else {
            self.children.iter().map(|c| c.weight).sum::<f64>() / self.children.len() as f64
        };
        self.children.push(Child {
            node: Node::Window(id),
            weight,
        });
    }

    /// Adds a window next to `anchor`, in the group that holds it, before it
    /// or `after` it, with that group's average weight. Returns false, adding
    /// nothing, when `anchor` isn't in the tree.
    pub fn insert_beside(&mut self, anchor: WindowId, id: WindowId, after: bool) -> bool {
        if let Some(index) = self
            .children
            .iter()
            .position(|c| c.node == Node::Window(anchor))
        {
            let weight =
                self.children.iter().map(|c| c.weight).sum::<f64>() / self.children.len() as f64;
            self.children.insert(
                index + usize::from(after),
                Child {
                    node: Node::Window(id),
                    weight,
                },
            );
            return true;
        }
        self.children.iter_mut().any(|child| match &mut child.node {
            Node::Container(inner) => inner.insert_beside(anchor, id, after),
            Node::Window(_) => false,
        })
    }

    /// Removes a window and normalises the tree for a root laid out
    /// `orientation`. Returns whether it was here.
    pub fn remove(&mut self, id: WindowId, orientation: Orientation) -> bool {
        let removed = remove_from(self, id);
        if removed {
            self.normalise(orientation);
        }
        removed
    }

    /// Drops empty containers, replaces single-child containers with their
    /// child, and merges a tiled child that runs the same way as its parent,
    /// keeping each window's share of the parent.
    pub fn normalise(&mut self, area_orientation: Orientation) {
        let own = self.orientation.unwrap_or(area_orientation);
        let children = std::mem::take(&mut self.children);
        for mut child in children {
            if let Node::Container(inner) = &mut child.node {
                let inner_orientation = inner.orientation.unwrap_or(own.opposite());
                inner.orientation = Some(inner_orientation);
                inner.normalise(inner_orientation);
                match inner.children.len() {
                    0 => continue,
                    1 => {
                        let only = inner.children.pop().unwrap();
                        child.node = only.node;
                    }
                    _ if inner_orientation == own
                        && inner.mode == Mode::Tiles
                        && self.mode == Mode::Tiles =>
                    {
                        let total: f64 = inner.children.iter().map(|c| c.weight).sum();
                        for grandchild in std::mem::take(&mut inner.children) {
                            self.children.push(Child {
                                weight: child.weight * grandchild.weight / total,
                                node: grandchild.node,
                            });
                        }
                        continue;
                    }
                    _ => {}
                }
            }
            self.children.push(child);
        }
    }

    /// Each window's frame inside `area`, with axis-specific gaps between tiles
    /// and `padding` points of offset between accordion windows. An accordion
    /// lays out around the child holding `focus`, as AeroSpace does: the
    /// windows either side of it peek out by twice the padding.
    pub fn frames(
        &self,
        area: Rect,
        inner: InnerGaps,
        padding: i32,
        focus: Option<WindowId>,
    ) -> Vec<(WindowId, Rect)> {
        let mut out = Vec::new();
        let orientation = self
            .orientation
            .unwrap_or_else(|| Orientation::automatic(area));
        lay_out(self, orientation, area, inner, padding, focus, &mut out);
        out
    }

    /// Whether `id` is anywhere in this container.
    pub fn holds(&self, id: WindowId) -> bool {
        self.children.iter().any(|child| match &child.node {
            Node::Window(window) => *window == id,
            Node::Container(inner) => inner.holds(id),
        })
    }

    /// Whether this container or any group inside it is an accordion.
    pub fn has_accordion(&self) -> bool {
        self.mode == Mode::Accordion
            || self.children.iter().any(|child| match &child.node {
                Node::Container(inner) => inner.has_accordion(),
                Node::Window(_) => false,
            })
    }
}

/// The smallest a tile gets from a hand resize, in points, whatever the app
/// allows.
const MIN_TILE: i32 = 60;

/// How far each edge of a frame moved, in points. Positive is right or down.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Edges {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Edges {
    /// How far each edge of `from` moved to reach `to`.
    pub fn between(from: Rect, to: Rect) -> Self {
        Self {
            left: to.x - from.x,
            top: to.y - from.y,
            right: (to.x + to.width) - (from.x + from.width),
            bottom: (to.y + to.height) - (from.y + from.height),
        }
    }
}

/// A hand resize to apply to a tree.
pub struct Resize<'a> {
    /// The area the tree is laid out in, its inner gaps and accordion padding.
    pub area: Rect,
    pub inner: InnerGaps,
    pub padding: i32,
    /// The window resized, its tile and the frame it now fills.
    pub id: WindowId,
    pub from: Rect,
    pub to: Rect,
    /// The least width and height an app accepts.
    pub minimum: &'a dyn Fn(WindowId) -> (i32, i32),
}

impl Container {
    /// Applies a hand resize of a window: each moved edge shared with a
    /// neighbour shifts the weights of the two tiles either side of it, in
    /// the group owning that edge. Edges on the outside of the layout, and
    /// every edge of a window inside an accordion, change nothing. A
    /// neighbour never shrinks below the minimum size its app accepts, so
    /// the edge stops where the neighbour has nothing left to give. Returns
    /// whether any weight changed.
    pub fn resize(&mut self, request: &Resize) -> bool {
        let orientation = self
            .orientation
            .unwrap_or_else(|| Orientation::automatic(request.area));
        let mut changed = false;
        resize_in(
            self,
            orientation,
            request.area,
            request,
            Edges::between(request.from, request.to),
            &mut changed,
        );
        changed
    }
}

fn resize_in(
    container: &mut Container,
    orientation: Orientation,
    area: Rect,
    request: &Resize,
    mut edges: Edges,
    changed: &mut bool,
) -> Edges {
    let id = request.id;
    let Some(index) = container
        .children
        .iter()
        .position(|child| match &child.node {
            Node::Window(window) => *window == id,
            Node::Container(group) => group.holds(id),
        })
    else {
        return edges;
    };
    let parts = child_areas(
        container,
        orientation,
        area,
        request.inner,
        request.padding,
        None,
    );
    if let Node::Container(group) = &mut container.children[index].node {
        let next = group.orientation.unwrap_or(orientation.opposite());
        edges = resize_in(group, next, parts[index], request, edges, changed);
    }
    if container.mode == Mode::Accordion {
        // The edges of an accordion's windows are offsets, not splits.
        return Edges::default();
    }
    let (lo, hi) = match orientation {
        Orientation::Horizontal => (&mut edges.left, &mut edges.right),
        Orientation::Vertical => (&mut edges.top, &mut edges.bottom),
    };
    if *lo != 0 && index > 0 {
        shift(
            container,
            orientation,
            &parts,
            index - 1,
            *lo,
            request,
            changed,
        );
        *lo = 0;
    }
    if *hi != 0 && index + 1 < container.children.len() {
        shift(container, orientation, &parts, index, *hi, request, changed);
        *hi = 0;
    }
    edges
}

/// Moves the boundary between children `first` and `first + 1` by `delta`
/// points, within what each side can give up.
fn shift(
    container: &mut Container,
    orientation: Orientation,
    parts: &[Rect],
    first: usize,
    delta: i32,
    request: &Resize,
    changed: &mut bool,
) {
    let minimum = request.minimum;
    let length = |rect: Rect| match orientation {
        Orientation::Horizontal => rect.width,
        Orientation::Vertical => rect.height,
    };
    let floor = |node: &Node| {
        let mut least = MIN_TILE;
        let windows = match node {
            Node::Window(window) => vec![*window],
            Node::Container(group) => group.windows(),
        };
        for window in windows {
            let (width, height) = minimum(window);
            least = least.max(match orientation {
                Orientation::Horizontal => width,
                Orientation::Vertical => height,
            });
        }
        least
    };
    let (before, after) = (length(parts[first]), length(parts[first + 1]));
    let most_before = (after - floor(&container.children[first + 1].node)).max(0);
    let most_after = (before - floor(&container.children[first].node)).max(0);
    let delta = delta.clamp(-most_after, most_before);
    let total_length: i32 = parts.iter().map(|part| length(*part)).sum();
    if delta == 0 || total_length <= 0 {
        return;
    }
    let total_weight: f64 = container
        .children
        .iter()
        .map(|child| child.weight.max(f64::EPSILON))
        .sum();
    let moved = f64::from(delta) * total_weight / f64::from(total_length);
    container.children[first].weight += moved;
    container.children[first + 1].weight -= moved;
    *changed = true;
}

fn collect(container: &Container, out: &mut Vec<WindowId>) {
    for child in &container.children {
        match &child.node {
            Node::Window(id) => out.push(*id),
            Node::Container(inner) => collect(inner, out),
        }
    }
}

fn remove_from(container: &mut Container, id: WindowId) -> bool {
    if let Some(index) = container
        .children
        .iter()
        .position(|c| c.node == Node::Window(id))
    {
        container.children.remove(index);
        return true;
    }
    container
        .children
        .iter_mut()
        .any(|child| match &mut child.node {
            Node::Container(inner) => remove_from(inner, id),
            Node::Window(_) => false,
        })
}

/// Splits `length` into weighted parts separated by `gap`. Boundaries round
/// from cumulative weights, so the parts always sum to the space available
/// and the same inputs always give the same split.
pub fn split(length: i32, gap: i32, weights: &[f64]) -> Vec<(i32, i32)> {
    let count = weights.len() as i32;
    if count == 0 {
        return Vec::new();
    }
    let gap = gap.max(0).min((length / count).max(0));
    let available = (length - gap * (count - 1)).max(0);
    let total: f64 = weights.iter().map(|w| w.max(f64::EPSILON)).sum();
    let mut out = Vec::with_capacity(weights.len());
    let mut cumulative = 0.0;
    let mut previous = 0;
    for (index, weight) in weights.iter().enumerate() {
        cumulative += weight.max(f64::EPSILON);
        let boundary = if index + 1 == weights.len() {
            available
        } else {
            (f64::from(available) * cumulative / total).round() as i32
        };
        out.push((previous + gap * index as i32, boundary - previous));
        previous = boundary;
    }
    out
}

/// The area each child of `container` takes inside `area`.
fn child_areas(
    container: &Container,
    orientation: Orientation,
    area: Rect,
    inner: InnerGaps,
    padding: i32,
    focus: Option<WindowId>,
) -> Vec<Rect> {
    let count = container.children.len();
    let focused = focus.and_then(|focus| {
        container
            .children
            .iter()
            .position(|child| match &child.node {
                Node::Window(id) => *id == focus,
                Node::Container(inner) => inner.holds(focus),
            })
    });
    match container.mode {
        Mode::Tiles => {
            let weights: Vec<f64> = container.children.iter().map(|c| c.weight).collect();
            match orientation {
                Orientation::Horizontal => split(area.width, inner.horizontal, &weights)
                    .into_iter()
                    .map(|(offset, size)| Rect {
                        x: area.x + offset,
                        width: size,
                        ..area
                    })
                    .collect(),
                Orientation::Vertical => split(area.height, inner.vertical, &weights)
                    .into_iter()
                    .map(|(offset, size)| Rect {
                        y: area.y + offset,
                        height: size,
                        ..area
                    })
                    .collect(),
            }
        }
        Mode::Accordion => (0..count)
            .map(|index| {
                let length = match orientation {
                    Orientation::Horizontal => area.width,
                    Orientation::Vertical => area.height,
                };
                // Keep at least half the length for the window itself.
                let padding = padding.clamp(0, length / 4);
                let (before, after) = match index {
                    _ if count == 1 => (0, 0),
                    0 => (0, padding),
                    _ if index + 1 == count => (padding, 0),
                    // The windows next to the focused one peek out further.
                    _ if Some(index + 1) == focused => (0, 2 * padding),
                    _ if Some(index - 1) == focused => (2 * padding, 0),
                    _ => (padding, padding),
                };
                match orientation {
                    Orientation::Horizontal => Rect {
                        x: area.x + before,
                        width: area.width - before - after,
                        ..area
                    },
                    Orientation::Vertical => Rect {
                        y: area.y + before,
                        height: area.height - before - after,
                        ..area
                    },
                }
            })
            .collect(),
    }
}

fn lay_out(
    container: &Container,
    orientation: Orientation,
    area: Rect,
    inner: InnerGaps,
    padding: i32,
    focus: Option<WindowId>,
    out: &mut Vec<(WindowId, Rect)>,
) {
    let parts = child_areas(container, orientation, area, inner, padding, focus);
    for (child, part) in container.children.iter().zip(parts) {
        match &child.node {
            Node::Window(id) => out.push((*id, part)),
            Node::Container(inner_container) => {
                let next = inner_container
                    .orientation
                    .unwrap_or(orientation.opposite());
                lay_out(inner_container, next, part, inner, padding, focus, out);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(width: i32, height: i32) -> Rect {
        Rect {
            x: 0,
            y: 0,
            width,
            height,
        }
    }

    fn window(id: WindowId, weight: f64) -> Child {
        Child {
            node: Node::Window(id),
            weight,
        }
    }

    #[test]
    fn weighted_splits_fill_the_length_exactly_and_repeatably() {
        let parts = split(1001, 8, &[1.0, 1.0, 1.0]);
        assert_eq!(parts, vec![(0, 328), (336, 329), (673, 328)]);
        assert_eq!(parts, split(1001, 8, &[1.0, 1.0, 1.0]));
        assert_eq!(split(100, 0, &[3.0, 1.0]), vec![(0, 75), (75, 25)]);
        assert!(split(100, 8, &[]).is_empty());
        // A gap wider than a share shrinks instead of overflowing.
        let tiny = split(10, 8, &[1.0, 1.0, 1.0]);
        assert!(tiny.iter().all(|&(_, size)| size >= 0));
        assert!(tiny.last().map(|&(o, s)| o + s).unwrap() <= 10);
    }

    #[test]
    fn the_root_uses_the_gap_for_the_displays_orientation() {
        let mut root = Container::default();
        root.insert(1);
        root.insert(2);
        let gaps = InnerGaps {
            horizontal: 10,
            vertical: 20,
        };
        let wide = root.frames(area(1000, 500), gaps, 0, None);
        assert_eq!(
            wide[0].1,
            Rect {
                x: 0,
                y: 0,
                width: 495,
                height: 500
            }
        );
        assert_eq!(
            wide[1].1,
            Rect {
                x: 505,
                y: 0,
                width: 495,
                height: 500
            }
        );
        let tall = root.frames(area(500, 1000), gaps, 0, None);
        assert_eq!(
            tall[1].1,
            Rect {
                x: 0,
                y: 510,
                width: 500,
                height: 490
            }
        );
    }

    #[test]
    fn a_window_goes_back_beside_its_neighbour_in_its_own_group() {
        let mut root = Container::default();
        root.insert(1);
        root.insert(2);
        let mut group = Container {
            orientation: Some(Orientation::Vertical),
            ..Default::default()
        };
        group.insert(3);
        group.insert(4);
        root.children.push(Child {
            node: Node::Container(group),
            weight: 1.0,
        });
        assert!(root.insert_beside(1, 9, true));
        assert_eq!(root.windows(), [1, 9, 2, 3, 4]);
        assert!(root.insert_beside(4, 8, false));
        assert_eq!(root.windows(), [1, 9, 2, 3, 8, 4]);
        let Node::Container(group) = &root.children[3].node else {
            panic!("the group stays a group");
        };
        assert_eq!(group.children.len(), 3);
        assert!(!root.insert_beside(7, 6, true));
        assert_eq!(root.windows().len(), 6);
    }

    #[test]
    fn an_accordion_lays_out_around_the_focused_window() {
        let root = Container {
            mode: Mode::Accordion,
            children: (1..=5).map(|id| window(id, 1.0)).collect(),
            ..Default::default()
        };
        let spans = |focus| {
            root.frames(area(1000, 500), InnerGaps::all(0), 30, focus)
                .into_iter()
                .map(|(_, r)| (r.x, r.x + r.width))
                .collect::<Vec<_>>()
        };
        // Focus on the middle window: its neighbours peek out by 60.
        assert_eq!(
            spans(Some(3)),
            [(0, 970), (0, 940), (30, 970), (60, 1000), (30, 1000)]
        );
        // No focus keeps the plain offsets.
        assert_eq!(
            spans(None),
            [(0, 970), (30, 970), (30, 970), (30, 970), (30, 1000)]
        );
    }

    #[test]
    fn accordions_offset_each_window_by_the_padding() {
        let root = Container {
            mode: Mode::Accordion,
            children: vec![window(1, 1.0), window(2, 1.0), window(3, 1.0)],
            ..Default::default()
        };
        let gaps = InnerGaps {
            horizontal: 8,
            vertical: 12,
        };
        let frames = root.frames(area(1000, 500), gaps, 30, None);
        assert_eq!(
            frames[0].1,
            Rect {
                x: 0,
                y: 0,
                width: 970,
                height: 500
            }
        );
        assert_eq!(
            frames[1].1,
            Rect {
                x: 30,
                y: 0,
                width: 940,
                height: 500
            }
        );
        assert_eq!(
            frames[2].1,
            Rect {
                x: 30,
                y: 0,
                width: 970,
                height: 500
            }
        );
    }

    #[test]
    fn tiles_inside_an_accordion_use_the_gap_for_their_own_axis() {
        let root = Container {
            mode: Mode::Accordion,
            children: vec![
                window(1, 1.0),
                Child {
                    node: Node::Container(Container {
                        children: vec![window(2, 1.0), window(3, 1.0)],
                        ..Default::default()
                    }),
                    weight: 1.0,
                },
            ],
            ..Default::default()
        };
        let gaps = InnerGaps {
            horizontal: 8,
            vertical: 12,
        };

        let wide = root.frames(area(1000, 500), gaps, 30, None);
        assert_eq!(wide[1].1.x, 30);
        assert_eq!(wide[2].1.x, 30);
        assert_eq!(wide[2].1.y - wide[1].1.height, 12);

        let tall = root.frames(area(500, 1000), gaps, 30, None);
        assert_eq!(tall[1].1.y, 30);
        assert_eq!(tall[2].1.y, 30);
        assert_eq!(tall[2].1.x - tall[1].1.width, 8);
    }

    #[test]
    fn normalising_flattens_single_children_and_merges_same_direction_groups() {
        let mut root = Container {
            children: vec![
                window(1, 2.0),
                Child {
                    node: Node::Container(Container {
                        orientation: Some(Orientation::Horizontal),
                        mode: Mode::Tiles,
                        children: vec![window(2, 1.0), window(3, 3.0)],
                    }),
                    weight: 2.0,
                },
                Child {
                    node: Node::Container(Container {
                        orientation: Some(Orientation::Vertical),
                        mode: Mode::Tiles,
                        children: vec![window(4, 1.0)],
                    }),
                    weight: 1.0,
                },
                Child {
                    node: Node::Container(Container::default()),
                    weight: 1.0,
                },
            ],
            ..Default::default()
        };
        root.normalise(Orientation::Horizontal);
        assert_eq!(
            root.children,
            vec![
                window(1, 2.0),
                window(2, 0.5),
                window(3, 1.5),
                window(4, 1.0)
            ]
        );
    }

    #[test]
    fn nested_groups_split_the_other_way_and_removal_collapses_them() {
        let mut root = Container {
            children: vec![
                window(1, 1.0),
                Child {
                    node: Node::Container(Container {
                        orientation: None,
                        mode: Mode::Tiles,
                        children: vec![window(2, 1.0), window(3, 1.0)],
                    }),
                    weight: 1.0,
                },
            ],
            ..Default::default()
        };
        let frames = root.frames(area(1000, 600), InnerGaps::all(0), 0, None);
        assert_eq!(
            frames[1].1,
            Rect {
                x: 500,
                y: 0,
                width: 500,
                height: 300
            }
        );
        assert_eq!(
            frames[2].1,
            Rect {
                x: 500,
                y: 300,
                width: 500,
                height: 300
            }
        );
        assert!(root.remove(3, Orientation::Horizontal));
        assert!(!root.remove(3, Orientation::Horizontal));
        assert_eq!(root.children, vec![window(1, 1.0), window(2, 1.0)]);
        assert_eq!(root.windows(), vec![1, 2]);
    }

    fn nested() -> Container {
        Container {
            orientation: Some(Orientation::Horizontal),
            mode: Mode::Tiles,
            children: vec![
                window(1, 1.0),
                Child {
                    node: Node::Container(Container {
                        orientation: Some(Orientation::Vertical),
                        mode: Mode::Tiles,
                        children: vec![window(2, 1.0), window(3, 1.0)],
                    }),
                    weight: 1.0,
                },
            ],
        }
    }

    fn frames_of(tree: &Container) -> Vec<(WindowId, Rect)> {
        tree.frames(area(1000, 600), InnerGaps::all(0), 0, None)
    }

    fn none(_: WindowId) -> (i32, i32) {
        (0, 0)
    }

    fn resize(
        tree: &mut Container,
        padding: i32,
        id: WindowId,
        from: Rect,
        to: Rect,
        minimum: &dyn Fn(WindowId) -> (i32, i32),
    ) -> bool {
        tree.resize(&Resize {
            area: area(1000, 600),
            inner: InnerGaps::all(0),
            padding,
            id,
            from,
            to,
            minimum,
        })
    }

    #[test]
    fn a_shared_edge_moves_the_weights_of_the_group_owning_it() {
        let mut tree = nested();
        let from = Rect {
            x: 500,
            y: 0,
            width: 500,
            height: 300,
        };
        let to = Rect {
            height: 400,
            ..from
        };
        assert!(resize(&mut tree, 0, 2, from, to, &none));
        let frames = frames_of(&tree);
        assert_eq!(frames[1].1.height, 400);
        assert_eq!(
            frames[2].1,
            Rect {
                x: 500,
                y: 400,
                width: 500,
                height: 200
            }
        );
        assert_eq!(frames[0].1.width, 500);

        let mut tree = nested();
        let to = Rect {
            x: 400,
            width: 600,
            ..from
        };
        assert!(resize(&mut tree, 0, 2, from, to, &none));
        let frames = frames_of(&tree);
        assert_eq!(frames[0].1.width, 400);
        assert_eq!(frames[1].1.x, 400);
        assert_eq!(frames[2].1.x, 400);
    }

    #[test]
    fn a_corner_moves_both_of_its_edges() {
        let mut tree = nested();
        let from = Rect {
            x: 500,
            y: 0,
            width: 500,
            height: 300,
        };
        let to = Rect {
            x: 400,
            y: 0,
            width: 600,
            height: 400,
        };
        assert!(resize(&mut tree, 0, 2, from, to, &none));
        let frames = frames_of(&tree);
        assert_eq!(frames[0].1.width, 400);
        assert_eq!(frames[1].1.height, 400);
    }

    #[test]
    fn outer_edges_and_accordions_change_nothing() {
        let mut tree = nested();
        let from = Rect {
            x: 500,
            y: 0,
            width: 500,
            height: 300,
        };
        let to = Rect {
            x: 500,
            y: 0,
            width: 700,
            height: 300,
        };
        assert!(!resize(&mut tree, 0, 2, from, to, &none));
        assert_eq!(tree, nested());

        let mut accordion = Container {
            orientation: Some(Orientation::Horizontal),
            mode: Mode::Accordion,
            children: vec![window(1, 1.0), window(2, 1.0)],
        };
        let from = Rect {
            x: 0,
            y: 0,
            width: 900,
            height: 600,
        };
        let to = Rect { width: 700, ..from };
        assert!(!resize(&mut accordion, 30, 1, from, to, &none));
    }

    #[test]
    fn a_neighbour_keeps_the_size_its_app_needs() {
        let mut tree = nested();
        let from = Rect {
            x: 500,
            y: 0,
            width: 500,
            height: 300,
        };
        let to = Rect {
            x: 400,
            width: 600,
            ..from
        };
        let minimum = |id: WindowId| if id == 1 { (450, 0) } else { (0, 0) };
        assert!(resize(&mut tree, 0, 2, from, to, &minimum));
        assert_eq!(frames_of(&tree)[0].1.width, 450);
        // Already at its smallest: nothing to give.
        let mut tree = nested();
        let tight = |id: WindowId| if id == 1 { (500, 0) } else { (0, 0) };
        assert!(!resize(&mut tree, 0, 2, from, to, &tight));
    }

    #[test]
    fn every_edge_of_an_accordion_member_tiles_back() {
        // A tile beside a vertical accordion: dragging the accordion's
        // outer edge must not move the split.
        let mut tree = Container {
            orientation: Some(Orientation::Horizontal),
            mode: Mode::Tiles,
            children: vec![
                window(1, 1.0),
                Child {
                    node: Node::Container(Container {
                        orientation: Some(Orientation::Vertical),
                        mode: Mode::Accordion,
                        children: vec![window(2, 1.0), window(3, 1.0)],
                    }),
                    weight: 1.0,
                },
            ],
        };
        let before = tree.clone();
        let from = Rect {
            x: 500,
            y: 0,
            width: 500,
            height: 570,
        };
        let to = Rect {
            x: 400,
            width: 600,
            ..from
        };
        assert!(!resize(&mut tree, 30, 2, from, to, &none));
        assert_eq!(tree, before);
    }
}
