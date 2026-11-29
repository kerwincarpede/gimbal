//! Serialises profile activations and reports only what the executor observed.

use std::path::Path;
use std::sync::Mutex;

use serde::Serialize;

use crate::runtime::{
    action::{Action, AppId, Platform, Target},
    executor::{Launcher, RunOutcome, run},
    trust::TrustStore,
};

use super::{apps, profiles::Profile};

/// Mirrors `Activation` in `src/workspace/api.ts`.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Activation {
    id: u32,
    profile_name: String,
    state: ActivationState,
    items: Vec<ItemProgress>,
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
                profile_name: profile.name.clone(),
                state: ActivationState::Running,
                items: profile
                    .items
                    .iter()
                    .map(|item| ItemProgress {
                        id: item.id.clone(),
                        label: item.label.clone(),
                        result: ItemResult::Pending,
                    })
                    .collect(),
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

    pub(super) fn execute(
        &self,
        profile: Profile,
        mut run_item: impl FnMut(&Action) -> ItemResult,
    ) {
        for (index, action) in profile.items.iter().enumerate() {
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
            let result = run_item(action);
            self.update(|active| {
                active.as_mut().expect("activation remains reserved").items[index].result = result;
            });
        }
        self.update(|active| {
            let plan = active.as_mut().expect("activation remains reserved");
            plan.state = ActivationState::Finished;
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

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;
    use crate::runtime::action::{CommandMode, CommandSpec, PlatformTargets};

    #[derive(Default)]
    struct FakeLauncher(Cell<usize>);

    impl Launcher for FakeLauncher {
        fn spawn_detached(&self, _: &str, _: &[String]) -> Result<(), String> {
            self.0.set(self.0.get() + 1);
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
}
