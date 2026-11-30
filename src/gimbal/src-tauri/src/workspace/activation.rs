//! Serialises profile activations and layout restores, reporting only what was observed.

use std::path::Path;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::runtime::{
    action::{Action, AppId, CommandSpec, Platform, PlatformTargets, Target},
    executor::{Launcher, RunOutcome, SystemLauncher, run},
    trust::TrustStore,
};

use super::{
    activity::{ActivityEntry, ActivityState},
    apps,
    layout::{
        Display, LayoutOutcome, Placement, PlacementResult, WAYLAND_GUIDANCE, WindowAccess,
        restore_on, select, summarize_placements,
    },
    profiles::Profile,
};

/// Mirrors `ActivationMode` in `src/workspace/api.ts`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum ActivationMode {
    Activate,
    Restore,
}

/// Mirrors `Activation` in `src/workspace/api.ts`.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Activation {
    id: u32,
    profile_name: String,
    mode: ActivationMode,
    state: ActivationState,
    items: Vec<ItemProgress>,
    #[serde(skip_serializing_if = "Option::is_none")]
    layout: Option<LayoutOutcome>,
}

/// Mirrors `ActivationState` in `src/workspace/api.ts`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
enum ActivationState {
    Running,
    Cancelling,
    Finished,
    Cancelled,
}

/// Mirrors `ItemProgress` in `src/workspace/api.ts`.
#[derive(Clone, Debug, Serialize)]
struct ItemProgress {
    id: String,
    label: String,
    result: ItemResult,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    placements: Vec<PlacementResult>,
}

/// Mirrors `ItemResult` in `src/workspace/api.ts`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub(super) enum ItemResult {
    Pending,
    Running,
    Cancelled,
    HandedOff,
    Reused,
    AlreadyRequested,
    Completed,
    Unavailable,
    Failed { reason: String },
}

impl Activation {
    /// A short account of what did not fully succeed, or `None` when every
    /// item ran and any layout was restored. A leader-started activation
    /// shows it in the overlay, so a partial result is never reported as
    /// success just because nobody was watching the workspace page.
    pub(super) fn shortfall(&self) -> Option<String> {
        let mut parts = Vec::new();
        let total = self.items.len();
        let failed: Vec<&ItemProgress> = self
            .items
            .iter()
            .filter(|item| matches!(item.result, ItemResult::Failed { .. }))
            .collect();
        if let Some(first) = failed.first()
            && let ItemResult::Failed { reason } = &first.result
        {
            parts.push(format!("{} failed.", of_items(failed.len(), total)));
            parts.push(format!("{}: {reason}", first.label));
        }
        let unavailable: Vec<&ItemProgress> = self
            .items
            .iter()
            .filter(|item| item.result == ItemResult::Unavailable)
            .collect();
        match self.mode {
            // An activation marks an item unavailable when it has no
            // target on this platform.
            ActivationMode::Activate if !unavailable.is_empty() => parts.push(format!(
                "{} {} unavailable on this platform.",
                of_items(unavailable.len(), total),
                is_are(unavailable.len())
            )),
            // A restore marks an item unavailable when none of its windows
            // could be placed; each placement says why.
            ActivationMode::Restore => {
                for item in unavailable {
                    let reason = item
                        .placements
                        .iter()
                        .find_map(|placement| match placement {
                            PlacementResult::Skipped { message } => Some(message.as_str()),
                            _ => None,
                        });
                    parts.push(match reason {
                        Some(reason) => format!("{} was not placed: {reason}", item.label),
                        None => format!("{} was not placed.", item.label),
                    });
                }
            }
            ActivationMode::Activate => {}
        }
        if self.state == ActivationState::Cancelled {
            let skipped = self
                .items
                .iter()
                .filter(|item| item.result == ItemResult::Cancelled)
                .count();
            parts.push(if skipped == 0 {
                "It was cancelled.".into()
            } else {
                format!(
                    "It was cancelled, so {} {} skipped.",
                    of_items(skipped, total),
                    if skipped == 1 { "was" } else { "were" }
                )
            });
        }
        match &self.layout {
            Some(
                LayoutOutcome::Partial { message }
                | LayoutOutcome::Unavailable { message }
                | LayoutOutcome::Failed { message },
            ) => parts.push(message.clone()),
            Some(LayoutOutcome::Restored { .. }) | None => {}
        }
        let verb = match self.mode {
            ActivationMode::Activate => "activated",
            ActivationMode::Restore => "restored",
        };
        (!parts.is_empty()).then(|| {
            let sentences: Vec<String> = parts.iter().map(|part| sentence(part)).collect();
            format!(
                "{} was not fully {verb}. {}",
                self.profile_name,
                sentences.join(" ")
            )
        })
    }
}

impl Activation {
    /// What the activity log keeps of this run, ended at `at`, or `None`
    /// while it is still running.
    pub(super) fn activity(&self, at: u64) -> Option<ActivityEntry> {
        let state = match self.state {
            ActivationState::Finished => ActivityState::Finished,
            ActivationState::Cancelled => ActivityState::Cancelled,
            ActivationState::Running | ActivationState::Cancelling => return None,
        };
        let done = self
            .items
            .iter()
            .filter(|item| {
                matches!(
                    item.result,
                    ItemResult::HandedOff
                        | ItemResult::Reused
                        | ItemResult::AlreadyRequested
                        | ItemResult::Completed
                )
            })
            .count();
        Some(ActivityEntry {
            at,
            mode: self.mode,
            state,
            total: self.items.len(),
            done,
            note: self.shortfall().or_else(|| self.reused()),
        })
    }

    /// "Slack was already running.", for an activation that reused apps.
    fn reused(&self) -> Option<String> {
        if self.mode != ActivationMode::Activate {
            return None;
        }
        let labels: Vec<&str> = self
            .items
            .iter()
            .filter(|item| item.result == ItemResult::Reused)
            .map(|item| item.label.trim())
            .collect();
        let names = match labels.as_slice() {
            [] => return None,
            [one] => return Some(format!("{one} was already running.")),
            [first, second] => format!("{first} and {second}"),
            [first, second, third] => format!("{first}, {second} and {third}"),
            [first, second, rest @ ..] => format!("{first}, {second} and {} more", rest.len()),
        };
        Some(format!("{names} were already running."))
    }
}

