//! JSON Schemas for the configuration files, written beside them as
//! `<name>.schema.json` so editors that read a file's `#:schema ./...`
//! line can check and complete it without reaching the network.

use std::path::Path;

use serde_json::{Value, json};

use super::config::{self, CONFIG_VERSION, ConfigError, FILES};

/// A schema file's name, such as `leaders.schema.json`.
pub fn schema_name(name: &str) -> String {
    format!("{name}.schema.json")
}

fn file_schema(name: &str, title: &str, properties: Value) -> Value {
    let mut properties = properties;
    if let Some(fields) = properties.as_object_mut() {
        fields.insert(
            "version".into(),
            json!({
                "description": "The file format version. Nimble refuses files from a newer version.",
                "type": "integer",
                "minimum": 1,
                "maximum": CONFIG_VERSION,
            }),
        );
    }
    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "title": title,
        "description": format!("Nimble's {}.", config::file_name(name)),
        "type": "object",
        "properties": properties,
    })
}

fn leaders() -> Value {
    let chord = "^\\S+( \\S+)*$";
    file_schema(
        "leaders",
        "Nimble leaders",
        json!({
            "leaders": {
                "description": "Each leader by ID, in the order they are listed.",
                "type": "object",
                "additionalProperties": {
                    "type": "object",
                    "required": ["name"],
                    "properties": {
                        "name": { "type": "string" },
                        "description": { "type": "string" },
                        "trigger": {
                            "type": "object",
                            "properties": {
                                "key": { "type": "string" },
                                "mode": { "type": "string" },
                                "holdMs": { "type": "integer", "minimum": 0 }
                            }
                        },
                        "helpMode": { "type": "string" },
                        "helpDelayMs": { "type": "integer", "minimum": 0 },
                        "menus": {
                            "description": "Submenus by chord: the keys that open them, separated by spaces, and their labels.",
                            "type": "object",
                            "propertyNames": { "pattern": chord },
                            "additionalProperties": {
                                "oneOf": [
                                    { "type": "string" },
                                    {
                                        "type": "object",
                                        "required": ["label"],
                                        "properties": {
                                            "label": { "type": "string" },
                                            "autoLabel": { "type": "boolean" }
                                        }
                                    }
                                ]
                            }
                        },
                        "keys": {
                            "description": "What each chord does: an action or a workspace.",
                            "type": "object",
                            "propertyNames": { "pattern": chord },
                            "additionalProperties": {
                                "type": "object",
                                "required": ["type"],
                                "properties": {
                                    "type": { "enum": ["action", "workspace"] },
                                    "autoLabel": { "type": "boolean" },
                                    "action": { "type": "object" },
                                    "label": { "type": "string" },
                                    "profileId": { "type": "string" },
                                    "mode": { "type": "string" }
                                }
                            }
                        }
                    }
                }
            }
        }),
    )
}

/// The schema for the configuration file `name`.
pub fn schema(name: &str) -> Value {
    match name {
        "leaders" => leaders(),
        "workspaces" => file_schema(
            name,
            "Nimble workspaces",
            json!({
                "profiles": {
                    "description": "Workspace profiles, matched by their id.",
                    "type": "array",
                    "items": {
                        "type": "object",
                        "required": ["id"],
                        "properties": { "id": { "type": "string" }, "name": { "type": "string" } }
                    }
                }
            }),
        ),
        "tiling" => file_schema(
            name,
            "Nimble tiling",
            json!({
                "desks": {
                    "description": "Persistent desks. Their display names live in computers.toml.",
                    "type": "object"
                }
            }),
        ),
        _ => file_schema(name, "Nimble settings", json!({})),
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
    fn every_schema_names_the_version() {
        for (name, _) in FILES {
            assert_eq!(schema(name)["properties"]["version"]["maximum"], 1);
        }
    }
}
