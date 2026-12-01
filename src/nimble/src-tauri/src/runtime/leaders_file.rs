//! The layout of `leaders.toml`: each leader is a `[leaders.<id>]` table,
//! its submenus sit in `[leaders.<id>.menus]` (prefix to label) and every
//! item that does something sits in `[leaders.<id>.keys]` under its whole
//! chord, keys separated by spaces:
//!
//! ```toml
//! [leaders.main]
//! name = "Main"
//!
//! [leaders.main.menus]
//! o = "Open"
//!
//! [leaders.main.keys]
//! "o b" = { type = "action", action = { ... } }
//! ```
//!
//! The `leader` namespace keeps its nested `items` tree; this module turns
//! one into the other, in order.

use serde_json::{Map, Value as Json};
use toml::{Table, Value};

/// The `leaders` table written for the `leader` namespace. A namespace
/// without a `leaders` list is written as it is.
pub fn to_file(namespace: &Json) -> Table {
    let Some(leaders) = namespace.get("leaders").and_then(Json::as_array) else {
        return match super::config::to_toml(namespace) {
            Some(Value::Table(table)) => table,
            _ => Table::new(),
        };
    };
    let mut tables = Table::new();
    for leader in leaders {
        let Some(fields) = leader.as_object() else {
            continue;
        };
        let Some(id) = fields.get("id").and_then(Json::as_str) else {
            continue;
        };
        let mut table = Table::new();
        for (key, value) in fields {
            if key == "id" || key == "items" {
                continue;
            }
            if let Some(value) = super::config::to_toml(value) {
                table.insert(key.clone(), value);
            }
        }
        let mut menus = Table::new();
        let mut keys = Table::new();
        if let Some(items) = fields.get("items").and_then(Json::as_array) {
            flatten(items, "", &mut menus, &mut keys);
        }
        if !menus.is_empty() {
            table.insert("menus".into(), Value::Table(menus));
        }
        if !keys.is_empty() {
            table.insert("keys".into(), Value::Table(keys));
        }
        tables.insert(id.to_owned(), Value::Table(table));
    }
    let mut root = Table::new();
    root.insert("leaders".into(), Value::Table(tables));
    root
}

fn flatten(items: &[Json], prefix: &str, menus: &mut Table, keys: &mut Table) {
    for item in items {
        let Some(fields) = item.as_object() else {
            continue;
        };
        let Some(key) = fields.get("key").and_then(Json::as_str) else {
            continue;
        };
        let path = if prefix.is_empty() {
            key.to_owned()
        } else {
            format!("{prefix} {key}")
        };
        if fields.get("type").and_then(Json::as_str) == Some("submenu") {
            let label = fields
                .get("label")
                .and_then(Json::as_str)
                .unwrap_or(key)
                .to_owned();
            let entry = match fields.get("autoLabel").and_then(Json::as_bool) {
                Some(auto) => {
                    let mut table = Table::new();
                    table.insert("label".into(), Value::String(label));
                    table.insert("autoLabel".into(), Value::Boolean(auto));
                    Value::Table(table)
                }
                None => Value::String(label),
            };
            menus.insert(path.clone(), entry);
            if let Some(children) = fields.get("items").and_then(Json::as_array) {
                flatten(children, &path, menus, keys);
            }
        } else {
            let mut rest = fields.clone();
            rest.remove("key");
            if let Some(value) = super::config::to_toml(&Json::Object(rest)) {
                keys.insert(path, value);
            }
        }
    }
}

/// One entry of a menu being rebuilt from chords.
enum Node {
    Menu {
        key: String,
        label: Option<Json>,
        auto_label: Option<Json>,
        children: Vec<Node>,
    },
    Item(String, Map<String, Json>),
}

impl Node {
    fn key(&self) -> &str {
        match self {
            Self::Menu { key, .. } | Self::Item(key, _) => key,
        }
    }

    fn into_json(self) -> Json {
        match self {
            Self::Item(key, mut fields) => {
                fields.insert("key".into(), Json::String(key));
                Json::Object(fields)
            }
            Self::Menu {
                key,
                label,
                auto_label,
                children,
            } => {
                let mut fields = Map::new();
                fields.insert("type".into(), Json::String("submenu".into()));
                fields.insert("key".into(), Json::String(key.clone()));
                if let Some(auto) = auto_label {
                    fields.insert("autoLabel".into(), auto);
                }
                fields.insert("label".into(), label.unwrap_or(Json::String(key)));
                fields.insert(
                    "items".into(),
                    Json::Array(children.into_iter().map(Node::into_json).collect()),
                );
                Json::Object(fields)
            }
        }
    }
}

