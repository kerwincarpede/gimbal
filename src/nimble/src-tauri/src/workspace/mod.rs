//! Workspace profiles use the shared configuration and action runtime.

mod activation;
mod activity;
mod apps;
#[cfg(test)]
mod bench_tests;
mod layout;
#[cfg(target_os = "macos")]
pub(crate) use layout::{display_uuid, screen_number};
mod profiles;

use std::sync::LazyLock;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager};

use crate::runtime::{
    RuntimeState,
    action::{AppId, Platform},
    announce_change,
    config::ConfigStore,
    executor::SystemLauncher,
};

use activation::{
    ActivationMode, Activations, ItemResult, LayoutPlan, check_restore, execute_action,
    execute_switch_action, finalize_layout, plan_layout, restore_existing_item,
    restore_item_placements, restore_items, switch_item_placements,
};
use layout::{BenchDesktop, Desktop, WindowAccess};
use profiles::{Profile, WorkspaceConfig, WorkspaceSnapshot};

const MOVED: &str = "The configuration folder changed. Reload benches before continuing.";
const CANCELLED: &str = "Activation was cancelled.";
const REMOVED: &str =
    "The bench this item opens was removed. Choose another bench for it in the leader menu.";
const REMOVED_PREVIOUS: &str = "The previous bench in this session was removed.";
const REMOVED_CURRENT: &str = "The current bench in this session was removed.";

/// What a saved bench trigger runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SavedMode {
    Activate,
    Switch,
    Restore,
}

/// What a session-level bench trigger runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BenchAction {
    Back,
    Reapply,
}

/// Announced whenever an activation or layout restore starts or ends, so
/// the workspace page follows runs started from a leader menu.
pub const ACTIVATION_EVENT: &str = "workspace://activation";

static ACTIVATIONS: LazyLock<Activations> = LazyLock::new(Activations::default);

/// One request to the workspace feature.
///
/// Mirrored by `WorkspaceRequest` in `src/workspace/api.ts`.
#[derive(Debug, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum WorkspaceRequest {
    /// Whether workspace profiles are available in this build.
    Status,
    /// Reads profiles from the current configuration.
    Load,
    /// Reads connected displays and native placement capability for this session.
    Displays,
    /// Lists the configured workspace names on any platform.
    DeskNames,
    /// Reads effective app rules and any pending excluded-app parked releases.
    AppRules,
    /// Which of these apps are excluded on this computer, in the same order.
    ExcludedApps { apps: Vec<AppId> },
    /// Changes one app's rule, if tiling.toml is still at `based_on`.
    SaveAppRule {
        folder: String,
        based_on: String,
        change: crate::tiling::rule_edit::RuleChange,
    },
    /// The app used last before Nimble, for App rules to offer first.
    LastApp,
    /// Starts the selected saved profile, if the page still shows the current configuration.
    Activate {
        profile_id: String,
        folder: String,
        based_on: String,
    },
    /// Warm-switches to the selected saved bench: opens missing apps and keeps open windows untouched.
    Switch {
        profile_id: String,
        folder: String,
        based_on: String,
    },
    /// Restores saved window placements for existing windows without launching apps or commands.
    Restore {
        profile_id: String,
        folder: String,
        based_on: String,
    },
    /// Reads activation progress, including the last result.
    Activation,
    /// Stops after the current item and skips the remaining items.
    Cancel { id: u32 },
    /// Saves workspace profiles against the configuration they were edited from.
    Save {
        config: WorkspaceConfig,
        folder: String,
        based_on: String,
    },
    /// Lists the apps installed on this computer, by the ID this platform
    /// launches them with.
    Apps,
    /// Whether each app ID resolves to an installed app on this computer.
    CheckApps { apps: Vec<AppId> },
    /// Names of registered macOS app bundles, in request order.
    BundleNames { bundle_ids: Vec<String> },
    /// Reads the windows open now, so a new profile can start from them.
    OpenWindows,
    /// The last runs of a profile, newest first.
    Activity { profile_id: String },
}

/// Effective app rules and any pending parked-window releases for excluded apps.
///
/// Mirrors `AppRulesSnapshot` in `src/workspace/api.ts`.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AppRulesSnapshot {
    /// The configuration folder the rules were read from.
    folder: String,
    /// The configuration's revision, for the next rule change.
    revision: String,
    /// Why the rules can't be changed in the app now: tiling.toml can't be
    /// read, so they come from its last good copy, or from no file.
    problem: Option<String>,
    float: Vec<crate::tiling::AppRule>,
    exclude: Vec<crate::tiling::AppRule>,
    pending_releases: Vec<crate::tiling::PendingExclusionRelease>,
    /// Rules that match nothing, and why.
    problems: Vec<String>,
}

/// The app rules a Bench run or capture honours, read fresh so they apply
/// even while window management is off or paused, and why tiling.toml
/// itself couldn't give them.
fn read_tiling(store: &ConfigStore) -> (crate::tiling::TilingConfig, Option<String>) {
    use crate::tiling::TilingConfig;
    let current = store
        .peek_namespace("tiling")
        .map_err(|error| error.to_string())
        .and_then(|value| TilingConfig::from_namespace(value.as_ref()));
    let error = match current {
        Ok(config) => return (config, None),
        Err(error) => error,
    };
    // A broken file falls back to its last good copy without writing it.
    if let Ok(value) = store.read_namespace("tiling")
        && let Ok(config) = TilingConfig::from_namespace(value.as_ref())
    {
        let problem = format!(
            "{error} Nimble is using the rules from its last good copy. Fix tiling.toml in your editor to change them."
        );
        return (config, Some(problem));
    }
    let problem = format!("{error} Fix tiling.toml in your editor to change the rules.");
    (TilingConfig::default(), Some(problem))
}

/// The app rules a Bench run or capture honours.
fn read_tiling_config(store: &ConfigStore) -> crate::tiling::TilingConfig {
    read_tiling(store).0
}

