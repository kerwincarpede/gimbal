//! Commands shared by CLI and file-configured shortcuts.

use super::tree::{Container, InnerGaps, Mode, Node, Orientation, Rect, WindowId};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Left,
    Down,
    Up,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Focus(Direction),
    Move(Direction),
    Join(Direction),
    Next,
    Previous,
    Grow,
    Shrink,
    Balance,
    Flatten,
    Layout,
    Float,
    Fullscreen,
    CloseOthers,
    Reload,
    Service,
}

impl Action {
    /// Parse the same words whether they came from argv or a shortcut.
    pub fn parse(command: &str) -> Option<Self> {
        use Action::*;
        Some(match command {
            "next" => Next,
            "previous" => Previous,
            "resize grow" => Grow,
            "resize shrink" => Shrink,
            "balance" => Balance,
            "flatten" => Flatten,
            "toggle-layout" => Layout,
            "toggle-float" => Float,
            "toggle-fullscreen" => Fullscreen,
            "close-others" => CloseOthers,
            "reload" => Reload,
            "service" => Service,
            _ => {
                let (verb, dir) = command.split_once(' ')?;
                let dir = match dir {
                    "left" => Direction::Left,
                    "right" => Direction::Right,
                    "up" => Direction::Up,
                    "down" => Direction::Down,
                    _ => return None,
                };
                match verb {
                    "focus" => Focus(dir),
                    "move" => Move(dir),
                    "join" => Join(dir),
                    _ => return None,
                }
            }
        })
    }
}

/// Internal names for the Workspace commands and their v1 CLI spellings.
pub const DESK_COMMANDS: [&str; 7] = [
    "desk-switch",
    "desk-next",
    "desk-previous",
    "desk-back",
    "desk-send",
    "desk-send-and-follow",
    "desk-move-all-then-switch",
];

/// The internal command behind either public CLI spelling.
pub fn desk_verb(verb: &str) -> Option<&'static str> {
    if let Some(suffix) = verb.strip_prefix("workspace-") {
        return DESK_COMMANDS
            .into_iter()
            .find(|command| command.strip_prefix("desk-") == Some(suffix));
    }
    DESK_COMMANDS.into_iter().find(|command| *command == verb)
}

/// Whether a desk command acts on a desk it names, such as `desk-switch 1`.
pub fn desk_needs_name(command: &str) -> bool {
    matches!(
        desk_verb(command),
        Some("desk-switch" | "desk-send" | "desk-send-and-follow" | "desk-move-all-then-switch")
    )
}

/// A desk command and the desk it names, as a shortcut spells it:
/// `desk-switch 1` or `desk-next`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeskCommand {
    pub command: &'static str,
    pub desk: Option<String>,
}

impl DeskCommand {
    /// Reads a command and, after a space, the desk name it needs. A
    /// command given a name it does not take, or missing one, is not read.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let (verb, desk) = match text.split_once(char::is_whitespace) {
            Some((verb, desk)) => (verb, Some(desk.trim().to_owned())),
            None => (text, None),
        };
        let command = desk_verb(verb)?;
        let desk = desk.filter(|d| !d.is_empty());
        (desk_needs_name(command) == desk.is_some()).then_some(Self { command, desk })
    }
}

fn neighbour(frames: &[(WindowId, Rect)], id: WindowId, dir: Direction) -> Option<WindowId> {
    let (_, frame) = frames.iter().find(|(w, _)| *w == id)?;
    let (x, y) = frame.centre();
    frames
        .iter()
        .filter_map(|(other, f)| {
            let (a, b) = f.centre();
            let dx = i64::from(a) - i64::from(x);
            let dy = i64::from(b) - i64::from(y);
            let (forward, side) = match dir {
                Direction::Left => (-dx, dy),
                Direction::Right => (dx, dy),
                Direction::Up => (-dy, dx),
                Direction::Down => (dy, dx),
            };
            (forward > 0).then_some((
                (forward * forward + side * side, side.abs(), *other),
                *other,
            ))
        })
        .min_by_key(|(distance, _)| *distance)
        .map(|(_, id)| id)
}

