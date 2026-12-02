//! The app's editor for named groups of live windows. Benches keep their own
//! request and configuration namespace.
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{AppHandle, Manager as _};

use super::desk_config::{
    ActionTrigger, Config, MAX_ACTIONS, Mode, Named, WorkspaceAction, is_hex_color,
};
use crate::{
    runtime::{
        RuntimeState, announce_change,
        config::{ConfigError, ConfigStore, workspace_edit_notice, write_atomic},
    },
    tiling::actions::DeskCommand,
};

const MIGRATION: &str = "named-workspaces-v1.json";

/// How this computer settled the Workspaces earlier releases implied, by
/// configuration folder.
#[derive(Default, Serialize, Deserialize)]
struct Migration {
    /// Folders that were brand new here, so they start with no Workspaces.
    #[serde(default)]
    fresh: BTreeSet<String>,
    /// Folders Nimble wrote the earlier built-in Workspaces to.
    #[serde(default)]
    seeded: BTreeSet<String>,
}

fn folder_key(store: &ConfigStore) -> String {
    store.folder().display().to_string()
}

fn migration(data: &Path) -> Migration {
    std::fs::read(data.join(MIGRATION))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn remember(data: &Path, update: impl FnOnce(&mut Migration) -> bool) -> Result<(), ConfigError> {
    let mut record = migration(data);
    if !update(&mut record) {
        return Ok(());
    }
    write_atomic(
        &data.join(MIGRATION),
        &serde_json::to_vec(&record).expect("the record serialises"),
    )
}

/// Whether the folder has never held anything, on this computer or before.
fn brand_new(store: &ConfigStore, data: &Path) -> bool {
    store.is_new()
        && !store.folder().join("tiling.schema.json").exists()
        && !data.join("desk-recovery.json").exists()
}

/// Whether the folder still relies on the seven Workspaces earlier releases
/// implied: it holds an earlier configuration but no Workspace list.
fn implied(store: &ConfigStore, data: &Path, desks: Option<&Value>) -> bool {
    desks.is_none_or(|desks| desks.get("named").is_none())
        && !migration(data).fresh.contains(&folder_key(store))
        && !brand_new(store, data)
}

/// Adds the earlier built-in Workspaces and overlay to a `desks` table that
/// has no Workspace list.
fn seed_rows(desks: &mut Value) -> Result<(), ConfigError> {
    let desks = object(desks)?;
    let legacy = Config::legacy();
    if !desks.contains_key("named") {
        desks.insert("named".into(), json!(legacy.named));
    }
    desks
        .entry("overlay")
        .or_insert_with(|| json!(legacy.overlay));
    Ok(())
}

/// The `desks` namespace as Nimble uses it. A folder that still relies on
/// the Workspaces earlier releases implied keeps them in memory until they
/// are saved, so keys and Bench targets keep working.
pub(crate) fn with_implied(
    store: &ConfigStore,
    data: &Path,
    desks: Option<Value>,
) -> Option<Value> {
    if !implied(store, data, desks.as_ref()) {
        return desks;
    }
    let mut seeded = desks.clone().unwrap_or_else(|| json!({}));
    seed_rows(&mut seeded).map_or(desks, |()| Some(seeded))
}

/// Writes the Workspaces earlier releases implied to a folder that still
/// relies on them, and remembers a brand-new folder so it starts with none.
/// An empty list in tiling.toml is an explicit decision and is kept. Until
/// the write succeeds, [`with_implied`] supplies them and the editor tries
/// again.
pub(crate) fn seed(store: &ConfigStore, data: &Path) -> Result<(), ConfigError> {
    let key = folder_key(store);
    if brand_new(store, data) {
        return remember(data, |record| record.fresh.insert(key));
    }
    let desks = store.read_namespace("desks")?;
    if !implied(store, data, desks.as_ref()) {
        return Ok(());
    }
    store.edit_workspaces(
        &store.current_revision()?,
        &["desks"],
        data,
        None,
        |namespaces| {
            seed_rows(
                namespaces
                    .entry("desks".into())
                    .or_insert_with(|| json!({})),
            )
        },
        || Ok(None),
    )?;
    remember(data, |record| record.seeded.insert(key))
}

/// Carries a brand-new folder's empty start to the folder it moved to, when
/// that folder took its tiling.toml.
pub(crate) fn relocated(from: &ConfigStore, to: &ConfigStore, data: &Path, copied_tiling: bool) {
    if copied_tiling && migration(data).fresh.contains(&folder_key(from)) {
        let _ = remember(data, |record| record.fresh.insert(folder_key(to)));
    }
}

/// Settles an edit a crash interrupted, then writes the earlier implicit
/// Workspaces to an existing configuration that relies on them.
pub(crate) fn initialise(store: &ConfigStore, data: &Path) -> Result<(), ConfigError> {
    if let Some(notice) = store.recover_workspace_edit()? {
        eprintln!("{notice}");
    }
    seed(store, data)
}

/// Mirrors `WorkspaceEdit` in src/live-workspaces/api.ts.
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum Edit {
    Create {
        name: String,
        color: Option<String>,
        display: String,
        position: usize,
    },
    Rename {
        name: String,
        target: String,
    },
    Remove {
        name: String,
        target: Option<String>,
    },
    Reorder {
        name: String,
        position: usize,
    },
    Color {
        name: String,
        color: Option<String>,
    },
    Preferred {
        name: String,
        display: String,
    },
    Override {
        name: String,
        display: Option<String>,
    },
    AddAction {
        name: String,
        trigger: ActionTrigger,
        action: WorkspaceAction,
    },
    ReorderAction {
        name: String,
        trigger: ActionTrigger,
        from: usize,
        to: usize,
    },
    RemoveAction {
        name: String,
        trigger: ActionTrigger,
        index: usize,
    },
    /// How switching presents the selected Workspace: focus only or isolated.
    Mode {
        mode: Mode,
    },
    /// Chooses the overlay app, by name or bundle ID, or turns it off with
    /// an empty one.
    Overlay {
        app: String,
    },
}

impl Edit {
    fn files(&self) -> &[&str] {
        match self {
            Self::Rename { .. } | Self::Remove { .. } => &["desks", "workspace", "computers"],
            Self::Override { .. } => &["desks", "computers"],
            _ => &["desks"],
        }
    }

    fn name(&self) -> Option<&str> {
        match self {
            Self::Create { .. } | Self::Mode { .. } | Self::Overlay { .. } => None,
            Self::Rename { name, .. }
            | Self::Remove { name, .. }
            | Self::Reorder { name, .. }
            | Self::Color { name, .. }
            | Self::Preferred { name, .. }
            | Self::Override { name, .. }
            | Self::AddAction { name, .. }
            | Self::ReorderAction { name, .. }
            | Self::RemoveAction { name, .. } => Some(name),
        }
    }

    fn rename(&self) -> Option<(&str, &str)> {
        match self {
            Self::Rename { name, target } => Some((name, target.trim())),
            _ => None,
        }
    }
}

fn object(value: &mut Value) -> Result<&mut serde_json::Map<String, Value>, ConfigError> {
    value
        .as_object_mut()
        .ok_or_else(|| ConfigError::Invalid("Expected a TOML table.".into()))
}

fn checked_name(name: &str, rows: &[Value], except: Option<usize>) -> Result<String, ConfigError> {
    let name = name.trim();
    if name.is_empty() || name.chars().any(char::is_control) {
        return Err(ConfigError::Invalid(
            "Enter a Workspace name without control characters.".into(),
        ));
    }
    if rows.iter().enumerate().any(|(index, row)| {
        Some(index) != except
            && row["name"]
                .as_str()
                .is_some_and(|old| old.trim().to_lowercase() == name.to_lowercase())
    }) {
        return Err(ConfigError::Invalid(
            "That Workspace name is already used. Names ignore case.".into(),
        ));
    }
    Ok(name.into())
}

fn checked_color(color: &Option<String>) -> Result<Value, ConfigError> {
    match color {
        Some(color) if is_hex_color(color) => Ok(json!(color.to_ascii_lowercase())),
        Some(_) => Err(ConfigError::Invalid("Choose a colour as #rrggbb.".into())),
        None => Ok(Value::Null),
    }
}

fn edit_file(
    namespaces: &mut BTreeMap<String, Value>,
    computer: &str,
    edit: &Edit,
) -> Result<Config, ConfigError> {
    let desks = namespaces
        .entry("desks".into())
        .or_insert_with(|| json!({}));
    Config::parse(Some(desks)).map_err(ConfigError::Invalid)?;
    let rows = object(desks)?
        .entry("named")
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .expect("the configuration was validated");
    let index = edit
        .name()
        .map(|name| {
            rows.iter()
                .position(|row| row["name"] == name)
                .ok_or_else(|| ConfigError::Invalid("This Workspace no longer exists.".into()))
        })
        .transpose()?;
    if let Edit::Create {
        name,
        color,
        display,
        position,
    } = edit
    {
        let name = checked_name(name, rows, None)?;
        let mut row = json!({"name": name});
        if !display.is_empty() {
            row["display"] = json!(display);
        }
        if color.is_some() {
            row["color"] = checked_color(color)?;
        }
        rows.insert((*position).min(rows.len()), row);
    }
    if let Some(index) = index {
        match edit {
            Edit::Rename { target, .. } => {
                let name = checked_name(target, rows, Some(index))?;
                rows[index]["name"] = json!(name);
            }
            Edit::Remove { target, .. } => {
                if (rows.len() == 1 && target.is_some())
                    || (rows.len() > 1
                        && !target.as_deref().is_some_and(|target| {
                            rows.iter()
                                .enumerate()
                                .any(|(i, row)| i != index && row["name"] == target)
                        }))
                {
                    return Err(ConfigError::Invalid(
                        "Choose another Workspace for its windows and Bench targets.".into(),
                    ));
                }
                rows.remove(index);
            }
            Edit::Reorder { position, .. } => {
                let row = rows.remove(index);
                rows.insert((*position).min(rows.len()), row);
            }
            Edit::Color { color, .. } => {
                if color.is_some() {
                    rows[index]["color"] = checked_color(color)?;
                } else {
                    object(&mut rows[index])?.remove("color");
                }
            }
            Edit::Preferred { display, .. } => {
                if display.is_empty() {
                    object(&mut rows[index])?.remove("display");
                } else {
                    rows[index]["display"] = json!(display);
                }
            }
            Edit::AddAction {
                trigger, action, ..
            } => {
                let action = action.normalised();
                action.validate().map_err(ConfigError::Invalid)?;
                let field = trigger.field();
                let list = object(&mut rows[index])?
                    .entry(field)
                    .or_insert_with(|| json!([]))
                    .as_array_mut()
                    .ok_or_else(|| ConfigError::Invalid("Expected a list of actions.".into()))?;
                if list.len() >= MAX_ACTIONS {
                    return Err(ConfigError::Invalid(format!(
                        "A Workspace can have at most {MAX_ACTIONS} {field} actions."
                    )));
                }
                list.push(json!(action));
            }
            Edit::ReorderAction {
                trigger, from, to, ..
            } => {
                let field = trigger.field();
                let list = object(&mut rows[index])?
                    .get_mut(field)
                    .and_then(Value::as_array_mut)
                    .ok_or_else(|| ConfigError::Invalid("That action no longer exists.".into()))?;
                if *from >= list.len() || *to >= list.len() {
                    return Err(ConfigError::Invalid("That action no longer exists.".into()));
                }
                let item = list.remove(*from);
                list.insert(*to, item);
            }
            Edit::RemoveAction {
                trigger,
                index: pos,
                ..
            } => {
                let field = trigger.field();
                let row = object(&mut rows[index])?;
                let list = row
                    .get_mut(field)
                    .and_then(Value::as_array_mut)
                    .ok_or_else(|| ConfigError::Invalid("That action no longer exists.".into()))?;
                if *pos >= list.len() {
                    return Err(ConfigError::Invalid("That action no longer exists.".into()));
                }
                list.remove(*pos);
                if list.is_empty() {
                    row.remove(field);
                }
            }
            Edit::Override { .. }
            | Edit::Create { .. }
            | Edit::Mode { .. }
            | Edit::Overlay { .. } => {}
        }
    }
    if let Edit::Mode { mode } = edit {
        // Focus only is the default: leave the file alone unless it names a mode.
        let table = object(desks)?;
        if *mode != Mode::Focus || table.contains_key("mode") {
            table.insert("mode".into(), json!(mode));
        }
    }
    if let Edit::Overlay { app } = edit {
        let app = app.trim();
        if app.chars().count() > 512 || app.chars().any(char::is_control) {
            return Err(ConfigError::Invalid(
                "Enter the overlay app's name or bundle ID without control characters.".into(),
            ));
        }
        let desks = object(desks)?;
        if app.is_empty() {
            desks.remove("overlay");
        } else {
            desks.insert("overlay".into(), json!(app));
        }
    }
    let config = Config::parse(Some(desks)).map_err(ConfigError::Invalid)?;
    match edit {
        Edit::Rename { name, target } => retarget(namespaces, name, Some(target.trim()), false)?,
        Edit::Remove { name, target } => retarget(namespaces, name, target.as_deref(), true)?,
        Edit::Override { name, display } => {
            let computers = namespaces
                .entry("computers".into())
                .or_insert_with(|| json!({}));
            let settings = object(computers)?
                .entry(computer)
                .or_insert_with(|| json!({}));
            let overrides = object(settings)?
                .entry(super::DESK_DISPLAYS)
                .or_insert_with(|| json!({}));
            let overrides = object(overrides)?;
            if let Some(display) = display {
                overrides.insert(name.clone(), json!(display));
            } else {
                overrides.remove(name);
            }
        }
        _ => {}
    }
    Ok(config)
}

fn each(value: Option<&mut Value>) -> impl Iterator<Item = &mut Value> {
    value.and_then(Value::as_array_mut).into_iter().flatten()
}

fn change_field(row: &mut Value, field: &str, old: &str, target: Option<&str>) {
    if let Some(row) = row.as_object_mut()
        && row.get(field).and_then(Value::as_str) == Some(old)
    {
        if let Some(target) = target {
            row.insert(field.into(), json!(target));
        } else {
            row.remove(field);
        }
    }
}

fn retarget(
    namespaces: &mut BTreeMap<String, Value>,
    old: &str,
    target: Option<&str>,
    removing: bool,
) -> Result<(), ConfigError> {
    if let Some(tiling) = namespaces.get_mut("tiling")
        && let Some(shortcuts) = tiling.get_mut("shortcuts")
    {
        for kind in ["direct", "service"] {
            let Some(keys) = shortcuts.get_mut(kind).and_then(Value::as_object_mut) else {
                continue;
            };
            keys.retain(|_, value| {
                let Some(binding) = value.as_str() else {
                    return true;
                };
                if !points_to(binding, old) {
                    return true;
                }
                if removing {
                    return false;
                }
                let verb = binding
                    .split_whitespace()
                    .next()
                    .expect("a recognised binding has a verb");
                *value = json!(format!(
                    "{verb} {}",
                    target.expect("a rename has a new name")
                ));
                true
            });
        }
    }
    if let Some(benches) = namespaces.get_mut("workspace") {
        for profile in each(benches.get_mut("profiles")) {
            change_field(profile, "landingDesk", old, target);
            for layout in each(profile.get_mut("layouts")) {
                for slot in each(layout.get_mut("placements")) {
                    change_field(slot, "desk", old, target);
                }
            }
        }
    }
    if let Some(computers) = namespaces
        .get_mut("computers")
        .and_then(Value::as_object_mut)
    {
        for computer in computers.values_mut() {
            if let Some(displays) = computer
                .get_mut(super::DESK_DISPLAYS)
                .and_then(Value::as_object_mut)
                && let Some(display) = displays.remove(old)
                && !removing
                && let Some(target) = target
            {
                if target != old && displays.contains_key(target) {
                    return Err(ConfigError::Invalid(format!(
                        "A computer already has a display override for {target}."
                    )));
                }
                displays.insert(target.into(), display);
            }
        }
    }
    Ok(())
}

fn points_to(binding: &str, name: &str) -> bool {
    DeskCommand::parse(binding).is_some_and(|parsed| parsed.desk.as_deref() == Some(name))
}

/// Mirrors `LiveWorkspaceRequest` in src/live-workspaces/api.ts.
#[derive(Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub(crate) enum Request {
    Load,
    Status,
    Edit {
        folder: String,
        based_on: String,
        edit: Edit,
    },
    Manage {
        action: Management,
    },
    /// Runs a `[hooks]` command once now and reports how it ended.
    RunHook {
        hook: String,
        /// The command was just saved, so a run that save started counts.
        #[serde(default)]
        saved: bool,
    },
    /// Releases Nimble's keys while the app records a key, so the chord
    /// reaches the recorder.
    RecordKeys {
        recording: bool,
    },
}

