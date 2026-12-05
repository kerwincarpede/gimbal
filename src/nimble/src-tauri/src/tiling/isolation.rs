use super::rules::{PendingExclusionRelease, ReleaseState};
use super::{DeskView, Desktop, Move, Observed, Rect, Screen, WindowId, screen_for};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Identity {
    pub pid: i32,
    pub started: (u64, u64),
    pub bundle_id: String,
    pub identifier: String,
    pub number: u32,
}

#[derive(Debug)]
pub enum IdentityError {
    Window {
        number: Option<u32>,
        reason: &'static str,
    },
    Read(String),
}

impl From<String> for IdentityError {
    fn from(reason: String) -> Self {
        Self::Read(reason)
    }
}

impl From<IdentityError> for String {
    fn from(error: IdentityError) -> Self {
        match error {
            IdentityError::Window { reason, .. } => reason.into(),
            IdentityError::Read(reason) => reason,
        }
    }
}

impl Identity {
    pub(crate) fn refusal(&self, reason: &'static str) -> IdentityError {
        IdentityError::Window {
            number: Some(self.number),
            reason,
        }
    }
}

pub type Topology = Vec<(u32, Rect)>;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ReleaseReport {
    pub released_ids: BTreeSet<WindowId>,
    pub blocked: Vec<PendingExclusionRelease>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Entry {
    identity: Identity,
    #[serde(skip)]
    app_name: String,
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
    skipped: BTreeMap<WindowId, String>,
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
        return Err("Unknown Workspace recovery journal version.".into());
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
    if let Some(folder) = path.parent() {
        std::fs::File::open(folder)
            .and_then(|directory| directory.sync_all())
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

pub(crate) fn admit(topology: &Topology, screens: &[Screen]) -> Result<Option<String>, String> {
    let matched = |screen: &Screen| {
        topology
            .iter()
            .filter(|(_, bounds)| fits(screen.work_area, *bounds))
            .count()
    };
    let usable: Vec<(u32, Rect)> = topology
        .iter()
        .copied()
        .filter(|(_, bounds)| {
            screens
                .iter()
                .filter(|screen| fits(screen.work_area, *bounds))
                .count()
                == 1
        })
        .collect();
    if usable.is_empty() {
        return Err("The display arrangement does not match the screens macOS reports.".into());
    }
    let mut notes = Vec::new();
    let skipped: Vec<&str> = screens
        .iter()
        .filter(|screen| matched(screen) != 1)
        .map(|screen| screen.name.as_str())
        .collect();
    if !skipped.is_empty() {
        notes.push(format!(
            "Skipped {}: a mirrored or inactive display, so its windows stay where they are.",
            skipped.join(" and ")
        ));
    }
    let blocked: Vec<&str> = usable
        .iter()
        .filter(|&&(id, bounds)| !corner_free(bounds, (id, bounds), topology))
        .filter_map(|&(_, bounds)| {
            screens
                .iter()
                .find(|screen| fits(screen.work_area, bounds))
                .map(|screen| screen.name.as_str())
        })
        .collect();
    if !blocked.is_empty() {
        notes.push(format!(
            "Other displays touch both bottom corners of {}, so a sliver of a hidden window may show.",
            blocked.join(" and ")
        ));
    }
    Ok((!notes.is_empty()).then(|| notes.join(" ")))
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

const SLIVER: i64 = 64;

fn intersects(a: Rect, b: Rect) -> bool {
    i64::from(a.x) < i64::from(b.x) + i64::from(b.width)
        && i64::from(b.x) < i64::from(a.x) + i64::from(a.width)
        && i64::from(a.y) < i64::from(b.y) + i64::from(b.height)
        && i64::from(b.y) < i64::from(a.y) + i64::from(a.height)
}

fn clear_of_others(frame: Rect, display: u32, topology: &Topology) -> bool {
    topology
        .iter()
        .all(|&(id, bounds)| id == display || !intersects(frame, bounds))
}

fn blocked_area(frame: Rect, display: u32, topology: &Topology) -> i64 {
    topology
        .iter()
        .filter(|&&(id, _)| id != display)
        .map(|&(_, bounds)| {
            let wide = (i64::from(frame.x) + i64::from(frame.width))
                .min(i64::from(bounds.x) + i64::from(bounds.width))
                - i64::from(frame.x).max(i64::from(bounds.x));
            let high = (i64::from(frame.y) + i64::from(frame.height))
                .min(i64::from(bounds.y) + i64::from(bounds.height))
                - i64::from(frame.y).max(i64::from(bounds.y));
            wide.max(0) * high.max(0)
        })
        .sum()
}

fn corner_frames(frame: Rect, bounds: Rect) -> Vec<Rect> {
    let Some(y) = bounds
        .y
        .checked_add(bounds.height)
        .and_then(|y| y.checked_sub(1))
    else {
        return Vec::new();
    };
    let right = bounds
        .x
        .checked_add(bounds.width)
        .and_then(|x| x.checked_sub(1));
    let left = bounds
        .x
        .checked_sub(frame.width)
        .and_then(|x| x.checked_add(1));
    [right, left]
        .into_iter()
        .flatten()
        .map(|x| Rect { x, y, ..frame })
        .filter(|parked| {
            parked.x.checked_add(parked.width).is_some()
                && parked.y.checked_add(parked.height).is_some()
        })
        .collect()
}

fn corner_free(frame: Rect, (id, bounds): (u32, Rect), topology: &Topology) -> bool {
    corner_frames(frame, bounds)
        .iter()
        .any(|parked| clear_of_others(*parked, id, topology))
}

fn parking_frame(frame: Rect, (id, bounds): (u32, Rect), topology: &Topology) -> Option<Rect> {
    let corners = corner_frames(frame, bounds);
    corners
        .iter()
        .copied()
        .find(|parked| clear_of_others(*parked, id, topology))
        .or_else(|| {
            corners
                .into_iter()
                .min_by_key(|parked| blocked_area(*parked, id, topology))
        })
}

fn in_corner(frame: Rect, (id, bounds): (u32, Rect), topology: &Topology) -> bool {
    let (x, y) = (i64::from(frame.x), i64::from(frame.y));
    let (right, bottom) = (x + i64::from(frame.width), y + i64::from(frame.height));
    let left_edge = i64::from(bounds.x);
    let right_edge = left_edge + i64::from(bounds.width);
    let bottom_edge = i64::from(bounds.y) + i64::from(bounds.height);
    let bottom_right = (right_edge - SLIVER..right_edge).contains(&x) && right > right_edge;
    let bottom_left = (left_edge + 1..=left_edge + SLIVER).contains(&right) && x < left_edge;
    if !(bottom > bottom_edge && y < bottom_edge && (bottom_right || bottom_left)) {
        return false;
    }
    let shown_width = right.min(right_edge) - x.max(left_edge);
    let shown_height = bottom_edge - y;
    let clamped_strip = y >= bottom_edge - i64::from(bounds.height) / 4
        && shown_width * shown_height <= SLIVER * SLIVER;
    if shown_height > SLIVER && !clamped_strip {
        return false;
    }
    clear_of_others(frame, id, topology)
        || (!corner_free(frame, (id, bounds), topology)
            && parking_frame(frame, (id, bounds), topology).is_some_and(|parked| {
                (i64::from(parked.x) - x).abs() <= SLIVER
                    && (i64::from(parked.y) - y).abs() <= SLIVER
            }))
}

fn hidden(frame: Rect, topology: &Topology) -> bool {
    offscreen(frame, topology)
        || topology
            .iter()
            .any(|&display| in_corner(frame, display, topology))
}

fn parking_display(
    screens: &[Screen],
    topology: &Topology,
    display: &str,
    frame: Rect,
) -> Option<(u32, Rect)> {
    let screen = screens
        .iter()
        .find(|screen| screen.id == display)
        .unwrap_or_else(|| screen_for(screens, frame));
    topology
        .iter()
        .copied()
        .find(|&(_, bounds)| fits(screen.work_area, bounds))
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
    topology: &Topology,
) -> Result<Rect, String> {
    let accepts = |actual: Rect| {
        actual == frame
            || topology.iter().any(|&display| {
                in_corner(frame, display, topology) && in_corner(actual, display, topology)
            })
    };
    let (id, current) = desktop
        .resolve_isolation(&change.identity)?
        .ok_or("The window closed during the desk change.")?;
    if accepts(current) {
        return Ok(current);
    }
    let placement = desktop.place(&[Move { id, frame }]);
    match desktop.resolve_isolation(&change.identity)? {
        Some((resolved, actual)) if resolved == id && accepts(actual) => {
            placement?;
            Ok(actual)
        }
        _ => Err("A window did not reach its requested frame.".into()),
    }
}

fn preflight_window(
    desktop: &mut dyn Desktop,
    id: WindowId,
) -> Result<(Identity, Rect), IdentityError> {
    let identity = desktop.isolation_identity(id)?;
    let (resolved, frame) = desktop
        .resolve_isolation(&identity)?
        .ok_or_else(|| identity.refusal("The window closed."))?;
    if resolved != id {
        return Err(identity.refusal("The window identity changed during preflight."));
    }
    Ok((identity, frame))
}

pub(crate) struct Switch<'a> {
    pub selection_only: bool,
    pub topology: Topology,
    pub screens: &'a [Screen],
    pub view: &'a DeskView,
    pub windows: &'a [Observed],
    pub display: &'a str,
    pub transfers: &'a [Move],
    pub unparked_transfers: &'a [Observed],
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

    pub(crate) fn count_for(&self, name: &str) -> usize {
        self.journal
            .entries
            .iter()
            .filter(|entry| entry.desk == name)
            .count()
    }

    pub(crate) fn rename_bytes(&self, old: &str, new: &str) -> Result<Option<Vec<u8>>, String> {
        if let Some(error) = &self.load_error {
            return Err(format!(
                "Could not read the Workspace recovery journal: {error}"
            ));
        }
        if !self.journal.entries.iter().any(|entry| entry.desk == old) || old == new {
            return Ok(None);
        }
        let mut journal = Journal {
            entries: self.journal.entries.clone(),
            pending: self.journal.pending.clone(),
        };
        for entry in &mut journal.entries {
            if entry.desk == old {
                entry.desk = new.into();
            }
        }
        serde_json::to_vec(&(1, journal))
            .map(Some)
            .map_err(|error| error.to_string())
    }

    pub(crate) fn rename(&mut self, old: &str, new: &str) {
        for entry in self
            .journal
            .entries
            .iter_mut()
            .chain(self.parked.values_mut())
        {
            if entry.desk == old {
                entry.desk = new.into();
            }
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

    pub(crate) fn skipped_reason(&mut self, view: &DeskView) -> Option<String> {
        self.skipped.retain(|id, _| {
            !self.parked.contains_key(id)
                && view.members.get(id).is_some_and(|desk| {
                    view.displays
                        .get(desk)
                        .and_then(|display| view.selected.get(display))
                        .is_some_and(|selected| selected != desk)
                })
        });
        (!self.skipped.is_empty())
            .then(|| self.skipped.values().cloned().collect::<Vec<_>>().join(" "))
    }

    pub(crate) fn visible_inactive_windows(
        &self,
        topology: &Topology,
        view: &DeskView,
        candidates: &[Observed],
    ) -> bool {
        candidates.iter().any(|window| {
            !self.parked.contains_key(&window.id)
                && view.members.get(&window.id).is_some_and(|desk| {
                    view.displays.get(desk).is_some_and(|display| {
                        view.selected
                            .get(display)
                            .is_some_and(|shown| shown != desk)
                    })
                })
                && !hidden(window.frame, topology)
        })
    }

    pub(crate) fn admission(
        &self,
        topology: &Topology,
        screens: &[Screen],
    ) -> Result<Option<String>, String> {
        if self.path.is_none() {
            return Err("Workspace recovery storage is unavailable.".into());
        }
        if self.pending {
            return Err("Restore the pending Workspace windows before hiding Workspaces.".into());
        }
        if let Some(error) = &self.declined {
            return Err(error.clone());
        }
        admit(topology, screens)
    }

    pub(crate) fn decline(&mut self, error: String) {
        self.declined = Some(error);
        self.require_recovery();
    }

    pub(crate) fn retry_hiding(&mut self) {
        self.declined = None;
    }

    pub(crate) fn reset_gate(&mut self) {
        self.retry_hiding();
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
        self.switch_with_store(desktop, request, save)
    }

    fn switch_with_store(
        &mut self,
        desktop: &mut dyn Desktop,
        request: Switch<'_>,
        mut store: impl FnMut(&Path, &Journal) -> Result<(), String>,
    ) -> Result<(), String> {
        let Switch {
            selection_only,
            topology,
            screens,
            view,
            windows,
            display,
            transfers,
            unparked_transfers,
        } = request;
        let path = self
            .path
            .as_ref()
            .ok_or("Workspace recovery storage is unavailable.")?;
        let mut next = self.parked.clone();
        let mut changes = Vec::new();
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
                if before != entry.parked || !hidden(before, &topology) {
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
        let mut skipped = BTreeMap::new();
        for (window, unparked) in windows
            .iter()
            .map(|window| (window, false))
            .chain(unparked_transfers.iter().map(|window| (window, true)))
        {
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
            if transfer.is_none() && (destination != display || screen.id != display) {
                continue;
            }
            let visible = unparked || view.selected.get(destination) == Some(desk);
            if visible && transfer.is_none() {
                continue;
            }
            if stale.contains(&window.id) {
                return Err("A desk window did not provide fresh Accessibility data.".into());
            }
            let (identity, before) = match preflight_window(desktop, window.id) {
                Ok(pair) => pair,
                Err(IdentityError::Window { number, reason })
                    if selection_only && !visible && transfer.is_none() =>
                {
                    let label = number.map_or_else(
                        || format!("tracked window {}", window.id),
                        |n| format!("window {n}"),
                    );
                    let app = if window.app_name.is_empty() {
                        window.bundle_id.as_deref().unwrap_or("Unknown app")
                    } else {
                        &window.app_name
                    };
                    skipped.insert(window.id, format!("Skipped {app} {label}: {reason}"));
                    continue;
                }
                Err(error) => return Err(error.into()),
            };
            if before != window.frame || hidden(before, &topology) {
                return Err("A desk window changed during preflight.".into());
            }
            let after = if visible {
                transfer
                    .expect("visible unchanged windows were skipped")
                    .frame
            } else {
                match parking_display(screens, &topology, destination, before)
                    .and_then(|parking| parking_frame(before, parking, &topology))
                {
                    Some(frame) => frame,
                    None => {
                        let app = if window.app_name.is_empty() {
                            window.bundle_id.as_deref().unwrap_or("Unknown app")
                        } else {
                            &window.app_name
                        };
                        skipped.insert(
                            window.id,
                            format!("Skipped {app}: its display can't hide windows."),
                        );
                        continue;
                    }
                }
            };
            let entry = Entry {
                identity: identity.clone(),
                app_name: window.app_name.clone(),
                desk: desk.clone(),
                display: screen.id.clone(),
                original: before,
                original_area: screen.work_area,
                activation: transfer.map_or(before, |movement| movement.frame),
                parked: after,
            };
            new_entries.push(entry.clone());
            if !visible {
                next.insert(window.id, entry);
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
            self.skipped.extend(skipped);
            self.topology = Some(topology);
            return Ok(());
        }
        let in_progress = Journal {
            entries: self.parked.values().cloned().chain(new_entries).collect(),
            pending: changes.clone(),
        };
        store(path, &in_progress)?;
        self.used = true;
        let mut committed = Journal::default();
        let mut attempted = 0;
        let mut finalizing = false;
        let verify_frames =
            |desktop: &mut dyn Desktop, changes: &[Transition], target: fn(&Transition) -> Rect| {
                for change in changes {
                    if desktop
                        .resolve_isolation(&change.identity)?
                        .map(|(_, frame)| frame)
                        != Some(target(change))
                    {
                        return Err("A desk window changed frame during the desk move.".to_owned());
                    }
                }
                Ok(())
            };
        let result = (|| {
            for change in &mut changes {
                if desktop
                    .resolve_isolation(&change.identity)?
                    .map(|(_, frame)| frame)
                    != Some(change.before)
                {
                    return Err("A desk window changed before it could be moved.".into());
                }
                attempted += 1;
                change.after = move_verified(desktop, change, change.after, &topology)?;
            }
            verify_frames(desktop, &changes, |change| change.after)?;
            if desktop.isolation_topology()? != topology {
                return Err("The display arrangement changed during the desk move.".into());
            }
            for entry in next.values_mut() {
                if let Some(change) = changes
                    .iter()
                    .find(|change| change.identity == entry.identity)
                {
                    entry.parked = change.after;
                }
            }
            committed.entries = next.values().cloned().collect();
            finalizing = true;
            store(path, &committed)
        })();
        if let Err(error) = result {
            let rollback_journal_ready = desktop
                .isolation_topology()
                .is_ok_and(|now| now == topology)
                && (!finalizing || store(path, &in_progress).is_ok());
            if rollback_journal_ready {
                let mut undone = true;
                for change in changes[..attempted].iter().rev() {
                    if !desktop
                        .isolation_topology()
                        .is_ok_and(|now| now == topology)
                    {
                        undone = false;
                        break;
                    }
                    undone &= move_verified(desktop, change, change.before, &topology).is_ok();
                }
                if undone
                    && verify_frames(desktop, &changes, |change| change.before).is_ok()
                    && desktop
                        .isolation_topology()
                        .is_ok_and(|now| now == topology)
                    && store(path, &self.journal).is_ok()
                {
                    self.require_recovery();
                    return Err(error);
                }
            }
            self.journal = in_progress;
            self.pending = true;
            return Err(format!("{error} Workspace recovery is pending."));
        }
        self.journal = committed;
        self.parked = next;
        self.skipped.extend(skipped);
        self.topology = Some(topology);
        Ok(())
    }

    pub(crate) fn pending_for_excluded(
        &self,
        is_excluded: impl Fn(Option<&str>, &str) -> bool,
        state: ReleaseState,
        reason: Option<&str>,
    ) -> Vec<PendingExclusionRelease> {
        self.journal
            .entries
            .iter()
            .filter(|entry| is_excluded(Some(entry.identity.bundle_id.as_str()), &entry.app_name))
            .map(|entry| PendingExclusionRelease {
                bundle_id: entry.identity.bundle_id.clone(),
                app_name: entry.app_name.clone(),
                workspace: entry.desk.clone(),
                state,
                reason: reason.map(str::to_owned),
            })
            .collect()
    }

    pub(crate) fn release_excluded(
        &mut self,
        desktop: &mut dyn Desktop,
        screens: &[Screen],
        observed_topology: Option<&Topology>,
        is_excluded: impl Fn(Option<&str>, &str) -> bool,
    ) -> Result<ReleaseReport, (String, Vec<PendingExclusionRelease>)> {
        let mut matching = Vec::new();
        let mut kept = Vec::new();
        for entry in &self.journal.entries {
            if is_excluded(Some(entry.identity.bundle_id.as_str()), &entry.app_name) {
                matching.push(entry.clone());
            } else {
                kept.push(entry.clone());
            }
        }
        if matching.is_empty() {
            return Ok(ReleaseReport::default());
        }
        let block_all = |reason: String, entries: &[Entry]| {
            let blocked = entries
                .iter()
                .map(|entry| PendingExclusionRelease {
                    bundle_id: entry.identity.bundle_id.clone(),
                    app_name: entry.app_name.clone(),
                    workspace: entry.desk.clone(),
                    state: ReleaseState::Blocked,
                    reason: Some(reason.clone()),
                })
                .collect();
            (reason, blocked)
        };
        if let Some(error) = &self.load_error {
            self.pending = true;
            return Err(block_all(
                format!("Could not read the desk recovery journal: {error}"),
                &matching,
            ));
        }
        let topology = match desktop.recovery_topology() {
            Ok(topology) => topology,
            Err(error) => {
                self.pending = true;
                return Err(block_all(error, &matching));
            }
        };
        let changed =
            || "Workspace recovery is waiting for a fresh display arrangement.".to_owned();
        if observed_topology != Some(&topology) {
            self.pending = true;
            return Err(block_all(changed(), &matching));
        }
        let drawable = screens
            .iter()
            .filter(|screen| {
                topology
                    .iter()
                    .any(|(_, bounds)| fits(screen.work_area, *bounds))
            })
            .cloned()
            .collect::<Vec<_>>();
        if drawable.is_empty() {
            self.pending = true;
            return Err(block_all(changed(), &matching));
        }
        let mut unresolved = Vec::new();
        let mut blocked = Vec::new();
        let mut restored = Vec::new();
        let mut gone = Vec::new();
        for entry in &matching {
            if desktop.recovery_topology().ok().as_ref() != Some(&topology) {
                self.pending = true;
                return Err(block_all(changed(), &matching));
            }
            match desktop.resolve_isolation(&entry.identity) {
                Ok(None) => gone.push(entry.clone()),
                Ok(Some((id, before))) if !hidden(before, &topology) => {
                    restored.push((entry.clone(), id));
                }
                Ok(Some((id, before))) => {
                    let target = if drawable
                        .iter()
                        .any(|screen| fits(entry.activation, screen.work_area))
                        && !hidden(entry.activation, &topology)
                    {
                        Ok(entry.activation)
                    } else {
                        restore_frame(entry, &drawable)
                    };
                    match target {
                        Ok(after) if !hidden(after, &topology) => {
                            let change = Transition {
                                identity: entry.identity.clone(),
                                before,
                                after,
                            };
                            match move_verified(desktop, &change, after, &topology) {
                                Ok(actual) if !hidden(actual, &topology) => {
                                    restored.push((entry.clone(), id));
                                }
                                Ok(_) => {
                                    let reason = "The window did not reach a visible frame.".into();
                                    blocked.push(PendingExclusionRelease {
                                        bundle_id: entry.identity.bundle_id.clone(),
                                        app_name: entry.app_name.clone(),
                                        workspace: entry.desk.clone(),
                                        state: ReleaseState::Blocked,
                                        reason: Some(reason),
                                    });
                                    unresolved.push(entry.clone());
                                }
                                Err(reason) => {
                                    blocked.push(PendingExclusionRelease {
                                        bundle_id: entry.identity.bundle_id.clone(),
                                        app_name: entry.app_name.clone(),
                                        workspace: entry.desk.clone(),
                                        state: ReleaseState::Blocked,
                                        reason: Some(reason),
                                    });
                                    unresolved.push(entry.clone());
                                }
                            }
                        }
                        Ok(_) => {
                            let reason = "No visible frame was available for release.".into();
                            blocked.push(PendingExclusionRelease {
                                bundle_id: entry.identity.bundle_id.clone(),
                                app_name: entry.app_name.clone(),
                                workspace: entry.desk.clone(),
                                state: ReleaseState::Blocked,
                                reason: Some(reason),
                            });
                            unresolved.push(entry.clone());
                        }
                        Err(reason) => {
                            blocked.push(PendingExclusionRelease {
                                bundle_id: entry.identity.bundle_id.clone(),
                                app_name: entry.app_name.clone(),
                                workspace: entry.desk.clone(),
                                state: ReleaseState::Blocked,
                                reason: Some(reason),
                            });
                            unresolved.push(entry.clone());
                        }
                    }
                }
                Err(reason) => {
                    blocked.push(PendingExclusionRelease {
                        bundle_id: entry.identity.bundle_id.clone(),
                        app_name: entry.app_name.clone(),
                        workspace: entry.desk.clone(),
                        state: ReleaseState::Blocked,
                        reason: Some(reason.into()),
                    });
                    unresolved.push(entry.clone());
                }
            }
        }
        let mut released_identities: BTreeSet<Identity> =
            gone.iter().map(|entry| entry.identity.clone()).collect();
        let mut released_ids = BTreeSet::new();
        for (entry, id) in restored {
            match desktop.resolve_isolation(&entry.identity) {
                Ok(None) => {
                    released_identities.insert(entry.identity);
                    released_ids.insert(id);
                }
                Ok(Some((resolved_id, frame))) if !hidden(frame, &topology) => {
                    released_identities.insert(entry.identity);
                    released_ids.insert(id);
                    released_ids.insert(resolved_id);
                }
                Ok(_) => {
                    let reason =
                        "The window went out of view before release could be confirmed.".into();
                    blocked.push(PendingExclusionRelease {
                        bundle_id: entry.identity.bundle_id.clone(),
                        app_name: entry.app_name.clone(),
                        workspace: entry.desk.clone(),
                        state: ReleaseState::Blocked,
                        reason: Some(reason),
                    });
                    unresolved.push(entry);
                }
                Err(reason) => {
                    blocked.push(PendingExclusionRelease {
                        bundle_id: entry.identity.bundle_id.clone(),
                        app_name: entry.app_name.clone(),
                        workspace: entry.desk.clone(),
                        state: ReleaseState::Blocked,
                        reason: Some(reason.into()),
                    });
                    unresolved.push(entry);
                }
            }
        }
        if desktop.recovery_topology().ok().as_ref() != Some(&topology) {
            self.pending = true;
            return Err(block_all(changed(), &matching));
        }
        if !released_identities.is_empty() {
            let mut entries = kept;
            entries.extend(unresolved.clone());
            let journal = Journal {
                entries,
                pending: Vec::new(),
            };
            let Some(path) = self.path.as_ref() else {
                self.pending = true;
                return Err(block_all(
                    "Workspace recovery storage is unavailable.".into(),
                    &matching,
                ));
            };
            if let Err(error) = save(path, &journal) {
                self.pending = true;
                return Err(block_all(error, &matching));
            }
            self.journal = journal;
            let removed_from_parked: Vec<WindowId> = self
                .parked
                .iter()
                .filter(|(_, entry)| released_identities.contains(&entry.identity))
                .map(|(&id, _)| id)
                .collect();
            for id in removed_from_parked {
                self.parked.remove(&id);
                released_ids.insert(id);
            }
        }
        if !blocked.is_empty() {
            let summary = blocked
                .first()
                .and_then(|item| item.reason.clone())
                .unwrap_or_else(|| {
                    "Some excluded windows still need to come back into view.".into()
                });
            return Err((
                format!(
                    "Could not release parked excluded windows before excluding: {summary} Choose Bring all windows back to retry."
                ),
                blocked,
            ));
        }
        Ok(ReleaseReport {
            released_ids,
            blocked,
        })
    }

    pub(crate) fn recover(
        &mut self,
        desktop: &mut dyn Desktop,
        screens: &[Screen],
        observed_topology: Option<&Topology>,
    ) -> Result<(), String> {
        if !self.has_entries() {
            return Ok(());
        }
        if let Some(error) = &self.load_error {
            return Err(format!("Could not read the desk recovery journal: {error}"));
        }
        self.pending = true;
        let topology = desktop.recovery_topology()?;
        let changed =
            || "Workspace recovery is waiting for a fresh display arrangement.".to_owned();
        if observed_topology != Some(&topology) {
            return Err(changed());
        }
        let screens = screens
            .iter()
            .filter(|screen| {
                topology
                    .iter()
                    .any(|(_, bounds)| fits(screen.work_area, *bounds))
            })
            .cloned()
            .collect::<Vec<_>>();
        if screens.is_empty() {
            return Err(changed());
        }
        let mut unresolved = Vec::new();
        let mut restored = Vec::new();
        for entry in &self.journal.entries {
            if desktop.recovery_topology()? != topology {
                return Err(changed());
            }
            let returned = match desktop.resolve_isolation(&entry.identity) {
                Ok(None) => true,
                Ok(Some((_, before))) => restore_frame(entry, &screens).is_ok_and(|after| {
                    if hidden(after, &topology) {
                        return false;
                    }
                    let change = Transition {
                        identity: entry.identity.clone(),
                        before,
                        after,
                    };
                    if move_verified(desktop, &change, after, &topology).is_ok() {
                        restored.push((entry, after));
                        true
                    } else {
                        false
                    }
                }),
                Err(_) => false,
            };
            if !returned {
                unresolved.push(entry.clone());
            }
        }
        for (entry, after) in restored {
            match desktop.resolve_isolation(&entry.identity) {
                Ok(None) => {}
                Ok(Some((_, frame))) if frame == after => {}
                _ => unresolved.push(entry.clone()),
            }
        }
        if desktop.recovery_topology()? != topology {
            return Err(changed());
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
            .ok_or("Workspace recovery storage is unavailable.")?;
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
        sliver: Option<(i32, i32)>,
        lowest_top: Option<i32>,
        reject_undo: Option<WindowId>,
        permission_lost: bool,
        journal_path: Option<PathBuf>,
        disturb: Option<(WindowId, WindowId, Rect)>,
        change_topology_after_move: Option<Topology>,
        change_topology_after_undo: Option<Topology>,
        mirrored: bool,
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
                let parking = hidden(movement.frame, &self.topology);
                let mut frame = movement.frame;
                if parking && self.clamp == Some(movement.id) {
                    frame.x -= 200;
                }
                if let Some((dx, dy)) = self.sliver.filter(|_| parking) {
                    frame.x -= dx;
                    frame.y -= dy;
                }
                if let Some(limit) = self.lowest_top.filter(|_| parking) {
                    frame.y = frame.y.min(limit);
                }
                if !parking && self.reject_undo == Some(movement.id) {
                    continue;
                }
                self.frames.insert(movement.id, frame);
                if self
                    .disturb
                    .as_ref()
                    .is_some_and(|(trigger, _, _)| *trigger == movement.id)
                {
                    let (_, disturbed, frame) = self.disturb.take().unwrap();
                    self.frames.insert(disturbed, frame);
                }
                if let Some(topology) = self.change_topology_after_move.take() {
                    self.topology = topology;
                }
                if !parking && let Some(topology) = self.change_topology_after_undo.take() {
                    self.topology = topology;
                }
            }
        }

        fn isolation_topology(&self) -> Result<Topology, String> {
            if self.mirrored {
                return Err("Mirroring prevents parking.".into());
            }
            Ok(self.topology.clone())
        }

        fn recovery_topology(&self) -> Result<Topology, String> {
            Ok(self.topology.clone())
        }

        fn stale(&self) -> BTreeSet<WindowId> {
            self.stale.clone()
        }

        fn isolation_identity(&self, id: WindowId) -> Result<Identity, IdentityError> {
            Ok(identity(id))
        }

        fn resolve_isolation(
            &mut self,
            key: &Identity,
        ) -> Result<Option<(WindowId, Rect)>, IdentityError> {
            let id = u64::from(key.number);
            if self.permission_lost {
                return Err(IdentityError::Read(
                    "Accessibility permission required.".into(),
                ));
            }
            if self.unavailable.contains(&id) {
                return Err(key.refusal("Protected or ambiguous identity."));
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
            layouts: BTreeMap::new(),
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
                selection_only: true,
                unparked_transfers: &[],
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
        assert!(hidden(fake.frames[&1], &fake.topology));
        assert!(hidden(fake.frames[&2], &fake.topology));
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
    fn releasing_an_excluded_app_brings_parked_windows_back_and_leaves_one_already_in_view() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("recovery.json");
        let mut isolation = Isolation::open(Ok(path.clone()));
        let (mut fake, windows, screens) = window_setup();
        fake.journal_path = Some(path.clone());
        switch(&mut isolation, &mut fake, &windows, &screens, &view()).unwrap();
        assert_eq!(isolation.parked_ids(), [1, 2].into());
        let by_hand = rect(300, 200, 90, 80);
        fake.frames.insert(1, by_hand);
        let topology = fake.topology.clone();
        let report = isolation
            .release_excluded(&mut fake, &screens, Some(&topology), |bundle_id, _| {
                bundle_id == Some("org.nimble.Test")
            })
            .unwrap();
        assert_eq!(fake.frames[&1], by_hand, "never snapped back");
        assert!(!hidden(fake.frames[&2], &topology));
        assert_eq!(report.released_ids, [1, 2].into());
        assert!(report.blocked.is_empty());
        assert!(!isolation.has_entries());
        assert!(read(&path).unwrap().entries.is_empty());
    }

    #[test]
    fn rename_keeps_parked_windows_recoverable_after_reopening_the_journal() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("recovery.json");
        let mut isolation = Isolation::open(Ok(path.clone()));
        let (mut fake, windows, screens) = window_setup();
        fake.journal_path = Some(path.clone());
        switch(&mut isolation, &mut fake, &windows, &screens, &view()).unwrap();
        let before = fake.frames.clone();
        let renamed = isolation.rename_bytes("1", "Review").unwrap().unwrap();
        assert_eq!(isolation.count_for("1"), 2);
        crate::runtime::config::write_atomic(&path, &renamed).unwrap();
        isolation.rename("1", "Review");
        assert_eq!(isolation.count_for("Review"), 2);
        assert_eq!(fake.frames, before);

        let mut reopened = Isolation::open(Ok(path));
        assert_eq!(reopened.count_for("Review"), 2);
        let topology = fake.topology.clone();
        reopened
            .recover(&mut fake, &screens, Some(&topology))
            .unwrap();
        for window in windows {
            assert_eq!(fake.frames[&window.id], window.frame);
        }
    }

    #[test]
    fn parks_an_explicit_send_to_an_inactive_desk_on_another_display() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("recovery.json");
        let mut isolation = Isolation::open(Ok(path.clone()));
        let (mut fake, mut windows, screens) = window_setup();
        windows[3].frame = rect(-180, 160, 90, 80);
        fake.frames.insert(4, windows[3].frame);
        fake.journal_path = Some(path.clone());
        let topology = fake.topology.clone();
        let mut view = view();
        view.selected.insert("A".into(), "1".into());
        view.displays.insert("7".into(), "B".into());
        view.members.insert(1, "7".into());
        view.members.insert(4, "7".into());
        let destination = rect(-210, 70, 90, 80);
        isolation
            .switch(
                &mut fake,
                Switch {
                    topology: topology.clone(),
                    screens: &screens,
                    view: &view,
                    windows: &windows,
                    display: "A",
                    selection_only: false,
                    unparked_transfers: &[],
                    transfers: &[Move {
                        id: 1,
                        frame: destination,
                    }],
                },
            )
            .unwrap();

        assert!(hidden(fake.frames[&1], &topology));
        assert_eq!(isolation.parked_ids(), [1].into());
        assert_eq!(fake.written.len(), 1);
        let journal = read(&path).unwrap();
        assert!(journal.pending.is_empty());
        assert_eq!(journal.entries[0].activation, destination);
        assert_eq!(journal.entries[0].original, windows[0].frame);
    }

    #[test]
    fn a_local_refusal_skips_only_the_outgoing_window_after_a_fresh_sample() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("recovery.json");
        let mut isolation = Isolation::open(Ok(path.clone()));
        let (mut fake, windows, screens) = window_setup();
        fake.stale.insert(2);
        let error = switch(&mut isolation, &mut fake, &windows, &screens, &view()).unwrap_err();
        assert!(error.contains("fresh Accessibility"));
        assert!(fake.written.is_empty());
        assert!(!path.exists());
        fake.stale.clear();
        fake.unavailable.insert(2);
        let mut view = view();
        switch(&mut isolation, &mut fake, &windows, &screens, &view).unwrap();
        assert_eq!(isolation.parked_ids(), [1].into());
        assert_eq!(
            read(&path)
                .unwrap()
                .entries
                .iter()
                .map(|e| e.identity.number)
                .collect::<Vec<_>>(),
            [1]
        );
        assert_eq!(fake.frames[&2], windows[1].frame);
        assert_eq!(
            isolation.skipped_reason(&view).unwrap(),
            "Skipped Fixture window 2: Protected or ambiguous identity."
        );

        fake.unavailable.insert(1);
        view.selected.insert("A".into(), "1".into());
        assert!(switch(&mut isolation, &mut fake, &windows, &screens, &view).is_err());
        assert_eq!(read(&path).unwrap().entries.len(), 1);
        fake.unavailable.remove(&1);
        let topology = fake.topology.clone();
        Isolation::open(Ok(path))
            .recover(&mut fake, &screens, Some(&topology))
            .unwrap();
        assert_eq!(fake.frames[&1], windows[0].frame);
        assert!(fake.written.iter().all(|m| m.id == 1));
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
    fn keeps_the_transaction_journal_if_a_display_unplugs_during_undo() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("recovery.json");
        let mut isolation = Isolation::open(Ok(path.clone()));
        let (mut fake, windows, screens) = window_setup();
        fake.clamp = Some(2);
        fake.change_topology_after_undo = Some(vec![fake.topology[1]]);
        let error = switch(&mut isolation, &mut fake, &windows, &screens, &view()).unwrap_err();
        assert!(error.contains("recovery is pending"));
        assert_eq!(read(&path).unwrap().entries.len(), 2);
        assert_eq!(read(&path).unwrap().pending.len(), 2);
        assert_eq!(
            fake.written
                .iter()
                .map(|movement| movement.id)
                .collect::<Vec<_>>(),
            [1, 2, 2]
        );
        assert_eq!(fake.frames[&2], windows[1].frame);
        assert!(hidden(fake.frames[&2], &fake.topology));
    }

    #[test]
    fn recovers_to_a_drawable_mirror_source_while_parking_stays_disallowed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("recovery.json");
        let mut isolation = Isolation::open(Ok(path.clone()));
        let (mut fake, windows, screens) = window_setup();
        switch(&mut isolation, &mut fake, &windows, &screens, &view()).unwrap();
        fake.mirrored = true;
        let topology = vec![fake.topology[1]];
        fake.topology = topology.clone();
        assert!(fake.isolation_topology().is_err());
        isolation.check_topology(None);
        assert!(isolation.needs_recovery());
        isolation
            .recover(&mut fake, &screens, Some(&topology))
            .unwrap();
        assert!(fits(fake.frames[&1], screens[1].work_area));
        assert!(fits(fake.frames[&2], screens[1].work_area));
        assert!(read(&path).unwrap().entries.is_empty());
    }

    #[test]
    fn verifies_the_whole_transaction_after_a_later_move_disturbs_an_earlier_one() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("recovery.json");
        let mut isolation = Isolation::open(Ok(path.clone()));
        let (mut fake, windows, screens) = window_setup();
        let before = fake.frames.clone();
        fake.disturb = Some((2, 1, rect(-40, 20, 90, 80)));
        assert!(
            switch(&mut isolation, &mut fake, &windows, &screens, &view())
                .unwrap_err()
                .contains("changed frame")
        );
        assert_eq!(fake.frames, before);
        assert!(read(&path).unwrap().entries.is_empty());
    }

    #[test]
    fn failure_after_rename_cannot_repark_windows_without_a_durable_record() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("recovery.json");
        let mut isolation = Isolation::open(Ok(path.clone()));
        let (mut fake, windows, screens) = window_setup();
        let mut view = view();
        switch(&mut isolation, &mut fake, &windows, &screens, &view).unwrap();
        view.selected.insert("A".into(), "1".into());
        fake.written.clear();
        let topology = fake.topology.clone();
        let request = Switch {
            topology,
            screens: &screens,
            view: &view,
            windows: &windows,
            display: "A",
            unparked_transfers: &[],
            transfers: &[],
            selection_only: true,
        };
        let mut writes = 0;
        let store = |path: &Path, journal: &Journal| {
            writes += 1;
            match writes {
                1 => save(path, journal),
                2 => {
                    save(path, journal)?;
                    Err("Directory sync failed after rename.".into())
                }
                _ => Err("Could not rearm the rollback journal.".into()),
            }
        };
        assert!(
            isolation
                .switch_with_store(&mut fake, request, store)
                .is_err()
        );
        assert_eq!(writes, 3);
        assert!(isolation.needs_recovery());
        assert_eq!(
            fake.written,
            [
                Move {
                    id: 1,
                    frame: windows[0].frame
                },
                Move {
                    id: 2,
                    frame: windows[1].frame
                },
            ]
        );
        assert!(read(&path).unwrap().entries.is_empty());
    }

    #[test]
    fn keeps_records_when_work_areas_are_stale_or_a_display_changes_during_recovery() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("recovery.json");
        let mut isolation = Isolation::open(Ok(path.clone()));
        let (mut fake, windows, screens) = window_setup();
        switch(&mut isolation, &mut fake, &windows, &screens, &view()).unwrap();
        fake.written.clear();
        let topology = fake.topology.clone();
        fake.topology.remove(0);
        isolation
            .recover(&mut fake, &screens, Some(&topology))
            .unwrap_err();
        assert!(fake.written.is_empty());

        fake.topology = topology.clone();
        fake.change_topology_after_move = Some(vec![topology[1]]);
        isolation
            .recover(&mut fake, &screens, Some(&topology))
            .unwrap_err();
        assert_eq!(fake.written.len(), 1);
        assert_eq!(read(&path).unwrap().entries.len(), 2);
        assert!(isolation.needs_recovery());
    }

    #[test]
    fn detects_a_visible_inactive_window_after_resume_or_unminimise() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("recovery.json");
        let mut isolation = Isolation::open(Ok(path));
        let (mut fake, windows, screens) = window_setup();
        let view = view();
        assert!(isolation.visible_inactive_windows(&fake.topology, &view, &windows));
        switch(&mut isolation, &mut fake, &windows[..1], &screens, &view).unwrap();
        assert!(!isolation.visible_inactive_windows(&fake.topology, &view, &windows[..1]));
        assert!(isolation.visible_inactive_windows(&fake.topology, &view, &windows));
        let topology = fake.topology.clone();
        isolation
            .recover(&mut fake, &screens, Some(&topology))
            .unwrap();
        assert!(isolation.visible_inactive_windows(&fake.topology, &view, &windows[..1]));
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
        let topology = fake.topology.clone();
        restarted
            .recover(&mut fake, &screens, Some(&topology))
            .unwrap_err();
        assert!(fake.written.is_empty());
        assert_eq!(read(&path).unwrap().entries.len(), 2);

        fake.permission_lost = false;
        fake.unavailable.insert(1);
        fake.reject_undo = None;
        restarted
            .recover(&mut fake, &screens, Some(&topology))
            .unwrap_err();
        assert_eq!(read(&path).unwrap().entries.len(), 1);
        assert!(fake.written.is_empty());

        fake.unavailable.clear();
        let smaller = screen("C", rect(900, 20, 60, 60), true);
        let topology = vec![(3, rect(900, 0, 60, 100))];
        fake.topology = topology.clone();
        restarted
            .recover(&mut fake, &[smaller], Some(&topology))
            .unwrap();
        assert_eq!(fake.frames[&1], rect(900, 20, 60, 60));
        assert_eq!(fake.frames[&4], windows[3].frame);
        assert!(!restarted.needs_recovery());
    }

    #[test]
    fn display_change_recovers_surviving_windows_and_ignores_a_closed_windows_replacement() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("recovery.json");
        let mut isolation = Isolation::open(Ok(path.clone()));
        let (mut fake, windows, screens) = window_setup();
        switch(&mut isolation, &mut fake, &windows, &screens, &view()).unwrap();
        fake.frames.remove(&1);
        let replacement = window(5, 20, 20);
        fake.frames.insert(replacement.id, replacement.frame);
        fake.written.clear();
        fake.topology.pop();
        isolation.check_topology(Some(&fake.topology));
        assert!(isolation.needs_recovery());
        let topology = fake.topology.clone();
        isolation
            .recover(&mut fake, &screens[..1], Some(&topology))
            .unwrap();
        assert_eq!(
            fake.written,
            [Move {
                id: 2,
                frame: windows[1].frame
            }]
        );
        assert!(read(&path).unwrap().entries.is_empty());
        assert_eq!(fake.frames[&replacement.id], replacement.frame);
    }

    #[test]
    fn parks_in_the_bottom_right_corner_or_bottom_left_beside_a_neighbour() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("recovery.json");
        let mut isolation = Isolation::open(Ok(path.clone()));
        let (mut fake, windows, screens) = window_setup();
        let mut view = view();
        switch(&mut isolation, &mut fake, &windows, &screens, &view).unwrap();
        assert_eq!(fake.frames[&1], rect(999, 639, 90, 80));
        assert_eq!(fake.frames[&2], rect(999, 639, 90, 80));
        assert_eq!(
            isolation.parked_geometry(1),
            Some((windows[0].frame, rect(999, 639, 90, 80)))
        );

        view.selected.insert("B".into(), "7".into());
        view.displays.insert("7".into(), "B".into());
        let topology = fake.topology.clone();
        isolation
            .switch(
                &mut fake,
                Switch {
                    topology,
                    screens: &screens,
                    view: &view,
                    windows: &windows,
                    display: "B",
                    selection_only: true,
                    unparked_transfers: &[],
                    transfers: &[],
                },
            )
            .unwrap();
        assert_eq!(fake.frames[&3], rect(-389, 549, 90, 80));
        assert!(hidden(fake.frames[&3], &fake.topology));
        assert_eq!(isolation.parked_ids(), [1, 2, 3].into());
        assert_eq!(read(&path).unwrap().entries.len(), 3);
    }

    #[test]
    fn accepts_the_frame_macos_clamps_within_the_corner() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("recovery.json");
        let mut isolation = Isolation::open(Ok(path.clone()));
        let (mut fake, windows, screens) = window_setup();
        fake.sliver = Some((39, 39));
        let mut view = view();
        switch(&mut isolation, &mut fake, &windows, &screens, &view).unwrap();
        let clamped = rect(960, 600, 90, 80);
        assert_eq!(fake.frames[&1], clamped);
        assert_eq!(
            isolation.parked_geometry(1),
            Some((windows[0].frame, clamped))
        );
        let journal = read(&path).unwrap();
        assert!(journal.pending.is_empty());
        assert!(journal.entries.iter().all(|entry| entry.parked == clamped));
        assert!(!isolation.visible_inactive_windows(
            &fake.topology,
            &view,
            &[Observed {
                frame: clamped,
                ..windows[0].clone()
            }]
        ));

        view.selected.insert("A".into(), "1".into());
        switch(&mut isolation, &mut fake, &windows, &screens, &view).unwrap();
        assert_eq!(fake.frames[&1], windows[0].frame);
        assert_eq!(fake.frames[&2], windows[1].frame);
        assert!(!isolation.has_entries());
    }

    #[test]
    fn hides_in_the_less_blocked_corner_when_both_are_blocked_and_returns_the_windows() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("recovery.json");
        let mut isolation = Isolation::open(Ok(path.clone()));
        let (mut fake, _, _) = window_setup();
        let topology = vec![
            (1, rect(0, 0, 1000, 640)),
            (2, rect(-300, 300, 300, 400)),
            (3, rect(1000, 300, 300, 400)),
        ];
        let screens = vec![screen("A", rect(0, 20, 1000, 600), true)];
        let windows = vec![window(1, 20, 20), window(2, 140, 20)];
        fake.topology = topology.clone();
        fake.frames = windows.iter().map(|w| (w.id, w.frame)).collect();
        fake.journal_path = Some(path.clone());
        let mut view = DeskView {
            members: [(1, "1".into()), (2, "1".into())].into(),
            displays: [("1".into(), "A".into()), ("2".into(), "A".into())].into(),
            selected: [("A".into(), "2".into())].into(),
            layouts: BTreeMap::new(),
        };
        let go = |isolation: &mut Isolation, fake: &mut Fake, view: &DeskView| {
            isolation.switch(
                fake,
                Switch {
                    topology: topology.clone(),
                    screens: &screens,
                    view,
                    windows: &windows,
                    display: "A",
                    selection_only: true,
                    unparked_transfers: &[],
                    transfers: &[],
                },
            )
        };
        go(&mut isolation, &mut fake, &view).unwrap();
        for id in [1, 2] {
            let frame = fake.frames[&id];
            assert_eq!(frame.y, 639);
            assert!(!clear_of_others(frame, 1, &topology));
            assert!(hidden(frame, &topology));
        }
        assert_eq!(isolation.parked_ids(), [1, 2].into());
        assert_eq!(read(&path).unwrap().entries.len(), 2);
        view.selected.insert("A".into(), "1".into());
        go(&mut isolation, &mut fake, &view).unwrap();
        assert_eq!(fake.frames[&1], windows[0].frame);
        assert_eq!(fake.frames[&2], windows[1].frame);
        assert!(!isolation.has_entries());
    }

    #[test]
    fn a_visible_window_straddling_a_corner_onto_another_display_is_not_hidden() {
        let topology = vec![(1, rect(0, 0, 1000, 640)), (2, rect(900, 500, 400, 400))];
        assert!(!hidden(rect(950, 600, 90, 80), &topology));
        assert!(
            hidden(rect(999, 639, 90, 80), &topology) || hidden(rect(-89, 639, 90, 80), &topology)
        );
    }

    #[test]
    fn skips_only_a_display_the_native_sample_leaves_out_and_names_it() {
        let (_, _, screens) = window_setup();
        let topology = vec![(1, rect(0, 0, 1000, 640))];
        let note = admit(&topology, &screens).unwrap().unwrap();
        assert!(note.contains("Skipped B"), "{note}");
        assert!(!note.contains("Skipped A"), "{note}");
    }

    #[test]
    fn rejects_a_clamp_that_leaves_more_than_a_sliver_visible() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("recovery.json");
        let mut isolation = Isolation::open(Ok(path.clone()));
        let (mut fake, windows, screens) = window_setup();
        let before = fake.frames.clone();
        fake.sliver = Some((0, 100));
        let error = switch(&mut isolation, &mut fake, &windows, &screens, &view()).unwrap_err();
        assert!(error.contains("requested frame"));
        assert_eq!(fake.frames, before);
        assert!(read(&path).unwrap().entries.is_empty());
    }

    fn built_in_display_with_placement_limit(
        lowest_top: i32,
    ) -> (Fake, Vec<Observed>, Vec<Screen>) {
        let observed = |id, app_name: &str, frame| Observed {
            id,
            bundle_id: None,
            app_name: app_name.into(),
            frame,
        };
        let windows = vec![
            observed(1, "Microsoft Edge", rect(14, 58, 2008, 1194)),
            observed(2, "T3 Code", rect(14, 58, 1000, 1194)),
            observed(3, "Ghostty", rect(1028, 58, 1014, 1194)),
        ];
        let fake = Fake {
            topology: vec![(1, rect(0, 0, 2056, 1329))],
            frames: windows.iter().map(|w| (w.id, w.frame)).collect(),
            lowest_top: Some(lowest_top),
            ..Fake::default()
        };
        let screens = vec![screen("A", rect(0, 38, 2056, 1228), true)];
        (fake, windows, screens)
    }

    fn switch_built_in(
        isolation: &mut Isolation,
        fake: &mut Fake,
        windows: &[Observed],
        screens: &[Screen],
        selected: &str,
    ) -> Result<(), String> {
        let view = DeskView {
            members: [(1, "1".into()), (2, "1".into()), (3, "1".into())].into(),
            displays: [("1".into(), "A".into()), ("2".into(), "A".into())].into(),
            selected: [("A".into(), selected.into())].into(),
            layouts: BTreeMap::new(),
        };
        let topology = fake.topology.clone();
        isolation.switch(
            fake,
            Switch {
                topology,
                screens,
                view: &view,
                windows,
                display: "A",
                selection_only: true,
                unparked_transfers: &[],
                transfers: &[],
            },
        )
    }

    #[test]
    fn parks_a_window_whose_top_stops_above_the_bottom_corner() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("recovery.json");
        let mut isolation = Isolation::open(Ok(path.clone()));
        let (mut fake, windows, screens) = built_in_display_with_placement_limit(1225);
        fake.journal_path = Some(path.clone());
        switch_built_in(&mut isolation, &mut fake, &windows, &screens, "2").unwrap();
        let parked = rect(2055, 1225, 2008, 1194);
        assert_eq!(fake.written[0].frame, rect(2055, 1328, 2008, 1194));
        assert_eq!(fake.frames[&1], parked);
        for window in &windows {
            assert!(hidden(fake.frames[&window.id], &fake.topology));
        }
        assert_eq!(isolation.parked_ids(), [1, 2, 3].into());
        assert_eq!(
            isolation.parked_geometry(1),
            Some((windows[0].frame, parked))
        );
        let journal = read(&path).unwrap();
        assert!(journal.pending.is_empty());
        assert_eq!(journal.entries[0].parked, parked);

        let topology = fake.topology.clone();
        let mut reopened = Isolation::open(Ok(path.clone()));
        let report = reopened
            .release_excluded(&mut fake, &screens, Some(&topology), |_, _| true)
            .unwrap();
        assert_eq!(report.released_ids, [1, 2, 3].into());
        for window in &windows {
            assert_eq!(fake.frames[&window.id], window.frame);
        }
        assert!(read(&path).unwrap().entries.is_empty());
    }

    #[test]
    fn restores_windows_from_clamped_parking_frames_when_switching_back() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("recovery.json");
        let mut isolation = Isolation::open(Ok(path.clone()));
        let (mut fake, windows, screens) = built_in_display_with_placement_limit(1225);
        switch_built_in(&mut isolation, &mut fake, &windows, &screens, "2").unwrap();
        switch_built_in(&mut isolation, &mut fake, &windows, &screens, "1").unwrap();
        for window in &windows {
            assert_eq!(fake.frames[&window.id], window.frame);
        }
        assert!(!isolation.has_entries());
        assert!(read(&path).unwrap().entries.is_empty());
    }

    #[test]
    fn rolls_back_when_an_app_holds_a_window_high_enough_to_show_it() {
        for lowest_top in [900, 1250] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("recovery.json");
            let mut isolation = Isolation::open(Ok(path.clone()));
            let (mut fake, mut windows, screens) =
                built_in_display_with_placement_limit(lowest_top);
            if lowest_top == 1250 {
                fake.sliver = Some((100, 0));
            }
            windows.truncate(1);
            let error =
                switch_built_in(&mut isolation, &mut fake, &windows, &screens, "2").unwrap_err();
            assert!(error.contains("requested frame"), "{error}");
            assert!(!error.contains("pending"), "{error}");
            assert_eq!(fake.frames[&1], windows[0].frame);
            assert!(read(&path).unwrap().entries.is_empty());
            assert!(!isolation.needs_recovery());
        }
        let topology = vec![(1, rect(0, 0, 2056, 1329))];
        assert!(hidden(rect(2055, 1225, 2008, 1194), &topology));
        assert!(!hidden(rect(2055, 900, 2008, 1194), &topology));
        assert!(!hidden(rect(2016, 1225, 2008, 1194), &topology));
        assert!(!hidden(rect(1990, 1225, 2008, 1194), &topology));
        assert!(!hidden(rect(2055, 1225, 2008, 90), &topology));
        let adjacent = vec![topology[0], (2, rect(2056, 1000, 1920, 1080))];
        assert!(!hidden(rect(2055, 1225, 2008, 1194), &adjacent));
    }

    #[test]
    fn admits_any_arrangement_and_names_displays_with_both_bottom_corners_blocked() {
        let (_, _, screens) = window_setup();
        let topology = vec![(1, rect(0, 0, 1000, 640)), (2, rect(-300, 0, 300, 550))];
        assert_eq!(admit(&topology, &screens), Ok(None));
        assert!(admit(&topology, &[]).is_err());
        let dir = tempfile::tempdir().unwrap();
        let mut isolation = Isolation::open(Ok(dir.path().join("recovery.json")));
        assert_eq!(isolation.admission(&topology, &screens), Ok(None));
        isolation.decline("A move failed.".into());
        assert_eq!(
            isolation.admission(&topology, &screens),
            Err("A move failed.".into())
        );
        assert!(Isolation::default().admission(&topology, &screens).is_err());

        let screens = vec![
            screen("M", rect(0, 25, 1000, 575), true),
            screen("L", rect(-1000, 300, 1000, 600), false),
            screen("R", rect(1000, 300, 1000, 600), false),
        ];
        let topology = vec![
            (1, rect(0, 0, 1000, 600)),
            (2, rect(-1000, 300, 1000, 600)),
            (3, rect(1000, 300, 1000, 600)),
        ];
        let note = admit(&topology, &screens).unwrap().unwrap();
        assert!(note.contains("both bottom corners of M"), "{note}");
        assert!(note.contains("sliver"), "{note}");
        let hidden = parking_frame(rect(0, 0, 400, 300), topology[0], &topology).unwrap();
        assert_eq!(hidden.y, 599);
        assert!(blocked_area(hidden, 1, &topology) > 0);
    }
}
