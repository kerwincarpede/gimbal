//! JSON Schemas for the configuration files, written beside them as
//! `<name>.schema.json` so editors that read a file's `#:schema ./...`
//! line can check and complete it without reaching the network.

use std::path::Path;

use serde_json::{Map, Value, json};

use super::config::{self, CONFIG_VERSION, ConfigError, FILES};

/// A schema file's name, such as `leaders.schema.json`.
pub fn schema_name(name: &str) -> String {
    format!("{name}.schema.json")
}

/// Collects schemas derived from the model types into one file schema,
/// moving their shared definitions to its top so every `$ref` resolves.
struct Builder {
    defs: Map<String, Value>,
}

impl Builder {
    fn part(&mut self, schema: schemars::Schema) -> Value {
        let mut value = serde_json::to_value(schema).unwrap_or_default();
        if let Some(fields) = value.as_object_mut() {
            if let Some(Value::Object(defs)) = fields.remove("$defs") {
                self.defs.extend(defs);
            }
            fields.remove("$schema");
            fields.remove("title");
        }
        value
    }

    fn finish(self, name: &str, title: &str, mut body: Value) -> Value {
        let fields = body.as_object_mut().expect("a file schema is an object");
        let properties = fields
            .entry("properties")
            .or_insert_with(|| json!({}))
            .as_object_mut()
            .expect("properties is an object");
        properties.insert(
            "version".into(),
            json!({
                "description": "The file format version. Nimble refuses files from a newer version.",
                "type": "integer",
                "minimum": 1,
                "maximum": CONFIG_VERSION,
            }),
        );
        fields.insert(
            "$schema".into(),
            json!("https://json-schema.org/draft/2020-12/schema"),
        );
        fields.insert("title".into(), json!(title));
        fields.insert(
            "description".into(),
            json!(format!("Nimble's {}.", config::file_name(name))),
        );
        if !self.defs.is_empty() {
            fields.insert("$defs".into(), Value::Object(self.defs));
        }
        body
    }
}

fn leaders() -> Value {
    use crate::leader::model::{BenchRun, HelpMode, Trigger, WorkspaceMode};
    use crate::runtime::action::Action;
    let mut builder = Builder { defs: Map::new() };
    let mut action = builder.part(schemars::schema_for!(Action));
    // An action written by hand may leave out its id and label.
    if let Some(fields) = action.as_object_mut() {
        fields.insert("required".into(), json!(["targets"]));
    }
    let trigger = builder.part(schemars::schema_for!(Trigger));
    let help = builder.part(schemars::schema_for!(HelpMode));
    let mode = builder.part(schemars::schema_for!(WorkspaceMode));
    let bench_run = builder.part(schemars::schema_for!(BenchRun));
    let chord = "^\\S+( \\S+)*$";
    let text = json!({ "type": "string" });
    let short = |field: &str, description: &str| {
        json!({
            "type": "object",
            "description": description,
            "required": [field],
            "properties": {
                field: text,
                "label": text,
                "id": text,
                "autoLabel": { "type": "boolean" }
            }
        })
    };
    let body = json!({
        "type": "object",
        "properties": {
            "leaders": {
                "description": "Each leader by ID, in the order they are listed.",
                "type": "object",
                "additionalProperties": {
                    "type": "object",
                    "required": ["name"],
                    "properties": {
                        "name": text,
                        "description": text,
                        "trigger": trigger,
                        "helpMode": help,
                        "helpDelayMs": { "type": "integer", "minimum": 0 },
                        "menus": {
                            "description": "Submenus by chord: the keys that open them, separated by spaces, and their labels.",
                            "type": "object",
                            "propertyNames": { "pattern": chord },
                            "additionalProperties": {
                                "oneOf": [
                                    text,
                                    {
                                        "type": "object",
                                        "required": ["label"],
                                        "properties": {
                                            "label": text,
                                            "autoLabel": { "type": "boolean" }
                                        }
                                    }
                                ]
                            }
                        },
                        "keys": {
                            "description": "What each chord does.",
                            "type": "object",
                            "propertyNames": { "pattern": chord },
                            "additionalProperties": {
                                "anyOf": [
                                    {
                                        "type": "object",
                                        "required": ["type", "action"],
                                        "properties": {
                                            "type": { "const": "action" },
                                            "autoLabel": { "type": "boolean" },
                                            "action": action
                                        }
                                    },
                                    {
                                        "type": "object",
                                        "required": ["type", "profileId"],
                                        "properties": {
                                            "type": { "const": "workspace" },
                                            "autoLabel": { "type": "boolean" },
                                            "label": text,
                                            "profileId": text,
                                            "mode": mode
                                        }
                                    },
                                    {
                                        "type": "object",
                                        "required": ["type", "run"],
                                        "additionalProperties": false,
                                        "properties": {
                                            "type": { "const": "bench" },
                                            "autoLabel": { "type": "boolean" },
                                            "label": text,
                                            "run": bench_run
                                        }
                                    },
                                    {
                                        "type": "object",
                                        "description": "A submenu with nothing in it yet.",
                                        "required": ["type"],
                                        "properties": {
                                            "type": { "const": "submenu" },
                                            "label": text,
                                            "autoLabel": { "type": "boolean" }
                                        }
                                    },
                                    short("url", "Opens a link on every system."),
                                    short("run", "Runs a shell script on every system."),
                                    short("app", "Opens an app: a bundle ID on macOS, an executable on Windows, a desktop entry on Linux."),
                                    short("folder", "Opens a folder on every system.")
                                ]
                            }
                        }
                    }
                }
            }
        }
    });
    builder.finish("leaders", "Nimble leaders", body)
}