/// Mirrors `Management` in src/live-workspaces/api.ts.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Management {
    Enable,
    Disable,
    Pause,
    Resume,
    /// Brings back every window and lets go, even with management off.
    Recover,
    /// Tries a blocked release of an excluded app's parked windows again.
    RetryRelease,
    /// Puts windows back where they were before Nimble tiled them, then
    /// turns management off.
    Restore,
    Switch(String),
}

/// Runs configuration and manager operations off the UI thread.
#[tauri::command]
pub(crate) async fn live_workspace_request(
    app: AppHandle,
    request: Request,
) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || handle(&app, request))
        .await
        .map_err(|error| error.to_string())?
}

fn handle(app: &AppHandle, request: Request) -> Result<Value, String> {
    let runtime = app.state::<RuntimeState>();
    match request {
        Request::Load => snapshot(app, &runtime),
        Request::Status => Ok(status(app)),
        Request::Manage { action } => {
            if let Management::Switch(name) = &action
                && name.trim().is_empty()
            {
                return Err("Choose a Workspace to switch to.".into());
            }
            #[cfg(unix)]
            {
                let manager = super::MANAGER
                    .get()
                    .ok_or("Window management is starting.")?;
                manager.refresh();
                match action {
                    Management::Enable => manager.management(true)?,
                    Management::Disable => manager.management(false)?,
                    Management::Pause => manager.pause(true),
                    Management::Resume => manager.pause(false),
                    Management::Recover => manager.recover(true)?,
                    Management::RetryRelease => manager.retry_exclusion_release()?,
                    Management::Restore => manager.recover(false)?,
                    Management::Switch(name) => {
                        manager.desk_command("desk-switch", Some(&name), false)?
                    }
                }
                snapshot(app, &runtime)
            }
            #[cfg(not(unix))]
            {
                let _ = action;
                Err("Window management is unavailable.".into())
            }
        }
        Request::RecordKeys { recording } => {
            #[cfg(unix)]
            if let Some(manager) = super::MANAGER.get() {
                manager.record_keys(recording);
            }
            #[cfg(not(unix))]
            let _ = recording;
            Ok(Value::Null)
        }
        Request::RunHook { hook, saved } => {
            #[cfg(unix)]
            {
                let tiling = runtime
                    .store()
                    .read_namespace("tiling")
                    .map_err(|error| error.to_string())?;
                let hooks = crate::tiling::TilingConfig::from_namespace(tiling.as_ref())?.hooks;
                let script = if hook == super::hooks::WORKSPACE_HOOK {
                    hooks.desk_changed
                } else {
                    hooks.focus_changed
                };
                let result = super::hooks::run_now(&hook, script.as_deref(), saved)?;
                serde_json::to_value(result).map_err(|error| error.to_string())
            }
            #[cfg(not(unix))]
            {
                let _ = (hook, saved);
                Err("Events run on macOS. They're saved here for your Mac.".into())
            }
        }
        Request::Edit {
            folder,
            based_on,
            edit,
        } => {
            let revision = save(&runtime, &folder, &based_on, &edit)?;
            announce_change(app, &revision);
            snapshot(app, &runtime)
        }
    }
}

