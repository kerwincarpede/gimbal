//! Journals isolated desk moves before touching AX, and replays only windows
//! that can still be identified independently of the old manager session.

use super::{DeskView, Desktop, Move, Observed, Rect, Screen, WindowId, screen_for};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// A unique AX identifier and window server number within one surviving app.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Identity {
    pub pid: i32,
    pub started: (u64, u64),
    pub bundle_id: String,
    pub identifier: String,
    pub number: u32,
}

/// A complete native display sample in the same desktop points as AX.
pub type Topology = Vec<(u32, Rect)>;

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Entry {
    identity: Identity,
    desk: String,
    display: String,
    original: Rect,
    original_area: Rect,
    activation: Rect,
    parked: Rect,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Transition {
    identity: Identity,
    before: Rect,
    after: Rect,
}

#[derive(Default, Serialize, Deserialize)]
struct Journal {
    entries: Vec<Entry>,
    pending: Vec<Transition>,
}

#[derive(Default)]
pub(crate) struct Isolation {
    path: Option<PathBuf>,
    journal: Journal,
    load_error: Option<String>,
    parked: BTreeMap<WindowId, Entry>,
    topology: Option<Topology>,
    pending: bool,
    declined: Option<String>,
    used: bool,
}

#[cfg(any(test, target_os = "macos"))]
fn read(path: &Path) -> Result<Journal, String> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Journal::default()),
        Err(error) => return Err(error.to_string()),
    };
    let (version, journal) =
        serde_json::from_slice::<(u8, Journal)>(&bytes).map_err(|error| error.to_string())?;
    if version != 1 {
        return Err("Unknown desk recovery journal version.".into());
    }
    let valid_frame = |frame: Rect| {
        frame.width > 0
            && frame.height > 0
            && frame.x.checked_add(frame.width).is_some()
            && frame.y.checked_add(frame.height).is_some()
    };
    let mut identities = BTreeSet::new();
    let entries_valid = journal.entries.iter().all(|entry| {
        let id = &entry.identity;
        id.pid > 0
            && id.number > 0
            && !id.bundle_id.is_empty()
            && !id.identifier.is_empty()
            && !entry.display.is_empty()
            && valid_frame(entry.original)
            && valid_frame(entry.activation)
            && valid_frame(entry.original_area)
            && valid_frame(entry.parked)
            && identities.insert(id)
    });
    if !entries_valid
        || !journal.pending.iter().all(|change| {
            identities.contains(&change.identity)
                && valid_frame(change.before)
                && valid_frame(change.after)
        })
    {
        return Err("The desk recovery journal is invalid.".into());
    }
    Ok(journal)
}