/// The submenu at `path`, created (in order) where it is missing.
fn menu_at<'a>(nodes: &'a mut Vec<Node>, path: &[&str]) -> &'a mut Vec<Node> {
    let Some((first, rest)) = path.split_first() else {
        return nodes;
    };
    let index = match nodes
        .iter()
        .position(|n| matches!(n, Node::Menu { .. }) && n.key() == *first)
    {
        Some(index) => index,
        None => {
            nodes.push(Node::Menu {
                key: (*first).to_owned(),
                label: None,
                auto_label: None,
                children: Vec::new(),
            });
            nodes.len() - 1
        }
    };
    match &mut nodes[index] {
        Node::Menu { children, .. } => menu_at(children, rest),
        Node::Item(..) => unreachable!("only menus are matched"),
    }
}

/// The `leader` namespace read from the file's top-level table. A file
/// without a `[leaders]` table is read as it is.
pub fn from_file(root: Table) -> Json {
    let Some(Value::Table(leaders)) = root.get("leaders").cloned() else {
        return serde_json::to_value(root).unwrap_or(Json::Null);
    };
    let mut list = Vec::new();
    for (id, leader) in leaders {
        let Value::Table(mut table) = leader else {
            continue;
        };
        let menus = table.remove("menus");
        let keys = table.remove("keys");
        let mut fields = Map::new();
        fields.insert("id".into(), Json::String(id));
        for (key, value) in table {
            fields.insert(key, serde_json::to_value(value).unwrap_or(Json::Null));
        }
        let mut items = Vec::new();
        // Items first, so a submenu sits where its first item does; a
        // submenu with no items follows its siblings.
        if let Some(Value::Table(keys)) = keys {
            for (chord, entry) in keys {
                let parts: Vec<&str> = chord.split_whitespace().collect();
                let Some((last, parents)) = parts.split_last() else {
                    continue;
                };
                let Ok(Json::Object(entry)) = serde_json::to_value(entry) else {
                    continue;
                };
                menu_at(&mut items, parents).push(Node::Item((*last).to_owned(), entry));
            }
        }
        if let Some(Value::Table(menus)) = menus {
            for (chord, entry) in menus {
                let parts: Vec<&str> = chord.split_whitespace().collect();
                let Some((last, parents)) = parts.split_last() else {
                    continue;
                };
                let siblings = menu_at(&mut items, parents);
                menu_at(siblings, &[*last]);
                let Some(Node::Menu {
                    label, auto_label, ..
                }) = siblings
                    .iter_mut()
                    .find(|n| matches!(n, Node::Menu { .. }) && n.key() == *last)
                else {
                    continue;
                };
                match entry {
                    Value::Table(entry) => {
                        *label = entry
                            .get("label")
                            .and_then(|l| serde_json::to_value(l).ok());
                        *auto_label = entry
                            .get("autoLabel")
                            .and_then(|a| serde_json::to_value(a).ok());
                    }
                    other => *label = serde_json::to_value(other).ok(),
                }
            }
        }
        fields.insert(
            "items".into(),
            Json::Array(items.into_iter().map(Node::into_json).collect()),
        );
        list.push(Json::Object(fields));
    }
    let mut namespace = Map::new();
    namespace.insert("leaders".into(), Json::Array(list));
    Json::Object(namespace)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample() -> Json {
        json!({"leaders": [
            {"id": "main", "name": "Main", "helpDelayMs": 400, "items": [
                {"type": "submenu", "key": "o", "label": "Open", "items": [
                    {"type": "action", "key": "b", "action": {"id": "a1", "label": "Browser"}},
                    {"type": "submenu", "key": "d", "label": "Docs", "autoLabel": false, "items": []}
                ]},
                {"type": "workspace", "key": "w", "label": "Work", "profileId": "p1", "mode": "launch"}
            ]},
            {"id": "alt", "name": "Alt", "items": []}
        ]})
    }

    #[test]
    fn chords_are_flat_and_round_trip_in_order() {
        let file = to_file(&sample());
        let main = file["leaders"]["main"].as_table().unwrap();
        assert_eq!(main["menus"]["o"].as_str(), Some("Open"));
        assert_eq!(main["menus"]["o d"]["autoLabel"].as_bool(), Some(false));
        assert_eq!(main["keys"]["o b"]["type"].as_str(), Some("action"));
        assert!(main["keys"]["o b"].get("key").is_none());
        let keys: Vec<&String> = file["leaders"].as_table().unwrap().keys().collect();
        assert_eq!(keys, ["main", "alt"]);
        assert_eq!(from_file(file), sample());
    }

    #[test]
    fn a_chord_without_a_menu_gets_one_labelled_by_its_key() {
        let mut root = Table::new();
        root.insert(
            "leaders".into(),
            toml::from_str::<Value>(
                "main = { name = \"M\", keys = { \"x y\" = { type = \"action\" } } }",
            )
            .unwrap(),
        );
        let namespace = from_file(root);
        assert_eq!(
            namespace["leaders"][0]["items"][0],
            json!({"type": "submenu", "key": "x", "label": "x", "items": [{"type": "action", "key": "y"}]})
        );
    }

    #[test]
    fn a_namespace_without_leaders_is_kept_as_it_is() {
        let legacy = json!({"items": []});
        assert_eq!(from_file(to_file(&legacy)), legacy);
    }
}