/// The live manager an edit remaps, where there is one.
#[cfg(unix)]
type Host = super::Manager;
#[cfg(not(unix))]
type Host = ();

fn save(
    runtime: &RuntimeState,
    folder: &str,
    based_on: &str,
    edit: &Edit,
) -> Result<String, String> {
    #[cfg(unix)]
    let manager = super::MANAGER.get().map(|manager| &**manager);
    #[cfg(not(unix))]
    let manager = None;
    #[cfg(target_os = "macos")]
    if manager.is_none() {
        return Err("Window management is starting. Try again in a moment.".into());
    }
    commit(manager, runtime, folder, based_on, edit)
}

/// Saves `edit`, first bringing back the windows a removed Workspace has
/// parked, then carries the change into the live manager's memory.
pub(super) fn commit(
    manager: Option<&Host>,
    runtime: &RuntimeState,
    folder: &str,
    based_on: &str,
    edit: &Edit,
) -> Result<String, String> {
    #[cfg(not(unix))]
    let _ = manager;
    // Do not let a sample taken before the edit replace the remapped live state.
    #[cfg(unix)]
    let _observe = manager.map(|manager| manager.observe.lock().unwrap());
    #[cfg(unix)]
    let mut state = manager.map(|manager| manager.state.lock().unwrap());
    let computer = runtime.computer();
    let data = runtime.workspace_data();
    let store = runtime.lock();
    if store.folder().as_os_str() != std::ffi::OsStr::new(folder) {
        return Err("The configuration folder changed. Reload before saving.".into());
    }
    #[cfg(unix)]
    if state.as_ref().is_some_and(|state| state.recipes > 0) {
        return Err("Wait for the running Bench to finish before editing Workspaces.".into());
    }
    #[cfg(unix)]
    let mut config = Config::default();
    let mut seeded = false;
    let result = store.edit_workspaces(
        based_on,
        edit.files(),
        data,
        edit.rename(),
        |namespaces| {
            if implied(&store, data, namespaces.get("desks")) {
                seed_rows(
                    namespaces
                        .entry("desks".into())
                        .or_insert_with(|| json!({})),
                )?;
                seeded = true;
            }
            let updated = edit_file(namespaces, &computer, edit)?;
            #[cfg(unix)]
            {
                config = updated;
            }
            #[cfg(not(unix))]
            let _ = updated;
            Ok(())
        },
        || {
            #[cfg(unix)]
            if let (Some(manager), Some(state)) = (manager, state.as_mut()) {
                if let Edit::Remove { .. } = edit {
                    let screens = crate::tiling::screens(&state.observation.displays);
                    super::Manager::recover_isolation(
                        state,
                        &mut manager.tiler.lock().unwrap(),
                        &screens,
                    )
                    .map_err(ConfigError::Invalid)?;
                }
                if let Some((old, new)) = edit.rename() {
                    return state
                        .isolation
                        .rename_bytes(old, new)
                        .map_err(ConfigError::Invalid);
                }
            }
            Ok(None)
        },
    );
    let revision = result
        .inspect_err(|_| {
            #[cfg(unix)]
            if let (Some(manager), Some(state)) = (manager, state.as_mut())
                && store.has_workspace_edit()
            {
                state.workspace_edit_pending = true;
                state.revision += 1;
                manager.changed.notify_all();
                manager.wake();
            }
        })
        .map_err(|error| error.to_string())?;
    if seeded {
        let _ = remember(data, |record| record.seeded.insert(folder_key(&store)));
    }
    #[cfg(unix)]
    if let (Some(manager), Some(state)) = (manager, state.as_mut()) {
        let screens = crate::tiling::screens(&state.observation.displays);
        state.desks.remember_selection(&screens);
        let mut tiler = manager.tiler.lock().unwrap();
        for (id, name) in tiler.take_reassigned() {
            state.desks.assign(id, &name);
        }
        if let Some((old, new)) = edit.rename() {
            state.isolation.rename(old, new);
            state.desks.retarget(old, Some(new), false);
            state.actions.rename(old, new);
            manager.action_results.rename(old, new);
            if let Some(desk) = state
                .desks
                .config
                .named
                .iter_mut()
                .find(|desk| desk.name == old)
            {
                desk.name = new.into();
            }
            tiler.rename_desk(old, new);
        }
        if let Edit::Remove { name, target } = edit {
            state.desks.retarget(name, target.as_deref(), true);
            manager.action_results.remove_workspace(name);
        }
        if let Edit::ReorderAction {
            name,
            trigger,
            from,
            to,
        } = edit
            && let Some(desk) = config.named.iter().find(|desk| desk.name == *name)
        {
            let len = match trigger {
                ActionTrigger::Enter => desk.enter.len(),
                ActionTrigger::Leave => desk.leave.len(),
            };
            manager
                .action_results
                .reorder_action(name, *trigger, *from, *to, len);
        }
        if let Edit::RemoveAction {
            name,
            trigger,
            index,
        } = edit
        {
            manager.action_results.remove_action(name, *trigger, *index);
        }
        let settings = store.read_namespace("computers").ok().flatten();
        let overrides = settings
            .as_ref()
            .and_then(|value| value.get(&computer))
            .and_then(|value| value.get(super::DESK_DISPLAYS));
        state
            .desks
            .replace_config(config.with_displays(overrides), &screens);
        if matches!(edit, Edit::Remove { .. }) {
            let current = state.desks.focus().0.to_owned();
            if state.tiling() {
                state.actions.rebase(Some(&current));
            } else {
                state.actions.deactivate();
            }
        }
        state.desk_error = None;
        state.workspace_edit_pending = false;
        state.revision += 1;
        manager.changed.notify_all();
        manager.wake();
    }
    Ok(revision)
}

