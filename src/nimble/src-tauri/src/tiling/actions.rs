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
    /// Gives keyboard focus to this display's Workspace bar.
    BarFocus,
    /// Starts or stops keeping the display awake, without editing a layout.
    ToggleDisplayAwake,
    /// Shows Nimble's main window, or hides it when it already has focus.
    ToggleNimble,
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
            "bar-focus" => BarFocus,
            "toggle-display-awake" => ToggleDisplayAwake,
            "toggle-nimble" => ToggleNimble,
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

/// Whether a Workspace command steps through the configured order and accepts
/// `--no-wrap`.
pub fn desk_steps(command: &str) -> bool {
    matches!(desk_verb(command), Some("desk-next" | "desk-previous"))
}

/// A Workspace command, the Workspace it names when it acts on one, and
/// whether step navigation stops at the ends (`--no-wrap`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeskCommand {
    pub command: &'static str,
    pub desk: Option<String>,
    pub no_wrap: bool,
}

impl DeskCommand {
    /// Reads a command and its CLI arguments. Named commands take one
    /// Workspace name; step commands accept an optional `--no-wrap`; other
    /// commands take no arguments.
    pub fn from_args(verb: &str, args: &[&str]) -> Option<Self> {
        let command = desk_verb(verb)?;
        if desk_needs_name(command) {
            let [desk] = args else { return None };
            return Some(Self {
                command,
                desk: Some((*desk).to_owned()),
                no_wrap: false,
            });
        }
        if desk_steps(command) {
            return match args {
                [] => Some(Self {
                    command,
                    desk: None,
                    no_wrap: false,
                }),
                ["--no-wrap"] => Some(Self {
                    command,
                    desk: None,
                    no_wrap: true,
                }),
                _ => None,
            };
        }
        args.is_empty().then_some(Self {
            command,
            desk: None,
            no_wrap: false,
        })
    }