impl Container {
    fn parent_of(
        &mut self,
        id: WindowId,
        inherited: Orientation,
    ) -> Option<(&mut Container, usize, Orientation)> {
        let orientation = self.orientation.unwrap_or(inherited);
        if let Some(index) = self
            .children
            .iter()
            .position(|c| c.node == Node::Window(id))
        {
            return Some((self, index, orientation));
        }
        self.children
            .iter_mut()
            .find_map(|child| match &mut child.node {
                Node::Window(_) => None,
                Node::Container(c) => c.parent_of(id, orientation.opposite()),
            })
    }
    fn balance(&mut self) {
        for child in &mut self.children {
            child.weight = 1.0;
            if let Node::Container(c) = &mut child.node {
                c.balance();
            }
        }
    }
    /// Apply an edit on one display, returning the window to focus if needed.
    pub(super) fn edit(
        &mut self,
        action: Action,
        id: WindowId,
        area: Rect,
        gap: InnerGaps,
        padding: i32,
    ) -> Result<Option<WindowId>, String> {
        use Action::*;
        let orientation = Orientation::automatic(area);
        let frames = self.frames(area, gap, padding);
        let ids = self.windows();
        let index = ids
            .iter()
            .position(|w| *w == id)
            .ok_or("Focus a tiled window first.")?;
        match action {
            Next | Previous => {
                let next = if action == Next {
                    (index + 1) % ids.len()
                } else {
                    (index + ids.len() - 1) % ids.len()
                };
                return Ok(Some(ids[next]));
            }
            Focus(dir) | Move(dir) | Join(dir) => {
                let other =
                    neighbour(&frames, id, dir).ok_or("No tiled window in that direction.")?;
                match action {
                    Focus(_) => return Ok(Some(other)),
                    Move(_) => {
                        // A temporary leaf value would collide with a real ID. Use a single traversal.
                        fn swap(c: &mut Container, a: WindowId, b: WindowId) {
                            for child in &mut c.children {
                                match &mut child.node {
                                    Node::Window(id) if *id == a => *id = b,
                                    Node::Window(id) if *id == b => *id = a,
                                    Node::Container(c) => swap(c, a, b),
                                    _ => {}
                                }
                            }
                        }
                        swap(self, id, other);
                    }
                    _ => {
                        self.remove(id, orientation);
                        let (parent, pos, axis) = self.parent_of(other, orientation).unwrap();
                        let mut group = Container {
                            orientation: Some(axis.opposite()),
                            ..Default::default()
                        };
                        group.insert(other);
                        group.insert(id);
                        parent.children[pos].node = Node::Container(group);
                    }
                }
            }
            Balance => self.balance(),
            Flatten => {
                self.children.clear();
                for w in ids {
                    self.insert(w);
                }
                self.mode = Mode::Tiles;
            }
            Layout => {
                let (p, _, _) = self.parent_of(id, orientation).unwrap();
                p.mode = match p.mode {
                    Mode::Tiles => Mode::Accordion,
                    Mode::Accordion => Mode::Tiles,
                };
            }
            Grow | Shrink => {
                let (parent, pos, axis) = self.parent_of(id, orientation).unwrap();
                if parent.mode != Mode::Tiles || parent.children.len() < 2 {
                    return Err("Resize needs two adjacent tiles.".into());
                }
                let other = if pos + 1 < parent.children.len() {
                    pos + 1
                } else {
                    pos - 1
                };
                // Tile lengths are proportional to weights inside this container.
                let (_, frame) = frames.iter().find(|(w, _)| *w == id).unwrap();
                let length = match axis {
                    Orientation::Horizontal => frame.width,
                    Orientation::Vertical => frame.height,
                };
                if length <= 0 {
                    return Err("This tile has no space to resize.".into());
                }
                let units = parent.children[pos].weight / f64::from(length);
                let (to, from) = if action == Grow {
                    (pos, other)
                } else {
                    (other, pos)
                };
                let delta = (50.0 * units).min((parent.children[from].weight - units).max(0.0));
                parent.children[from].weight -= delta;
                parent.children[to].weight += delta;
            }
            _ => return Err("This command does not edit the tree.".into()),
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Action::*;
    fn tree() -> Container {
        let mut tree = Container::default();
        for id in 1..=3 {
            tree.insert(id);
        }
        tree
    }
    const NO_GAPS: InnerGaps = InnerGaps::all(0);
    const AREA: Rect = Rect {
        x: 0,
        y: 0,
        width: 900,
        height: 600,
    };
    #[test]
    fn commands_follow_spatial_order_and_traverse_nested_groups() {
        let mut tree = tree();
        assert_eq!(
            tree.edit(Focus(Direction::Right), 1, AREA, NO_GAPS, 0),
            Ok(Some(2))
        );
        assert!(
            tree.edit(Move(Direction::Left), 1, AREA, NO_GAPS, 0)
                .is_err()
        );
        tree.edit(Move(Direction::Left), 2, AREA, NO_GAPS, 0)
            .unwrap();
        assert_eq!(tree.windows(), vec![2, 1, 3]);
        tree.edit(Join(Direction::Left), 3, AREA, NO_GAPS, 0)
            .unwrap();
        assert!(matches!(tree.children[1].node, Node::Container(_)));
        assert_eq!(tree.edit(Next, 3, AREA, NO_GAPS, 0), Ok(Some(2)));
        assert_eq!(tree.edit(Previous, 2, AREA, NO_GAPS, 0), Ok(Some(3)));
        tree.edit(Layout, 1, AREA, NO_GAPS, 0).unwrap();
        assert!(matches!(&tree.children[1].node,Node::Container(c) if c.mode==Mode::Accordion));
        tree.edit(Flatten, 2, AREA, NO_GAPS, 0).unwrap();
        assert_eq!(tree.children.len(), 3);
    }
    #[test]
    fn desk_commands_take_a_desk_name_only_when_they_need_one() {
        let parse = DeskCommand::parse;
        assert_eq!(
            parse("desk-switch 1"),
            Some(DeskCommand {
                command: "desk-switch",
                desk: Some("1".into())
            })
        );
        assert_eq!(
            parse(" desk-send-and-follow  My Desk ").unwrap().desk,
            Some("My Desk".into())
        );
        assert_eq!(parse("desk-back").unwrap().desk, None);
        assert_eq!(parse("desk-switch\t1").unwrap().desk, Some("1".into()));
        for command in DESK_COMMANDS {
            let name = desk_needs_name(command);
            assert_eq!(parse(command).is_some(), !name, "{command}");
            assert_eq!(parse(&format!("{command} 2")).is_some(), name, "{command}");
        }
        assert_eq!(parse("desk-switch "), None);
        assert_eq!(parse("desk-jump 1"), None);
        assert_eq!(Action::parse("desk-switch 1"), None);
    }

    #[test]
    fn resize_transfers_fifty_points_and_balance_restores_equal_shares() {
        let mut tree = tree();
        tree.edit(Grow, 1, AREA, NO_GAPS, 0).unwrap();
        let widths = |tree: &Container| {
            tree.frames(AREA, NO_GAPS, 0)
                .into_iter()
                .map(|(_, r)| r.width)
                .collect::<Vec<_>>()
        };
        assert_eq!(widths(&tree), vec![350, 250, 300]);
        tree.edit(Shrink, 1, AREA, NO_GAPS, 0).unwrap();
        assert_eq!(widths(&tree), vec![300, 300, 300]);
        tree.edit(Grow, 3, AREA, NO_GAPS, 0).unwrap();
        tree.edit(Balance, 3, AREA, NO_GAPS, 0).unwrap();
        assert_eq!(widths(&tree), vec![300, 300, 300]);
    }
}