/// "1 of 1 item", "2 of 3 items".
fn of_items(count: usize, total: usize) -> String {
    let noun = if total == 1 { "item" } else { "items" };
    format!("{count} of {total} {noun}")
}

fn is_are(count: usize) -> &'static str {
    if count == 1 { "is" } else { "are" }
}

/// Ends `text` with a full stop unless it already ends a sentence, so
/// reasons from commands and adapters join into readable text.
fn sentence(text: &str) -> String {
    let text = text.trim();
    if text.ends_with(['.', '!', '?']) {
        text.to_string()
    } else {
        format!("{text}.")
    }
}

#[derive(Default)]
pub(super) struct Activations(Mutex<Option<Activation>>);

impl Activations {
    fn update<T>(&self, f: impl FnOnce(&mut Option<Activation>) -> T) -> T {
        f(&mut self.0.lock().unwrap_or_else(|error| error.into_inner()))
    }

    pub(super) fn current(&self) -> Option<Activation> {
        self.update(|active| active.clone())
    }

    pub(super) fn start(&self, profile: &Profile) -> Result<Activation, String> {
        if profile.items.is_empty() {
            return Err("Add an item before activating this profile.".into());
        }
        self.reserve(
            profile.name.clone(),
            ActivationMode::Activate,
            &profile.items,
        )
    }

    /// Reserves a layout restore that reports only the given items.
    pub(super) fn start_restore(
        &self,
        profile: &Profile,
        items: &[Action],
    ) -> Result<Activation, String> {
        self.reserve(profile.name.clone(), ActivationMode::Restore, items)
    }

    fn reserve(
        &self,
        profile_name: String,
        mode: ActivationMode,
        items: &[Action],
    ) -> Result<Activation, String> {
        self.update(|active| {
            if active.as_ref().is_some_and(|plan| {
                matches!(
                    plan.state,
                    ActivationState::Running | ActivationState::Cancelling
                )
            }) {
                return Err("A workspace profile is already activating.".into());
            }
            let next = Activation {
                id: active.as_ref().map_or(1, |plan| plan.id.wrapping_add(1)),
                profile_name,
                mode,
                state: ActivationState::Running,
                items: items
                    .iter()
                    .map(|item| ItemProgress {
                        id: item.id.clone(),
                        label: item.label.clone(),
                        result: ItemResult::Pending,
                        placements: Vec::new(),
                    })
                    .collect(),
                layout: None,
            };
            *active = Some(next.clone());
            Ok(next)
        })
    }

    pub(super) fn cancel(&self, id: u32) -> Option<Activation> {
        self.update(|active| {
            if let Some(plan) = active.as_mut()
                && plan.id == id
                && plan.state == ActivationState::Running
            {
                plan.state = ActivationState::Cancelling;
            }
            active.clone()
        })
    }

    pub(super) fn cancelling(&self) -> bool {
        self.update(|active| {
            active
                .as_ref()
                .is_some_and(|plan| plan.state == ActivationState::Cancelling)
        })
    }

    #[cfg(test)]
    fn execute(&self, profile: Profile, mut run_item: impl FnMut(&Action) -> ItemResult) {
        self.execute_with_layout(
            &profile.items,
            |action| (run_item(action), Vec::new()),
            |_, _| None,
        );
    }

    pub(super) fn execute_with_layout(
        &self,
        items: &[Action],
        mut run_item: impl FnMut(&Action) -> (ItemResult, Vec<PlacementResult>),
        finish_layout: impl FnOnce(bool, &[PlacementResult]) -> Option<LayoutOutcome>,
    ) {
        let mut collected = Vec::new();
        for (index, action) in items.iter().enumerate() {
            let go = self.update(|active| {
                let plan = active
                    .as_mut()
                    .expect("activation reserved before execution");
                if plan.state == ActivationState::Cancelling {
                    return false;
                }
                plan.items[index].result = ItemResult::Running;
                true
            });
            if !go {
                break;
            }
            let (result, placements) = run_item(action);
            collected.extend(placements.iter().cloned());
            self.update(|active| {
                let item = &mut active.as_mut().expect("activation remains reserved").items[index];
                item.result = result;
                item.placements = placements;
            });
        }
        let cancelled = self.cancelling();
        let layout = finish_layout(cancelled, &collected);
        self.update(|active| {
            let plan = active.as_mut().expect("activation remains reserved");
            plan.layout = layout;
            plan.state = if plan.state == ActivationState::Cancelling {
                ActivationState::Cancelled
            } else {
                ActivationState::Finished
            };
            for item in &mut plan.items {
                if item.result == ItemResult::Pending {
                    item.result = ItemResult::Cancelled;
                    plan.state = ActivationState::Cancelled;
                }
            }
        });
    }
}

pub(super) fn execute_action(
    action: &Action,
    platform: Platform,
    trust: &TrustStore,
    launcher: &dyn Launcher,
    is_running: impl FnOnce(&AppId) -> bool,
    before_launch: impl FnOnce() -> Result<(), String>,
    requested_apps: &mut Vec<AppId>,
) -> ItemResult {
    let target = action.targets.for_platform(platform);
    if let Target::App { app } = target {
        if is_running(app) {
            return ItemResult::Reused;
        }
        if requested_apps.iter().any(|id| apps::same_identity(id, app)) {
            return ItemResult::AlreadyRequested;
        }
    }
    match target {
        Target::Unavailable => return ItemResult::Unavailable,
        Target::Folder { path } if !Path::new(path).is_dir() => {
            return ItemResult::Failed {
                reason: "The folder could not be found or opened.".into(),
            };
        }
        _ => {}
    }
    if let Err(reason) = before_launch() {
        return ItemResult::Failed { reason };
    }
    match run(action, platform, trust, launcher) {
        Ok(RunOutcome::HandedOff) => {
            if let Target::App { app } = target {
                requested_apps.push(app.clone());
            }
            ItemResult::HandedOff
        }
        Ok(RunOutcome::Exited { code: Some(0), .. }) => ItemResult::Completed,
        Ok(RunOutcome::Exited { code, stderr, .. }) => {
            let message = match code {
                Some(code) => format!("Command exited with code {code}."),
                None => "The command stopped before it could finish.".into(),
            };
            let detail: String = stderr.trim().chars().take(300).collect();
            let reason = if detail.is_empty() {
                message
            } else {
                format!("{message} {detail}")
            };
            ItemResult::Failed { reason }
        }
        Ok(RunOutcome::TimedOut) => ItemResult::Failed {
            reason: "The command timed out.".into(),
        },
        Err(error) => ItemResult::Failed {
            reason: error.to_string(),
        },
    }
}

