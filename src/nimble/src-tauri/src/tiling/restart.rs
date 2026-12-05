use super::isolation::Identity;
use super::tree::{Container, Mode, Node};
use super::{DeskView, Engine, Observed, Screen, Tiler, TilingConfig, Tracked, WindowId};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
#[cfg(any(target_os = "macos", test))]
use std::io::Read;
#[cfg(any(target_os = "macos", test))]
use std::path::Path;
use std::path::PathBuf;

const VERSION: u32 = 1;
const MAX_BYTES: u64 = 4 * 1024 * 1024;
const MAX_INCOMPLETE_SAMPLES: u8 = 2;

#[derive(Deserialize, Serialize)]
struct Window {
    identity: Identity,
    workspace: Option<String>,
    float_override: Option<(bool, bool)>,
}

#[derive(Deserialize, Serialize)]
pub(crate) struct Snapshot {
    version: u32,
    windows: BTreeMap<WindowId, Window>,
    trees: BTreeMap<String, Container>,
    layouts: BTreeMap<String, Mode>,
    fullscreen: BTreeMap<String, WindowId>,
    focus: BTreeMap<String, WindowId>,
    pub(crate) selected: BTreeMap<String, String>,
    pub(crate) current: String,
}

#[derive(Default)]
pub(crate) struct Restart {
    path: Option<PathBuf>,
    pub(crate) pending: Option<Snapshot>,
    incomplete_samples: u8,
}

impl Restart {
    #[cfg(any(target_os = "macos", test))]
    pub(crate) fn open(path: PathBuf) -> Self {
        let pending = read(&path);
        Self {
            path: Some(path),
            pending,
            ..Self::default()
        }
    }

    fn take_when_ready(&mut self, fresh: bool) -> Option<Snapshot> {
        if self.pending.is_some() && !fresh && self.incomplete_samples < MAX_INCOMPLETE_SAMPLES {
            self.incomplete_samples += 1;
            return None;
        }
        self.pending.take()
    }
}

#[cfg(any(target_os = "macos", test))]
fn read(path: &Path) -> Option<Snapshot> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > MAX_BYTES {
        return None;
    }
    let snapshot: Snapshot = serde_json::from_slice(&bytes).ok()?;
    (snapshot.version == VERSION).then_some(snapshot)
}

impl Tiler {
    pub(crate) fn save_restart(
        &self,
        screens: &[Screen],
        desks: DeskView,
        current: &str,
    ) -> Result<(), String> {
        let Some(path) = &self.restart.path else {
            return Ok(());
        };
        let engine = &self.engine;
        let stale = self.desktop.stale();
        let Some(config) = &engine.config else {
            return Ok(());
        };
        let mut windows = BTreeMap::new();
        for id in desks
            .members
            .keys()
            .chain(engine.windows.keys())
            .copied()
            .collect::<BTreeSet<_>>()
        {
            if stale.contains(&id) {
                continue;
            }
            let Ok(identity) = self.desktop.isolation_identity(id) else {
                continue;
            };
            let float_override = engine.float_overrides.get(&id).and_then(|value| {
                let (bundle, name) = engine.apps.get(&id)?;
                Some((config.floats(bundle.as_deref(), name), *value))
            });
            windows.insert(
                id,
                Window {
                    identity,
                    workspace: desks.members.get(&id).cloned(),
                    float_override,
                },
            );
        }
        let snapshot = Snapshot {
            version: VERSION,
            windows,
            trees: engine.trees.clone(),
            layouts: engine
                .trees
                .keys()
                .map(|key| {
                    let mode = engine
                        .tree_layouts
                        .get(key)
                        .copied()
                        .unwrap_or_else(|| engine.layout_for(screens, config, key));
                    (key.clone(), mode)
                })
                .collect(),
            fullscreen: engine.fullscreen.clone(),
            focus: engine.tree_focus.clone(),
            selected: desks.selected,
            current: current.into(),
        };
        let bytes = serde_json::to_vec(&snapshot).map_err(|error| error.to_string())?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err("The saved tiling layout is too large.".into());
        }
        crate::runtime::config::write_atomic(path, &bytes).map_err(|error| error.to_string())
    }

    pub(super) fn restore_restart(
        &mut self,
        screens: &[Screen],
        windows: &[Observed],
        config: &TilingConfig,
    ) -> bool {
        if self.restart.pending.is_none() {
            return true;
        }
        if screens.is_empty() {
            return false;
        }
        let Some(snapshot) = self
            .restart
            .take_when_ready(self.desktop.fresh_isolation_snapshot())
        else {
            return false;
        };
        let mut live = BTreeMap::new();
        let stale = self.desktop.stale();
        for window in windows {
            if !stale.contains(&window.id)
                && let Ok(identity) = self.desktop.isolation_identity(window.id)
            {
                live.entry(identity)
                    .and_modify(|id| *id = None)
                    .or_insert(Some(window));
            }
        }
        snapshot.apply(&mut self.engine, screens, config, live);
        if let Some(path) = &self.restart.path {
            let _ = std::fs::remove_file(path);
        }
        true
    }
}