/// The files a Workspace edit saves to, by namespace.
const EDITED: [&str; 3] = ["desks", "workspace", "computers"];

fn snapshot(app: &AppHandle, runtime: &RuntimeState) -> Result<Value, String> {
    let store = runtime.store();
    let data = runtime.workspace_data();
    // Try again to save the Workspaces earlier releases implied.
    let seed_error = seed(&store, data).err().map(|error| error.to_string());
    let snapshot = store.load().map_err(|error| error.to_string())?;
    let values = &snapshot.document.namespaces;
    let pending = implied(&store, data, values.get("desks"));
    let desks = with_implied(&store, data, values.get("desks").cloned());
    let config = Config::parse(desks.as_ref())?;
    let computer = runtime.computer();
    let overrides = values
        .get("computers")
        .and_then(|value| value.get(&computer))
        .and_then(|value| value.get(super::DESK_DISPLAYS));
    let benches: Vec<String> = values
        .get("workspace")
        .and_then(|value| value["profiles"].as_array())
        .into_iter()
        .flatten()
        .filter_map(|bench| bench["name"].as_str().map(str::to_owned))
        .collect();
    Ok(json!({
        "folder": snapshot.folder,
        "revision": snapshot.revision,
        // Only a problem in a file an edit saves to stops editing.
        "problem": store.problem_with(&EDITED).map_err(|error| error.to_string())?,
        "notice": workspace_edit_notice(),
        "upgraded": pending || migration(data).seeded.contains(&folder_key(&store)),
        "benches": benches,
        "upgradeError": seed_error.filter(|_| pending),
        "workspaces": config.named.iter().map(|desk| describe(desk, &config.named, values, overrides)).collect::<Vec<_>>(),
        "mode": config.mode,
        "overlay": config.overlay,
        // The setup screens edit these through the namespace save.
        "tiling": values.get("tiling"),
        "leaderKeys": leader_keys(values.get("leader")),
        "status": status(app),
    }))
}

/// The Leader Cuts that open on a shortcut, so the Keys screen never takes
/// one of their keys.
fn leader_keys(leader: Option<&Value>) -> Vec<Value> {
    leader
        .and_then(|value| value["leaders"].as_array())
        .into_iter()
        .flatten()
        .filter(|leader| leader["trigger"]["mode"] == "shortcut")
        .filter_map(|leader| {
            let key = leader["trigger"]["key"]
                .as_str()
                .filter(|key| !key.is_empty())?;
            Some(json!({"name": leader["name"], "key": key}))
        })
        .collect()
}

fn status(app: &AppHandle) -> Value {
    #[cfg(unix)]
    let host = super::MANAGER.get().map(|manager| {
        let state = manager.state.lock().unwrap();
        let mut status = state.snapshot();
        let screens = crate::tiling::screens(&state.observation.displays);
        if let Some(rows) = status["workspaces"].as_array_mut() {
            for row in rows {
                let parked = row["name"]
                    .as_str()
                    .map_or(0, |name| state.isolation.count_for(name));
                row["parked"] = json!(parked);
                state.desks.describe(row, &screens);
            }
        }
        status["actionResults"] = manager
            .action_results
            .snapshot_for(&state.desks.config.named);
        status
    });
    #[cfg(not(unix))]
    let host: Option<Value> = None;
    let mut status = host.unwrap_or_else(|| json!({"ownership": "unsupported"}));
    #[cfg(unix)]
    {
        status["hooks"] = super::hooks::results();
    }
    if status["ownership"] != "manager" || status["displays"].as_array().is_none_or(Vec::is_empty) {
        #[cfg(unix)]
        {
            status["displays"] = crate::workspace::manager_observation(app).displays;
        }
        #[cfg(not(unix))]
        {
            status["displays"] = crate::workspace::inspect_displays(app)["displays"].clone();
        }
    }
    status
}