pub(super) fn run_wayland_command(
    command: &CommandSpec,
    trust: &TrustStore,
    before_launch: impl FnOnce() -> Result<(), String>,
) -> LayoutOutcome {
    if let Err(message) = before_launch() {
        return LayoutOutcome::Failed { message };
    }
    let action = Action {
        id: "wayland-layout".into(),
        label: "Wayland compositor command".into(),
        targets: PlatformTargets {
            linux: Target::Command {
                command: command.clone(),
            },
            ..PlatformTargets::default()
        },
    };
    match run(&action, Platform::Linux, trust, &SystemLauncher) {
        Ok(RunOutcome::Exited { code: Some(0), .. }) => LayoutOutcome::Partial {
            message: "Ran the configured Wayland compositor command. Wayland does not report native window positions back to Gimbal.".into(),
        },
        Ok(RunOutcome::Exited { code, stderr, .. }) => {
            let base = match code {
                Some(code) => format!("Wayland compositor command exited with code {code}."),
                None => "The Wayland compositor command stopped before it could finish.".into(),
            };
            let detail: String = stderr.trim().chars().take(300).collect();
            let message = if detail.is_empty() {
                base
            } else {
                format!("{base} {detail}")
            };
            LayoutOutcome::Failed { message }
        }
        Ok(RunOutcome::TimedOut) => LayoutOutcome::Failed {
            message: "The Wayland compositor command timed out.".into(),
        },
        Ok(RunOutcome::HandedOff) => LayoutOutcome::Partial {
            message: "Handed off the configured Wayland compositor command.".into(),
        },
        Err(error) => LayoutOutcome::Failed {
            message: error.to_string(),
        },
    }
}

pub(super) enum LayoutPlan<'a, D> {
    None,
    Wayland {
        command: Option<&'a CommandSpec>,
        has_linux_layouts: bool,
    },
    Unavailable(String),
    Selected {
        desktop: D,
        displays: Vec<Display>,
        placements: &'a [Placement],
        exact_topology: bool,
    },
}

pub(super) fn plan_layout<'a, D>(
    profile: &'a Profile,
    platform: Platform,
    wayland: bool,
    open_desktop: impl FnOnce() -> Result<(D, Vec<Display>), String>,
) -> LayoutPlan<'a, D> {
    let has_platform_layouts = profile
        .layouts
        .iter()
        .any(|layout| layout.platform == platform && !layout.placements.is_empty());
    if wayland && platform == Platform::Linux {
        if profile.wayland_command.is_none() && !has_platform_layouts {
            return LayoutPlan::None;
        }
        return LayoutPlan::Wayland {
            command: profile.wayland_command.as_ref(),
            has_linux_layouts: has_platform_layouts,
        };
    }
    if !has_platform_layouts {
        return LayoutPlan::None;
    }
    let (desktop, displays) = match open_desktop() {
        Ok(ready) => ready,
        Err(reason) => return LayoutPlan::Unavailable(reason),
    };
    match select(&profile.layouts, platform, &displays) {
        Ok(Some((saved, exact_topology))) => LayoutPlan::Selected {
            desktop,
            displays,
            placements: &saved.placements,
            exact_topology,
        },
        Ok(None) => LayoutPlan::None,
        Err(reason) => LayoutPlan::Unavailable(reason),
    }
}

/// Rejects a restore before the desktop is opened when the profile has nothing to restore.
pub(super) fn check_restore(
    profile: &Profile,
    platform: Platform,
    wayland: bool,
) -> Result<(), String> {
    let has_platform_layout = profile
        .layouts
        .iter()
        .any(|layout| layout.platform == platform && !layout.placements.is_empty());
    let has_wayland_command = platform == Platform::Linux && profile.wayland_command.is_some();
    if has_platform_layout || has_wayland_command {
        Ok(())
    } else if wayland {
        Err(
            "Configure a display layout or trusted Wayland compositor command before restoring."
                .into(),
        )
    } else {
        Err("Add a display layout for this platform before restoring.".into())
    }
}

/// Lists the items a layout restore reports on.
///
/// Only items placed in the selected display setup are listed, so an item
/// placed only in another setup is left out instead of shown as unavailable.
/// When the desktop could not be read, every item placed in a setup for this
/// platform is listed so each one reports why.
pub(super) fn restore_items<D>(
    profile: &Profile,
    platform: Platform,
    plan: &LayoutPlan<'_, D>,
) -> Vec<Action> {
    let placed = |item: &Action| match plan {
        LayoutPlan::Selected { placements, .. } => placements
            .iter()
            .any(|placement| placement.item_id == item.id),
        LayoutPlan::Unavailable(_) => profile.layouts.iter().any(|layout| {
            layout.platform == platform
                && layout
                    .placements
                    .iter()
                    .any(|placement| placement.item_id == item.id)
        }),
        LayoutPlan::None | LayoutPlan::Wayland { .. } => false,
    };
    profile
        .items
        .iter()
        .filter(|item| placed(item))
        .cloned()
        .collect()
}

pub(super) fn restore_item_placements<D: WindowAccess>(
    plan: &LayoutPlan<'_, D>,
    item: &Action,
    platform: Platform,
    item_result: &ItemResult,
    waiting: bool,
    check: impl Fn() -> Result<(), String>,
) -> Vec<PlacementResult> {
    let LayoutPlan::Selected {
        desktop,
        displays,
        placements,
        ..
    } = plan
    else {
        return Vec::new();
    };
    let matching: Vec<&Placement> = placements
        .iter()
        .filter(|placement| placement.item_id == item.id)
        .collect();
    if matching.is_empty() {
        return Vec::new();
    }
    match (item.targets.for_platform(platform), item_result) {
        (Target::App { app }, ItemResult::Reused) => {
            restore_on(desktop, displays, app, &matching, false, check)
        }
        (Target::App { app }, ItemResult::HandedOff | ItemResult::AlreadyRequested) => {
            restore_on(desktop, displays, app, &matching, waiting, check)
        }
        _ => matching
            .iter()
            .map(|_| PlacementResult::skipped("Skipped because the application did not start."))
            .collect(),
    }
}