impl Snapshot {
    fn apply(
        self,
        engine: &mut Engine,
        screens: &[Screen],
        config: &TilingConfig,
        live: BTreeMap<Identity, Option<&Observed>>,
    ) {
        let mut counts = BTreeMap::new();
        for window in self.windows.values() {
            *counts.entry(&window.identity).or_insert(0usize) += 1;
        }
        let mut tiles = BTreeMap::new();
        for (old, saved) in &self.windows {
            if counts[&saved.identity] != 1 {
                continue;
            }
            let Some(Some(window)) = live.get(&saved.identity) else {
                continue;
            };
            if engine.is_overlay(window, config) || engine.is_excluded(window, config) {
                continue;
            }
            if let Some(desk) = saved
                .workspace
                .as_ref()
                .filter(|desk| engine.desks.is_desk(desk))
            {
                engine.reassigned.insert(window.id, desk.clone());
                engine.desks.members.insert(window.id, desk.clone());
            }
            if let Some((rule, value)) = saved.float_override
                && rule == config.floats(window.bundle_id.as_deref(), &window.app_name)
            {
                engine.float_overrides.insert(window.id, value);
            }
            if !engine.is_floating(window, config) {
                tiles.insert(*old, *window);
            }
        }
        engine.config = Some(config.clone());
        for (key, mut tree) in self.trees {
            let desk = engine.desks.is_desk(&key);
            if !desk
                && (!screens.iter().any(|screen| screen.id == key)
                    || engine.desks.selected.contains_key(&key))
            {
                continue;
            }
            remap(&mut tree, &mut |old| {
                let window = *tiles.get(&old)?;
                let member = engine.desks.members.get(&window.id);
                if member.map(String::as_str) != desk.then_some(key.as_str()) {
                    return None;
                }
                tiles.remove(&old);
                let mut tracked = Tracked::new(window.frame);
                tracked.tree = Some(key.clone());
                tracked.member = member.cloned();
                engine.windows.insert(window.id, tracked);
                if self.focus.get(&key) == Some(&old) {
                    engine.tree_focus.insert(key.clone(), window.id);
                }
                if self.fullscreen.get(&key) == Some(&old) {
                    engine.fullscreen.insert(key.clone(), window.id);
                }
                Some(window.id)
            });
            if !tree.children.is_empty() {
                if let Some(mode) = self.layouts.get(&key) {
                    engine.tree_layouts.insert(key.clone(), *mode);
                }
                engine.trees.insert(key, tree);
            }
        }
    }
}

