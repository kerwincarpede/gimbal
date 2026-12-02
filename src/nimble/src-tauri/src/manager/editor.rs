//! The app's editor for named groups of live windows. Benches keep their own
//! request and configuration namespace.
use std::{collections::BTreeMap, path::Path};

use serde::Deserialize;
use serde_json::{Value, json};
use tauri::{AppHandle, Manager as _};

use super::desk_config::{Config, Named, is_hex_color};
use crate::{
    runtime::{
        RuntimeState, announce_change,
        config::{ConfigError, ConfigStore, write_atomic},
    },
    tiling::actions::DeskCommand,
};

const MIGRATION: &str = "named-workspaces-v1.json";

/// Materialise the former implicit Workspaces once for existing installations.
/// An empty array in tiling.toml is an explicit decision and survives restarts.
pub(crate) fn initialise(store: &ConfigStore, data: &Path) -> Result<(), ConfigError> {
    store.recover_workspace_edit(data)?;
    let marker = data.join(MIGRATION);
    if marker
        .try_exists()
        .map_err(|error| ConfigError::Io(error.to_string()))?
    {
        return Ok(());
    }
    let revision = store.current_revision()?;
    let mut seeded = false;
    if !store.is_new()
        || store.folder().join("tiling.schema.json").exists()
        || data.join("desk-recovery.json").exists()
    {
        store.edit_workspaces(
            &revision,
            &["desks"],
            data,
            None,
            |namespaces| {
                let desks = object(
                    namespaces
                        .entry("desks".into())
                        .or_insert_with(|| json!({})),
                )?;
                Config::parse(Some(&Value::Object(desks.clone()))).map_err(ConfigError::Invalid)?;
                let legacy = Config::legacy();
                if !desks.contains_key("named") {
                    desks.insert("named".into(), json!(legacy.named));
                    seeded = true;
                }
                desks
                    .entry("overlay")
                    .or_insert_with(|| json!(legacy.overlay));
                Ok(())
            },
            || Ok(None),
        )?;
    }
    write_atomic(
        &marker,
        &serde_json::to_vec(&seeded).expect("a boolean serialises"),
    )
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
            Self::Create { .. } => None,
            Self::Rename { name, .. }
            | Self::Remove { name, .. }
            | Self::Reorder { name, .. }
            | Self::Color { name, .. }
            | Self::Preferred { name, .. }
            | Self::Override { name, .. } => Some(name),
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
            Edit::Override { .. } | Edit::Create { .. } => {}
        }
    }
    let config = Config::parse(Some(desks)).map_err(ConfigError::Invalid)?;
    match edit {
        Edit::Rename { name, target } => retarget(namespaces, name, Some(target.trim()), false),
        Edit::Remove { name, target } => retarget(namespaces, name, target.as_deref(), true),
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
    let displays = namespaces
        .get("computers")
        .and_then(|computers| computers.get(computer))
        .and_then(|settings| settings.get(super::DESK_DISPLAYS));
    Ok(config.with_displays(displays))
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
) {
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
                displays.insert(target.into(), display);
            }
        }
    }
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
}