pub(super) fn restore_existing_item<D: WindowAccess>(
    plan: &LayoutPlan<'_, D>,
    item: &Action,
    platform: Platform,
    check: impl Fn() -> Result<(), String>,
) -> (ItemResult, Vec<PlacementResult>) {
    match plan {
        LayoutPlan::Unavailable(reason) => (
            ItemResult::Failed {
                reason: reason.clone(),
            },
            Vec::new(),
        ),
        LayoutPlan::Selected { placements, .. } => {
            let has_placements = placements
                .iter()
                .any(|placement| placement.item_id == item.id);
            if !has_placements {
                return (ItemResult::Unavailable, Vec::new());
            }
            let results =
                restore_item_placements(plan, item, platform, &ItemResult::Reused, false, check);
            let moved_any = results
                .iter()
                .any(|result| !matches!(result, PlacementResult::Skipped { .. }));
            let status = if moved_any {
                ItemResult::Reused
            } else {
                ItemResult::Unavailable
            };
            (status, results)
        }
        LayoutPlan::None | LayoutPlan::Wayland { .. } => (ItemResult::Unavailable, Vec::new()),
    }
}

pub(super) fn finalize_layout<D>(
    plan: &LayoutPlan<'_, D>,
    collected: &[PlacementResult],
    cancelled: bool,
    mode: ActivationMode,
    trust: &TrustStore,
    before_launch: impl FnOnce() -> Result<(), String>,
) -> Option<LayoutOutcome> {
    match plan {
        LayoutPlan::None => None,
        LayoutPlan::Unavailable(reason) => Some(LayoutOutcome::Unavailable {
            message: reason.clone(),
        }),
        LayoutPlan::Wayland {
            command: Some(command),
            ..
        } => {
            if cancelled {
                Some(LayoutOutcome::Unavailable {
                    message: "Skipped the Wayland compositor command after cancellation.".into(),
                })
            } else {
                Some(run_wayland_command(command, trust, before_launch))
            }
        }
        LayoutPlan::Wayland {
            command: None,
            has_linux_layouts: true,
        } => Some(LayoutOutcome::Unavailable {
            message: match mode {
                ActivationMode::Activate => {
                    format!("Applications were opened without placing windows. {WAYLAND_GUIDANCE}")
                }
                ActivationMode::Restore => WAYLAND_GUIDANCE.into(),
            },
        }),
        LayoutPlan::Wayland {
            command: None,
            has_linux_layouts: false,
        } => None,
        LayoutPlan::Selected { exact_topology, .. } => {
            match summarize_placements(collected, *exact_topology) {
                Some(outcome) => Some(outcome),
                None if mode == ActivationMode::Restore => Some(LayoutOutcome::Unavailable {
                    message: "This display setup has no window placements configured.".into(),
                }),
                None => None,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::BTreeMap;

    use super::*;
    use crate::runtime::action::{CommandMode, CommandSpec, PlatformTargets};
    use crate::workspace::layout::{Rect, RelativeRect, SavedLayout, Window};

    #[derive(Default)]
    struct FakeLauncher(Cell<usize>);

    impl Launcher for FakeLauncher {
        fn spawn_detached(&self, _: &str, _: &[String]) -> Result<(), String> {
            self.0.set(self.0.get() + 1);
            Ok(())
        }
    }

    struct FakeDesktop {
        windows: Vec<Window<u32>>,
        placed: RefCell<Vec<(u32, Rect)>>,
    }

    impl WindowAccess for FakeDesktop {
        type Handle = u32;

        fn windows(&self, _: &AppId) -> Result<Vec<Window<Self::Handle>>, String> {
            Ok(self
                .windows
                .iter()
                .map(|w| Window {
                    handle: w.handle,
                    title: w.title.clone(),
                    frame: w.frame,
                })
                .collect())
        }

        fn place(&self, window: &Self::Handle, _: &AppId, rect: Rect) -> Result<(), String> {
            self.placed.borrow_mut().push((*window, rect));
            Ok(())
        }
    }

    fn action(label: &str, linux: Target) -> Action {
        Action {
            id: label.into(),
            label: label.into(),
            targets: PlatformTargets {
                linux,
                ..PlatformTargets::default()
            },
        }
    }

    fn app(id: &str) -> Target {
        Target::App {
            app: AppId::DesktopId { id: id.into() },
        }
    }

    fn profile() -> Profile {
        Profile {
            id: "work".into(),
            name: "Work".into(),
            layouts: Vec::new(),
            wayland_command: None,
            color: None,
            glyph: None,
            items: vec![
                action("Browser", app("org.example.Browser")),
                action("Editor", app("org.example.Editor.desktop")),
                action("Duplicate editor", app("org.example.Editor")),
                action("Unavailable", Target::Unavailable),
            ],
        }
    }

    #[test]
    fn reuses_running_apps_and_hands_off_missing_apps_once() {
        let activations = Activations::default();
        let launcher = FakeLauncher::default();
        let profile = profile();
        let run = |item: &Action, requested: &mut Vec<AppId>, editor_running| {
            execute_action(
                item,
                Platform::Linux,
                &TrustStore::default(),
                &launcher,
                |id| matches!(id, AppId::DesktopId { id } if id == "org.example.Browser" || editor_running),
                || Ok(()),
                requested,
            )
        };
        activations.start(&profile).unwrap();
        let mut requested = Vec::new();
        activations.execute(profile.clone(), |item| run(item, &mut requested, false));
        let first = activations.current().unwrap();
        assert_eq!(first.state, ActivationState::Finished);
        let result = |plan: Activation| {
            plan.items
                .into_iter()
                .map(|item| item.result)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            result(first.clone()),
            vec![
                ItemResult::Reused,
                ItemResult::HandedOff,
                ItemResult::AlreadyRequested,
                ItemResult::Unavailable,
            ]
        );

        let second = activations.start(&profile).unwrap();
        assert_ne!(first.id, second.id);
        let mut requested = Vec::new();
        activations.execute(profile, |item| run(item, &mut requested, true));
        assert_eq!(
            result(activations.current().unwrap()),
            vec![
                ItemResult::Reused,
                ItemResult::Reused,
                ItemResult::Reused,
                ItemResult::Unavailable,
            ]
        );
        assert_eq!(launcher.0.get(), 1);
    }

    #[test]
    fn shortfalls_report_failures_unavailable_items_cancellation_and_layouts() {
        let activations = Activations::default();
        let profile = profile();
        activations.start(&profile).unwrap();
        activations.execute(profile.clone(), |_| ItemResult::HandedOff);
        assert_eq!(activations.current().unwrap().shortfall(), None);

        activations.start(&profile).unwrap();
        activations.execute(profile.clone(), |item| match item.label.as_str() {
            // A reason without a full stop still ends its sentence.
            "Editor" => ItemResult::Failed {
                reason: "Not found (gtk-launch exited with code 2)".into(),
            },
            "Unavailable" => ItemResult::Unavailable,
            _ => ItemResult::Reused,
        });
        assert_eq!(
            activations.current().unwrap().shortfall().unwrap(),
            "Work was not fully activated. 1 of 4 items failed. Editor: Not found \
             (gtk-launch exited with code 2). 1 of 4 items is unavailable on this platform."
        );

        let next = activations.start(&profile).unwrap();
        activations.execute(profile.clone(), |_| {
            activations.cancel(next.id);
            ItemResult::HandedOff
        });
        assert_eq!(
            activations.current().unwrap().shortfall().unwrap(),
            "Work was not fully activated. It was cancelled, so 3 of 4 items were skipped."
        );

        // Cancelling during the only item skips nothing, and says no count.
        let single = Profile {
            items: profile.items[..1].to_vec(),
            ..profile.clone()
        };
        let only = activations.start(&single).unwrap();
        activations.execute(single.clone(), |_| {
            activations.cancel(only.id);
            ItemResult::HandedOff
        });
        assert_eq!(
            activations.current().unwrap().shortfall().unwrap(),
            "Work was not fully activated. It was cancelled."
        );

        activations.start(&single).unwrap();
        activations.execute(single.clone(), |_| ItemResult::Unavailable);
        assert_eq!(
            activations.current().unwrap().shortfall().unwrap(),
            "Work was not fully activated. 1 of 1 item is unavailable on this platform."
        );

        // A restore's unplaced window is not found, not unavailable here.
        activations.start_restore(&single, &single.items).unwrap();
        activations.execute_with_layout(
            &single.items,
            |_| {
                (
                    ItemResult::Unavailable,
                    vec![PlacementResult::Skipped {
                        message: "No matching window was found.".into(),
                    }],
                )
            },
            |_, _| {
                Some(LayoutOutcome::Unavailable {
                    message: "No windows were moved (1 placement skipped).".into(),
                })
            },
        );
        let message = activations.current().unwrap().shortfall().unwrap();
        assert_eq!(
            message,
            "Work was not fully restored. Browser was not placed: No matching window was found. \
             No windows were moved (1 placement skipped)."
        );
        assert!(!message.contains("unavailable on this platform"));
    }

    #[test]
    fn ended_runs_are_summarised_for_the_activity_log() {
        let activations = Activations::default();
        let mut profile = profile();
        profile.items = ["Slack", "Zoom", "Mail", "Docs", "Notes"]
            .iter()
            .map(|label| Action {
                id: label.to_lowercase(),
                label: (*label).into(),
                targets: PlatformTargets::default(),
            })
            .collect();
        let running = activations.start(&profile).unwrap();
        assert_eq!(running.activity(1), None);
        let mut results = vec![
            ItemResult::Reused,
            ItemResult::Reused,
            ItemResult::HandedOff,
            ItemResult::Completed,
            ItemResult::AlreadyRequested,
        ]
        .into_iter();
        activations.execute(profile.clone(), |_| results.next().unwrap());
        let entry = activations.current().unwrap().activity(42).unwrap();
        assert_eq!(entry.at, 42);
        assert_eq!(entry.mode, ActivationMode::Activate);
        assert_eq!(entry.state, ActivityState::Finished);
        assert_eq!((entry.done, entry.total), (5, 5));
        assert_eq!(
            entry.note.as_deref(),
            Some("Slack and Zoom were already running.")
        );

        // A shortfall wins over reused apps.
        activations.start(&profile).unwrap();
        let mut results = vec![
            ItemResult::Reused,
            ItemResult::Failed {
                reason: "No such app.".into(),
            },
        ]
        .into_iter();
        activations.execute(profile.clone(), |_| {
            results.next().unwrap_or(ItemResult::Reused)
        });
        let entry = activations.current().unwrap().activity(43).unwrap();
        assert_eq!(entry.done, 4);
        assert!(entry.note.unwrap().contains("1 of 5 items failed."));

        let mut reused = activations.current().unwrap();
        for item in &mut reused.items {
            item.result = ItemResult::Reused;
        }
        assert_eq!(
            reused.reused().as_deref(),
            Some("Slack, Zoom and 3 more were already running.")
        );
        reused.items.truncate(3);
        assert_eq!(
            reused.reused().as_deref(),
            Some("Slack, Zoom and Mail were already running.")
        );
        reused.items.truncate(1);
        assert_eq!(
            reused.reused().as_deref(),
            Some("Slack was already running.")
        );
        reused.mode = ActivationMode::Restore;
        assert_eq!(reused.reused(), None);

        // A cancelled run records how far it got.
        activations.start(&profile).unwrap();
        let id = activations.current().unwrap().id;
        activations.execute(profile, |_| {
            activations.cancel(id);
            ItemResult::Completed
        });
        let entry = activations.current().unwrap().activity(44).unwrap();
        assert_eq!(entry.state, ActivityState::Cancelled);
        assert_eq!((entry.done, entry.total), (1, 5));
        assert!(entry.note.unwrap().contains("cancelled"));
    }

    #[test]
    fn switching_folders_during_lookup_prevents_launch() {
        use super::super::{MOVED, ensure_folder};
        use crate::runtime::config::ConfigStore;

        let active_folder = Cell::new("original");
        let check_folder = || ensure_folder(&ConfigStore::new(active_folder.get()), "original");
        assert!(check_folder().is_ok());
        let launcher = FakeLauncher::default();
        let mut requested_apps = Vec::new();
        let result = execute_action(
            &action("Editor", app("org.example.Editor")),
            Platform::Linux,
            &TrustStore::default(),
            &launcher,
            |_| {
                active_folder.set("other");
                false
            },
            check_folder,
            &mut requested_apps,
        );
        assert_eq!(
            result,
            ItemResult::Failed {
                reason: MOVED.into()
            }
        );
        assert_eq!(launcher.0.get(), 0);
        assert!(requested_apps.is_empty());
    }

    #[test]
    fn cancellation_stops_the_queue_and_guards_against_overlapping_runs() {
        let activations = Activations::default();
        let profile = profile();
        let first = activations.start(&profile).unwrap();
        assert!(activations.start(&profile).is_err());
        assert_eq!(
            activations.cancel(first.id.wrapping_add(1)).unwrap().state,
            ActivationState::Running
        );
        let attempts = Cell::new(0);
        activations.execute(profile.clone(), |_| {
            attempts.set(attempts.get() + 1);
            let progress = activations.cancel(first.id).unwrap();
            assert_eq!(progress.state, ActivationState::Cancelling);
            assert_eq!(progress.items[0].result, ItemResult::Running);
            assert!(activations.start(&profile).is_err());
            ItemResult::HandedOff
        });
        assert_eq!(attempts.get(), 1);
        let progress = activations.current().unwrap();
        assert_eq!(progress.state, ActivationState::Cancelled);
        assert_eq!(progress.items[0].result, ItemResult::HandedOff);
        assert!(
            progress.items[1..]
                .iter()
                .all(|item| item.result == ItemResult::Cancelled)
        );
        assert!(activations.start(&profile).is_ok());
    }

    #[test]
    fn trusted_commands_run_once_through_failure_and_cancellation() {
        let temp = tempfile::tempdir().unwrap();
        let platform = Platform::current();
        let mut trust = TrustStore::load(temp.path());
        let mut trusted_item = |label: &str, log: &str, code: u32| {
            let exit = if platform == Platform::Windows {
                format!(" & exit /b {code}")
            } else {
                format!("; exit {code}")
            };
            let command = CommandSpec {
                mode: CommandMode::Shell {
                    script: format!("echo ran>>{log}{exit}"),
                },
                cwd: Some(temp.path().display().to_string()),
                env: vec![],
                timeout_ms: 5000,
                max_output_bytes: 1024,
            };
            trust.set(&command, true).unwrap();
            let mut item = action(label, Target::Unavailable);
            let target = Target::Command { command };
            match platform {
                Platform::Windows => item.targets.windows = target,
                Platform::Macos => item.targets.macos = target,
                Platform::Linux => item.targets.linux = target,
            }
            item
        };
        let profile = Profile {
            items: vec![
                trusted_item("Fail", "failed.log", 7),
                trusted_item("Complete", "complete.log", 0),
                trusted_item("Skip", "skipped.log", 0),
            ],
            ..profile()
        };
        let activations = Activations::default();
        let first = activations.start(&profile).unwrap();
        activations.execute(profile, |item| {
            let outcome = execute_action(
                item,
                platform,
                &trust,
                &FakeLauncher::default(),
                |_| false,
                || Ok(()),
                &mut Vec::new(),
            );
            if item.label == "Complete" {
                activations.cancel(first.id);
            }
            outcome
        });

        let progress = activations.current().unwrap();
        assert_eq!(progress.state, ActivationState::Cancelled);
        assert!(
            matches!(&progress.items[0].result, ItemResult::Failed { reason } if reason.contains("code 7"))
        );
        assert_eq!(progress.items[1].result, ItemResult::Completed);
        assert_eq!(progress.items[2].result, ItemResult::Cancelled);
        for log in ["failed.log", "complete.log"] {
            let contents = std::fs::read_to_string(temp.path().join(log)).unwrap();
            assert_eq!(contents.lines().map(str::trim).collect::<Vec<_>>(), ["ran"]);
        }
        assert!(!temp.path().join("skipped.log").exists());
    }

    #[test]
    fn activation_reports_failures_and_continues_without_retrying() {
        let temp = tempfile::tempdir().unwrap();
        let missing = temp.path().join("missing");
        let profile = Profile {
            items: vec![
                action(
                    "Folder",
                    Target::Folder {
                        path: missing.display().to_string(),
                    },
                ),
                action(
                    "Imported",
                    Target::Command {
                        command: CommandSpec {
                            mode: CommandMode::Shell {
                                script: "echo imported".into(),
                            },
                            env: vec![],
                            cwd: None,
                            timeout_ms: 1000,
                            max_output_bytes: 1024,
                        },
                    },
                ),
                action(
                    "URL",
                    Target::Url {
                        url: "https://example.com".into(),
                    },
                ),
            ],
            ..profile()
        };
        let activations = Activations::default();
        let launcher = FakeLauncher::default();
        let attempts = Cell::new(0);
        activations.start(&profile).unwrap();
        activations.execute(profile, |item| {
            attempts.set(attempts.get() + 1);
            execute_action(
                item,
                Platform::Linux,
                &TrustStore::default(),
                &launcher,
                |_| false,
                || Ok(()),
                &mut Vec::new(),
            )
        });
        let progress = activations.current().unwrap();
        assert_eq!(progress.state, ActivationState::Finished);
        assert!(
            matches!(&progress.items[0].result, ItemResult::Failed { reason } if reason.contains("folder"))
        );
        assert!(
            matches!(&progress.items[1].result, ItemResult::Failed { reason } if reason.contains("Trust this command"))
        );
        assert_eq!(progress.items[2].result, ItemResult::HandedOff);
        assert_eq!(attempts.get(), 3);
        assert_eq!(launcher.0.get(), 1);
    }

    #[test]
    fn restores_layout_and_reports_unavailable_and_wayland_honestly() {
        let mut laid_out = profile();
        laid_out.layouts.push(SavedLayout {
            platform: Platform::Linux,
            displays: vec!["DP-1".into()],
            display_names: BTreeMap::new(),
            placements: vec![Placement {
                id: "p1".into(),
                item_id: "Browser".into(),
                title: String::new(),
                display_id: "DP-1".into(),
                rect: RelativeRect {
                    x: 0,
                    y: 0,
                    width: 50,
                    height: 100,
                },
            }],
        });

        // Native restore places matched window without launching.
        let desktop = FakeDesktop {
            windows: vec![Window {
                handle: 11,
                title: "Browser".into(),
                frame: Rect {
                    x: 0,
                    y: 0,
                    width: 800,
                    height: 600,
                },
            }],
            placed: RefCell::new(Vec::new()),
        };
        let displays = vec![Display {
            id: "DP-1".into(),
            name: "Desk".into(),
            work_area: Rect {
                x: 0,
                y: 0,
                width: 2000,
                height: 1000,
            },
            primary: true,
        }];
        let plan = plan_layout(&laid_out, Platform::Linux, false, || {
            Ok((desktop, displays))
        });
        let activations = Activations::default();
        assert_eq!(check_restore(&laid_out, Platform::Linux, false), Ok(()));
        let items = restore_items(&laid_out, Platform::Linux, &plan);
        let started = activations.start_restore(&laid_out, &items).unwrap();
        assert_eq!(started.mode, ActivationMode::Restore);
        assert_eq!(started.items.len(), 1);
        activations.execute_with_layout(
            &items,
            |item| restore_existing_item(&plan, item, Platform::Linux, || Ok(())),
            |cancelled, collected| {
                finalize_layout(
                    &plan,
                    collected,
                    cancelled,
                    ActivationMode::Restore,
                    &TrustStore::default(),
                    || Ok(()),
                )
            },
        );
        let done = activations.current().unwrap();
        assert_eq!(
            done.layout,
            Some(LayoutOutcome::Restored {
                message: "Restored 1 window.".into()
            })
        );
        assert_eq!(done.items[0].result, ItemResult::Reused);
        assert_eq!(done.items[0].placements.len(), 1);

        // Unavailable adapter reports permission/capability failure without claiming Reused.
        let denied = plan_layout::<FakeDesktop>(&laid_out, Platform::Linux, false, || {
            Err("Permission denied.".into())
        });
        let (denied_item, denied_placements) =
            restore_existing_item(&denied, &laid_out.items[0], Platform::Linux, || Ok(()));
        assert_eq!(
            denied_item,
            ItemResult::Failed {
                reason: "Permission denied.".into()
            }
        );
        assert!(denied_placements.is_empty());
        assert_eq!(restore_items(&laid_out, Platform::Linux, &denied).len(), 1);
        assert_eq!(
            finalize_layout(
                &denied,
                &[],
                false,
                ActivationMode::Activate,
                &TrustStore::default(),
                || Ok(()),
            ),
            Some(LayoutOutcome::Unavailable {
                message: "Permission denied.".into()
            })
        );

        // Empty selected topology in Restore mode reports Unavailable instead of Restored.
        let empty_selected: LayoutPlan<'_, FakeDesktop> = LayoutPlan::Selected {
            desktop: FakeDesktop {
                windows: Vec::new(),
                placed: RefCell::new(Vec::new()),
            },
            displays: Vec::new(),
            placements: &[],
            exact_topology: true,
        };
        assert_eq!(
            restore_existing_item(&empty_selected, &laid_out.items[0], Platform::Linux, || Ok(
                ()
            )),
            (ItemResult::Unavailable, Vec::new())
        );
        assert!(matches!(
            finalize_layout(
                &empty_selected,
                &[],
                false,
                ActivationMode::Restore,
                &TrustStore::default(),
                || Ok(()),
            ),
            Some(LayoutOutcome::Unavailable { message }) if message.contains("no window placements")
        ));

        // Wayland without compositor command reports launch-only honestly.
        let wayland_only = plan_layout::<FakeDesktop>(&laid_out, Platform::Linux, true, || {
            panic!("Wayland must not open native X11 desktop")
        });
        assert!(matches!(
            finalize_layout(
                &wayland_only,
                &[],
                false,
                ActivationMode::Activate,
                &TrustStore::default(),
                || Ok(()),
            ),
            Some(LayoutOutcome::Unavailable { message }) if message.contains("without placing windows")
        ));
    }

    #[test]
    fn restore_lists_only_items_placed_in_the_selected_display_setup() {
        let placement = |item_id: &str, display_id: &str| Placement {
            id: format!("{item_id}-{display_id}"),
            item_id: item_id.into(),
            title: String::new(),
            display_id: display_id.into(),
            rect: RelativeRect {
                x: 0,
                y: 0,
                width: 100,
                height: 100,
            },
        };
        let mut profile = profile();
        profile.layouts = vec![
            SavedLayout {
                platform: Platform::Linux,
                displays: vec!["eDP-1".into()],
                display_names: BTreeMap::new(),
                placements: vec![placement("Editor", "eDP-1")],
            },
            SavedLayout {
                platform: Platform::Linux,
                displays: vec!["DP-1".into()],
                display_names: BTreeMap::new(),
                placements: vec![placement("Browser", "DP-1")],
            },
        ];
        let desk = vec![Display {
            id: "DP-1".into(),
            name: "Desk".into(),
            work_area: Rect {
                x: 0,
                y: 0,
                width: 2560,
                height: 1440,
            },
            primary: true,
        }];
        let window = |handle, title: &str| Window {
            handle,
            title: title.into(),
            frame: Rect {
                x: 0,
                y: 0,
                width: 800,
                height: 600,
            },
        };
        let desktop = FakeDesktop {
            windows: vec![window(21, "Browser")],
            placed: RefCell::new(Vec::new()),
        };
        let plan = plan_layout(&profile, Platform::Linux, false, || Ok((desktop, desk)));
        let items = restore_items(&profile, Platform::Linux, &plan);
        assert_eq!(
            items
                .iter()
                .map(|item| item.id.as_str())
                .collect::<Vec<_>>(),
            ["Browser"]
        );

        let activations = Activations::default();
        let started = activations.start_restore(&profile, &items).unwrap();
        assert_eq!(started.items.len(), 1);
        activations.execute_with_layout(
            &items,
            |item| restore_existing_item(&plan, item, Platform::Linux, || Ok(())),
            |cancelled, collected| {
                finalize_layout(
                    &plan,
                    collected,
                    cancelled,
                    ActivationMode::Restore,
                    &TrustStore::default(),
                    || Ok(()),
                )
            },
        );
        let done = activations.current().unwrap();
        assert_eq!(
            done.items
                .iter()
                .map(|item| (item.id.as_str(), &item.result))
                .collect::<Vec<_>>(),
            [("Browser", &ItemResult::Reused)]
        );
        assert!(
            done.items
                .iter()
                .all(|item| item.result != ItemResult::Unavailable)
        );

        // Nothing to restore on Wayland without a command or on a platform
        // without layouts, and a Wayland plan lists no native items.
        assert!(check_restore(&profile, Platform::Windows, false).is_err());
        let mut no_layouts = profile.clone();
        no_layouts.layouts.clear();
        assert!(
            check_restore(&no_layouts, Platform::Linux, true)
                .is_err_and(|message| message.contains("Wayland compositor command"))
        );
        let wayland = plan_layout::<FakeDesktop>(&profile, Platform::Linux, true, || {
            panic!("Wayland must not open native X11 desktop")
        });
        assert!(restore_items(&profile, Platform::Linux, &wayland).is_empty());
    }

    /// Lists no windows until the given call, then one "Main" window.
    struct StartingDesktop {
        ready_on: usize,
        calls: Cell<usize>,
        placed: RefCell<Vec<(u32, Rect)>>,
    }

    impl WindowAccess for StartingDesktop {
        type Handle = u32;

        fn windows(&self, _: &AppId) -> Result<Vec<Window<Self::Handle>>, String> {
            self.calls.set(self.calls.get() + 1);
            if self.calls.get() < self.ready_on {
                return Ok(Vec::new());
            }
            Ok(vec![Window {
                handle: 7,
                title: "Main".into(),
                frame: Rect {
                    x: 0,
                    y: 0,
                    width: 400,
                    height: 300,
                },
            }])
        }

        fn place(&self, window: &Self::Handle, _: &AppId, rect: Rect) -> Result<(), String> {
            self.placed.borrow_mut().push((*window, rect));
            Ok(())
        }
    }

    #[test]
    fn activation_places_launched_windows_and_skips_failed_launches() {
        let placements = [Placement {
            id: "editor-desk".into(),
            item_id: "Editor".into(),
            title: String::new(),
            display_id: "DP-1".into(),
            rect: RelativeRect {
                x: 0,
                y: 0,
                width: 100,
                height: 100,
            },
        }];
        let plan = |ready_on| LayoutPlan::Selected {
            desktop: StartingDesktop {
                ready_on,
                calls: Cell::new(0),
                placed: RefCell::new(Vec::new()),
            },
            displays: vec![Display {
                id: "DP-1".into(),
                name: "Desk".into(),
                work_area: Rect {
                    x: 0,
                    y: 0,
                    width: 1920,
                    height: 1080,
                },
                primary: true,
            }],
            placements: &placements,
            exact_topology: true,
        };
        let editor = action("Editor", app("org.example.Editor"));

        // A launched app is polled until its window appears, then placed.
        let launched = plan(2);
        let results = restore_item_placements(
            &launched,
            &editor,
            Platform::Linux,
            &ItemResult::HandedOff,
            true,
            || Ok(()),
        );
        assert!(matches!(
            results.as_slice(),
            [PlacementResult::Restored { .. }]
        ));
        let LayoutPlan::Selected { desktop, .. } = &launched else {
            unreachable!()
        };
        assert_eq!(desktop.calls.get(), 2);
        assert_eq!(desktop.placed.borrow().len(), 1);

        // A failed launch skips its placements without looking for windows.
        let failed = plan(1);
        let results = restore_item_placements(
            &failed,
            &editor,
            Platform::Linux,
            &ItemResult::Failed {
                reason: "No such app.".into(),
            },
            true,
            || Ok(()),
        );
        assert_eq!(
            results,
            vec![PlacementResult::skipped(
                "Skipped because the application did not start."
            )]
        );
        let LayoutPlan::Selected { desktop, .. } = &failed else {
            unreachable!()
        };
        assert_eq!(desktop.calls.get(), 0);
        assert!(desktop.placed.borrow().is_empty());
    }

    #[test]
    fn activation_skips_the_wayland_command_after_cancellation() {
        let command = CommandSpec {
            mode: CommandMode::Shell {
                script: "echo arranged".into(),
            },
            cwd: None,
            env: Vec::new(),
            timeout_ms: 2000,
            max_output_bytes: 1024,
        };
        let plan: LayoutPlan<'_, FakeDesktop> = LayoutPlan::Wayland {
            command: Some(&command),
            has_linux_layouts: true,
        };
        let launched = Cell::new(false);
        let outcome = finalize_layout(
            &plan,
            &[],
            true,
            ActivationMode::Activate,
            &TrustStore::default(),
            || {
                launched.set(true);
                Ok(())
            },
        );
        assert_eq!(
            outcome,
            Some(LayoutOutcome::Unavailable {
                message: "Skipped the Wayland compositor command after cancellation.".into()
            })
        );
        assert!(!launched.get());
    }

    #[cfg(unix)]
    #[test]
    fn wayland_command_requires_trust_and_reports_partial_or_failure() {
        let temp = tempfile::tempdir().unwrap();
        let mut trust = TrustStore::load(temp.path());
        let ok_cmd = CommandSpec {
            mode: CommandMode::Shell {
                script: "echo arranged".into(),
            },
            cwd: None,
            env: Vec::new(),
            timeout_ms: 2000,
            max_output_bytes: 1024,
        };
        assert!(matches!(
            run_wayland_command(&ok_cmd, &trust, || Ok(())),
            LayoutOutcome::Failed { message } if message.contains("not trusted")
        ));
        trust.set(&ok_cmd, true).unwrap();
        assert!(matches!(
            run_wayland_command(&ok_cmd, &trust, || Ok(())),
            LayoutOutcome::Partial { message } if message.contains("Wayland compositor command")
        ));

        let fail_cmd = CommandSpec {
            mode: CommandMode::Shell {
                script: "echo nope >&2; exit 2".into(),
            },
            ..ok_cmd.clone()
        };
        trust.set(&fail_cmd, true).unwrap();
        assert!(matches!(
            run_wayland_command(&fail_cmd, &trust, || Ok(())),
            LayoutOutcome::Failed { message } if message.contains("code 2") && message.contains("nope")
        ));

        assert!(matches!(
            run_wayland_command(&ok_cmd, &trust, || Err("Folder switched.".into())),
            LayoutOutcome::Failed { message } if message == "Folder switched."
        ));
    }
}
