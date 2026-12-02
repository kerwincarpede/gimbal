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
    #[cfg(unix)]
    let mut config = Config::default();
    let result = store.edit_workspaces(
        based_on,
        edit.files(),
        runtime.workspace_data(),
        edit.rename(),
        |namespaces| {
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
                && store.check_workspace_edit().is_err()
            {
                state.workspace_edit_pending = true;
                state.revision += 1;
                manager.changed.notify_all();
                manager.wake();
            }
        })
        .map_err(|error| error.to_string())?;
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
        status
    });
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
    fn fresh_stays_empty_and_upgrade_writes_the_old_defaults_once() {
        let root = tempfile::tempdir().unwrap();
        let fresh = ConfigStore::new(root.path().join("fresh"));
        let local = root.path().join("local");
        initialise(&fresh, &local).unwrap();
        assert!(fresh.is_new(), "a first run does not create a config file");
        fs::create_dir_all(fresh.folder()).unwrap();
        fs::write(
            fresh.file("tiling"),
            "# made after the upgrade\ninner = 5\n",
        )
        .unwrap();
        initialise(&fresh, &local).unwrap();
        assert!(fresh.peek_namespace("desks").unwrap().is_none());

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
        assert_eq!(fs::read(local.join(MIGRATION)).unwrap(), b"true");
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
}