    /// Reads a command and, after a space, the Workspace name or flag it
    /// takes. A command given an unsupported argument, or missing a Workspace
    /// name, is not read.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let (verb, rest) = match text.split_once(char::is_whitespace) {
            Some((verb, rest)) => (verb, Some(rest.trim()).filter(|s| !s.is_empty())),
            None => (text, None),
        };
        match rest {
            Some(arg) => Self::from_args(verb, &[arg]),
            None => Self::from_args(verb, &[]),
        }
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
    /// In an accordion, the windows overlap, so direction follows the
    /// group's order along its axis, as in AeroSpace: the window before or
    /// after this one. None at either end or across the axis, where the
    /// spatial search applies.
    fn accordion_sibling(
        &mut self,
        id: WindowId,
        dir: Direction,
        inherited: Orientation,
    ) -> Option<WindowId> {
        let (parent, index, axis) = self.parent_of(id, inherited)?;
        if parent.mode != Mode::Accordion {
            return None;
        }
        let forward = match (axis, dir) {
            (Orientation::Horizontal, Direction::Right)
            | (Orientation::Vertical, Direction::Down) => true,
            (Orientation::Horizontal, Direction::Left) | (Orientation::Vertical, Direction::Up) => {
                false
            }
            _ => return None,
        };
        let sibling = if forward {
            parent.children.get(index + 1)?
        } else {
            parent.children.get(index.checked_sub(1)?)?
        };
        match &sibling.node {
            Node::Window(other) => Some(*other),
            Node::Container(group) => {
                let windows = group.windows();
                if forward {
                    windows.first().copied()
                } else {
                    windows.last().copied()
                }
            }
        }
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
        let frames = self.frames(area, gap, padding, Some(id));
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
                let other = self
                    .accordion_sibling(id, dir, orientation)
                    .or_else(|| neighbour(&frames, id, dir))
                    .ok_or("No tiled window in that direction.")?;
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
    fn accordion_directions_follow_its_order_not_its_overlapping_frames() {
        let mut tree = Container {
            mode: Mode::Accordion,
            ..Default::default()
        };
        for id in 1..=4 {
            tree.insert(id);
        }
        // Frames overlap almost entirely, so centres alone would skip 3.
        assert_eq!(
            tree.edit(Focus(Direction::Left), 4, AREA, NO_GAPS, 30),
            Ok(Some(3))
        );
        assert_eq!(
            tree.edit(Focus(Direction::Right), 2, AREA, NO_GAPS, 30),
            Ok(Some(3))
        );
        assert!(
            tree.edit(Focus(Direction::Left), 1, AREA, NO_GAPS, 30)
                .is_err()
        );
        tree.edit(Move(Direction::Left), 4, AREA, NO_GAPS, 30)
            .unwrap();
        assert_eq!(tree.windows(), vec![1, 2, 4, 3]);
    }

    #[test]
    fn desk_commands_take_a_desk_name_only_when_they_need_one() {
        let parse = DeskCommand::parse;
        assert_eq!(
            parse("desk-switch 1"),
            Some(DeskCommand {
                command: "desk-switch",
                desk: Some("1".into()),
                no_wrap: false,
            })
        );
        assert_eq!(
            parse(" desk-send-and-follow  My Desk ").unwrap().desk,
            Some("My Desk".into())
        );
        assert_eq!(parse("desk-back").unwrap().desk, None);
        assert_eq!(parse("desk-switch\t1").unwrap().desk, Some("1".into()));
        assert_eq!(
            parse("desk-next --no-wrap"),
            Some(DeskCommand {
                command: "desk-next",
                desk: None,
                no_wrap: true,
            })
        );
        assert_eq!(
            parse(" desk-previous\t--no-wrap "),
            Some(DeskCommand {
                command: "desk-previous",
                desk: None,
                no_wrap: true,
            })
        );
        assert_eq!(
            DeskCommand::from_args("desk-next", &[]),
            Some(DeskCommand {
                command: "desk-next",
                desk: None,
                no_wrap: false,
            })
        );
        assert_eq!(
            DeskCommand::from_args("desk-previous", &["--no-wrap"]),
            Some(DeskCommand {
                command: "desk-previous",
                desk: None,
                no_wrap: true,
            })
        );
        assert_eq!(
            parse("workspace-next --no-wrap"),
            Some(DeskCommand {
                command: "desk-next",
                desk: None,
                no_wrap: true,
            })
        );
        assert_eq!(
            parse(" workspace-previous\t--no-wrap "),
            Some(DeskCommand {
                command: "desk-previous",
                desk: None,
                no_wrap: true,
            })
        );
        assert_eq!(
            DeskCommand::from_args("workspace-next", &[]),
            Some(DeskCommand {
                command: "desk-next",
                desk: None,
                no_wrap: false,
            })
        );
        assert_eq!(
            DeskCommand::from_args("workspace-previous", &["--no-wrap"]),
            Some(DeskCommand {
                command: "desk-previous",
                desk: None,
                no_wrap: true,
            })
        );
        assert!(desk_steps("workspace-next"));
        assert!(desk_steps("workspace-previous"));
        assert!(!desk_steps("workspace-back"));
        for command in DESK_COMMANDS {
            let workspace_spelling =
                format!("workspace-{}", command.strip_prefix("desk-").unwrap());
            for spelling in [command, workspace_spelling.as_str()] {
                let name = desk_needs_name(spelling);
                let steps = desk_steps(spelling);
                assert_eq!(parse(spelling).is_some(), !name, "{spelling}");
                assert_eq!(
                    parse(&format!("{spelling} 2")).is_some(),
                    name,
                    "{spelling}"
                );
                assert_eq!(
                    parse(&format!("{spelling} --no-wrap")).is_some(),
                    name || steps,
                    "{spelling}"
                );
                assert_eq!(
                    DeskCommand::from_args(spelling, &["--no-wrap"]).is_some(),
                    name || steps,
                    "{spelling}"
                );
                if let Some(parsed) = parse(&format!("{spelling} --no-wrap")) {
                    assert_eq!(parsed.command, command, "{spelling}");
                    assert_eq!(parsed.no_wrap, steps, "{spelling}");
                }
            }
        }
        for bad in [
            "desk-switch ",
            "workspace-switch ",
            "desk-jump 1",
            "workspace-jump 1",
            "desk-next --wrap",
            "workspace-next --wrap",
            "desk-previous --wrap",
            "workspace-previous --wrap",
            "desk-next --NO-WRAP",
            "workspace-next --NO-WRAP",
            "desk-next --no-wrap --no-wrap",
            "workspace-next --no-wrap --no-wrap",
            "desk-previous --no-wrap 1",
            "workspace-previous --no-wrap 1",
            "desk-back --no-wrap",
            "workspace-back --no-wrap",
        ] {
            assert_eq!(parse(bad), None, "{bad}");
        }
        assert_eq!(
            DeskCommand::from_args("workspace-next", &["--no-wrap", "--no-wrap"]),
            None
        );
        assert_eq!(
            DeskCommand::from_args("workspace-switch", &["1", "--no-wrap"]),
            None
        );
        assert_eq!(
            DeskCommand::from_args("desk-next", &["--no-wrap", "--no-wrap"]),
            None
        );
        assert_eq!(
            DeskCommand::from_args("desk-switch", &["1", "--no-wrap"]),
            None
        );
        assert_eq!(Action::parse("desk-switch 1"), None);
    }

    #[test]
    fn bar_focus_is_a_command_without_arguments() {
        assert_eq!(Action::parse("bar-focus"), Some(BarFocus));
        assert_eq!(Action::parse("bar-focus left"), None);
    }

    #[test]
    fn display_awake_is_a_command_without_arguments_and_never_edits_the_tree() {
        assert_eq!(
            Action::parse("toggle-display-awake"),
            Some(ToggleDisplayAwake)
        );
        assert_eq!(Action::parse("toggle-display-awake off"), None);
        assert!(
            tree()
                .edit(ToggleDisplayAwake, 1, AREA, NO_GAPS, 0)
                .is_err()
        );
    }

    #[test]
    fn toggle_nimble_is_a_command_without_arguments_and_never_edits_the_tree() {
        assert_eq!(Action::parse("toggle-nimble"), Some(ToggleNimble));
        assert_eq!(Action::parse("toggle-nimble now"), None);
        assert!(tree().edit(ToggleNimble, 1, AREA, NO_GAPS, 0).is_err());
    }

    #[test]
    fn bar_focus_does_not_edit_the_tree() {
        assert!(tree().edit(BarFocus, 1, AREA, NO_GAPS, 0).is_err());
    }

    #[test]
    fn resize_transfers_fifty_points_and_balance_restores_equal_shares() {
        let mut tree = tree();
        tree.edit(Grow, 1, AREA, NO_GAPS, 0).unwrap();
        let widths = |tree: &Container| {
            tree.frames(AREA, NO_GAPS, 0, None)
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