fn save(path: &Path, journal: &Journal) -> Result<(), String> {
    let bytes = serde_json::to_vec(&(1, journal)).map_err(|error| error.to_string())?;
    crate::runtime::config::write_atomic(path, &bytes).map_err(|error| error.to_string())?;
    // Persist the renamed entry, so a power loss cannot leave a move without
    // the journal that describes how to undo it.
    if let Some(folder) = path.parent() {
        std::fs::File::open(folder)
            .and_then(|directory| directory.sync_all())
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

/// A QA build accepts only its explicitly supplied native display snapshot.
/// A release build has no admitted arrangement until real hardware passes QA.
pub(crate) fn verified(topology: &Topology, screens: &[Screen]) -> bool {
    if !cfg!(all(debug_assertions, target_os = "macos"))
        || topology.is_empty()
        || topology.len() != screens.len()
        || !screens.iter().all(|screen| {
            topology
                .iter()
                .any(|(_, bounds)| fits(screen.work_area, *bounds))
        })
    {
        return false;
    }
    let fingerprint = topology
        .iter()
        .map(|(id, r)| format!("{id}:{},{},{},{}", r.x, r.y, r.width, r.height))
        .collect::<Vec<_>>()
        .join(";");
    option_env!("NIMBLE_QA_DESK_TOPOLOGY") == Some(fingerprint.as_str())
}

fn fits(frame: Rect, bounds: Rect) -> bool {
    frame.width > 0
        && frame.height > 0
        && frame.x >= bounds.x
        && frame.y >= bounds.y
        && i64::from(frame.x) + i64::from(frame.width)
            <= i64::from(bounds.x) + i64::from(bounds.width)
        && i64::from(frame.y) + i64::from(frame.height)
            <= i64::from(bounds.y) + i64::from(bounds.height)
}

fn offscreen(frame: Rect, topology: &Topology) -> bool {
    topology.iter().all(|(_, bounds)| {
        i64::from(frame.x) + i64::from(frame.width) <= i64::from(bounds.x)
            || i64::from(bounds.x) + i64::from(bounds.width) <= i64::from(frame.x)
            || i64::from(frame.y) + i64::from(frame.height) <= i64::from(bounds.y)
            || i64::from(bounds.y) + i64::from(bounds.height) <= i64::from(frame.y)
    })
}

fn parking_frame(frame: Rect, topology: &Topology) -> Option<Rect> {
    let left = topology.iter().map(|(_, bounds)| bounds.x).min()?;
    let x = left.checked_sub(frame.width)?.checked_sub(64)?;
    Some(Rect { x, ..frame }).filter(|parked| offscreen(*parked, topology))
}

fn restore_frame(entry: &Entry, screens: &[Screen]) -> Result<Rect, String> {
    if screens.is_empty() {
        return Err("No display is available for desk recovery.".into());
    }
    if let Some(screen) = screens.iter().find(|screen| screen.id == entry.display)
        && (screen.work_area == entry.original_area || fits(entry.original, screen.work_area))
    {
        return Ok(entry.original);
    }
    let area = screens
        .iter()
        .find(|screen| screen.id == entry.display)
        .unwrap_or_else(|| screen_for(screens, entry.original))
        .work_area;
    let width = entry.original.width.min(area.width);
    let height = entry.original.height.min(area.height);
    Ok(Rect {
        x: entry.original.x.clamp(area.x, area.x + area.width - width),
        y: entry
            .original
            .y
            .clamp(area.y, area.y + area.height - height),
        width,
        height,
    })
}

fn move_verified(
    desktop: &mut dyn Desktop,
    change: &Transition,
    frame: Rect,
) -> Result<(), String> {
    let (id, current) = desktop
        .resolve_isolation(&change.identity)?
        .ok_or("The window closed during the desk change.")?;
    if current != frame {
        let placement = desktop.place(&[Move { id, frame }]);
        if desktop.resolve_isolation(&change.identity)? != Some((id, frame)) {
            return Err("A window did not reach its requested frame.".into());
        }
        placement?;
    }
    Ok(())
}

pub(crate) struct Switch<'a> {
    pub topology: Topology,
    pub screens: &'a [Screen],
    pub view: &'a DeskView,
    pub windows: &'a [Observed],
    pub display: &'a str,
    pub transfers: &'a [Move],
}

impl Isolation {
    #[cfg(any(test, target_os = "macos"))]
    pub(crate) fn open(path: Result<PathBuf, String>) -> Self {
        match path.and_then(|path| read(&path).map(|journal| (path, journal))) {
            Ok((path, journal)) => {
                let pending = !journal.entries.is_empty() || !journal.pending.is_empty();
                Self {
                    path: Some(path),
                    pending,
                    used: pending,
                    journal,
                    ..Self::default()
                }
            }
            Err(error) => Self {
                load_error: Some(error),
                pending: true,
                ..Self::default()
            },
        }
    }

    pub(crate) fn has_entries(&self) -> bool {
        self.pending || !self.parked.is_empty()
    }

    pub(crate) fn needs_recovery(&self) -> bool {
        self.pending
    }

    pub(crate) fn used(&self) -> bool {
        self.used
    }

    pub(crate) fn parked_ids(&self) -> BTreeSet<WindowId> {
        self.parked.keys().copied().collect()
    }

    pub(crate) fn parked_frame(&self, id: WindowId) -> Option<Rect> {
        self.parked.get(&id).map(|entry| entry.activation)
    }

    pub(crate) fn parked_geometry(&self, id: WindowId) -> Option<(Rect, Rect)> {
        self.parked
            .get(&id)
            .map(|entry| (entry.activation, entry.parked))
    }

    pub(crate) fn declined(&self) -> Option<&str> {
        self.declined.as_deref()
    }

    pub(crate) fn admitted(&self, topology: &Topology, screens: &[Screen]) -> bool {
        self.path.is_some()
            && !self.pending
            && self.declined.is_none()
            && verified(topology, screens)
    }

    pub(crate) fn decline(&mut self, error: String) {
        self.declined = Some(error);
        self.require_recovery();
    }

    pub(crate) fn reset_gate(&mut self) {
        self.declined = None;
        self.require_recovery();
    }

    pub(crate) fn require_recovery(&mut self) {
        self.pending |= self.has_entries();
    }

    pub(crate) fn check_topology(&mut self, actual: Option<&Topology>) {
        if self
            .topology
            .as_ref()
            .is_some_and(|topology| Some(topology) != actual)
        {
            self.reset_gate();
            self.topology = None;
        }
    }

    pub(crate) fn switch(
        &mut self,
        desktop: &mut dyn Desktop,
        request: Switch<'_>,
    ) -> Result<(), String> {
        let Switch {
            topology,
            screens,
            view,
            windows,
            display,
            transfers,
        } = request;
        let path = self
            .path
            .as_ref()
            .ok_or("Desk recovery storage is unavailable.")?;
        let mut next = self.parked.clone();
        let mut changes = Vec::new();
        // Include entries missing from the current AX observation. Hidden,
        // protected and ambiguous windows must never be written using stale IDs.
        for (&id, entry) in &self.parked {
            let Some(desk) = view.members.get(&id) else {
                continue;
            };
            let Some(destination) = view.displays.get(desk) else {
                continue;
            };
            if destination != display || view.selected.get(destination) != Some(desk) {
                continue;
            }
            if let Some((_, before)) = desktop.resolve_isolation(&entry.identity)? {
                if before != entry.parked || !offscreen(before, &topology) {
                    return Err("A parked window no longer has its parked frame.".into());
                }
                changes.push(Transition {
                    identity: entry.identity.clone(),
                    before,
                    after: entry.activation,
                });
            }
            next.remove(&id);
        }
        if !desktop.fresh_isolation_snapshot() {
            return Err("The desk's Accessibility sample is incomplete.".into());
        }
        let stale = desktop.stale();
        let mut new_entries = Vec::new();
        for window in windows {
            if self.parked.contains_key(&window.id) {
                continue;
            }
            let Some(desk) = view.members.get(&window.id) else {
                continue;
            };
            let Some(destination) = view.displays.get(desk) else {
                continue;
            };
            let screen = screen_for(screens, window.frame);
            let transfer = transfers.iter().find(|movement| movement.id == window.id);
            if destination != display || (screen.id != display && transfer.is_none()) {
                continue;
            }
            let visible = view.selected.get(destination) == Some(desk);
            if visible && transfer.is_none() {
                continue;
            }
            if stale.contains(&window.id) {
                return Err("A desk window did not provide fresh Accessibility data.".into());
            }
            let identity = desktop.isolation_identity(window.id)?;
            let (id, before) = desktop
                .resolve_isolation(&identity)?
                .ok_or("A desk window closed.")?;
            if id != window.id || before != window.frame || offscreen(before, &topology) {
                return Err("A desk window changed during preflight.".into());
            }
            let after = if visible {
                transfer
                    .expect("visible unchanged windows were skipped")
                    .frame
            } else {
                parking_frame(before, &topology).ok_or("No safe frame is available for parking.")?
            };
            let entry = Entry {
                identity: identity.clone(),
                desk: desk.clone(),
                display: screen.id.clone(),
                original: before,
                original_area: screen.work_area,
                activation: transfer.map_or(before, |movement| movement.frame),
                parked: after,
            };
            new_entries.push(entry.clone());
            if !visible {
                next.insert(id, entry);
            }
            changes.push(Transition {
                identity,
                before,
                after,
            });
        }
        let now = desktop.isolation_topology()?;
        if now != topology {
            return Err("The display arrangement changed during desk preflight.".into());
        }
        if changes.is_empty() && next.len() == self.parked.len() {
            self.topology = Some(topology);
            return Ok(());
        }
        let in_progress = Journal {
            entries: self.parked.values().cloned().chain(new_entries).collect(),
            pending: changes.clone(),
        };
        save(path, &in_progress)?;
        self.used = true;
        let committed = Journal {
            entries: next.values().cloned().collect(),
            pending: Vec::new(),
        };
        let mut attempted = Vec::new();
        let result = (|| {
            for change in &changes {
                if desktop
                    .resolve_isolation(&change.identity)?
                    .map(|(_, frame)| frame)
                    != Some(change.before)
                {
                    return Err("A desk window changed before it could be moved.".into());
                }
                attempted.push(change);
                move_verified(desktop, change, change.after)?;
            }
            if desktop.isolation_topology()? != topology {
                return Err("The display arrangement changed during the desk move.".into());
            }
            save(path, &committed)
        })();
        if let Err(error) = result {
            let mut undone = true;
            for change in attempted.into_iter().rev() {
                undone &= move_verified(desktop, change, change.before).is_ok();
            }
            if !undone || save(path, &self.journal).is_err() {
                self.journal = in_progress;
                self.pending = true;
                return Err(format!("{error} Desk recovery is pending."));
            }
            self.require_recovery();
            return Err(error);
        }
        self.journal = committed;
        self.parked = next;
        self.topology = Some(topology);
        Ok(())
    }

    pub(crate) fn recover(
        &mut self,
        desktop: &mut dyn Desktop,
        screens: &[Screen],
    ) -> Result<(), String> {
        if !self.has_entries() {
            return Ok(());
        }
        if let Some(error) = &self.load_error {
            return Err(format!("Could not read the desk recovery journal: {error}"));
        }
        self.pending = true;
        let mut unresolved = Vec::new();
        for entry in &self.journal.entries {
            let returned = match desktop.resolve_isolation(&entry.identity) {
                Ok(None) => true,
                Ok(Some((_, before))) => restore_frame(entry, screens).is_ok_and(|after| {
                    let change = Transition {
                        identity: entry.identity.clone(),
                        before,
                        after,
                    };
                    move_verified(desktop, &change, after).is_ok()
                }),
                Err(_) => false,
            };
            if !returned {
                unresolved.push(entry.clone());
            }
        }
        let remaining =
            "Some desk windows still need to be restored. Choose Bring all windows back to retry.";
        if !unresolved.is_empty() && unresolved.len() == self.journal.entries.len() {
            return Err(remaining.into());
        }
        let journal = Journal {
            entries: unresolved,
            pending: Vec::new(),
        };
        let path = self
            .path
            .as_ref()
            .ok_or("Desk recovery storage is unavailable.")?;
        save(path, &journal)?;
        self.pending = !journal.entries.is_empty();
        self.journal = journal;
        self.parked.clear();
        if self.pending {
            Err(remaining.into())
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: i32, y: i32, width: i32, height: i32) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    fn screen(id: &str, area: Rect, primary: bool) -> Screen {
        Screen {
            id: id.into(),
            name: id.into(),
            work_area: area,
            primary,
            built_in: primary,
            app_kit_screen_index: None,
        }
    }

    fn identity(id: WindowId) -> Identity {
        Identity {
            pid: 123,
            started: (12, 34),
            bundle_id: "org.nimble.Test".into(),
            identifier: format!("control-{id}"),
            number: id as u32,
        }
    }

    fn window(id: WindowId, x: i32, y: i32) -> Observed {
        Observed {
            id,
            bundle_id: None,
            app_name: "Fixture".into(),
            frame: rect(x, y, 90, 80),
        }
    }

    #[derive(Default)]
    struct Fake {
        frames: BTreeMap<WindowId, Rect>,
        topology: Topology,
        written: Vec<Move>,
        unavailable: BTreeSet<WindowId>,
        stale: BTreeSet<WindowId>,
        clamp: Option<WindowId>,
        reject_undo: Option<WindowId>,
        permission_lost: bool,
        journal_path: Option<PathBuf>,
    }

    impl Desktop for Fake {
        fn windows(&mut self) -> Result<Vec<Observed>, String> {
            unreachable!("The transaction only uses a supplied observation and live identity reads")
        }

        fn apply(&mut self, moves: &[Move]) {
            for &movement in moves {
                if let Some(path) = &self.journal_path {
                    let disk = read(path).unwrap();
                    assert!(!disk.entries.is_empty());
                }
                self.written.push(movement);
                let mut frame = movement.frame;
                if frame.x < 0 && self.clamp == Some(movement.id) {
                    frame.x = -50;
                }
                if frame.x >= 0 && self.reject_undo == Some(movement.id) {
                    continue;
                }
                self.frames.insert(movement.id, frame);
            }
        }

        fn isolation_topology(&self) -> Result<Topology, String> {
            Ok(self.topology.clone())
        }

        fn stale(&self) -> BTreeSet<WindowId> {
            self.stale.clone()
        }

        fn isolation_identity(&self, id: WindowId) -> Result<Identity, String> {
            Ok(identity(id))
        }

        fn resolve_isolation(
            &mut self,
            key: &Identity,
        ) -> Result<Option<(WindowId, Rect)>, String> {
            let id = u64::from(key.number);
            if self.permission_lost || self.unavailable.contains(&id) {
                return Err("Protected, stale or ambiguous identity.".into());
            }
            Ok((key == &identity(id))
                .then(|| self.frames.get(&id).map(|&frame| (id, frame)))
                .flatten())
        }
    }

    fn view() -> DeskView {
        DeskView {
            members: [(1, "1".into()), (2, "1".into()), (3, "6".into())].into(),
            displays: [
                ("1".into(), "A".into()),
                ("2".into(), "A".into()),
                ("6".into(), "B".into()),
            ]
            .into(),
            selected: [("A".into(), "2".into()), ("B".into(), "6".into())].into(),
        }
    }

    fn window_setup() -> (Fake, Vec<Observed>, Vec<Screen>) {
        let windows = vec![
            window(1, 20, 20),
            window(2, 140, 20),
            window(3, -200, 70),
            window(4, 500, 20),
        ];
        let screens = vec![
            screen("A", rect(0, 20, 1000, 600), true),
            screen("B", rect(-300, 50, 300, 500), false),
        ];
        let topology = vec![(1, rect(0, 0, 1000, 640)), (2, rect(-300, 0, 300, 550))];
        let fake = Fake {
            topology,
            frames: windows
                .iter()
                .map(|window| (window.id, window.frame))
                .collect(),
            ..Fake::default()
        };
        (fake, windows, screens)
    }

    fn switch(
        isolation: &mut Isolation,
        fake: &mut Fake,
        windows: &[Observed],
        screens: &[Screen],
        view: &DeskView,
    ) -> Result<(), String> {
        isolation.switch(
            fake,
            Switch {
                topology: vec![(1, rect(0, 0, 1000, 640)), (2, rect(-300, 0, 300, 550))],
                screens,
                view,
                windows,
                display: "A",
                transfers: &[],
            },
        )
    }

    #[test]
    fn parks_only_this_displays_inactive_members_and_reads_back_on_switch() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("recovery.json");
        let mut isolation = Isolation::open(Ok(path.clone()));
        let (mut fake, windows, screens) = window_setup();
        fake.journal_path = Some(path.clone());
        let mut view = view();
        switch(&mut isolation, &mut fake, &windows, &screens, &view).unwrap();
        assert!(offscreen(fake.frames[&1], &fake.topology));
        assert!(offscreen(fake.frames[&2], &fake.topology));
        assert_eq!(fake.frames[&3], windows[2].frame);
        assert_eq!(fake.frames[&4], windows[3].frame);
        let bytes = std::fs::read_to_string(&path).unwrap();
        assert!(!bytes.contains("Fixture"));
        assert!(read(&path).unwrap().pending.is_empty());
        assert_eq!(isolation.parked_ids(), [1, 2].into());
        view.selected.insert("A".into(), "1".into());
        switch(&mut isolation, &mut fake, &windows, &screens, &view).unwrap();
        assert_eq!(fake.frames[&1], windows[0].frame);
        assert_eq!(fake.frames[&2], windows[1].frame);
        assert!(!isolation.has_entries());
    }

    #[test]
    fn stale_or_ambiguous_identity_aborts_before_first_write() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("recovery.json");
        let mut isolation = Isolation::open(Ok(path.clone()));
        let (mut fake, windows, screens) = window_setup();
        fake.stale.insert(2);
        let error = switch(&mut isolation, &mut fake, &windows, &screens, &view()).unwrap_err();
        assert!(error.contains("fresh Accessibility"));
        fake.stale.clear();
        fake.unavailable.insert(2);
        let error = switch(&mut isolation, &mut fake, &windows, &screens, &view()).unwrap_err();
        assert!(error.contains("ambiguous identity"));
        assert!(fake.written.is_empty());
        assert!(!path.exists());
    }

    #[test]
    fn clamping_rolls_back_including_the_window_that_failed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("recovery.json");
        let mut isolation = Isolation::open(Ok(path.clone()));
        let (mut fake, windows, screens) = window_setup();
        let before = fake.frames.clone();
        fake.clamp = Some(2);
        switch(&mut isolation, &mut fake, &windows, &screens, &view()).unwrap_err();
        assert_eq!(fake.frames, before);
        assert_eq!(
            fake.written
                .iter()
                .map(|movement| movement.id)
                .collect::<Vec<_>>(),
            [1, 2, 2, 1]
        );
        assert!(read(&path).unwrap().entries.is_empty());
        assert!(!isolation.needs_recovery());
    }

    #[test]
    fn crash_replay_waits_for_permission_and_protected_windows() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("recovery.json");
        let mut isolation = Isolation::open(Ok(path.clone()));
        let (mut fake, windows, screens) = window_setup();
        fake.clamp = Some(2);
        fake.reject_undo = Some(1);
        switch(&mut isolation, &mut fake, &windows, &screens, &view()).unwrap_err();
        assert!(isolation.needs_recovery());
        assert_eq!(read(&path).unwrap().pending.len(), 2);
        let mut restarted = Isolation::open(Ok(path.clone()));
        fake.permission_lost = true;
        fake.written.clear();
        restarted.recover(&mut fake, &screens).unwrap_err();
        assert!(fake.written.is_empty());
        assert_eq!(read(&path).unwrap().entries.len(), 2);

        fake.permission_lost = false;
        fake.unavailable.insert(1);
        fake.reject_undo = None;
        restarted.recover(&mut fake, &screens).unwrap_err();
        assert_eq!(read(&path).unwrap().entries.len(), 1);
        assert!(fake.written.is_empty());

        fake.unavailable.clear();
        let smaller = screen("C", rect(900, 20, 60, 60), true);
        restarted.recover(&mut fake, &[smaller]).unwrap();
        assert_eq!(fake.frames[&1], rect(900, 20, 60, 60));
        assert_eq!(fake.frames[&4], windows[3].frame);
        assert!(!restarted.needs_recovery());
    }

    #[test]
    fn display_change_requires_recovery_and_a_gone_app_is_not_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("recovery.json");
        let mut isolation = Isolation::open(Ok(path.clone()));
        let (mut fake, windows, screens) = window_setup();
        switch(&mut isolation, &mut fake, &windows, &screens, &view()).unwrap();
        fake.frames.remove(&1);
        fake.written.clear();
        fake.topology.pop();
        isolation.check_topology(Some(&fake.topology));
        assert!(isolation.needs_recovery());
        isolation.recover(&mut fake, &screens[..1]).unwrap();
        assert_eq!(
            fake.written,
            [Move {
                id: 2,
                frame: windows[1].frame
            }]
        );
        assert!(read(&path).unwrap().entries.is_empty());
    }
}