fn remap(tree: &mut Container, resolve: &mut impl FnMut(WindowId) -> Option<WindowId>) {
    tree.children.retain_mut(|child| {
        if !(1e-12..=1e12).contains(&child.weight) {
            return false;
        }
        match &mut child.node {
            Node::Window(id) => {
                if let Some(new) = resolve(*id) {
                    *id = new;
                    true
                } else {
                    false
                }
            }
            Node::Container(inner) => {
                remap(inner, resolve);
                !inner.children.is_empty()
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tiling::{
        Command, Desktop, Move, Rect,
        isolation::IdentityError,
        tree::{Child, Orientation},
    };

    struct Session(Vec<(WindowId, u32, u64)>);

    impl Desktop for Session {
        fn windows(&mut self) -> Result<Vec<Observed>, String> {
            Ok(self
                .0
                .iter()
                .map(|(id, _, _)| Observed {
                    id: *id,
                    bundle_id: Some("app".into()),
                    app_name: "Editor".into(),
                    frame: Rect {
                        x: 20,
                        y: 20,
                        width: 40,
                        height: 40,
                    },
                })
                .collect())
        }

        fn isolation_identity(&self, id: WindowId) -> Result<Identity, IdentityError> {
            let (_, number, started) = self.0.iter().find(|(local, _, _)| *local == id).unwrap();
            Ok(Identity {
                pid: 8,
                started: (*started, 0),
                bundle_id: "app".into(),
                identifier: String::new(),
                number: *number,
            })
        }

        fn apply(&mut self, _: &[Move]) {}
    }

    fn tile(id: WindowId, weight: f64) -> Child {
        Child {
            node: Node::Window(id),
            weight,
        }
    }

    fn display() -> [Screen; 1] {
        [Screen {
            id: "screen".into(),
            name: "Display".into(),
            primary: true,
            built_in: true,
            app_kit_screen_index: None,
            work_area: Rect {
                x: 0,
                y: 0,
                width: 1000,
                height: 900,
            },
        }]
    }

    #[test]
    fn restart_remaps_layouts_but_skips_reused_and_ambiguous_window_identities() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("layout.json");
        let config = TilingConfig::default();
        let screens = display();
        let desks = DeskView {
            displays: [("A".into(), "screen".into()), ("B".into(), "screen".into())].into(),
            selected: [("screen".into(), "A".into())].into(),
            ..Default::default()
        };
        let mut old = Tiler::new(Box::new(Session(vec![
            (1, 10, 100),
            (2, 20, 100),
            (3, 30, 100),
            (4, 40, 100),
            (5, 50, 100),
        ])));
        old.restart = Restart::open(path.clone());
        let mut before = desks.clone();
        before.members = (1..=5).map(|id| (id, "B".to_owned())).collect();
        old.set_desks(before.clone());
        old.run(Command::Tick { active: true }, &screens, &config)
            .unwrap();
        let group = Container {
            mode: Mode::Accordion,
            orientation: Some(Orientation::Horizontal),
            children: vec![tile(4, 2.), tile(3, 1.)],
        };
        old.engine.trees.insert(
            "B".into(),
            Container {
                orientation: Some(Orientation::Vertical),
                mode: Mode::Accordion,
                children: vec![
                    tile(2, 3.),
                    Child {
                        node: Node::Container(group.clone()),
                        weight: 2.,
                    },
                    tile(1, 1.),
                    tile(5, 1.),
                ],
            },
        );
        old.engine.fullscreen.insert("B".into(), 2);
        old.engine.tree_focus.insert("B".into(), 3);
        old.save_restart(&screens, before, "A").unwrap();
        let mut new = Tiler::new(Box::new(Session(vec![
            (1, 30, 100),
            (2, 40, 100),
            (3, 20, 100),
            (4, 10, 101),
            (5, 50, 100),
            (6, 50, 100),
        ])));
        new.restart = Restart::open(path);
        new.set_desks(desks);
        new.run(Command::Tick { active: true }, &screens, &config)
            .unwrap();
        for id in 4..=6 {
            assert_eq!(new.engine.desks.members[&id], "A");
        }
        for id in 1..=3 {
            assert_eq!(new.engine.desks.members[&id], "B");
        }
        let restored = &new.engine.trees["B"];
        assert_eq!(restored.orientation, Some(Orientation::Vertical));
        assert_eq!(restored.mode, Mode::Accordion);
        assert_eq!(new.engine.fullscreen["B"], 3);
        assert_eq!(new.engine.tree_focus["B"], 1);
        assert_eq!(
            restored.children,
            vec![
                tile(3, 3.),
                Child {
                    node: Node::Container(Container {
                        children: vec![tile(2, 2.), tile(1, 1.)],
                        ..group
                    }),
                    weight: 2.
                }
            ]
        );
    }

    #[test]
    fn restore_waits_for_fresh_samples_but_does_not_block_tiling_indefinitely() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("layout.json");
        let desks = DeskView::default();
        let mut old = Tiler::new(Box::new(Session(vec![(1, 10, 100)])));
        old.restart = Restart::open(path.clone());
        old.run(
            Command::Tick { active: true },
            &display(),
            &TilingConfig::default(),
        )
        .unwrap();
        old.save_restart(&display(), desks, "").unwrap();

        let mut restart = Restart::open(path.clone());
        assert!(restart.take_when_ready(false).is_none());
        assert!(restart.take_when_ready(true).is_some());

        let mut restart = Restart::open(path);
        for _ in 0..MAX_INCOMPLETE_SAMPLES {
            assert!(restart.take_when_ready(false).is_none());
        }
        assert!(restart.take_when_ready(false).is_some());
        assert!(restart.pending.is_none());
    }

    #[test]
    fn current_layout_and_float_rules_win_over_outdated_settings() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("layout.json");
        let screens = display();
        let desktop = || Box::new(Session(vec![(1, 10, 100), (2, 20, 100)]));
        let tick = Command::Tick { active: true };
        let mut old = Tiler::new(desktop());
        old.restart = Restart::open(path.clone());
        old.engine.float_overrides.insert(1, true);
        old.run(tick, &screens, &TilingConfig::default()).unwrap();
        old.save_restart(&screens, DeskView::default(), "").unwrap();

        let config = TilingConfig::from_namespace(Some(&serde_json::json!({
            "layout": "accordion",
            "float": [{"bundleId": "app"}]
        })))
        .unwrap();
        let mut new = Tiler::new(desktop());
        new.restart = Restart::open(path.clone());
        new.run(tick, &screens, &config).unwrap();
        assert!(new.engine.float_overrides.is_empty());
        assert!(new.engine.trees.is_empty());

        old.save_restart(&screens, DeskView::default(), "").unwrap();
        let mut new = Tiler::new(desktop());
        new.restart = Restart::open(path);
        new.run(
            tick,
            &screens,
            &TilingConfig {
                float: Vec::new(),
                ..config
            },
        )
        .unwrap();
        assert!(new.engine.float_overrides[&1]);
        assert_eq!(new.engine.trees["screen"].mode, Mode::Accordion);
        assert_eq!(new.engine.trees["screen"].windows(), vec![2]);
    }

    #[test]
    fn invalid_weights_and_duplicate_tree_entries_are_pruned() {
        let mut tree = Container {
            children: vec![
                tile(1, 0.),
                tile(2, f64::INFINITY),
                tile(3, 2.),
                tile(3, 3.),
            ],
            ..Default::default()
        };
        let mut ids = BTreeMap::from([(1, 11), (2, 12), (3, 13)]);
        remap(&mut tree, &mut |id| ids.remove(&id));
        assert_eq!(tree.children, vec![tile(13, 2.)]);
        assert_eq!(ids.len(), 2);
    }

    #[test]
    fn damaged_and_future_layout_files_allow_a_fresh_start() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("layout.json");
        for data in [b"{".as_slice(), br#"{"version":2,"windows":{},"trees":{},"layouts":{},"fullscreen":{},"focus":{},"selected":{},"current":""}"#] {
            std::fs::write(&path,data).unwrap();
            assert!(Restart::open(path.clone()).pending.is_none());
        }
    }
}