fn alias(schema: &mut Value, canonical: &str, legacy: &str) {
    let mut property = schema["properties"][canonical].clone();
    property["deprecated"] = json!(true);
    schema["properties"][legacy] = property;
    let constraint = json!({"not": {"required": [canonical, legacy]}});
    match schema.get_mut("allOf").and_then(Value::as_array_mut) {
        Some(rules) => rules.push(constraint),
        None => schema["allOf"] = json!([constraint]),
    }
}

/// The schema for the configuration file `name`.
pub fn schema(name: &str) -> Value {
    match name {
        "leaders" => leaders(),
        "benches" | "workspaces" => {
            let mut builder = Builder { defs: Map::new() };
            let body = builder.part(crate::workspace::namespace_schema());
            if let Some(profile) = builder.defs.get_mut("Profile") {
                alias(profile, "landingWorkspace", "landingDesk");
            }
            if let Some(placement) = builder.defs.get_mut("Placement") {
                alias(placement, "workspace", "desk");
            }
            builder.finish(name, "Nimble benches", body)
        }
        "tiling" => {
            let mut builder = Builder { defs: Map::new() };
            let mut body = builder.part(schemars::schema_for!(crate::tiling::TilingConfig));
            let mut desks = builder.part(crate::manager::desks_schema());
            if let Some(fields) = desks.as_object_mut() {
                fields.insert(
                    "description".into(),
                    json!("Persistent workspaces on macOS, in order."),
                );
            }
            if let Some(properties) = body
                .as_object_mut()
                .and_then(|b| b.get_mut("properties"))
                .and_then(Value::as_object_mut)
            {
                properties.insert("workspaces".into(), desks);
            }
            alias(&mut body, "workspaces", "desks");
            if let Some(hooks) = builder.defs.get_mut("HookConfig") {
                alias(hooks, "workspaceChanged", "deskChanged");
            }
            builder.finish(name, "Nimble tiling", body)
        }
        "computers" => {
            let mut builder = Builder { defs: Map::new() };
            let mut entry = builder.part(schemars::schema_for!(super::settings::ComputerSettings));
            alias(&mut entry, "workspaceDisplays", "deskDisplays");
            builder.finish(
                name,
                "Nimble computers",
                json!({
                    "type": "object",
                    "description": "Each computer's own settings, by its name. They win over settings.toml on that computer only.",
                    "additionalProperties": entry
                }),
            )
        }
        _ => {
            let mut builder = Builder { defs: Map::new() };
            let body = builder.part(schemars::schema_for!(super::settings::SharedSettings));
            builder.finish(name, "Nimble settings", body)
        }
    }
}