/// The rules as App rules shows them, with `pending` parked releases.
fn app_rules(
    store: &ConfigStore,
    pending: Vec<crate::tiling::PendingExclusionRelease>,
) -> Result<AppRulesSnapshot, String> {
    let revision = store
        .current_revision()
        .map_err(|error| error.to_string())?;
    let (tiling, problem) = read_tiling(store);
    Ok(AppRulesSnapshot {
        folder: store.folder().to_string_lossy().into_owned(),
        revision,
        problem,
        problems: tiling.rule_problems(),
        float: tiling.float,
        exclude: tiling.exclude,
        pending_releases: pending,
    })
}

/// Changes one app's rule on tiling.toml as it is on disk, keeping the rest
/// of the file as written, if the file is still at `based_on`.
fn save_app_rule(
    store: &ConfigStore,
    based_on: &str,
    change: &crate::tiling::rule_edit::RuleChange,
) -> Result<(), String> {
    let mut refused = None;
    store
        .update_namespace("tiling", based_on, |raw| {
            change.apply(raw).map_err(|error| {
                refused = Some(error.clone());
                crate::runtime::config::ConfigError::Invalid(error)
            })
        })
        .map(|_| ())
        .map_err(|error| refused.unwrap_or_else(|| error.to_string()))
}

/// The app used last before Nimble, where this platform can tell.
fn last_app() -> Option<apps::InstalledApp> {
    #[cfg(target_os = "macos")]
    {
        layout::last_app().map(|(name, id)| apps::InstalledApp {
            name,
            app: AppId::BundleId { id },
        })
    }
    #[cfg(not(target_os = "macos"))]
    None
}

/// Handles one workspace request, with configuration and desktop I/O on a blocking worker.
#[tauri::command]
pub async fn workspace_request(app: AppHandle, request: WorkspaceRequest) -> Result<Value, String> {
    match request {
        WorkspaceRequest::Status => Ok(json!({ "profiles": true })),
        WorkspaceRequest::Load => {
            let handle = app.clone();
            let snapshot =
                blocking(move || profiles::load(&handle.state::<RuntimeState>().store())).await?;
            ensure_folder(&app.state::<RuntimeState>().store(), &snapshot.folder)?;
            Ok(json!(snapshot))
        }
        WorkspaceRequest::Displays => {
            let handle = app.clone();
            let displays = blocking(move || Ok(layout::inspect(&handle))).await?;
            Ok(json!(displays))
        }
        WorkspaceRequest::DeskNames => {
            let names = blocking(move || {
                let runtime = app.state::<RuntimeState>();
                let store = runtime.store();
                let value = store
                    .read_namespace("desks")
                    .map_err(|error| error.to_string())?;
                crate::manager::desk_names(runtime.desks(&store, value).as_ref())
            })
            .await?;
            Ok(json!(names))
        }
        WorkspaceRequest::AppRules => {
            let rules = blocking(move || {
                let store = app.state::<RuntimeState>().store();
                app_rules(&store, crate::manager::pending_exclusion_releases())
            })
            .await?;
            Ok(json!(rules))
        }
        WorkspaceRequest::ExcludedApps { apps } => {
            let excluded = blocking(move || {
                let tiling = read_tiling_config(&app.state::<RuntimeState>().store());
                Ok(layout::excluded_apps(&apps, &tiling))
            })
            .await?;
            Ok(json!(excluded))
        }
        WorkspaceRequest::SaveAppRule {
            folder,
            based_on,
            change,
        } => {
            let handle = app.clone();
            let rules = blocking(move || {
                in_current_folder(
                    || handle.state::<RuntimeState>().store(),
                    &folder,
                    |store| {
                        save_app_rule(store, &based_on, &change)?;
                        app_rules(store, crate::manager::pending_exclusion_releases())
                    },
                )
            })
            .await?;
            announce_change(&app, &rules.revision);
            crate::manager::rules_changed();
            Ok(json!(rules))
        }
        WorkspaceRequest::LastApp => Ok(json!(blocking(|| Ok(last_app())).await?)),
        WorkspaceRequest::Activate {
            profile_id,
            folder,
            based_on,
        } => {
            let profile = load_profile(&app, profile_id, folder.clone(), based_on).await?;
            Ok(json!(begin_activate(app, profile, folder, Hooks::none())?))
        }
        WorkspaceRequest::Switch {
            profile_id,
            folder,
            based_on,
        } => {
            let profile = load_profile(&app, profile_id, folder.clone(), based_on).await?;
            Ok(json!(begin_switch(app, profile, folder, Hooks::none())?))
        }
        WorkspaceRequest::Restore {
            profile_id,
            folder,
            based_on,
        } => {
            let profile = load_profile(&app, profile_id, folder.clone(), based_on).await?;
            Ok(json!(
                begin_restore(app, profile, folder, Hooks::none(), false).await?
            ))
        }
        WorkspaceRequest::Activation => Ok(json!(ACTIVATIONS.current())),
        WorkspaceRequest::Cancel { id } => Ok(json!(ACTIVATIONS.cancel(id))),
        WorkspaceRequest::Save {
            config,
            folder,
            based_on,
        } => {
            let handle = app.clone();
            let snapshot = blocking(move || {
                in_current_folder(
                    || handle.state::<RuntimeState>().store(),
                    &folder,
                    |store| profiles::save(store, config, folder.clone(), &based_on),
                )
            })
            .await?;
            ensure_folder(&app.state::<RuntimeState>().store(), &snapshot.folder)?;
            announce_change(&app, &snapshot.revision);
            Ok(json!(snapshot))
        }
        WorkspaceRequest::Apps => Ok(json!(blocking(|| Ok(apps::installed())).await?)),
        WorkspaceRequest::CheckApps { apps } => {
            if apps.len() > apps::MAX_CHECKS {
                return Err(format!(
                    "Check at most {} apps at a time.",
                    apps::MAX_CHECKS
                ));
            }
            Ok(json!(blocking(move || Ok(apps::check(&apps))).await?))
        }
        WorkspaceRequest::BundleNames { bundle_ids } => {
            if bundle_ids.len() > apps::MAX_CHECKS {
                return Err(format!(
                    "Look up at most {} bundle IDs at a time.",
                    apps::MAX_CHECKS
                ));
            }
            Ok(json!(
                blocking(move || Ok(apps::bundle_names(&bundle_ids))).await?
            ))
        }
        WorkspaceRequest::OpenWindows => {
            let handle = app.clone();
            Ok(json!(
                blocking(move || {
                    let store = handle.state::<RuntimeState>().store();
                    let tiling = read_tiling_config(&store);
                    Ok(layout::open_windows(&handle, &tiling))
                })
                .await?
            ))
        }
        WorkspaceRequest::Activity { profile_id } => {
            check_profile_id(&profile_id)?;
            let folder = app.state::<RuntimeState>().data_folder().to_path_buf();
            Ok(json!(
                blocking(move || Ok(activity::read(&folder, &profile_id))).await?
            ))
        }
    }
}

