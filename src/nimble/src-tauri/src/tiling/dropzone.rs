//! Drop zones: where a window dragged over a tile would go, and how the
//! tree changes when it is dropped. Platform neutral.

use serde::Serialize;

use super::tree::{Child, Container, Mode, Node, Orientation, Rect, WindowId};

/// How much of a tile's width and height, from each edge, counts as that
/// edge. The rest in the middle swaps.
const EDGE_SHARE: f64 = 0.25;

/// A side of a tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Edge {
    Left,
    Right,
    Top,
    Bottom,
}

impl Edge {
    fn axis(self) -> Orientation {
        match self {
            Self::Left | Self::Right => Orientation::Horizontal,
            Self::Top | Self::Bottom => Orientation::Vertical,
        }
    }

    /// Whether the dropped window goes after the target in layout order.
    fn after(self) -> bool {
        matches!(self, Self::Right | Self::Bottom)
    }
}

/// What a drop does: the middle swaps, an edge inserts beside, above or below.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Zone {
    Swap,
    Insert(Edge),
}

/// The tile under the pointer and what dropping there does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hit {
    pub target: WindowId,
    pub zone: Zone,
    /// The part of the tile to light up: all of it to swap, the half on the
    /// edge's side to insert.
    pub rect: Rect,
}

/// The zone of `tile` the point `(x, y)` is in, or `None` outside it.
pub fn zone_in(tile: Rect, x: i32, y: i32) -> Option<Zone> {
    if !tile.contains(x, y) || tile.width <= 0 || tile.height <= 0 {
        return None;
    }
    // Distance from each edge as a share of the tile, so a corner goes to
    // the nearer edge.
    let left = f64::from(x - tile.x) / f64::from(tile.width);
    let right = 1.0 - left;
    let top = f64::from(y - tile.y) / f64::from(tile.height);
    let bottom = 1.0 - top;
    let nearest = [
        (left, Edge::Left),
        (right, Edge::Right),
        (top, Edge::Top),
        (bottom, Edge::Bottom),
    ]
    .into_iter()
    .min_by(|a, b| a.0.total_cmp(&b.0))
    .expect("four edges");
    Some(if nearest.0 < EDGE_SHARE {
        Zone::Insert(nearest.1)
    } else {
        Zone::Swap
    })
}

/// The part of `tile` a zone lights up.
pub fn zone_rect(tile: Rect, zone: Zone) -> Rect {
    let Zone::Insert(edge) = zone else {
        return tile;
    };
    let (half_w, half_h) = (tile.width / 2, tile.height / 2);
    match edge {
        Edge::Left => Rect {
            width: half_w,
            ..tile
        },
        Edge::Right => Rect {
            x: tile.x + tile.width - half_w,
            width: half_w,
            ..tile
        },
        Edge::Top => Rect {
            height: half_h,
            ..tile
        },
        Edge::Bottom => Rect {
            y: tile.y + tile.height - half_h,
            height: half_h,
            ..tile
        },
    }
}

/// The tile under `(x, y)` among `tiles`, never the dragged window's own.
/// Callers list tiled windows only, so floats and excluded windows never match.
pub fn hit(tiles: &[(WindowId, Rect)], dragged: WindowId, x: i32, y: i32) -> Option<Hit> {
    tiles
        .iter()
        .filter(|(id, _)| *id != dragged)
        .find_map(|&(target, tile)| {
            let zone = zone_in(tile, x, y)?;
            Some(Hit {
                target,
                zone,
                rect: zone_rect(tile, zone),
            })
        })
}

/// Swaps the places of two windows that are in the same tree or in two.
/// `first` and `second` are `a`'s tree and `b`'s; they may be one tree.
pub fn swap(first: &mut Container, second: Option<&mut Container>, a: WindowId, b: WindowId) {
    fn replace(c: &mut Container, from: WindowId, to: WindowId) {
        for child in &mut c.children {
            match &mut child.node {
                Node::Window(id) if *id == from => *id = to,
                Node::Container(inner) => replace(inner, from, to),
                _ => {}
            }
        }
    }
    match second {
        None => {
            // One traversal, since a temporary value could collide with a real ID.
            fn both(c: &mut Container, a: WindowId, b: WindowId) {
                for child in &mut c.children {
                    match &mut child.node {
                        Node::Window(id) if *id == a => *id = b,
                        Node::Window(id) if *id == b => *id = a,
                        Node::Container(inner) => both(inner, a, b),
                        _ => {}
                    }
                }
            }
            both(first, a, b);
        }
        Some(second) => {
            replace(first, a, b);
            replace(second, b, a);
        }
    }
}

/// Puts `id` beside `target` on `edge`. Where `target`'s group runs the edge's
/// way, or is an accordion, `id` joins that group in order. Otherwise both go
/// in a new group across it, as `join` makes. `root` is the orientation of
/// the tree's root for its display. False, changing nothing, when `target`
/// isn't in the tree.
pub fn insert(
    tree: &mut Container,
    root: Orientation,
    target: WindowId,
    id: WindowId,
    edge: Edge,
) -> bool {
    let own = tree.orientation.unwrap_or(root);
    place(tree, own, target, id, edge)
}