/// Writes each file's schema into `folder`, only where it changed, so a
/// folder kept in a dotfiles repository is not touched on every start.
pub fn write_schemas(folder: &Path) -> Result<(), ConfigError> {
    for (name, _) in FILES {
        let path = folder.join(schema_name(name));
        let mut bytes = serde_json::to_vec_pretty(&schema(name))
            .map_err(|e| ConfigError::Invalid(e.to_string()))?;
        bytes.push(b'\n');
        if std::fs::read(&path).ok().as_deref() != Some(bytes.as_slice()) {
            config::write_atomic(&path, &bytes)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schemas_are_written_once_and_kept_until_they_change() {
        let dir = tempfile::tempdir().unwrap();
        write_schemas(dir.path()).unwrap();
        let path = dir.path().join("leaders.schema.json");
        let written: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(written["title"], "Nimble leaders");
        let modified = std::fs::metadata(&path).unwrap().modified().unwrap();
        write_schemas(dir.path()).unwrap();
        assert_eq!(
            std::fs::metadata(&path).unwrap().modified().unwrap(),
            modified
        );
        for (name, _) in FILES {
            assert!(dir.path().join(schema_name(name)).exists());
        }
    }

    #[test]
    fn schemas_are_derived_from_the_model() {
        let tiling = schema("tiling");
        for field in [
            "workspaces",
            "inner",
            "outer",
            "layout",
            "accordionPadding",
            "displays",
            "float",
            "exclude",
            "shortcuts",
            "hooks",
            "desks",
        ] {
            assert!(tiling["properties"].get(field).is_some(), "{field}");
        }
        assert!(
            tiling["properties"]["desks"]["properties"]
                .get("named")
                .is_some()
        );
        assert_eq!(
            tiling["properties"]["inner"]["$ref"],
            "#/$defs/InnerGapInput"
        );
        let inner = &tiling["$defs"]["InnerGapInput"];
        assert_eq!(inner["anyOf"][0]["type"], "integer");
        let axes = &inner["anyOf"][1];
        assert!(axes["properties"].get("horizontal").is_some());
        assert!(axes["properties"].get("vertical").is_some());
        assert!(axes.get("required").is_none());
        let tiling_text = tiling.to_string();
        assert!(tiling_text.contains("workspaceChanged"));
        assert!(tiling_text.contains("deskChanged"));
        assert!(tiling_text.contains("focusChanged"));
        assert!(tiling_text.contains("\"run\""));
        assert!(tiling_text.contains("\"enter\""));
        assert!(tiling_text.contains("\"leave\""));
        assert!(tiling_text.contains("\"bench\""));
        for field in [
            "platform",
            "bundleId",
            "appName",
            "exe",
            "aumid",
            "desktopId",
            "wmClass",
        ] {
            assert!(tiling_text.contains(field), "{field}");
        }
        let workspaces = schema("benches");
        assert!(workspaces["properties"].get("profiles").is_some());
        assert!(workspaces["$defs"].get("Profile").is_some());
        let leaders = schema("leaders").to_string();
        assert!(leaders.contains("\"targets\""));
        assert!(leaders.contains("bundleId"));
        assert!(leaders.contains("\"bench\""));
        assert!(leaders.contains("\"switch\""));
        assert!(leaders.contains("\"back\""));
        assert!(leaders.contains("\"reapply\""));
        assert!(workspaces.to_string().contains("\"landingWorkspace\""));
        assert!(workspaces.to_string().contains("\"rerunOnSwitch\""));
        assert!(workspaces.to_string().contains("\"workspace\""));
    }

    #[test]
    fn settings_and_computers_schemas_are_typed() {
        let settings = schema("settings");
        for field in [
            "textScale",
            "theme",
            "menu",
            "hyper",
            "updateChannel",
            "startAtLogin",
            "autosave",
        ] {
            assert!(settings["properties"].get(field).is_some(), "{field}");
        }
        let computers = schema("computers").to_string();
        assert!(computers.contains("workspaceDisplays"));
        assert!(computers.contains("deskDisplays"));
        assert!(computers.contains("keyboard"));
        assert!(!computers.contains("resumeWindowManagementAtLogin"));
        assert!(
            settings["properties"]
                .get("resumeWindowManagementAtLogin")
                .is_none()
        );
        assert!(computers.contains("textScale"));
    }

    #[test]
    fn every_schema_names_the_version() {
        for (name, _) in FILES {
            assert_eq!(schema(name)["properties"]["version"]["maximum"], 1);
        }
    }
}