/// Refuses a bench ID no saved bench could have.
fn check_profile_id(profile_id: &str) -> Result<(), String> {
    if profile_id.trim().is_empty() || profile_id.len() > activity::MAX_PROFILE_ID {
        Err("Choose a saved bench.".into())
    } else {
        Ok(())
    }
}

/// What a caller outside the workspace page hears about a run it started.
struct Hooks {
    /// Once the run is reserved, before its first item starts.
    started: Box<dyn FnOnce() + Send>,
    /// Once the run ends, with [`activation::Activation::shortfall`].
    finished: Box<dyn FnOnce(Option<String>) + Send>,
}

impl Hooks {
    fn none() -> Self {
        Self {
            started: Box::new(|| {}),
            finished: Box::new(|_| {}),
        }
    }
}

/// Announces that the activation changed, so an open workspace page follows
/// a run it did not start, such as one from a leader menu.
fn announce(app: &AppHandle) {
    let _ = app.emit(ACTIVATION_EVENT, ());
}

/// Ends a run: records it in the bench's activity, then tells the page
/// and the caller. Superseded switches skip shared announcements and activity
/// overwrite so they do not clobber the newer run.
fn finish_run(
    app: &AppHandle,
    profile_id: &str,
    ended: Option<activation::Activation>,
    finished: Box<dyn FnOnce(Option<String>) + Send>,
) {
    let Some(ended) = ended else {
        finished(None);
        return;
    };
    if let Some(entry) = ended.activity(activity::now()) {
        let folder = app.state::<RuntimeState>().data_folder().to_path_buf();
        if let Err(error) = activity::record(&folder, profile_id, entry) {
            eprintln!("Nimble could not record workspace activity: {error}");
        }
    }
    announce(app);
    finished(ended.shortfall());
}

fn check_active_folder(
    app: &AppHandle,
    folder: &str,
    run_id: u32,
    generation: u64,
) -> Result<(), String> {
    if !ACTIVATIONS.is_current_run(run_id, generation)
        || ACTIVATIONS.cancelling_run(run_id, generation)
    {
        return Err(CANCELLED.into());
    }
    ensure_folder(&app.state::<RuntimeState>().store(), folder)
}

/// Reserves an activation of `profile` and runs it on a worker: the one path
/// for the benches page and leader menus alike.
fn begin_activate(
    app: AppHandle,
    profile: Profile,
    folder: String,
    hooks: Hooks,
) -> Result<activation::Activation, String> {
    let (progress, generation) = ACTIVATIONS.start_activate_run(&profile)?;
    let run_id = progress.id;
    announce(&app);
    (hooks.started)();
    // Keep the job alive if the page reloads, and check the folder before
    // handing off each item or placement.
    drop(tauri::async_runtime::spawn_blocking(move || {
        let platform = Platform::current();
        let wayland = layout::wayland();
        let tiling = read_tiling_config(&app.state::<RuntimeState>().store());
        let plan = plan_layout(&profile, platform, wayland, tiling, || {
            let desktop = Desktop::open(&app)?;
            desktop.check_access()?;
            let displays = desktop.displays()?;
            Ok((desktop, displays))
        });
        let _placement = crate::manager::reserve_recipe();
        let mut requested_apps = Vec::new();
        let check = || check_active_folder(&app, &folder, run_id, generation);
        let done = ACTIVATIONS.execute_run_with_layout(
            run_id,
            generation,
            &profile.items,
            |item| {
                let state = app.state::<RuntimeState>();
                if let Err(reason) = ensure_folder(&state.store(), &folder) {
                    return (ItemResult::Failed { reason }, Vec::new());
                }
                let result = execute_action(
                    item,
                    platform,
                    &SystemLauncher,
                    apps::is_running,
                    check,
                    &mut requested_apps,
                );
                let placements =
                    restore_item_placements(&plan, item, platform, &result, true, check);
                (result, placements)
            },
            |cancelled, collected| {
                let state = app.state::<RuntimeState>();
                finalize_layout(
                    &plan,
                    collected,
                    cancelled,
                    ActivationMode::Activate,
                    profile.landing_desk.as_deref(),
                    || ensure_folder(&state.store(), &folder),
                )
            },
        );
        drop(_placement);
        finish_run(&app, &profile.id, done, hooks.finished);
    }));
    Ok(progress)
}