/// Mirrors `Management` in src/live-workspaces/api.ts.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Management {
    Enable,
    Disable,
    Pause,
    Resume,
    Recover,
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
                    Management::Switch(name) => manager.desk_command("desk-switch", Some(&name))?,
                }
                snapshot(app, &runtime)
            }
            #[cfg(not(unix))]
            {
                let _ = action;
                Err("Window management is unavailable.".into())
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

fn save(
    runtime: &RuntimeState,
    folder: &str,
    based_on: &str,
    edit: &Edit,
) -> Result<String, String> {
    #[cfg(unix)]
    let manager = super::MANAGER.get();
    #[cfg(target_os = "macos")]
    if manager.is_none() {
        return Err("Window management is starting. Try again in a moment.".into());
    }
    // Do not let a sample taken before the edit replace the remapped live state.
    #[cfg(unix)]
    let _observe = manager.map(|manager| manager.observe.lock().unwrap());
    #[cfg(unix)]
    let mut state = manager.map(|manager| manager.state.lock().unwrap());
    let computer = runtime.computer();
    let store = runtime.lock();
    if store.folder().as_os_str() != std::ffi::OsStr::new(folder) {
        return Err("The configuration folder changed. Reload before saving.".into());
    }
    #[cfg(unix)]
    if state.as_ref().is_some_and(|state| state.recipes > 0) {
        return Err("Wait for the running Bench to finish before editing Workspaces.".into());
    }
    let mut config = Config::default();
    let result = store.edit_workspaces(
        based_on,
        edit.files(),
        runtime.workspace_data(),
        edit.rename(),
        |namespaces| {
            config = edit_file(namespaces, &computer, edit)?;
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
            if let Some(state) = state.as_mut() {
                state.workspace_edit_pending = store.check_workspace_edit().is_err();
            }
        })
        .map_err(|error| error.to_string())?;
    #[cfg(unix)]
    if let (Some(manager), Some(state)) = (manager, state.as_mut()) {
        let mut tiler = manager.tiler.lock().unwrap();
        for (id, name) in tiler.take_reassigned() {
            state.desks.assign(id, &name);
        }
        if let Some((old, new)) = edit.rename() {
            state.isolation.rename(old, new);
            state.desks.retarget(old, Some(new), false);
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
        }
        let settings = store.read_namespace("computers").ok().flatten();
        let overrides = settings
            .as_ref()
            .and_then(|value| value.get(&computer))
            .and_then(|value| value.get(super::DESK_DISPLAYS));
        let screens = crate::tiling::screens(&state.observation.displays);
        state
            .desks
            .replace_config(config.with_displays(overrides), &screens);
        state.desk_error = None;
        state.revision += 1;
        manager.changed.notify_all();
        manager.wake();
    }
    Ok(revision)
}

fn snapshot(app: &AppHandle, runtime: &RuntimeState) -> Result<Value, String> {
    let store = runtime.store();
    let snapshot = store.load().map_err(|error| error.to_string())?;
    let values = &snapshot.document.namespaces;
    let config = Config::parse(values.get("desks"))?;
    let computer = runtime.computer();
    let overrides = values
        .get("computers")
        .and_then(|value| value.get(&computer))
        .and_then(|value| value.get(super::DESK_DISPLAYS));
    Ok(json!({
        "folder": snapshot.folder,
        "revision": snapshot.revision,
        "problem": snapshot.recovered_from.or(snapshot.bench_error),
        "upgraded": std::fs::read(runtime.workspace_data().join(MIGRATION)).is_ok_and(|bytes| bytes == b"true"),
        "workspaces": config.named.iter().map(|desk| describe(desk, values, overrides)).collect::<Vec<_>>(),
        "status": status(app),
    }))
}

fn status(app: &AppHandle) -> Value {
    #[cfg(unix)]
    let host = super::MANAGER
        .get()
        .map(|manager| manager.state.lock().unwrap().snapshot());
    #[cfg(not(unix))]
    let host: Option<Value> = None;
    let mut status = host.unwrap_or_else(|| json!({"ownership": "unsupported"}));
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

fn describe(desk: &Named, values: &BTreeMap<String, Value>, overrides: Option<&Value>) -> Value {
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
                        .is_some_and(|script| script.contains(&desk.name))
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
                    .is_some_and(|script| script.contains(&desk.name))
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
    json!({
        "name": desk.name, "color": desk.color, "display": desk.display,
        "computerDisplay": overrides.and_then(|value| value.get(&desk.name)),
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
                        .is_some_and(|script| script.contains(name))
                        || command["program"]
                            .as_str()
                            .is_some_and(|program| program.contains(name))
                        || command["args"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .any(|arg| arg.as_str().is_some_and(|arg| arg.contains(name)))
                })
            })
        {
            found.push(format!("Leader Cut {path}"));
        }
        command_links(&item["items"], name, &path, found);
    }
}