fn describe(
    desk: &Named,
    all: &[Named],
    values: &BTreeMap<String, Value>,
    overrides: Option<&Value>,
) -> Value {
    let mut keys = Vec::new();
    let mut commands = Vec::new();
    let mut benches = Vec::new();
    if let Some(tiling) = values.get("tiling") {
        for kind in ["direct", "service"] {
            if let Some(bindings) = tiling["shortcuts"][kind].as_object() {
                for (chord, binding) in bindings {
                    if binding
                        .as_str()
                        .is_some_and(|binding| points_to(binding, &desk.name))
                    {
                        keys.push(json!({"chord": chord, "scope": kind, "command": binding}));
                    } else if binding["run"]
                        .as_str()
                        .is_some_and(|script| mentions(script, &desk.name))
                    {
                        commands.push(format!("Command key {chord}"));
                    }
                }
            }
        }
        if let Some(hooks) = tiling["hooks"].as_object() {
            for (hook, script) in hooks {
                if script
                    .as_str()
                    .is_some_and(|script| mentions(script, &desk.name))
                {
                    commands.push(format!("Hook {hook}"));
                }
            }
        }
    }
    if let Some(profiles) = values
        .get("workspace")
        .and_then(|value| value["profiles"].as_array())
    {
        for bench in profiles {
            let landing = bench["landingDesk"] == desk.name;
            let placements = bench["layouts"]
                .as_array()
                .into_iter()
                .flatten()
                .flat_map(|layout| layout["placements"].as_array().into_iter().flatten())
                .filter(|slot| slot["desk"] == desk.name)
                .count();
            if landing || placements > 0 {
                benches.push(
                    json!({"name": bench["name"], "landing": landing, "placements": placements}),
                );
            }
        }
    }
    if let Some(leaders) = values
        .get("leader")
        .and_then(|value| value["leaders"].as_array())
    {
        for leader in leaders {
            command_links(
                &leader["items"],
                &desk.name,
                leader["name"].as_str().unwrap_or("Leader Cut"),
                &mut commands,
            );
        }
    }
    for other in all {
        for (kind, actions) in [("enter", &other.enter), ("leave", &other.leave)] {
            if actions.iter().any(|action| {
                action
                    .command_script()
                    .is_some_and(|script| script.contains(&desk.name))
            }) {
                commands.push(format!("Workspace {} {kind} action", other.name));
            }
        }
    }
    json!({
        "name": desk.name, "color": desk.color, "display": desk.display,
        "computerDisplay": overrides.and_then(|value| value.get(&desk.name)),
        "enter": desk.enter, "leave": desk.leave,
        "keys": keys, "benches": benches, "commands": commands,
    })
}