#[allow(clippy::too_many_arguments)]
fn focus_switch_target<D: WindowAccess>(
    activations: &Activations,
    plan: &LayoutPlan<'_, D>,
    run_id: u32,
    generation: u64,
    cancelled: bool,
    target: Option<&(AppId, D::Handle)>,
    landing_desk: Option<&str>,
) -> Option<String> {
    if cancelled {
        return None;
    }
    activations
        .with_current_run(run_id, generation, || {
            if let Some(desk) = landing_desk {
                return match plan {
                    LayoutPlan::Selected { desktop, .. } => desktop.select_desk(desk).err(),
                    LayoutPlan::Unavailable(reason) => {
                        Some(format!("Landing workspace '{desk}' unchanged: {reason}"))
                    }
                    _ => Some(format!(
                        "Landing workspace '{desk}' is not supported on this platform."
                    )),
                };
            }
            if let Some((app_id, handle)) = target
                && let LayoutPlan::Selected { desktop, .. } = plan
            {
                let _ = desktop.focus(handle, app_id);
            }
            None
        })
        .flatten()
}

fn check_switch_placement(
    activations: &Activations,
    run_id: u32,
    generation: u64,
    check_folder: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    check_folder()?;
    if activations.is_current_run(run_id, generation)
        && activations.cancelling_run(run_id, generation)
    {
        Err(CANCELLED.into())
    } else {
        Ok(())
    }
}

/// Reserves a warm switch to `profile`: opens only missing apps (in the
/// background when supported), preserves open windows, reruns only opted-in
/// non-app items, and focuses a window only if this switch is not superseded.
fn begin_switch(
    app: AppHandle,
    profile: Profile,
    folder: String,
    hooks: Hooks,
) -> Result<activation::Activation, String> {
    let (progress, generation) = ACTIVATIONS.start_switch_run(&profile)?;
    let run_id = progress.id;
    announce(&app);
    (hooks.started)();
    drop(tauri::async_runtime::spawn_blocking(move || {
        let platform = Platform::current();
        let wayland = layout::wayland();
        let tiling = read_tiling_config(&app.state::<RuntimeState>().store());
        let plan = plan_layout(&profile, platform, wayland, tiling, || {
            let desktop = Desktop::open(&app)?;
            desktop.check_access()?;
            let displays = desktop.displays()?;
            Ok((desktop, displays))
        });
        let mut requested_apps = Vec::new();
        let focus_target = std::cell::RefCell::new(None);
        let plan = wrap_bench_plan(plan, true);
        let check = || check_active_folder(&app, &folder, run_id, generation);
        // An app already handed off by an older switch may appear late. Route
        // its slots, but never launch another item or give it landing focus.
        let placement_check = || {
            check_switch_placement(&ACTIVATIONS, run_id, generation, || {
                ensure_folder(&app.state::<RuntimeState>().store(), &folder)
            })
        };
        let done = ACTIVATIONS.execute_run_with_layout(
            run_id,
            generation,
            &profile.items,
            |item| {
                let state = app.state::<RuntimeState>();
                if let Err(reason) = ensure_folder(&state.store(), &folder) {
                    return (ItemResult::Failed { reason }, Vec::new());
                }
                let result = execute_switch_action(
                    item,
                    platform,
                    &SystemLauncher,
                    apps::is_running,
                    check,
                    &mut requested_apps,
                    &profile.rerun_on_switch,
                );
                let (placements, candidate) =
                    switch_item_placements(&plan, item, platform, &result, true, placement_check);
                if focus_target.borrow().is_none() {
                    *focus_target.borrow_mut() = candidate;
                }
                (result, placements)
            },
            |cancelled, collected| {
                let landing_note = focus_switch_target(
                    &ACTIVATIONS,
                    &plan,
                    run_id,
                    generation,
                    cancelled,
                    focus_target.borrow().as_ref(),
                    profile.landing_desk.as_deref(),
                );
                let state = app.state::<RuntimeState>();
                let outcome = finalize_layout(
                    &plan,
                    collected,
                    cancelled,
                    ActivationMode::Switch,
                    None,
                    || ensure_folder(&state.store(), &folder),
                );
                activation::with_layout_note(outcome, landing_note)
            },
        );
        finish_run(&app, &profile.id, done, hooks.finished);
    }));
    Ok(progress)
}

