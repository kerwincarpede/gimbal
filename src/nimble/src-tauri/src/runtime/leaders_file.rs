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

use serde_json::{Map, Value as Json, json};
use toml::{Table, Value};

/// The `leaders` table written for the `leader` namespace. A namespace
/// without a `leaders` list is written as it is. A chord whose entry in
/// `existing` (the file as it was) means the same is written as it was, so
/// short forms stay short and omitted IDs stay omitted.
pub fn to_file(namespace: &Json, existing: Option<&Table>) -> Table {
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
        let old_keys = existing
            .and_then(|root| root.get("leaders"))
            .and_then(|leaders| leaders.get(id))
            .and_then(|leader| leader.get("keys"))
            .and_then(Value::as_table);
        if let Some(items) = fields.get("items").and_then(Json::as_array) {
            let mut out = Flat {
                leader: id,
                old_keys,
                menus: &mut menus,
                keys: &mut keys,
            };
            out.flatten(items, "");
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

/// Where [`Flat::flatten`] writes one leader's chords.
struct Flat<'a> {
    leader: &'a str,
    old_keys: Option<&'a Table>,
    menus: &'a mut Table,
    keys: &'a mut Table,
}

impl Flat<'_> {
    /// The entry as the file had it, when it still means `long`.
    fn kept(&self, chord: &str, long: &Map<String, Json>) -> Option<Value> {
        let old = self.old_keys?.get(chord)?;
        let Ok(Json::Object(entry)) = serde_json::to_value(old) else {
            return None;
        };
        (expand(self.leader, chord, entry) == *long).then(|| old.clone())
    }

    fn flatten(&mut self, items: &[Json], prefix: &str) {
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
                let children = fields
                    .get("items")
                    .and_then(Json::as_array)
                    .filter(|c| !c.is_empty());
                match children {
                    Some(children) => {
                        self.menus.insert(path.clone(), entry);
                        self.flatten(children, &path);
                    }
                    // An empty submenu has no item to hold its place, so it is
                    // listed with the items, in order.
                    None => {
                        let mut table = match entry {
                            Value::Table(table) => table,
                            label => {
                                let mut table = Table::new();
                                table.insert("label".into(), label);
                                table
                            }
                        };
                        table.insert("type".into(), Value::String("submenu".into()));
                        self.keys.insert(path, Value::Table(table));
                    }
                }
            } else {
                let mut rest = fields.clone();
                rest.remove("key");
                let value = self
                    .kept(&path, &rest)
                    .or_else(|| super::config::to_toml(&Json::Object(rest)));
                if let Some(value) = value {
                    self.keys.insert(path, value);
                }
            }
        }
    }
}

/// The ID an action written without one gets: stable for its leader and
/// chord, so reading the file again gives the same ID.
pub fn generated_id(leader: &str, chord: &str) -> String {
    format!("{leader}:{}", chord.replace(' ', "+"))
}

/// The same target on every platform.
fn everywhere(target: Json) -> Json {
    json!({ "windows": target.clone(), "macos": target.clone(), "linux": target })
}