fn command_links(items: &Value, name: &str, path: &str, found: &mut Vec<String>) {
    for item in items.as_array().into_iter().flatten() {
        let path = format!("{path} › {}", item["key"].as_str().unwrap_or_default());
        if item["action"]["targets"]
            .as_object()
            .is_some_and(|targets| {
                targets.values().any(|target| {
                    let command = &target["command"];
                    command["script"]
                        .as_str()
                        .is_some_and(|script| mentions(script, name))
                        || command["program"]
                            .as_str()
                            .is_some_and(|program| mentions(program, name))
                        || command["args"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .any(|arg| arg.as_str().is_some_and(|arg| mentions(arg, name)))
                })
            })
        {
            found.push(format!("Leader Cut {path}"));
        }
        command_links(&item["items"], name, &path, found);
    }
}

/// Whether a shell command names the Workspace as a whole word or argument,
/// so a Workspace called `1` is not found inside `sleep 10`.
fn mentions(command: &str, name: &str) -> bool {
    let name = name.trim();
    if name.is_empty() {
        return false;
    }
    let separates =
        |c: Option<char>| c.is_none_or(|c| c.is_whitespace() || "'\"`=,;:()[]{}<>|&".contains(c));
    command.match_indices(name).any(|(at, found)| {
        separates(command[..at].chars().next_back())
            && separates(command[at + found.len()..].chars().next())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn apply(store: &ConfigStore, data: &Path, edit: Edit) -> Result<String, ConfigError> {
        store.edit_workspaces(
            &store.current_revision()?,
            edit.files(),
            data,
            edit.rename(),
            |values| {
                edit_file(values, "Work Mac", &edit)?;
                Ok(())
            },
            || Ok(None),
        )
    }

    #[test]
    fn overlay_edits_choose_the_app_or_turn_it_off_and_keep_the_file() {
        let root = tempfile::tempdir().unwrap();
        let local = root.path().join("local");
        let store = ConfigStore::new(root.path().join("folder"));
        fs::create_dir_all(store.folder()).unwrap();
        let text = "version = 1\n[workspaces]\nnamed = [{ name = 'Code' }] # mine\noverlay = 'OpenWhispr'\n";
        fs::write(store.file("tiling"), text).unwrap();
        let edit = |app: &str| Edit::Overlay { app: app.into() };
        apply(&store, &local, edit(" com.example.Whisper ")).unwrap();
        let raw = fs::read_to_string(store.file("tiling")).unwrap();
        assert!(raw.contains("named = [{ name = 'Code' }] # mine"), "{raw}");
        let read = || Config::parse(store.peek_namespace("desks").unwrap().as_ref()).unwrap();
        assert_eq!(read().overlay, "com.example.Whisper");
        apply(&store, &local, edit("")).unwrap();
        assert_eq!(read().overlay, "");
        assert_eq!(read().named.len(), 1);
        assert!(matches!(
            apply(&store, &local, edit("bad\napp")),
            Err(ConfigError::Invalid(message)) if message.contains("control characters")
        ));
    }

    #[test]
    fn fresh_stays_empty_and_upgrade_writes_the_old_defaults_once() {
        let root = tempfile::tempdir().unwrap();
        let fresh = ConfigStore::new(root.path().join("fresh"));
        let local = root.path().join("local");
        initialise(&fresh, &local).unwrap();
        assert!(fresh.is_new(), "a first run does not create a config file");
        fs::create_dir_all(fresh.folder()).unwrap();
        fs::write(fresh.folder().join("tiling.schema.json"), "{}").unwrap();
        fs::write(
            fresh.file("tiling"),
            "# made after the upgrade\ninner = 5\n",
        )
        .unwrap();
        initialise(&fresh, &local).unwrap();
        assert!(fresh.peek_namespace("desks").unwrap().is_none());
        assert_eq!(with_implied(&fresh, &local, None), None);

        let upgraded = ConfigStore::new(root.path().join("upgraded"));
        let local = root.path().join("old-local");
        fs::create_dir_all(upgraded.folder()).unwrap();
        write_atomic(
            &upgraded.file("tiling"),
            b"version = 1\n# my keys\n[shortcuts.direct]\n\"Alt+1\" = 'desk-switch 1'\n",
        )
        .unwrap();
        initialise(&upgraded, &local).unwrap();
        let raw = fs::read_to_string(upgraded.file("tiling")).unwrap();
        assert!(raw.contains("# my keys\n[shortcuts.direct]\n\"Alt+1\" = 'desk-switch 1'"));
        assert_eq!(
            Config::parse(upgraded.peek_namespace("desks").unwrap().as_ref()).unwrap(),
            Config::legacy()
        );
        assert!(migration(&local).seeded.contains(&folder_key(&upgraded)));
        fs::write(
            upgraded.file("tiling"),
            "version = 1\n[workspaces]\nnamed = []\n",
        )
        .unwrap();
        initialise(&upgraded, &local).unwrap();
        assert!(
            crate::manager::desk_names(upgraded.peek_namespace("desks").unwrap().as_ref())
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn an_unwritten_seed_keeps_the_old_defaults_in_memory_and_retries() {
        let root = tempfile::tempdir().unwrap();
        let local = root.path().join("local");
        let store = ConfigStore::new(root.path().join("old"));
        fs::create_dir_all(store.folder()).unwrap();
        let keys = "version = 1\n[shortcuts.direct]\n\"Alt+1\" = 'desk-switch 1'\n";
        fs::write(
            store
                .folder()
                .join(crate::runtime::config::last_good_name("tiling")),
            keys,
        )
        .unwrap();
        fs::write(store.file("tiling"), format!("{keys}[hooks\n")).unwrap();
        assert!(matches!(
            initialise(&store, &local),
            Err(ConfigError::Broken(_))
        ));
        let desks = store.read_namespace("desks").unwrap();
        assert_eq!(desks, None);
        let desks = with_implied(&store, &local, desks);
        assert_eq!(Config::parse(desks.as_ref()).unwrap(), Config::legacy());
        assert!(!migration(&local).seeded.contains(&folder_key(&store)));

        fs::write(store.file("tiling"), keys).unwrap();
        seed(&store, &local).unwrap();
        let written = store.read_namespace("desks").unwrap();
        assert_eq!(Config::parse(written.as_ref()).unwrap(), Config::legacy());
        assert_eq!(with_implied(&store, &local, written.clone()), written);
        assert!(migration(&local).seeded.contains(&folder_key(&store)));
    }

    #[test]
    fn a_folder_adopted_later_is_seeded_by_its_contents() {
        let root = tempfile::tempdir().unwrap();
        let local = root.path().join("local");
        let fresh = ConfigStore::new(root.path().join("fresh"));
        initialise(&fresh, &local).unwrap();
        fs::create_dir_all(fresh.folder()).unwrap();
        fs::write(fresh.file("tiling"), "inner = 5\n").unwrap();

        // An earlier release's folder, chosen later on this computer.
        let old = ConfigStore::new(root.path().join("dotfiles"));
        fs::create_dir_all(old.folder()).unwrap();
        fs::write(old.file("leaders"), "version = 1\n").unwrap();
        seed(&old, &local).unwrap();
        assert_eq!(
            crate::manager::desk_names(old.peek_namespace("desks").unwrap().as_ref())
                .unwrap()
                .len(),
            7
        );

        // A brand-new folder's empty start moves with its tiling.toml.
        let moved = ConfigStore::new(root.path().join("moved"));
        fs::create_dir_all(moved.folder()).unwrap();
        fs::copy(fresh.file("tiling"), moved.file("tiling")).unwrap();
        relocated(&fresh, &moved, &local, true);
        seed(&moved, &local).unwrap();
        assert!(moved.peek_namespace("desks").unwrap().is_none());
    }

    #[test]
    fn an_edit_on_the_implied_workspaces_keeps_them() {
        let root = tempfile::tempdir().unwrap();
        let local = root.path().join("local");
        let store = ConfigStore::new(root.path().join("old"));
        fs::create_dir_all(store.folder()).unwrap();
        fs::write(store.file("tiling"), "version = 1\n").unwrap();
        let edit = Edit::Create {
            name: "Mail".into(),
            color: None,
            display: "".into(),
            position: 7,
        };
        let mut seeded = false;
        store
            .edit_workspaces(
                &store.current_revision().unwrap(),
                edit.files(),
                &local,
                None,
                |values| {
                    if implied(&store, &local, values.get("desks")) {
                        seed_rows(values.entry("desks".into()).or_insert_with(|| json!({})))?;
                        seeded = true;
                    }
                    edit_file(values, "Work Mac", &edit).map(|_| ())
                },
                || Ok(None),
            )
            .unwrap();
        assert!(seeded);
        let names =
            crate::manager::desk_names(store.peek_namespace("desks").unwrap().as_ref()).unwrap();
        assert_eq!(names, ["1", "2", "3", "4", "5", "6", "7", "Mail"]);
    }

    #[test]
    fn names_differing_in_case_still_load_but_new_ones_must_differ() {
        let root = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(root.path());
        fs::write(
            store.file("tiling"),
            "version = 1\n[hooks]\nfocus-changed = 'echo hi'\n[workspaces]\nnamed = [{ name = 'code' }, { name = 'Code' }]\n",
        )
        .unwrap();
        let snapshot = store.load().unwrap();
        assert_eq!(snapshot.recovered_from, None);
        assert_eq!(
            snapshot.document.namespaces["tiling"]["hooks"]["focus-changed"],
            "echo hi"
        );
        assert_eq!(
            crate::manager::desk_names(snapshot.document.namespaces.get("desks")).unwrap(),
            ["code", "Code"]
        );
        let create = Edit::Create {
            name: "CODE".into(),
            color: None,
            display: "".into(),
            position: 0,
        };
        assert!(apply(&store, root.path(), create).is_err());
        let rename = Edit::Rename {
            name: "code".into(),
            target: "CoDe".into(),
        };
        assert!(apply(&store, root.path(), rename).is_err());
        let recolour = Edit::Color {
            name: "Code".into(),
            color: Some("#112233".into()),
        };
        apply(&store, root.path(), recolour).unwrap();
    }

    #[test]
    fn shell_commands_mention_a_workspace_only_as_a_whole_word() {
        for (command, name) in [
            ("nimble desk-switch 1", "1"),
            ("nimble workspace-send '1'", "1"),
            ("open --workspace=1 && echo done", "1"),
            ("nimble desk-switch \"Deep Work\"", "Deep Work"),
        ] {
            assert!(mentions(command, name), "{command}");
        }
        for (command, name) in [
            ("sleep 10", "1"),
            ("open -a App1", "1"),
            ("echo $1", "1"),
            ("cd ~/Code/project", "Code"),
            ("codesign --verify", "code"),
            ("anything", " "),
        ] {
            assert!(!mentions(command, name), "{command}");
        }
        let desk = Named {
            name: "1".into(),
            color: None,
            display: String::new(),
            enter: Vec::new(),
            leave: Vec::new(),
        };
        let values = BTreeMap::from([(
            "tiling".to_owned(),
            json!({
                "shortcuts": {"direct": {
                    "Alt+S": {"run": "sleep 10 && say 11"},
                    "Alt+1": {"run": "nimble desk-switch 1"},
                }},
                "hooks": {"focus-changed": "sketchybar --trigger 10"},
            }),
        )]);
        assert_eq!(
            describe(&desk, std::slice::from_ref(&desk), &values, None)["commands"],
            json!(["Command key Alt+1"])
        );
    }

    #[test]
    fn rename_and_remove_keep_toml_spelling_comments_and_shell_commands() {
        let source = tempfile::tempdir().unwrap();
        let local = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(source.path());
        for (file, bytes) in [
            (
                "tiling",
                include_str!("../../tests/fixtures/workspace-names/v1/tiling.toml"),
            ),
            (
                "workspaces",
                include_str!("../../tests/fixtures/workspace-names/v1/workspaces.toml"),
            ),
            (
                "computers",
                include_str!("../../tests/fixtures/workspace-names/v1/computers.toml"),
            ),
            (
                "leaders",
                include_str!("../../tests/fixtures/workspace-names/v1/leaders.toml"),
            ),
        ] {
            fs::write(store.file(file), bytes).unwrap();
        }
        let tiling = fs::read_to_string(store.file("tiling")).unwrap().replace(
            "[hooks]",
            "\"Alt+C\" = { run  = 'nimble desk-switch Code' } # manual\n\n[shortcuts.service]\nc = 'workspace-send Code' # service\n\n[hooks]",
        );
        fs::write(store.file("tiling"), &tiling).unwrap();
        let leaders = fs::read(store.file("leaders")).unwrap();
        apply(
            &store,
            local.path(),
            Edit::Rename {
                name: "Code".into(),
                target: "Review".into(),
            },
        )
        .unwrap();
        let renamed = fs::read_to_string(store.file("tiling")).unwrap();
        assert!(renamed.contains("[[desks.named]]\nname = \"Review\""));
        assert!(renamed.contains("\"Alt+1\" = \"desk-switch Review\""));
        assert!(renamed.contains("c = \"workspace-send Review\" # service"));
        assert!(renamed.contains("\"Alt+C\" = { run  = 'nimble desk-switch Code' } # manual"));
        assert_eq!(
            renamed.split("[hooks]").nth(1),
            tiling.split("[hooks]").nth(1)
        );
        let benches = fs::read_to_string(store.file("workspaces")).unwrap();
        assert!(benches.contains("landingDesk = \"Review\" # Keep this landing target."));
        assert!(benches.contains("desk = \"Review\" # Keep this slot target."));
        assert!(benches.contains("futureSlot = true"));
        assert!(!store.file("benches").exists());
        let computers = fs::read_to_string(store.file("computers")).unwrap();
        assert!(computers.contains("deskDisplays = { Review = \"DELL\" } # Keep this override."));
        assert_eq!(fs::read(store.file("leaders")).unwrap(), leaders);

        let remove = |target: Option<&str>| Edit::Remove {
            name: "Review".into(),
            target: target.map(str::to_owned),
        };
        apply(
            &store,
            local.path(),
            Edit::Create {
                name: "Mail".into(),
                display: "built-in".into(),
                color: None,
                position: 1,
            },
        )
        .unwrap();
        assert!(apply(&store, local.path(), remove(None)).is_err());
        let edit = remove(Some("Mail"));
        // Failed physical recovery must happen before the first config write.
        let before = store.current_revision().unwrap();
        assert!(
            store
                .edit_workspaces(
                    &before,
                    edit.files(),
                    local.path(),
                    None,
                    |values| {
                        edit_file(values, "Work Mac", &edit)?;
                        Ok(())
                    },
                    || Err(ConfigError::Invalid(
                        "A parked window refused to move".into()
                    ))
                )
                .is_err()
        );
        assert_eq!(store.current_revision().unwrap(), before);
        apply(&store, local.path(), edit).unwrap();
        let removed = fs::read_to_string(store.file("tiling")).unwrap();
        assert!(!removed.contains("desk-switch Review"));
        assert!(!removed.contains("workspace-send Review"));
        assert!(removed.contains("nimble desk-switch Code"));
        assert!(
            fs::read_to_string(store.file("workspaces"))
                .unwrap()
                .contains("landingDesk = \"Mail\"")
        );

        apply(
            &store,
            local.path(),
            Edit::Remove {
                name: "Mail".into(),
                target: None,
            },
        )
        .unwrap();
        assert_eq!(
            store.peek_namespace("desks").unwrap().unwrap()["named"],
            json!([])
        );
        assert!(
            store.peek_namespace("workspace").unwrap().unwrap()["profiles"][0]
                .get("landingDesk")
                .is_none()
        );
    }

    #[test]
    fn reordering_keeps_comments_with_rows_and_stale_and_broken_edits_write_nothing() {
        let root = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(root.path());
        let file = store.file("tiling");
        let text = "version = 1\n[workspaces]\n# Code comment\n[[workspaces.named]]\nname = 'Code'\nfuture = 7\n# Mail comment\n[[workspaces.named]]\nname = 'Mail'\n";
        fs::write(&file, text).unwrap();
        let based_on = store.current_revision().unwrap();
        let edit = Edit::Reorder {
            name: "Code".into(),
            position: 1,
        };
        apply(&store, root.path(), edit).unwrap();
        let reordered = fs::read_to_string(&file).unwrap();
        assert!(
            reordered.find("# Mail comment").unwrap() < reordered.find("# Code comment").unwrap()
        );
        assert!(
            reordered.contains("# Code comment\n[[workspaces.named]]\nname = 'Code'\nfuture = 7")
        );
        assert!(matches!(
            store.edit_workspaces(
                &based_on,
                &["desks"],
                root.path(),
                None,
                |_| panic!("stale"),
                || panic!("stale")
            ),
            Err(ConfigError::Conflict { .. })
        ));
        assert_eq!(fs::read_to_string(&file).unwrap(), reordered);

        fs::write(&file, "version = 1\n[workspaces]\nnamed = [").unwrap();
        let result = apply(
            &store,
            root.path(),
            Edit::Create {
                name: "Notes".into(),
                color: None,
                display: "".into(),
                position: 0,
            },
        );
        assert!(matches!(result, Err(ConfigError::Broken(_))));
        assert_eq!(
            fs::read_to_string(&file).unwrap(),
            "version = 1\n[workspaces]\nnamed = ["
        );
        assert!(store.load().unwrap().recovered_from.is_some());
    }

    #[cfg(unix)]
    #[test]
    fn a_workspace_edit_writes_through_a_link() {
        let root = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(root.path());
        let target = root.path().join("dotfile.toml");
        fs::write(
            &target,
            "version = 1\n[workspaces]\nnamed = [{ name = 'Code' }]\n",
        )
        .unwrap();
        std::os::unix::fs::symlink(&target, store.file("tiling")).unwrap();
        apply(
            &store,
            root.path(),
            Edit::Create {
                name: "chat".into(),
                color: None,
                display: "".into(),
                position: 0,
            },
        )
        .unwrap();
        assert!(store.file("tiling").is_symlink());
        assert!(
            fs::read_to_string(&target)
                .unwrap()
                .contains("name = 'Code'")
        );
        assert!(
            apply(
                &store,
                root.path(),
                Edit::Rename {
                    name: "Code".into(),
                    target: " Chat ".into()
                }
            )
            .is_err()
        );
    }

    #[test]
    fn workspace_actions_save_reorder_carry_on_rename_drop_on_remove_and_keep_unrelated_toml() {
        let root = tempfile::tempdir().unwrap();
        let local = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(root.path());
        let initial = "\
version = 1
# Unrelated top comment
inner = { horizontal = 8, vertical = 12 }

[shortcuts.direct]
\"Alt+1\" = 'workspace-switch Mail'

[hooks]
# Keep hooks byte-for-byte
workspaceChanged = 'echo \"$NIMBLE_FOCUSED_WORKSPACE\"'

[workspaces]
# Mail workspace
[[workspaces.named]]
name = \"Mail\"
display = \"HISENSE\"

# Code workspace
[[workspaces.named]]
name = \"Code\"
display = \"built-in\"
";
        fs::write(store.file("tiling"), initial).unwrap();

        // Add all 4 action types to Mail (enter + leave).
        for (trigger, action) in [
            (
                ActionTrigger::Enter,
                WorkspaceAction::Bench {
                    bench: "Inbox zero".into(),
                },
            ),
            (
                ActionTrigger::Enter,
                WorkspaceAction::Command {
                    command: "echo enter Mail".into(),
                },
            ),
            (
                ActionTrigger::Enter,
                WorkspaceAction::App {
                    app: "com.spotify.client".into(),
                    label: Some("Spotify".into()),
                },
            ),
            (
                ActionTrigger::Enter,
                WorkspaceAction::Url {
                    url: "https://mail.example.com".into(),
                },
            ),
            (
                ActionTrigger::Leave,
                WorkspaceAction::Command {
                    command: "echo leave".into(),
                },
            ),
        ] {
            apply(
                &store,
                local.path(),
                Edit::AddAction {
                    name: "Mail".into(),
                    trigger,
                    action,
                },
            )
            .unwrap();
        }

        // Reorder enter actions: move index 3 (URL) to index 0.
        apply(
            &store,
            local.path(),
            Edit::ReorderAction {
                name: "Mail".into(),
                trigger: ActionTrigger::Enter,
                from: 3,
                to: 0,
            },
        )
        .unwrap();

        // Every byte outside Mail's actions is kept.
        let url = "\n[[workspaces.named.enter]]\nurl = \"https://mail.example.com\"\n";
        let enter = "\n[[workspaces.named.enter]]\nbench = \"Inbox zero\"\n\
            \n[[workspaces.named.enter]]\ncommand = \"echo enter Mail\"\n\
            \n[[workspaces.named.enter]]\napp = \"com.spotify.client\"\nlabel = \"Spotify\"\n";
        let leave = "\n[[workspaces.named.leave]]\ncommand = \"echo leave\"\n";
        let mail = "name = \"Mail\"\ndisplay = \"HISENSE\"\n";
        let after_actions = fs::read_to_string(store.file("tiling")).unwrap();
        assert_eq!(
            after_actions,
            initial.replace(mail, &format!("{mail}{url}{enter}{leave}"))
        );
        let parsed = Config::parse(store.peek_namespace("desks").unwrap().as_ref()).unwrap();
        assert_eq!(parsed.named[0].enter.len(), 4);
        assert_eq!(
            parsed.named[0].enter[0],
            WorkspaceAction::Url {
                url: "https://mail.example.com".into()
            }
        );
        assert_eq!(parsed.named[0].leave.len(), 1);

        // Describe reports command actions mentioning the Workspace name.
        let values = store.load().unwrap().document.namespaces;
        let desc = describe(&parsed.named[0], &parsed.named, &values, None);
        assert!(
            desc["commands"]
                .as_array()
                .unwrap()
                .iter()
                .any(|c| c == "Workspace Mail enter action")
        );

        // Rename Mail -> Inbox carries all enter and leave actions in the same revision-checked save.
        apply(
            &store,
            local.path(),
            Edit::Rename {
                name: "Mail".into(),
                target: "Inbox".into(),
            },
        )
        .unwrap();
        // Only the name and the key that switches to it change.
        let renamed_toml = fs::read_to_string(store.file("tiling")).unwrap();
        assert_eq!(
            renamed_toml,
            after_actions
                .replace("name = \"Mail\"", "name = \"Inbox\"")
                .replace("'workspace-switch Mail'", "\"workspace-switch Inbox\"")
        );
        let renamed = Config::parse(store.peek_namespace("desks").unwrap().as_ref()).unwrap();
        assert_eq!(renamed.named[0].name, "Inbox");
        assert_eq!(renamed.named[0].enter, parsed.named[0].enter);
        assert_eq!(renamed.named[0].leave, parsed.named[0].leave);

        // Remove one enter action and the only leave action (omitting empty leave key).
        apply(
            &store,
            local.path(),
            Edit::RemoveAction {
                name: "Inbox".into(),
                trigger: ActionTrigger::Enter,
                index: 0,
            },
        )
        .unwrap();
        apply(
            &store,
            local.path(),
            Edit::RemoveAction {
                name: "Inbox".into(),
                trigger: ActionTrigger::Leave,
                index: 0,
            },
        )
        .unwrap();
        assert_eq!(
            fs::read_to_string(store.file("tiling")).unwrap(),
            renamed_toml.replacen(url, "", 1).replacen(leave, "", 1)
        );

        // Remove Inbox -> Code drops Inbox's actions completely in the same revision-checked save.
        apply(
            &store,
            local.path(),
            Edit::Remove {
                name: "Inbox".into(),
                target: Some("Code".into()),
            },
        )
        .unwrap();
        // Inbox goes with its actions, comment and key; nothing else changes.
        assert_eq!(
            fs::read_to_string(store.file("tiling")).unwrap(),
            initial
                .replace("\"Alt+1\" = 'workspace-switch Mail'\n", "")
                .replace(
                    &format!("# Mail workspace\n[[workspaces.named]]\n{mail}"),
                    ""
                )
        );
        let final_cfg = Config::parse(store.peek_namespace("desks").unwrap().as_ref()).unwrap();
        assert_eq!(final_cfg.named.len(), 1);
        assert_eq!(final_cfg.named[0].name, "Code");
        assert!(final_cfg.named[0].enter.is_empty());
        assert!(final_cfg.named[0].leave.is_empty());
    }

    #[test]
    fn switching_mode_keeps_the_file_spelling_and_only_names_a_mode_when_needed() {
        let root = tempfile::tempdir().unwrap();
        let local = root.path().join("local");
        let store = ConfigStore::new(root.path().join("config"));
        fs::create_dir_all(store.folder()).unwrap();
        let text = "version = 1\n\n[workspaces] # mine\nnamed = [{ name = 'Code' }]\n";
        fs::write(store.file("tiling"), text).unwrap();
        let mode = |mode| apply(&store, &local, Edit::Mode { mode });
        mode(Mode::Focus).unwrap();
        assert_eq!(fs::read_to_string(store.file("tiling")).unwrap(), text);
        mode(Mode::Isolated).unwrap();
        let isolated = fs::read_to_string(store.file("tiling")).unwrap();
        assert!(isolated.starts_with(text), "{isolated}");
        assert!(isolated.contains("mode = \"isolated\""), "{isolated}");
        mode(Mode::Focus).unwrap();
        let focus = fs::read_to_string(store.file("tiling")).unwrap();
        assert_eq!(focus, isolated.replace("isolated", "focus"));
    }

    #[test]
    fn leader_keys_list_only_shortcut_triggers() {
        let leader = json!({"leaders": [
            {"name": "Main", "trigger": {"mode": "shortcut", "key": "Alt+Space"}},
            {"name": "Tap", "trigger": {"mode": "tap", "key": "MetaRight"}},
            {"name": "Unset", "trigger": {"mode": "shortcut", "key": ""}}
        ]});
        assert_eq!(
            leader_keys(Some(&leader)),
            [json!({"name": "Main", "key": "Alt+Space"})]
        );
        assert!(leader_keys(None).is_empty());
    }
}