fn wrap_bench_plan<D>(plan: LayoutPlan<'_, D>, routing: bool) -> LayoutPlan<'_, BenchDesktop<D>> {
    match plan {
        LayoutPlan::Selected {
            desktop,
            displays,
            placements,
            ambiguous,
            exact_topology,
            tiling,
        } => LayoutPlan::Selected {
            desktop: BenchDesktop { desktop, routing },
            displays,
            placements,
            ambiguous,
            exact_topology,
            tiling,
        },
        LayoutPlan::None => LayoutPlan::None,
        LayoutPlan::Unavailable(reason) => LayoutPlan::Unavailable(reason),
        LayoutPlan::Wayland {
            command,
            has_linux_layouts,
        } => LayoutPlan::Wayland {
            command,
            has_linux_layouts,
        },
    }
}

/// Reserves a layout restore of `profile`'s existing windows and runs it on
/// a worker, launching nothing.
async fn begin_restore(
    app: AppHandle,
    profile: Profile,
    folder: String,
    hooks: Hooks,
    reapply: bool,
) -> Result<activation::Activation, String> {
    let platform = Platform::current();
    let wayland = layout::wayland();
    check_restore(&profile, platform, wayland)?;
    // The restore lists only items placed in the selected display
    // setup, which is known once the worker has read the displays.
    let (reserved, mut started) = tauri::async_runtime::channel(1);
    drop(tauri::async_runtime::spawn_blocking(move || {
        let tiling = read_tiling_config(&app.state::<RuntimeState>().store());
        let plan = plan_layout(&profile, platform, wayland, tiling, || {
            let desktop = Desktop::open(&app)?;
            desktop.check_access()?;
            let displays = desktop.displays()?;
            Ok((desktop, displays))
        });
        let plan = wrap_bench_plan(plan, reapply);
        let items = restore_items(&profile, platform, &plan);
        let started_run = ACTIVATIONS.start_restore_run(&profile, &items);
        let (progress, generation) = match started_run {
            Ok((progress, generation)) => {
                let _ = reserved.blocking_send(Ok(progress.clone()));
                (progress, generation)
            }
            Err(error) => {
                let _ = reserved.blocking_send(Err(error));
                return;
            }
        };
        let run_id = progress.id;
        let _placement = (!reapply).then(crate::manager::reserve_recipe);
        announce(&app);
        (hooks.started)();
        let check = || check_active_folder(&app, &folder, run_id, generation);
        let done = ACTIVATIONS.execute_run_with_layout(
            run_id,
            generation,
            &items,
            |item| {
                let state = app.state::<RuntimeState>();
                if let Err(reason) = ensure_folder(&state.store(), &folder) {
                    return (ItemResult::Failed { reason }, Vec::new());
                }
                restore_existing_item(&plan, item, platform, check)
            },
            |cancelled, collected| {
                let state = app.state::<RuntimeState>();
                finalize_layout(
                    &plan,
                    collected,
                    cancelled,
                    ActivationMode::Restore,
                    if reapply {
                        None
                    } else {
                        profile.landing_desk.as_deref()
                    },
                    || ensure_folder(&state.store(), &folder),
                )
            },
        );
        drop(_placement);
        finish_run(&app, &profile.id, done, hooks.finished);
    }));
    started
        .recv()
        .await
        .ok_or("The layout restore stopped before it started.")?
}

/// Runs a saved bench from Leader Cuts through the shared workspace path,
/// reserving the run before returning.
pub async fn run_saved(
    app: &AppHandle,
    profile_id: &str,
    mode: SavedMode,
    started: impl FnOnce() + Send + 'static,
    finished: impl FnOnce(Option<String>) + Send + 'static,
) -> Result<Value, String> {
    let handle = app.clone();
    let id = profile_id.to_owned();
    let (profile, folder) = blocking(move || {
        let snapshot = profiles::load(&handle.state::<RuntimeState>().store())?;
        let folder = snapshot.folder.clone();
        Ok((resolve(snapshot, &id, REMOVED)?, folder))
    })
    .await?;
    ensure_folder(&app.state::<RuntimeState>().store(), &folder)?;
    let hooks = Hooks {
        started: Box::new(started),
        finished: Box::new(finished),
    };
    let progress = match mode {
        SavedMode::Activate => begin_activate(app.clone(), profile, folder, hooks)?,
        SavedMode::Switch => begin_switch(app.clone(), profile, folder, hooks)?,
        SavedMode::Restore => begin_restore(app.clone(), profile, folder, hooks, false).await?,
    };
    Ok(json!(progress))
}

fn resolve_bench_action(
    activations: &Activations,
    snapshot: WorkspaceSnapshot,
    action: BenchAction,
) -> Result<Profile, String> {
    let (target_id, missing) = match action {
        BenchAction::Back => (
            activations
                .previous_bench()
                .ok_or("No previous bench in this session.")?,
            REMOVED_PREVIOUS,
        ),
        BenchAction::Reapply => (
            activations
                .current_bench()
                .ok_or("No current bench in this session. Switch to or launch a bench first.")?,
            REMOVED_CURRENT,
        ),
    };
    resolve(snapshot, &target_id, missing)
}

/// Runs a session bench action (`back` or `reapply`) from Leader Cuts.
pub async fn run_bench(
    app: &AppHandle,
    action: BenchAction,
    started: impl FnOnce() + Send + 'static,
    finished: impl FnOnce(Option<String>) + Send + 'static,
) -> Result<Value, String> {
    let handle = app.clone();
    let (profile, folder) = blocking(move || {
        let snapshot = profiles::load(&handle.state::<RuntimeState>().store())?;
        let folder = snapshot.folder.clone();
        Ok((
            resolve_bench_action(&ACTIVATIONS, snapshot, action)?,
            folder,
        ))
    })
    .await?;
    ensure_folder(&app.state::<RuntimeState>().store(), &folder)?;
    let hooks = Hooks {
        started: Box::new(started),
        finished: Box::new(finished),
    };
    let progress = match action {
        BenchAction::Back => begin_switch(app.clone(), profile, folder, hooks)?,
        BenchAction::Reapply => begin_restore(app.clone(), profile, folder, hooks, true).await?,
    };
    Ok(json!(progress))
}

/// Runs a CLI bench command on the local socket server thread, reserving the
/// bench run synchronously before the endpoint acknowledges the request.
#[cfg(unix)]
pub fn run_cli(app: &AppHandle, command: &str, target: Option<&str>) -> Result<(), String> {
    let store = app.state::<RuntimeState>().store();
    let snapshot = profiles::load(&store)?;
    let folder = snapshot.folder.clone();
    ensure_folder(&store, &folder)?;
    match command {
        "bench-switch" => {
            let name = target.ok_or("Pass the name of a bench to switch to.")?;
            let profile = resolve_by_name(snapshot, name)?;
            begin_switch(app.clone(), profile, folder, Hooks::none())?;
            Ok(())
        }
        "bench-back" => {
            let profile = resolve_bench_action(&ACTIVATIONS, snapshot, BenchAction::Back)?;
            begin_switch(app.clone(), profile, folder, Hooks::none())?;
            Ok(())
        }
        "bench-reapply" => {
            let profile = resolve_bench_action(&ACTIVATIONS, snapshot, BenchAction::Reapply)?;
            tauri::async_runtime::block_on(begin_restore(
                app.clone(),
                profile,
                folder,
                Hooks::none(),
                true,
            ))?;
            Ok(())
        }
        _ => Err(format!("Unknown bench command: {command}")),
    }
}

/// Checks whether each app ID resolves to an installed app on macOS.
#[cfg(target_os = "macos")]
pub(crate) fn check_apps(apps: &[AppId]) -> Vec<bool> {
    apps::check(apps)
}

/// Warm-switches to a saved bench by name on behalf of a Workspace action.
/// `on_finish` is owned by the switch's `Hooks::finished` callback so the
/// caller's re-entry suppression stays active even if the 60-second wait times
/// out before the switch actually completes.
#[cfg(unix)]
pub(crate) fn switch_from_workspace_action(
    app: &AppHandle,
    name: &str,
    on_finish: Box<dyn FnOnce() + Send>,
) -> Result<(), String> {
    let store = app.state::<RuntimeState>().store();
    let snapshot = profiles::load(&store)?;
    let folder = snapshot.folder.clone();
    ensure_folder(&store, &folder)?;
    let profile = resolve_by_name(snapshot, name)?;
    let (done_tx, done_rx) = std::sync::mpsc::sync_channel(1);
    let hooks = Hooks {
        started: Box::new(|| {}),
        finished: Box::new(move |shortfall| {
            let _ = done_tx.send(shortfall);
            on_finish();
        }),
    };
    begin_switch(app.clone(), profile, folder, hooks)?;
    match done_rx.recv_timeout(std::time::Duration::from_secs(60)) {
        Ok(None) => Ok(()),
        Ok(Some(shortfall)) => Err(shortfall),
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
            Err("The Bench switch did not finish within 60 seconds.".into())
        }
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
            Err("The Bench switch stopped before finishing.".into())
        }
    }
}