fn place(c: &mut Container, own: Orientation, target: WindowId, id: WindowId, edge: Edge) -> bool {
    if let Some(pos) = c
        .children
        .iter()
        .position(|child| child.node == Node::Window(target))
    {
        if c.mode == Mode::Accordion || own == edge.axis() {
            let weight =
                c.children.iter().map(|x| x.weight).sum::<f64>() / c.children.len() as f64;
            c.children.insert(
                pos + usize::from(edge.after()),
                Child {
                    node: Node::Window(id),
                    weight,
                },
            );
        } else {
            let mut group = Container {
                orientation: Some(edge.axis()),
                ..Container::default()
            };
            if edge.after() {
                group.insert(target);
                group.insert(id);
            } else {
                group.insert(id);
                group.insert(target);
            }
            c.children[pos].node = Node::Container(group);
        }
        return true;
    }
    c.children.iter_mut().any(|child| match &mut child.node {
        Node::Container(inner) => {
            let inner_own = inner.orientation.unwrap_or(own.opposite());
            inner.orientation = Some(inner_own);
            place(inner, inner_own, target, id, edge)
        }
        Node::Window(_) => false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tile(x: i32) -> Rect {
        Rect {
            x,
            y: 0,
            width: 400,
            height: 400,
        }
    }

    fn tree(ids: &[WindowId]) -> Container {
        let mut tree = Container::default();
        for &id in ids {
            tree.insert(id);
        }
        tree
    }

    #[test]
    fn the_middle_swaps_and_each_edge_inserts() {
        let t = tile(0);
        assert_eq!(zone_in(t, 200, 200), Some(Zone::Swap));
        assert_eq!(zone_in(t, 20, 200), Some(Zone::Insert(Edge::Left)));
        assert_eq!(zone_in(t, 380, 200), Some(Zone::Insert(Edge::Right)));
        assert_eq!(zone_in(t, 200, 10), Some(Zone::Insert(Edge::Top)));
        assert_eq!(zone_in(t, 200, 390), Some(Zone::Insert(Edge::Bottom)));
        // A corner goes to the nearer edge.
        assert_eq!(zone_in(t, 10, 50), Some(Zone::Insert(Edge::Left)));
        assert_eq!(zone_in(t, 50, 10), Some(Zone::Insert(Edge::Top)));
        assert_eq!(zone_in(t, 400, 200), None);
    }

    #[test]
    fn a_zone_lights_up_the_half_it_would_fill() {
        let t = tile(0);
        assert_eq!(zone_rect(t, Zone::Swap), t);
        assert_eq!(
            zone_rect(t, Zone::Insert(Edge::Left)),
            Rect {
                x: 0,
                y: 0,
                width: 200,
                height: 400
            }
        );
        assert_eq!(
            zone_rect(t, Zone::Insert(Edge::Bottom)),
            Rect {
                x: 0,
                y: 200,
                width: 400,
                height: 200
            }
        );
    }

    #[test]
    fn the_dragged_window_s_own_tile_never_matches() {
        let tiles = [(1, tile(0)), (2, tile(400))];
        assert_eq!(hit(&tiles, 1, 100, 200), None);
        let found = hit(&tiles, 1, 600, 200).unwrap();
        assert_eq!((found.target, found.zone), (2, Zone::Swap));
        assert_eq!(hit(&tiles, 1, 900, 200), None);
    }

    #[test]
    fn swapping_exchanges_places_in_one_tree_or_two() {
        let mut one = tree(&[1, 2, 3]);
        swap(&mut one, None, 1, 3);
        assert_eq!(one.windows(), vec![3, 2, 1]);
        let (mut a, mut b) = (tree(&[1, 2]), tree(&[3, 4]));
        swap(&mut a, Some(&mut b), 1, 3);
        assert_eq!((a.windows(), b.windows()), (vec![3, 2], vec![1, 4]));
    }

    #[test]
    fn inserting_along_the_group_adds_a_tile_and_across_it_wraps_both() {
        let mut t = tree(&[1, 2]);
        assert!(insert(&mut t, Orientation::Horizontal, 1, 3, Edge::Right));
        assert_eq!(t.windows(), vec![1, 3, 2]);
        assert!(insert(&mut t, Orientation::Horizontal, 2, 4, Edge::Top));
        assert_eq!(t.windows(), vec![1, 3, 4, 2]);
        let Node::Container(group) = &t.children[2].node else {
            panic!("a new group");
        };
        assert_eq!(group.orientation, Some(Orientation::Vertical));
        // Dropping on the group's own axis joins the group.
        assert!(insert(&mut t, Orientation::Horizontal, 2, 5, Edge::Bottom));
        assert_eq!(t.windows(), vec![1, 3, 4, 2, 5]);
        assert!(!insert(&mut t, Orientation::Horizontal, 9, 6, Edge::Left));
    }

    #[test]
    fn an_accordion_takes_the_window_in_order() {
        let mut t = Container {
            mode: Mode::Accordion,
            ..tree(&[1, 2])
        };
        assert!(insert(&mut t, Orientation::Horizontal, 1, 3, Edge::Top));
        assert_eq!(t.windows(), vec![3, 1, 2]);
    }
}