/// A `keys` entry in its long form: short forms (`url`, `run`, `app`,
/// `folder`) become an action with the same target on every platform, and an
/// action without an `id` or `label` gets one.
pub fn expand(leader: &str, chord: &str, mut entry: Map<String, Json>) -> Map<String, Json> {
    if !entry.contains_key("type") && !entry.contains_key("action") {
        let short = ["url", "run", "app", "folder"]
            .into_iter()
            .find_map(|kind| entry.remove(kind).map(|value| (kind, value)));
        if let Some((kind, value)) = short {
            let text = value.as_str().unwrap_or_default().to_owned();
            let target = match kind {
                "url" => json!({ "type": "url", "url": text }),
                "folder" => json!({ "type": "folder", "path": text }),
                "run" => json!({ "type": "command", "command": {
                    "mode": "shell", "script": text, "cwd": null, "env": [],
                    "timeoutMs": 60000, "maxOutputBytes": 65536
                }}),
                _ => {
                    let app = |kind: &str, field: &str| json!({ "type": "app", "app": { "kind": kind, field: text } });
                    let targets = json!({
                        "macos": app("bundleId", "id"),
                        "windows": app("exe", "path"),
                        "linux": app("desktopId", "id"),
                    });
                    let mut action = Map::new();
                    if let Some(id) = entry.remove("id") {
                        action.insert("id".into(), id);
                    }
                    if let Some(label) = entry.remove("label") {
                        action.insert("label".into(), label);
                    }
                    action.insert("targets".into(), targets);
                    entry.insert("type".into(), json!("action"));
                    entry.insert("action".into(), Json::Object(action));
                    return expand(leader, chord, entry);
                }
            };
            let mut action = Map::new();
            if let Some(id) = entry.remove("id") {
                action.insert("id".into(), id);
            }
            if let Some(label) = entry.remove("label") {
                action.insert("label".into(), label);
            }
            action.insert("targets".into(), everywhere(target));
            entry.insert("type".into(), json!("action"));
            entry.insert("action".into(), Json::Object(action));
        }
    }
    if entry.get("type").and_then(Json::as_str) == Some("action")
        && let Some(Json::Object(action)) = entry.get_mut("action")
    {
        action
            .entry("id")
            .or_insert_with(|| Json::String(generated_id(leader, chord)));
        if !action.contains_key("label") {
            let label = chord.rsplit(' ').next().unwrap_or(chord).to_owned();
            action.insert("label".into(), Json::String(label));
        }
    }
    entry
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
        fields.insert("id".into(), Json::String(id.clone()));
        for (key, value) in table {
            fields.insert(key, serde_json::to_value(value).unwrap_or(Json::Null));
        }
        let mut items = Vec::new();
        // Items first, so a submenu sits where its first item does; an empty
        // submenu is listed among the items.
        if let Some(Value::Table(keys)) = keys {
            for (chord, entry) in keys {
                let parts: Vec<&str> = chord.split_whitespace().collect();
                let Some((last, parents)) = parts.split_last() else {
                    continue;
                };
                let Ok(Json::Object(entry)) = serde_json::to_value(entry) else {
                    continue;
                };
                let entry = expand(&id, &chord, entry);
                if entry.get("type").and_then(Json::as_str) == Some("submenu") {
                    let siblings = menu_at(&mut items, parents);
                    menu_at(siblings, &[*last]);
                    if let Some(Node::Menu {
                        label, auto_label, ..
                    }) = siblings
                        .iter_mut()
                        .find(|n| matches!(n, Node::Menu { .. }) && n.key() == *last)
                    {
                        *label = entry.get("label").cloned();
                        *auto_label = entry.get("autoLabel").cloned();
                    }
                    continue;
                }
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
        let file = to_file(&sample(), None);
        let main = file["leaders"]["main"].as_table().unwrap();
        assert_eq!(main["menus"]["o"].as_str(), Some("Open"));
        assert_eq!(main["keys"]["o d"]["autoLabel"].as_bool(), Some(false));
        assert_eq!(main["keys"]["o d"]["type"].as_str(), Some("submenu"));
        assert_eq!(main["keys"]["o b"]["type"].as_str(), Some("action"));
        assert!(main["keys"]["o b"].get("key").is_none());
        let keys: Vec<&String> = file["leaders"].as_table().unwrap().keys().collect();
        assert_eq!(keys, ["main", "alt"]);
        assert_eq!(from_file(file), sample());
    }

    #[test]
    fn an_empty_submenu_keeps_its_place_before_an_item() {
        let namespace = json!({"leaders": [{"id": "main", "name": "Main", "items": [
            {"type": "submenu", "key": "d", "label": "Docs", "items": []},
            {"type": "workspace", "key": "w", "label": "Work", "profileId": "p1", "mode": "launch"},
            {"type": "submenu", "key": "o", "label": "Open", "items": [
                {"type": "submenu", "key": "e", "label": "Empty", "items": []},
                {"type": "workspace", "key": "x", "label": "X", "profileId": "p2", "mode": "launch"}
            ]}
        ]}]});
        assert_eq!(from_file(to_file(&namespace, None)), namespace);
    }

    #[test]
    fn short_forms_and_missing_ids_expand_and_are_kept_on_save() {
        let text = "[leaders.main]\nname = \"Main\"\n[leaders.main.keys]\nb = { url = \"https://example.com\" }\nr = { run = \"make\", label = \"Build\" }\na = { app = \"com.app\" }\nf = { type = \"action\", action = { label = \"F\", targets = { windows = { type = \"unavailable\" }, macos = { type = \"folder\", path = \"/f\" }, linux = { type = \"unavailable\" } } } }\n";
        let root: Table = toml::from_str(text).unwrap();
        let namespace = from_file(root.clone());
        let items = &namespace["leaders"][0]["items"];
        assert_eq!(items[0]["action"]["id"], "main:b");
        assert_eq!(
            items[0]["action"]["targets"]["linux"],
            json!({"type": "url", "url": "https://example.com"})
        );
        assert_eq!(items[1]["action"]["label"], "Build");
        assert_eq!(
            items[1]["action"]["targets"]["macos"]["command"]["script"],
            "make"
        );
        assert_eq!(
            items[2]["action"]["targets"]["macos"]["app"],
            json!({"kind": "bundleId", "id": "com.app"})
        );
        assert_eq!(items[3]["action"]["id"], "main:f");
        let config = crate::leader::read_config(Some(&namespace)).unwrap();
        assert!(config.validate().is_ok());

        let written = to_file(&namespace, Some(&root));
        assert_eq!(
            written["leaders"]["main"]["keys"],
            root["leaders"]["main"]["keys"]
        );
        let mut changed = namespace.clone();
        changed["leaders"][0]["items"][0]["action"]["label"] = json!("Example");
        let written = to_file(&changed, Some(&root));
        let b = &written["leaders"]["main"]["keys"]["b"];
        assert_eq!(b["action"]["label"].as_str(), Some("Example"));
        assert_eq!(b["action"]["id"].as_str(), Some("main:b"));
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
        assert_eq!(from_file(to_file(&legacy, None)), legacy);
    }

    #[test]
    fn switch_and_bench_items_round_trip_through_leaders_toml() {
        let namespace = json!({"leaders": [{
            "id": "main",
            "name": "Main",
            "items": [
                {"type": "workspace", "key": "s", "label": "Work", "profileId": "p1", "mode": "switch"},
                {"type": "bench", "key": "p", "label": "Previous bench", "run": "back"},
                {"type": "bench", "key": "r", "label": "Reapply bench", "run": "reapply"}
            ]
        }]});
        let file = to_file(&namespace, None);
        let keys = file["leaders"]["main"]["keys"].as_table().unwrap();
        assert_eq!(keys["s"]["mode"].as_str(), Some("switch"));
        assert_eq!(keys["p"]["type"].as_str(), Some("bench"));
        assert_eq!(keys["p"]["run"].as_str(), Some("back"));
        assert_eq!(keys["r"]["run"].as_str(), Some("reapply"));
        assert_eq!(from_file(file), namespace);
        assert!(
            crate::leader::read_config(Some(&namespace))
                .unwrap()
                .validate()
                .is_ok()
        );
    }
}