/// Resolves a bench name case-insensitively, rejecting missing, ambiguous or
/// damaged benches.
fn resolve_by_name(snapshot: WorkspaceSnapshot, name: &str) -> Result<Profile, String> {
    let wanted = name.trim().to_lowercase();
    if wanted.is_empty() {
        return Err("Name the bench to switch to.".into());
    }
    let mut matches = snapshot
        .config
        .profiles
        .iter()
        .filter(|profile| profile.name.trim().to_lowercase() == wanted);
    let Some(first) = matches.next() else {
        return Err(format!("No bench is called \"{}\".", name.trim()));
    };
    if matches.next().is_some() {
        return Err(format!(
            "More than one bench is called \"{}\".",
            name.trim()
        ));
    }
    let id = first.id.clone();
    let missing = format!("No bench is called \"{}\".", name.trim());
    resolve(snapshot, &id, &missing)
}

/// The stored profile `profile_id`, unless it is missing or damaged.
fn resolve(
    snapshot: WorkspaceSnapshot,
    profile_id: &str,
    missing: &str,
) -> Result<Profile, String> {
    if let Some(error) = snapshot.profile_errors.get(profile_id) {
        return Err(error.clone());
    }
    snapshot
        .config
        .profiles
        .into_iter()
        .find(|profile| profile.id == profile_id)
        .ok_or_else(|| missing.into())
}

async fn load_profile(
    app: &AppHandle,
    profile_id: String,
    folder: String,
    based_on: String,
) -> Result<Profile, String> {
    let handle = app.clone();
    let requested_folder = folder.clone();
    let profile = blocking(move || {
        in_current_folder(
            || handle.state::<RuntimeState>().store(),
            &folder,
            |store| {
                let snapshot = profiles::load(store)?;
                if snapshot.revision != based_on {
                    return Err(
                        "The configuration changed. Reload the benches before activating.".into(),
                    );
                }
                resolve(snapshot, &profile_id, "This bench could not be found.")
            },
        )
    })
    .await?;
    ensure_folder(&app.state::<RuntimeState>().store(), &requested_folder)?;
    Ok(profile)
}

fn ensure_folder(store: &ConfigStore, folder: &str) -> Result<(), String> {
    if store.folder().to_string_lossy() == folder {
        Ok(())
    } else {
        Err(MOVED.into())
    }
}

fn in_current_folder<T>(
    current_store: impl Fn() -> ConfigStore,
    folder: &str,
    work: impl FnOnce(&ConfigStore) -> Result<T, String>,
) -> Result<T, String> {
    let store = current_store();
    ensure_folder(&store, folder)?;
    let result = work(&store);
    ensure_folder(&current_store(), folder)?;
    result
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|error| error.to_string())?
}

/// The JSON Schema of the `workspace` namespace.
pub fn namespace_schema() -> schemars::Schema {
    schemars::schema_for!(profiles::WorkspaceConfig)
}

/// Whether `value` is a readable `workspace` namespace.
pub fn check_namespace(value: &serde_json::Value) -> Result<(), String> {
    profiles::check_namespace(value)
}

/// The display inspection shared by Bench pickers and the Workspace editor.
#[cfg(not(unix))]
pub(crate) fn inspect_displays(app: &AppHandle) -> Value {
    json!(layout::inspect(app))
}

#[cfg(unix)]
pub(crate) fn manager_observation(app: &AppHandle) -> crate::manager::Observation {
    let info = layout::inspect(app);
    #[cfg(target_os = "macos")]
    let (focused, conflict) = layout::manager_apps();
    #[cfg(not(target_os = "macos"))]
    let (focused, conflict) = (None, None);
    let displays = info
        .displays
        .iter()
        .map(|display| {
            let value = serde_json::to_value(display).unwrap_or_default();
            #[cfg(target_os = "macos")]
            let value = {
                let mut value = value;
                if let Some((index, builtin)) = display.app_kit {
                    value["appKitScreenIndex"] = serde_json::json!(index);
                    value["builtIn"] = serde_json::json!(builtin);
                }
                value
            };
            value
        })
        .collect();
    crate::manager::Observation {
        supported: cfg!(target_os = "macos"),
        permission: info.unavailable.is_none(),
        focused,
        conflict,
        displays,
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    #[test]
    fn a_folder_switch_during_work_invalidates_the_result() {
        let current = Cell::new("original");
        let result = in_current_folder(
            || ConfigStore::new(current.get()),
            "original",
            |store| {
                assert_eq!(store.folder().to_str(), Some("original"));
                current.set("moved");
                Ok(())
            },
        );
        assert_eq!(result, Err(MOVED.into()));
        let result = in_current_folder(
            || ConfigStore::new(current.get()),
            "original",
            |_| panic!("work in an abandoned folder must not start"),
        );
        assert_eq!(result, Err::<(), _>(MOVED.into()));
    }

    fn snapshot(profiles: Vec<Profile>, errors: &[(&str, &str)]) -> WorkspaceSnapshot {
        WorkspaceSnapshot {
            folder: "/config".into(),
            revision: "r1".into(),
            recovered_from: None,
            config: WorkspaceConfig { profiles },
            profile_errors: errors
                .iter()
                .map(|(id, error)| ((*id).to_string(), (*error).to_string()))
                .collect(),
        }
    }

    fn profile(id: &str, name: &str) -> Profile {
        Profile {
            id: id.into(),
            name: name.into(),
            items: Vec::new(),
            layouts: Vec::new(),
            wayland_command: None,
            color: None,
            glyph: None,
            landing_desk: None,
            rerun_on_switch: Vec::new(),
        }
    }

    #[test]
    fn new_requests_parse_with_camel_case_fields() {
        let request: WorkspaceRequest = serde_json::from_value(json!({
            "kind": "checkApps",
            "apps": [{ "kind": "desktopId", "id": "org.example.App" }],
        }))
        .unwrap();
        assert!(matches!(request, WorkspaceRequest::CheckApps { apps } if apps.len() == 1));
        let request: WorkspaceRequest =
            serde_json::from_value(json!({ "kind": "activity", "profileId": "work" })).unwrap();
        assert!(
            matches!(request, WorkspaceRequest::Activity { profile_id } if profile_id == "work")
        );
        for kind in ["apps", "openWindows", "appRules", "lastApp"] {
            assert!(serde_json::from_value::<WorkspaceRequest>(json!({ "kind": kind })).is_ok());
        }
        let save = serde_json::from_value::<WorkspaceRequest>(json!({
            "kind": "saveAppRule",
            "folder": "/config",
            "basedOn": "r1",
            "change": {"label": "Rider", "apps": [{"bundleId": "com.jetbrains.rider"}], "rule": "excludeFromManagement"},
        }))
        .unwrap();
        assert!(matches!(
            save,
            WorkspaceRequest::SaveAppRule { change, .. }
                if change.rule == crate::tiling::rules::AppPlacementRule::ExcludeFromManagement
                    && change.remove.is_empty()
        ));
        // The page names the rule; an unknown one is refused.
        assert!(
            serde_json::from_value::<WorkspaceRequest>(json!({
                "kind": "saveAppRule", "folder": "/config", "basedOn": "r1",
                "change": {"label": null, "apps": [], "rule": "tile"},
            }))
            .is_err()
        );
        assert!(check_profile_id("work").is_ok());
        assert!(check_profile_id(" ").is_err());
        assert!(check_profile_id(&"x".repeat(activity::MAX_PROFILE_ID + 1)).is_err());
    }

    #[test]
    fn stored_profile_ids_resolve_by_id_not_by_name() {
        let found = resolve(
            snapshot(vec![profile("a", "Work"), profile("b", "Home")], &[]),
            "b",
            REMOVED,
        )
        .unwrap();
        assert_eq!(found.name, "Home");
        // A renamed profile keeps its ID, so the leader item still finds it.
        let renamed = resolve(snapshot(vec![profile("b", "Evening")], &[]), "b", REMOVED);
        assert_eq!(renamed.unwrap().name, "Evening");
    }

    #[test]
    fn removed_and_damaged_profiles_are_refused_without_a_fallback() {
        // An import that replaced the profiles leaves an ID nothing matches;
        // no other profile is started in its place.
        let removed = resolve(snapshot(vec![profile("other", "Work")], &[]), "a", REMOVED);
        assert_eq!(removed.unwrap_err(), REMOVED);
        let damaged = resolve(
            snapshot(
                vec![profile("a", "Work")],
                &[("a", "Each item in Work needs a unique ID.")],
            ),
            "a",
            REMOVED,
        );
        assert_eq!(damaged.unwrap_err(), "Each item in Work needs a unique ID.");
    }

    #[test]
    fn switch_requests_bench_actions_and_resolve_by_name_work() {
        let req: WorkspaceRequest = serde_json::from_value(json!({
            "kind": "switch",
            "profileId": "work",
            "folder": "/config",
            "basedOn": "r1",
        }))
        .unwrap();
        assert!(matches!(
            req,
            WorkspaceRequest::Switch { profile_id, .. } if profile_id == "work"
        ));
        assert!(matches!(BenchAction::Back, BenchAction::Back));
        assert!(matches!(BenchAction::Reapply, BenchAction::Reapply));

        let found = resolve_by_name(
            snapshot(vec![profile("a", "Work"), profile("b", "Home")], &[]),
            " work ",
        )
        .unwrap();
        assert_eq!(found.id, "a");

        assert!(resolve_by_name(snapshot(vec![profile("a", "Work")], &[]), "  ").is_err());
        assert!(
            resolve_by_name(snapshot(vec![profile("a", "Work")], &[]), "Focus")
                .unwrap_err()
                .contains("No bench is called \"Focus\"")
        );
        assert!(
            resolve_by_name(
                snapshot(vec![profile("a", "Work"), profile("b", "work")], &[]),
                "Work"
            )
            .unwrap_err()
            .contains("More than one bench")
        );
    }

    #[test]
    fn focus_switch_target_skips_cancelled_and_superseded_runs() {
        use std::cell::RefCell;

        use crate::runtime::action::{Action, PlatformTargets, Target};

        struct FocusDesktop(RefCell<Vec<u32>>);
        impl WindowAccess for FocusDesktop {
            type Handle = u32;

            fn windows(&self, _: &AppId) -> Result<Vec<layout::Window<Self::Handle>>, String> {
                Ok(Vec::new())
            }

            fn place(&self, _: &Self::Handle, _: &AppId, _: layout::Rect) -> Result<(), String> {
                Ok(())
            }

            fn focus(&self, window: &Self::Handle, _: &AppId) -> Result<(), String> {
                self.0.borrow_mut().push(*window);
                Ok(())
            }

            fn select_desk(&self, desk: &str) -> Result<(), String> {
                if desk != "dev" {
                    return Err("Unknown desk.".into());
                }
                self.0.borrow_mut().push(777);
                Ok(())
            }
        }

        let app_id = AppId::DesktopId {
            id: "org.example.Editor".into(),
        };
        let mut bench_a = profile("a", "Bench A");
        bench_a.items.push(Action {
            id: "ed".into(),
            label: "Editor".into(),
            targets: PlatformTargets {
                linux: Target::App {
                    app: app_id.clone(),
                },
                ..PlatformTargets::default()
            },
        });
        let mut bench_b = profile("b", "Bench B");
        bench_b.items = bench_a.items.clone();

        let activations = Activations::default();
        let (run_a, gen_a) = activations.start_switch_run(&bench_a).unwrap();
        let desktop = FocusDesktop(RefCell::new(Vec::new()));
        let plan = LayoutPlan::Selected {
            desktop,
            displays: Vec::new(),
            placements: &[],
            ambiguous: Default::default(),
            exact_topology: true,
            tiling: Default::default(),
        };
        let target = (app_id, 42);

        // Cancelled switch does not focus.
        focus_switch_target(
            &activations,
            &plan,
            run_a.id,
            gen_a,
            true,
            Some(&target),
            None,
        );
        let LayoutPlan::Selected { desktop, .. } = &plan else {
            unreachable!()
        };
        assert!(desktop.0.borrow().is_empty());

        // Active uncancelled switch focuses.
        focus_switch_target(
            &activations,
            &plan,
            run_a.id,
            gen_a,
            false,
            Some(&target),
            None,
        );
        assert_eq!(*desktop.0.borrow(), [42]);

        // Once superseded by Bench B, stale focus calls from Bench A are ignored.
        let (run_b, gen_b) = activations.start_switch_run(&bench_b).unwrap();
        focus_switch_target(
            &activations,
            &plan,
            run_a.id,
            gen_a,
            false,
            Some(&target),
            None,
        );
        focus_switch_target(
            &activations,
            &plan,
            run_a.id,
            gen_a,
            false,
            Some(&target),
            Some("dev"),
        );
        assert_eq!(*desktop.0.borrow(), [42]);

        // Bench B itself can focus.
        focus_switch_target(
            &activations,
            &plan,
            run_b.id,
            gen_b,
            false,
            Some(&(target.0.clone(), 99)),
            None,
        );
        assert_eq!(*desktop.0.borrow(), [42, 99]);
        // A landing desk delegates focus to the manager's desk history, not
        // to the first slot (which could live on an entirely different desk).
        assert_eq!(
            focus_switch_target(
                &activations,
                &plan,
                run_b.id,
                gen_b,
                false,
                Some(&target),
                Some("dev")
            ),
            None
        );
        assert_eq!(*desktop.0.borrow(), [42, 99, 777]);
        assert_eq!(
            focus_switch_target(
                &activations,
                &plan,
                run_b.id,
                gen_b,
                false,
                Some(&target),
                Some("unknown")
            ),
            Some("Unknown desk.".into())
        );
        assert_eq!(*desktop.0.borrow(), [42, 99, 777]);
        activations.cancel(run_b.id);
        focus_switch_target(
            &activations,
            &plan,
            run_b.id,
            gen_b,
            false,
            Some(&target),
            Some("dev"),
        );
        assert_eq!(*desktop.0.borrow(), [42, 99, 777]);
    }

    #[test]
    fn resolve_bench_action_handles_missing_removed_and_present_session_benches() {
        use crate::runtime::action::{Action, PlatformTargets, Target};

        let mut bench_a = profile("a", "Alpha");
        bench_a.items.push(Action {
            id: "docs".into(),
            label: "Docs".into(),
            targets: PlatformTargets {
                linux: Target::Url {
                    url: "https://example.com".into(),
                },
                ..PlatformTargets::default()
            },
        });
        let mut bench_b = profile("b", "Beta");
        bench_b.items = bench_a.items.clone();

        let activations = Activations::default();
        assert_eq!(
            resolve_bench_action(
                &activations,
                snapshot(vec![bench_a.clone()], &[]),
                BenchAction::Back
            )
            .unwrap_err(),
            "No previous bench in this session."
        );
        assert_eq!(
            resolve_bench_action(
                &activations,
                snapshot(vec![bench_a.clone()], &[]),
                BenchAction::Reapply
            )
            .unwrap_err(),
            "No current bench in this session. Switch to or launch a bench first."
        );

        activations.start_switch_run(&bench_a).unwrap();
        activations.start_switch_run(&bench_b).unwrap();

        assert_eq!(
            resolve_bench_action(
                &activations,
                snapshot(vec![bench_a.clone(), bench_b.clone()], &[]),
                BenchAction::Back
            )
            .unwrap()
            .id,
            "a"
        );
        assert_eq!(
            resolve_bench_action(
                &activations,
                snapshot(vec![bench_a.clone(), bench_b.clone()], &[]),
                BenchAction::Reapply
            )
            .unwrap()
            .id,
            "b"
        );

        assert_eq!(
            resolve_bench_action(
                &activations,
                snapshot(vec![bench_b], &[]),
                BenchAction::Back
            )
            .unwrap_err(),
            REMOVED_PREVIOUS
        );
        assert_eq!(
            resolve_bench_action(
                &activations,
                snapshot(vec![bench_a], &[]),
                BenchAction::Reapply
            )
            .unwrap_err(),
            REMOVED_CURRENT
        );
    }
}
