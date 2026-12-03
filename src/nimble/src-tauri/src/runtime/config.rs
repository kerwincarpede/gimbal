//! The whole configuration, as commented TOML files in one folder:
//! `leaders.toml`, `benches.toml`, `tiling.toml` (with `[workspaces]`) and
//! `settings.toml`. Features still read and save it by namespace
//! (`leader`, `workspace`, ...); each namespace lives in one file.
//!
//! Saves are atomic (write a temporary file, then rename) and are made onto
//! the file's parsed document, so comments and layout survive. Each file
//! keeps its last good copy as `<name>.last-good.toml` in this computer's
//! local data folder and has its own
//! revision; the configuration's revision lists them all, and a save names
//! the revision it was based on, so an edit made outside Nimble to the file
//! being saved is reported as a conflict instead of being overwritten.
//! Moving the folder, importing and exporting always cover every file.

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use toml_edit::{ArrayOfTables, DocumentMut, Item, Table};

use super::action::fnv1a;

/// The file format version this build writes and reads.
pub const CONFIG_VERSION: u32 = 1;

/// Each configuration file and the namespaces it holds. The first
/// namespace's fields sit at the top of the file; any others sit under a
/// table named after them.
pub const FILES: &[(&str, &[&str])] = &[
    ("leaders", &["leader"]),
    (BENCHES, &["workspace"]),
    (LEGACY_BENCHES, &["workspace"]),
    ("tiling", &["tiling", "desks"]),
    ("settings", &["settings"]),
];

/// The Bench recipe file name on a new install.
pub const BENCHES: &str = "benches";
/// The v1 spelling of the Bench recipe file.
pub const LEGACY_BENCHES: &str = "workspaces";

fn bench_file(name: &str) -> bool {
    matches!(name, BENCHES | LEGACY_BENCHES)
}

/// The namespaces features may store. A feature adds its name to [`FILES`].
pub const NAMESPACES: &[&str] = &["leader", "workspace", "settings", "tiling", "desks"];

/// A configuration file's name inside the folder, such as `leaders.toml`.
pub fn file_name(name: &str) -> String {
    format!("{name}.toml")
}

/// The copy of a file that last loaded cleanly, such as
/// `leaders.last-good.toml`.
pub fn last_good_name(name: &str) -> String {
    format!("{name}.last-good.toml")
}

fn check_file(name: &str) -> Result<(), ConfigError> {
    if FILES.iter().any(|(file, _)| *file == name) {
        Ok(())
    } else {
        Err(ConfigError::Invalid(format!(
            "There is no {} configuration file.",
            file_name(name)
        )))
    }
}

/// The file holding `namespace`.
pub fn file_of(namespace: &str) -> Option<&'static str> {
    FILES
        .iter()
        .find(|(_, held)| held.contains(&namespace))
        .map(|(name, _)| *name)
}

/// The configuration as features see it: one value per namespace.
///
/// Mirrored by `ConfigDocument` in `src/runtime/types.ts`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConfigDocument {
    pub version: u32,
    #[serde(default)]
    pub namespaces: BTreeMap<String, Value>,
}

impl Default for ConfigDocument {
    fn default() -> Self {
        Self {
            version: CONFIG_VERSION,
            namespaces: BTreeMap::new(),
        }
    }
}

/// What a load found, with the revision a later save must name.
///
/// Mirrored by `ConfigSnapshot` in `src/runtime/types.ts`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigSnapshot {
    pub folder: String,
    pub revision: String,
    pub document: ConfigDocument,
    /// Set when a file was unreadable and its last good copy was used.
    pub recovered_from: Option<String>,
    /// Explains why the Bench namespace was omitted from this load.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bench_error: Option<String>,
}

/// Why the configuration could not be read or written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    Io(String),
    Invalid(String),
    /// The file changed on disk since the revision the save was based on.
    Conflict {
        on_disk: String,
    },
    UnknownNamespace(String),
    /// Both Bench filenames are present, so neither can be chosen.
    BenchFileConflict,
    NewerVersion(u32),
    /// The file on disk cannot be read, so a save would overwrite it; the
    /// text says where its first problem is.
    Broken(String),
}

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => write!(f, "Could not read or write the configuration: {e}"),
            Self::Invalid(e) => write!(f, "The configuration is not valid: {e}"),
            Self::Conflict { .. } => write!(
                f,
                "The configuration changed outside Nimble. Reload it before saving."
            ),
            Self::BenchFileConflict => write!(
                f,
                "Keep only one Bench file in the folder: benches.toml or workspaces.toml."
            ),
            Self::UnknownNamespace(n) => write!(f, "There is no \"{n}\" configuration."),
            Self::NewerVersion(v) => write!(
                f,
                "The configuration was written by a newer Nimble (version {v}). Update Nimble to open it."
            ),
            Self::Broken(problem) => write!(
                f,
                "{problem} Fix it in your editor; Nimble saves nothing to it until then."
            ),
        }
    }
}

fn io(error: std::io::Error) -> ConfigError {
    ConfigError::Io(error.to_string())
}

/// The revision of a file's bytes; `"none"` when there is no file.
pub fn revision(bytes: Option<&[u8]>) -> String {
    bytes.map_or_else(|| "none".into(), |b| format!("{:016x}", fnv1a(b)))
}

/// One file's part of a configuration revision; `"none"` when the revision
/// does not name it.
pub fn revision_part(revision: &str, name: &str) -> String {
    revision
        .split(';')
        .filter_map(|part| part.split_once('='))
        .find(|(file, _)| *file == name)
        .map_or_else(|| "none".into(), |(_, rev)| rev.into())
}

/// `revision` with one file's part replaced, keeping the others as given so
/// an outside edit to another file is still noticed.
pub fn with_revision_part(revision: &str, name: &str, value: &str) -> String {
    FILES
        .iter()
        .map(|(file, _)| {
            let part = if *file == name {
                value.to_owned()
            } else {
                revision_part(revision, file)
            };
            format!("{file}={part}")
        })
        .collect::<Vec<_>>()
        .join(";")
}

fn check_namespace(name: &str) -> Result<(), ConfigError> {
    if NAMESPACES.contains(&name) {
        Ok(())
    } else {
        Err(ConfigError::UnknownNamespace(name.into()))
    }
}

/// Reads one file's text into its namespaces.
fn parse(name: &str, bytes: &[u8]) -> Result<BTreeMap<String, Value>, ConfigError> {
    let text = std::str::from_utf8(bytes).map_err(|e| ConfigError::Invalid(e.to_string()))?;
    let root: toml::Table = toml::from_str(text)
        .map_err(|e| ConfigError::Invalid(format!("{}: {e}", file_name(name))))?;
    split(name, root)
}

fn parse_workspace_config(
    name: &str,
    bytes: &[u8],
) -> Result<BTreeMap<String, Value>, ConfigError> {
    let namespaces = parse(name, bytes)?;
    if let Some(desks) = namespaces.get("desks") {
        crate::manager::check_desks(desks).map_err(ConfigError::Invalid)?;
    }
    Ok(namespaces)
}

fn held(name: &str) -> &'static [&'static str] {
    FILES
        .iter()
        .find(|(file, _)| *file == name)
        .map_or(&[][..], |(_, held)| *held)
}

fn split(name: &str, mut root: toml::Table) -> Result<BTreeMap<String, Value>, ConfigError> {
    if let Some(version) = root.remove("version") {
        let version = version.as_integer().ok_or_else(|| {
            ConfigError::Invalid(format!("{}: version is not a number", file_name(name)))
        })?;
        if version > i64::from(CONFIG_VERSION) {
            return Err(ConfigError::NewerVersion(
                u32::try_from(version).unwrap_or(u32::MAX),
            ));
        }
    }
    normalize_names(name, &mut root)?;
    let held = held(name);
    let mut namespaces = BTreeMap::new();
    for secondary in held.iter().skip(1) {
        if let Some(value) = root.remove(*secondary) {
            let value =
                serde_json::to_value(value).map_err(|e| ConfigError::Invalid(e.to_string()))?;
            namespaces.insert((*secondary).to_owned(), value);
        }
    }
    if let Some(primary) = held.first()
        && !root.is_empty()
    {
        let value = if *primary == "leader" {
            super::leaders_file::from_file(root)
        } else {
            serde_json::to_value(root).map_err(|e| ConfigError::Invalid(e.to_string()))?
        };
        namespaces.insert((*primary).to_owned(), value);
    }
    Ok(namespaces)
}

fn normalize_names(name: &str, root: &mut toml::Table) -> Result<(), ConfigError> {
    if name == "tiling"
        && let Some(workspaces) = root.remove("workspaces")
    {
        if root.contains_key("desks") {
            return Err(ConfigError::Invalid(
                "Use only one of [workspaces] and [desks] in tiling.toml.".into(),
            ));
        }
        root.insert("desks".into(), workspaces);
    }
    super::workspace_names::read_aliases(name, root)
}

/// A JSON value as TOML; `None` for an unset (null) value, which is
/// omitted, as are unset fields and array entries inside it.
pub fn to_toml(value: &Value) -> Option<toml::Value> {
    Some(match value {
        Value::Null => return None,
        Value::Bool(b) => toml::Value::Boolean(*b),
        Value::Number(n) => match n.as_i64() {
            Some(i) => toml::Value::Integer(i),
            None => toml::Value::Float(n.as_f64().unwrap_or_default()),
        },
        Value::String(s) => toml::Value::String(s.clone()),
        Value::Array(values) => toml::Value::Array(values.iter().filter_map(to_toml).collect()),
        Value::Object(fields) => toml::Value::Table(
            fields
                .iter()
                .filter_map(|(k, v)| to_toml(v).map(|v| (k.clone(), v)))
                .collect(),
        ),
    })
}

/// The top-level table a file's namespaces are written as.
fn join(
    name: &str,
    namespaces: &BTreeMap<String, Value>,
    existing: Option<&toml::Table>,
) -> Result<toml::Table, ConfigError> {
    let mut root = toml::Table::new();
    root.insert(
        "version".into(),
        toml::Value::Integer(CONFIG_VERSION.into()),
    );
    for (index, namespace) in held(name).iter().enumerate() {
        let Some(value) = namespaces.get(*namespace) else {
            continue;
        };
        let fields = if index == 0 && *namespace == "leader" {
            Some(super::leaders_file::to_file(value, existing))
        } else if index == 0 {
            match to_toml(value) {
                Some(toml::Value::Table(fields)) => Some(fields),
                _ => None,
            }
        } else {
            None
        };
        match fields {
            Some(fields) => {
                for (key, field) in fields {
                    if key != "version" {
                        root.insert(key, field);
                    }
                }
            }
            None => {
                if let Some(value) = to_toml(value) {
                    root.insert((*namespace).to_owned(), value);
                }
            }
        }
    }
    normalize_names(name, &mut root)?;
    super::workspace_names::file_spelling(name, &mut root, existing);
    Ok(root)
}

/// The text a new file starts with. `schema` is what its `#:schema` line
/// points at, see [`super::schemas::reference`].
fn new_file(schema: &str) -> String {
    format!("#:schema {schema}\nversion = {CONFIG_VERSION}\n")
}

/// Tables this deep or deeper are written inline, so a chord or an action
/// stays on one line instead of opening headers of its own.
const INLINE_DEPTH: usize = 4;

/// Gap settings, written on one line when new at any depth, such as
/// `inner = { vertical = 16 }` in a `[[displays]]` entry, instead of a
/// `[displays.inner]` header.
const INLINE_KEYS: [&str; 2] = ["inner", "outer"];

/// The file's new text: `namespaces` saved onto `existing`, keeping its
/// comments, order and layout wherever the values did not change.
pub fn render(
    name: &str,
    schema: &str,
    existing: Option<&str>,
    namespaces: &BTreeMap<String, Value>,
) -> Result<String, ConfigError> {
    let mut document = existing
        .and_then(|text| text.parse::<DocumentMut>().ok())
        .unwrap_or_else(|| {
            new_file(schema)
                .parse::<DocumentMut>()
                .expect("the new file template parses")
        });
    let before = existing.and_then(|text| toml::from_str::<toml::Table>(text).ok());
    merge_table(
        document.as_table_mut(),
        &join(name, namespaces, before.as_ref())?,
        1,
    );
    Ok(document.to_string())
}

fn merge_table(table: &mut Table, fields: &toml::Table, depth: usize) {
    let stale: Vec<String> = table
        .iter()
        .map(|(key, _)| key.to_owned())
        .filter(|key| !fields.contains_key(key))
        .collect();
    for key in stale {
        table.remove(&key);
    }
    for (key, value) in fields {
        match table.get_mut(key) {
            Some(Item::Table(old)) if !value.is_table() => {
                // A header or dotted table becomes one assignment, such as
                // separate gaps linked back into one number. The header's
                // comment moves to the end of the new line.
                let comment = old
                    .decor()
                    .suffix()
                    .and_then(|suffix| suffix.as_str())
                    .map(str::trim)
                    .filter(|suffix| suffix.starts_with('#'))
                    .map(str::to_owned);
                let mut replacement = new_field(key, value, depth);
                if let (Some(comment), Item::Value(new)) = (comment, &mut replacement) {
                    new.decor_mut().set_suffix(format!(" {comment}"));
                }
                table.insert(key, replacement);
                if let Some(mut name) = table.key_mut(key) {
                    *name.leaf_decor_mut() = toml_edit::Decor::default();
                    *name.dotted_decor_mut() = toml_edit::Decor::default();
                }
            }
            Some(item) => merge_item(item, value, depth),
            None => {
                table.insert(key, new_field(key, value, depth));
            }
        }
    }
}

/// A new item for `key`: gap settings stay on one line.
fn new_field(key: &str, value: &toml::Value, depth: usize) -> Item {
    if value.is_table() && INLINE_KEYS.contains(&key) {
        Item::Value(new_value(value))
    } else {
        new_item(value, depth)
    }
}

fn merge_item(item: &mut Item, value: &toml::Value, depth: usize) {
    match (item, value) {
        (Item::Table(table), toml::Value::Table(fields)) => merge_table(table, fields, depth + 1),
        (Item::ArrayOfTables(tables), toml::Value::Array(values))
            if !values.is_empty() && values.iter().all(toml::Value::is_table) =>
        {
            merge_tables(tables, values, depth + 1);
        }
        (Item::Value(old), value)
            if (value.is_table() && (old.is_inline_table() || old.is_integer()))
                || (value.is_array() && old.is_array()) =>
        {
            // Keep an assignment on the same line when editing an inline
            // table or expanding a shared numeric gap into separate values.
            merge_value(old, value);
        }
        (item, value) => {
            if item_value(item).as_ref() == Some(value) {
                return;
            }
            let mut replacement = new_item(value, depth);
            if let (Item::Value(old), Item::Value(new)) = (&*item, &mut replacement) {
                *new.decor_mut() = old.decor().clone();
            }
            *item = replacement;
        }
    }
}

fn merge_value(old: &mut toml_edit::Value, value: &toml::Value) {
    if let (Some(table), toml::Value::Table(fields)) = (old.as_inline_table_mut(), value) {
        table.retain(|key, _| fields.contains_key(key));
        for (key, field) in fields {
            if let Some(entry) = table.get_mut(key) {
                merge_value(entry, field);
            } else {
                table.insert(key, new_value(field));
            }
        }
    } else if let (Some(array), toml::Value::Array(values)) = (old.as_array_mut(), value)
        && array.len() == values.len()
    {
        for (entry, value) in array.iter_mut().zip(values) {
            merge_value(entry, value);
        }
    } else if plain_value(old).as_ref() != Some(value) {
        let mut replacement = new_value(value);
        *replacement.decor_mut() = old.decor().clone();
        *old = replacement;
    }
}

/// Matches entries with an ID, a saved display setup or a name by their
/// identity, so moving or removing one keeps every other entry's comments.
fn merge_tables(tables: &mut ArrayOfTables, values: &[toml::Value], depth: usize) {
    let mut old: Vec<Option<Table>> = tables.iter().cloned().map(Some).collect();
    let mut merged = ArrayOfTables::new();
    let mut previous = None;
    let mut reordered = false;
    let names: Vec<&toml::Value> = values
        .iter()
        .filter_map(|value| value.as_table()?.get("name"))
        .collect();
    for (index, value) in values.iter().enumerate() {
        let Some(fields) = value.as_table() else {
            continue;
        };
        let found = if let Some(id) = fields.get("id") {
            old.iter().position(|table| {
                table
                    .as_ref()
                    .and_then(|t| t.get("id"))
                    .and_then(item_value)
                    .as_ref()
                    == Some(id)
            })
        } else if let (Some(platform), Some(displays)) =
            (fields.get("platform"), fields.get("displays"))
        {
            old.iter().position(|table| {
                table.as_ref().is_some_and(|t| {
                    let old_platform = t.get("platform").and_then(item_value);
                    let old_displays = t.get("displays").and_then(item_value);
                    old_platform.as_ref() == Some(platform)
                        && old_displays
                            .as_ref()
                            .and_then(super::workspace_names::display_set)
                            == super::workspace_names::display_set(displays)
                })
            })
        } else if let Some(name) = fields.get("name").filter(|name| {
            old.iter()
                .flatten()
                .any(|t| t.get("id").is_none() && name_of(t).as_ref() == Some(*name))
        }) {
            old.iter().position(|table| {
                table
                    .as_ref()
                    .is_some_and(|t| t.get("id").is_none() && name_of(t).as_ref() == Some(name))
            })
        } else {
            // A renamed entry keeps its place, unless its old name is still in use.
            old.get(index)
                .and_then(Option::as_ref)
                .is_some_and(|t| {
                    t.get("id").is_none() && name_of(t).is_none_or(|name| !names.contains(&&name))
                })
                .then_some(index)
        };
        let mut table = match found.and_then(|i| old[i].take()) {
            Some(table) => {
                reordered |= previous.is_some_and(|p| p > found.unwrap_or(0));
                previous = found;
                table
            }
            None => new_table_entry(),
        };
        merge_table(&mut table, fields, depth);
        merged.push(table);
    }
    // The file is written in table position order; moved entries drop
    // their positions so each stays with its own nested tables.
    if reordered {
        for table in merged.iter_mut() {
            clear_positions(table);
        }
    }
    *tables = merged;
}

/// Separate a new array entry from the preceding table.
fn new_table_entry() -> Table {
    let mut table = Table::new();
    table.decor_mut().set_prefix("\n");
    table
}

/// An entry's `name`, read as a value.
fn name_of(table: &Table) -> Option<toml::Value> {
    table.get("name").and_then(item_value)
}

fn clear_positions(table: &mut Table) {
    table.set_position(None);
    for (_, item) in table.iter_mut() {
        match item {
            Item::Table(table) => clear_positions(table),
            Item::ArrayOfTables(tables) => tables.iter_mut().for_each(clear_positions),
            _ => {}
        }
    }
}

fn new_item(value: &toml::Value, depth: usize) -> Item {
    match value {
        toml::Value::Table(fields) if depth < INLINE_DEPTH => {
            let mut table = Table::new();
            for (key, field) in fields {
                table.insert(key, new_field(key, field, depth + 1));
            }
            Item::Table(table)
        }
        toml::Value::Array(values)
            if depth < INLINE_DEPTH
                && !values.is_empty()
                && values.iter().all(toml::Value::is_table) =>
        {
            let mut tables = ArrayOfTables::new();
            for value in values {
                if let Item::Table(table) = new_item(value, depth) {
                    tables.push(table);
                }
            }
            Item::ArrayOfTables(tables)
        }
        other => Item::Value(new_value(other)),
    }
}

fn new_value(value: &toml::Value) -> toml_edit::Value {
    match value {
        toml::Value::Boolean(b) => (*b).into(),
        toml::Value::Integer(i) => (*i).into(),
        toml::Value::Float(f) => (*f).into(),
        toml::Value::String(s) => s.as_str().into(),
        toml::Value::Datetime(d) => (*d).into(),
        toml::Value::Array(values) => {
            toml_edit::Value::Array(values.iter().map(new_value).collect())
        }
        toml::Value::Table(fields) => {
            let mut table = toml_edit::InlineTable::new();
            for (key, field) in fields {
                table.insert(key, new_value(field));
            }
            toml_edit::Value::InlineTable(table)
        }
    }
}

/// An item's value, ignoring its comments and layout.
fn item_value(item: &Item) -> Option<toml::Value> {
    plain_value(item.as_value()?)
}

fn plain_value(value: &toml_edit::Value) -> Option<toml::Value> {
    let mut value = value.clone();
    value.decor_mut().clear();
    let mut parsed: toml::Table = toml::from_str(&format!("x = {value}")).ok()?;
    parsed.remove("x")
}

/// A problem found in a file's text, at a 1-based line and column.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TextError {
    pub line: usize,
    pub column: usize,
    pub message: String,
}

/// The 1-based line and column of byte `offset` in `text`.
fn line_column(text: &str, offset: usize) -> (usize, usize) {
    let mut end = offset.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let before = &text[..end];
    let line = before.matches('\n').count() + 1;
    let column = before
        .rsplit('\n')
        .next()
        .map_or(0, |last| last.chars().count())
        + 1;
    (line, column)
}

/// Whether a namespace's value reads as its feature reads it.
fn check_value(namespace: &str, value: &Value) -> Result<(), String> {
    match namespace {
        "leader" => crate::leader::read_config(Some(value))?.validate(),
        "workspace" => crate::workspace::check_namespace(value),
        "tiling" => crate::tiling::TilingConfig::from_namespace(Some(value)).map(|_| ()),
        "desks" => crate::manager::check_desks(value),
        "settings" => super::settings::check_settings(value),
        _ => Ok(()),
    }
}

/// The 1-based line of the first table header or key in `text` that
/// mentions `word`, or of the first line that is not a comment.
fn line_of(text: &str, word: &str) -> usize {
    let meaningful = |line: &str| {
        let line = line.trim_start();
        !line.is_empty() && !line.starts_with('#')
    };
    text.lines()
        .position(|line| meaningful(line) && line.contains(word))
        .or_else(|| text.lines().position(meaningful))
        .map_or(1, |index| index + 1)
}

/// The word a feature's complaint quotes, such as `delayedx` in "unknown
/// variant `delayedx`, expected ..." or `abc` in `invalid type: string
/// "abc"`. A missing field is not in the text, so it points nowhere.
fn quoted(message: &str) -> Option<&str> {
    if message.contains("missing field") {
        return None;
    }
    let start = message.find(['`', '"'])?;
    let quote = message[start..].chars().next()?;
    let rest = &message[start + 1..];
    let word = &rest[..rest.find(quote)?];
    (!word.trim().is_empty()).then_some(word)
}

/// Where the keys and values in `text` that read as `word` start.
#[derive(Default)]
struct Found {
    keys: Vec<usize>,
    values: Vec<usize>,
}

impl Found {
    fn key(&mut self, key: &toml_edit::Key, word: &str) {
        if key.get() == word {
            self.keys.extend(key.span().map(|span| span.start));
        }
    }

    fn table(&mut self, text: &str, table: &Table, word: &str) {
        for (name, _) in table.iter() {
            let Some((key, item)) = table.get_key_value(name) else {
                continue;
            };
            self.key(key, word);
            match item {
                Item::Table(inner) => self.table(text, inner, word),
                Item::ArrayOfTables(tables) => {
                    for inner in tables.iter() {
                        self.table(text, inner, word);
                    }
                }
                Item::Value(value) => self.value(text, value, word),
                Item::None => {}
            }
        }
    }

    fn value(&mut self, text: &str, value: &toml_edit::Value, word: &str) {
        match value {
            toml_edit::Value::Array(values) => {
                for inner in values.iter() {
                    self.value(text, inner, word);
                }
            }
            toml_edit::Value::InlineTable(table) => {
                for (name, _) in table.iter() {
                    let Some((key, item)) = table.get_key_value(name) else {
                        continue;
                    };
                    self.key(key, word);
                    if let Some(inner) = item.as_value() {
                        self.value(text, inner, word);
                    }
                }
            }
            toml_edit::Value::String(string) => {
                if string.value() == word {
                    self.values.extend(value.span().map(|span| span.start));
                }
            }
            _ => {
                // A number, boolean or date as written, such as `-5`.
                if let Some(span) = value.span()
                    && text.get(span.clone()).is_some_and(|raw| raw.trim() == word)
                {
                    self.values.push(span.start);
                }
            }
        }
    }
}

/// The 1-based line and column of the key or value in `text` that a
/// feature's complaint `message` quotes, looking only under the top-level
/// table `within` when one is named. A complaint about a field points at a
/// key; any other at a value first.
fn locate(text: &str, within: &str, message: &str) -> Option<(usize, usize)> {
    let word = quoted(message)?;
    let document = toml_edit::Document::parse(text).ok()?;
    let mut found = Found::default();
    if within.is_empty() {
        found.table(text, document.as_table(), word);
    } else {
        match document.as_table().get(within)? {
            Item::Table(table) => found.table(text, table, word),
            Item::Value(value) => found.value(text, value, word),
            _ => {}
        }
    }
    let (first, second) = if message.contains("field `") {
        (found.keys, found.values)
    } else {
        (found.values, found.keys)
    };
    let starts = if first.is_empty() { second } else { first };
    starts
        .into_iter()
        .min()
        .map(|start| line_column(text, start))
}

/// Why `bytes`, the file `name` as it is on disk, cannot be read, at its
/// first problem: "leaders.toml has a mistake on line 9, column 12: ...".
fn problem(name: &str, bytes: &[u8]) -> String {
    let first = std::str::from_utf8(bytes)
        .ok()
        .and_then(|text| check_text(name, text).into_iter().next());
    match first {
        Some(error) => {
            // TOML's own messages can run over several lines.
            let message = error
                .message
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .collect::<Vec<_>>()
                .join("; ");
            format!(
                "{} has a mistake on line {}, column {}: {}.",
                file_name(name),
                error.line,
                error.column,
                message.trim_end_matches('.')
            )
        }
        None => format!("{} cannot be read as text.", file_name(name)),
    }
}

/// What is wrong with `text` as the configuration file `name`: its TOML
/// syntax, its version, then whether each feature can read it. Empty when it
/// can be saved.
pub fn check_text(name: &str, text: &str) -> Vec<TextError> {
    match toml::from_str::<toml::Table>(text) {
        Err(error) => {
            let (line, column) = error
                .span()
                .map_or((1, 1), |span| line_column(text, span.start));
            vec![TextError {
                line,
                column,
                message: error.message().trim().to_owned(),
            }]
        }
        Ok(root) => match split(name, root.clone()) {
            Ok(namespaces) => namespaces
                .iter()
                .filter_map(|(namespace, value)| {
                    check_value(namespace, value).err().map(|e| (namespace, e))
                })
                .map(|(namespace, message)| {
                    // A secondary namespace sits under its own table.
                    let within = if held(name).first() == Some(&namespace.as_str()) {
                        ""
                    } else if namespace == "desks" && root.contains_key("workspaces") {
                        "workspaces"
                    } else {
                        namespace
                    };
                    let (line, column) = locate(text, within, &message)
                        .unwrap_or_else(|| (line_of(text, within), 1));
                    TextError {
                        line,
                        column,
                        message,
                    }
                })
                .collect(),
            Err(error) => {
                let offset = text
                    .lines()
                    .scan(0, |start, line| {
                        let here = *start;
                        *start += line.len() + 1;
                        Some((here, line))
                    })
                    .find(|(_, line)| line.trim_start().starts_with("version"))
                    .map_or(0, |(start, _)| start);
                let (line, column) = line_column(text, offset);
                vec![TextError {
                    line,
                    column,
                    message: error.to_string(),
                }]
            }
        },
    }
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Held across every check-then-write, so two saves based on one revision
/// give one success and one conflict, never a silent overwrite.
static WRITE_LOCK: Mutex<()> = Mutex::new(());

/// The revision of the last file Nimble itself wrote at each path (as given,
/// not resolved), so the watcher can tell Nimble's own saves from outside
/// edits.
static LAST_WRITTEN: Mutex<BTreeMap<PathBuf, String>> = Mutex::new(BTreeMap::new());

fn write_guard() -> MutexGuard<'static, ()> {
    WRITE_LOCK.lock().unwrap_or_else(|p| p.into_inner())
}

/// Records that the watcher has seen `file` at `revision`, so the same
/// bytes are not announced twice, while a later change back to bytes Nimble
/// wrote earlier (such as a broken file repaired to its last good copy) still
/// is.
pub fn note_seen(file: &Path, revision: &str) {
    LAST_WRITTEN
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .insert(file.to_path_buf(), revision.to_owned());
}

/// The revision of the last file Nimble itself wrote at `file`, if any.
pub fn last_written(file: &Path) -> Option<String> {
    LAST_WRITTEN
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .get(file)
        .cloned()
}
/// Writes `bytes` to `path` so a crash leaves either the old or the new file.
/// A symlinked file is written through its link, so it stays a link.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), ConfigError> {
    let resolved = resolve_link(path)?;
    let path = resolved.as_path();
    let folder = path.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(folder).map_err(io)?;
    // Unique per write, so two writers never share a temporary file.
    let unique = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let temporary = folder.join(format!(
        ".{}.{}.{unique}.tmp",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("nimble"),
        std::process::id()
    ));
    {
        let mut file = fs::File::create(&temporary).map_err(io)?;
        file.write_all(bytes).map_err(io)?;
        file.sync_all().map_err(io)?;
    }
    fs::rename(&temporary, path).map_err(io)
}

/// Where a symlinked file points, or `path` itself when it is not a link.
fn resolve_link(path: &Path) -> Result<PathBuf, ConfigError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() => fs::canonicalize(path).map_err(io),
        Ok(_) => Ok(path.to_path_buf()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(path.to_path_buf()),
        Err(error) => Err(io(error)),
    }
}

/// The user's home folder: `HOME`, or `USERPROFILE` on Windows.
pub fn home_folder() -> Option<PathBuf> {
    #[cfg(windows)]
    let home = std::env::var_os("USERPROFILE");
    #[cfg(not(windows))]
    let home = std::env::var_os("HOME");
    home.filter(|h| !h.is_empty()).map(PathBuf::from)
}

/// The configuration folder used until another is chosen: `~/.config/nimble`
/// on every system, ignoring `XDG_CONFIG_HOME` so one dotfiles layout works
/// everywhere. A symlinked folder is kept as given, never resolved.
pub fn default_folder(home: &Path) -> PathBuf {
    home.join(".config").join("nimble")
}

/// The configuration in one folder.
#[derive(Debug, Clone)]
pub struct ConfigStore {
    folder: PathBuf,
    /// This computer's own data folder, which holds an unfinished Workspace
    /// edit. `None` keeps no such record.
    local: Option<PathBuf>,
}

/// One file as loaded: its namespaces and why its last good copy was used.
type Loaded = (BTreeMap<String, Value>, Option<String>);

impl ConfigStore {
    /// A store over `folder`. Nothing is read until [`Self::load`].
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self {
            folder: folder.into(),
            local: None,
        }
    }

    /// The same store, settling any unfinished Workspace edit recorded in
    /// `local`, this computer's own data folder, before it reads or saves.
    pub(crate) fn with_local(mut self, local: impl Into<PathBuf>) -> Self {
        self.local = Some(local.into());
        self
    }

    /// What the `#:schema` line of the file `name` points at.
    fn schema(&self, name: &str) -> String {
        let folder = self.local.as_deref().map(super::schemas::folder);
        super::schemas::reference(folder.as_deref(), name)
    }

    /// The folder holding the configuration.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The path of the configuration file `name`, as given (never resolved).
    pub fn file(&self, name: &str) -> PathBuf {
        self.folder.join(file_name(name))
    }

    fn present(&self, name: &str) -> Result<bool, ConfigError> {
        match fs::symlink_metadata(self.file(name)) {
            Ok(_) => Ok(true),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(io(e)),
        }
    }

    /// The Bench recipe filename stem in this folder, including a dangling link.
    pub fn bench_file(&self) -> Result<&'static str, ConfigError> {
        if self.present(LEGACY_BENCHES)? {
            if self.present(BENCHES)? {
                return Err(ConfigError::BenchFileConflict);
            }
            return Ok(LEGACY_BENCHES);
        }
        Ok(BENCHES)
    }

    fn active_files(
        benches: Option<&str>,
    ) -> impl Iterator<Item = (&'static str, &'static [&'static str])> + Clone {
        FILES
            .iter()
            .copied()
            .filter(move |(name, _)| !bench_file(name) || Some(*name) == benches)
    }

    fn benches_if_unambiguous(&self) -> Result<Option<&'static str>, ConfigError> {
        match self.bench_file() {
            Ok(name) => Ok(Some(name)),
            Err(ConfigError::BenchFileConflict) => Ok(None),
            Err(error) => Err(error),
        }
    }

    fn namespace_file(&self, namespace: &str) -> Result<&'static str, ConfigError> {
        match file_of(namespace) {
            Some(BENCHES) => self.bench_file(),
            Some(file) => Ok(file),
            None => Err(ConfigError::UnknownNamespace(namespace.into())),
        }
    }

    /// Where the last good copy of the file `name` is kept: in this
    /// computer's local data folder, in a folder for each configuration
    /// folder, so the files a user edits are the only ones in theirs. A store
    /// with no local data folder keeps it beside the file.
    fn last_good(&self, name: &str) -> PathBuf {
        match &self.local {
            Some(local) => local
                .join("last-good")
                .join(format!(
                    "{:016x}",
                    fnv1a(self.folder.to_string_lossy().as_bytes())
                ))
                .join(last_good_name(name)),
            None => self.folder.join(last_good_name(name)),
        }
    }

    /// Whether nothing was ever saved here: no configuration file and no
    /// last good copy, as on the first run.
    pub fn is_new(&self) -> bool {
        FILES.iter().all(|(name, _)| {
            matches!(self.present(name), Ok(false)) && !self.last_good(name).exists()
        })
    }

    fn read(&self, name: &str) -> Result<Option<Vec<u8>>, ConfigError> {
        match fs::read(self.file(name)) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && !self.present(name)? => Ok(None),
            Err(e) => Err(io(e)),
        }
    }

    /// The revision of the file `name` on disk now.
    pub fn file_revision(&self, name: &str) -> Result<String, ConfigError> {
        match self.read(name) {
            Ok(bytes) => Ok(revision(bytes.as_deref())),
            Err(_) if self.present(name)? => Ok("unreadable".into()),
            Err(error) => Err(error),
        }
    }

    /// The configuration's revision now: every file's revision.
    pub fn current_revision(&self) -> Result<String, ConfigError> {
        let mut combined = String::new();
        for (name, _) in FILES {
            combined = with_revision_part(&combined, name, &self.file_revision(name)?);
        }
        Ok(combined)
    }

    fn load_file(&self, name: &str, refresh_backup: bool) -> Result<Loaded, ConfigError> {
        let bytes = self.read(name);
        let parsed = match &bytes {
            Ok(None) => return Ok((BTreeMap::new(), None)),
            Ok(Some(bytes)) => parse_workspace_config(name, bytes),
            Err(error) => Err(error.clone()),
        };
        match parsed {
            Ok(namespaces) => {
                if let (true, Ok(Some(bytes))) = (refresh_backup, bytes) {
                    let _ = write_atomic(&self.last_good(name), &bytes);
                }
                Ok((namespaces, None))
            }
            Err(ConfigError::NewerVersion(v)) => Err(ConfigError::NewerVersion(v)),
            Err(error) => {
                let backup = fs::read(self.last_good(name)).map_err(|_| error.clone())?;
                let namespaces =
                    parse_workspace_config(name, &backup).map_err(|_| error.clone())?;
                let message = match bytes {
                    Ok(Some(bytes)) => problem(name, &bytes),
                    _ => format!("{} could not be read. {error}", file_name(name)),
                };
                Ok((namespaces, Some(message)))
            }
        }
    }

    /// Reads every file. An unreadable file falls back to its last good
    /// copy, which is reported; a missing file holds nothing.
    pub fn load(&self) -> Result<ConfigSnapshot, ConfigError> {
        let _guard = write_guard();
        self.check_workspace_edit()?;
        let revision = self.current_revision()?;
        let mut document = ConfigDocument::default();
        let mut recovered = Vec::new();
        let benches = self.benches_if_unambiguous()?;
        for (name, _) in Self::active_files(benches) {
            let (namespaces, recovered_from) = self.load_file(name, true)?;
            document.namespaces.extend(namespaces);
            recovered.extend(recovered_from);
        }
        Ok(ConfigSnapshot {
            folder: self.folder.display().to_string(),
            revision,
            document,
            recovered_from: (!recovered.is_empty()).then(|| recovered.join(" ")),
            bench_error: benches
                .is_none()
                .then(|| ConfigError::BenchFileConflict.to_string()),
        })
    }

    /// Why a file holding one of `namespaces` opened from its last good copy
    /// or cannot be chosen, for a feature that saves only to those files.
    pub(crate) fn problem_with(&self, namespaces: &[&str]) -> Result<Option<String>, ConfigError> {
        let _guard = write_guard();
        self.check_workspace_edit()?;
        let mut files = Vec::new();
        let mut problems = Vec::new();
        for namespace in namespaces {
            match self.namespace_file(namespace) {
                Ok(file) if !files.contains(&file) => files.push(file),
                Ok(_) => {}
                Err(error @ ConfigError::BenchFileConflict) => problems.push(error.to_string()),
                Err(error) => return Err(error),
            }
        }
        for file in files {
            problems.extend(self.load_file(file, false)?.1);
        }
        Ok((!problems.is_empty()).then(|| problems.join(" ")))
    }

    /// Reads every file without refreshing the last good copies, for callers
    /// that poll often. A missing file holds nothing.
    pub fn peek(&self) -> Result<ConfigDocument, ConfigError> {
        let _guard = write_guard();
        self.check_workspace_edit()?;
        let mut document = ConfigDocument::default();
        for (name, _) in Self::active_files(self.benches_if_unambiguous()?) {
            if let Some(bytes) = self.read(name)? {
                document.namespaces.extend(parse(name, &bytes)?);
            }
        }
        Ok(document)
    }

    /// Reads one namespace from its own file only, without refreshing the
    /// last good copy, for callers that poll often: a broken file elsewhere
    /// never stops it. A missing file or namespace is `None`.
    pub fn peek_namespace(&self, namespace: &str) -> Result<Option<Value>, ConfigError> {
        let _guard = write_guard();
        self.check_workspace_edit()?;
        let file = self.namespace_file(namespace)?;
        Ok(match self.read(file)? {
            None => None,
            Some(bytes) => parse(file, &bytes)?.remove(namespace),
        })
    }

    /// Reads one namespace from its own file, falling back to that file's
    /// last good copy when it is broken, without writing anything. A missing
    /// file or namespace is `None`.
    pub fn read_namespace(&self, namespace: &str) -> Result<Option<Value>, ConfigError> {
        let _guard = write_guard();
        self.check_workspace_edit()?;
        let file = self.namespace_file(namespace)?;
        Ok(self.load_file(file, false)?.0.remove(namespace))
    }

    /// Changes one namespace as it is on disk now, under the write lock, so
    /// nothing written between the read and the write is lost. A broken file
    /// is refused rather than overwritten. Returns the configuration's
    /// revision after the write.
    pub fn modify_namespace(
        &self,
        namespace: &str,
        change: impl FnOnce(&mut Option<Value>),
    ) -> Result<String, ConfigError> {
        check_namespace(namespace)?;
        let _guard = write_guard();
        self.check_workspace_edit()?;
        let file = self.namespace_file(namespace)?;
        let mut namespaces = self.writable(file)?;
        let mut value = namespaces.remove(namespace);
        change(&mut value);
        if let Some(value) = value {
            namespaces.insert(namespace.to_owned(), value);
        }
        self.write_file(file, &namespaces)?;
        self.current_revision()
    }

    /// The namespaces the file `name` holds on disk now, for a save onto it.
    /// A file that cannot be read is refused rather than overwritten: its
    /// last good copy is only a fallback to read, so an edit someone is
    /// making to it outside Nimble, comments and all, is never lost.
    fn writable(&self, name: &str) -> Result<BTreeMap<String, Value>, ConfigError> {
        let Some(bytes) = self.read(name)? else {
            return Ok(BTreeMap::new());
        };
        parse(name, &bytes).map_err(|error| match error {
            ConfigError::NewerVersion(v) => ConfigError::NewerVersion(v),
            _ => ConfigError::Broken(problem(name, &bytes)),
        })
    }

    /// Writes one file's namespaces onto its current text, refusing a file
    /// that cannot be read. The caller holds the write lock and has checked
    /// the revision.
    fn write_file(
        &self,
        name: &str,
        namespaces: &BTreeMap<String, Value>,
    ) -> Result<String, ConfigError> {
        self.writable(name)?;
        let existing = self.read(name)?;
        let text = render(
            name,
            &self.schema(name),
            existing
                .as_deref()
                .and_then(|b| std::str::from_utf8(b).ok()),
            namespaces,
        )?;
        let bytes = text.into_bytes();
        let written = revision(Some(bytes.as_slice()));
        LAST_WRITTEN
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(self.file(name), written.clone());
        write_atomic(&self.file(name), &bytes)?;
        write_atomic(&self.last_good(name), &bytes)?;
        Ok(written)
    }

    /// Writes every namespace, if every file is still at `based_on`.
    /// Files whose namespaces are all missing are left alone.
    pub fn save(&self, document: &ConfigDocument, based_on: &str) -> Result<String, ConfigError> {
        for name in document.namespaces.keys() {
            check_namespace(name)?;
        }
        let _guard = write_guard();
        self.check_workspace_edit()?;
        let on_disk = self.current_revision()?;
        for (name, _) in FILES {
            if revision_part(&on_disk, name) != revision_part(based_on, name) {
                return Err(ConfigError::Conflict { on_disk });
            }
        }
        let benches = match document.namespaces.contains_key("workspace") {
            true => Some(self.bench_file()?),
            false => self.benches_if_unambiguous()?,
        };
        let active = Self::active_files(benches);
        for (name, _) in active.clone() {
            self.writable(name)?;
        }
        let mut combined = on_disk;
        for (name, held) in active {
            let namespaces: BTreeMap<String, Value> = document
                .namespaces
                .iter()
                .filter(|(n, _)| held.contains(&n.as_str()))
                .map(|(n, v)| (n.clone(), v.clone()))
                .collect();
            if namespaces.is_empty() && !self.file(name).exists() {
                continue;
            }
            let written = self.write_file(name, &namespaces)?;
            combined = with_revision_part(&combined, name, &written);
        }
        Ok(combined)
    }

    /// Replaces one namespace, keeping the rest of its file as it is on
    /// disk, if that file is still at its part of `based_on`.
    pub fn save_namespace(
        &self,
        name: &str,
        value: Value,
        based_on: &str,
    ) -> Result<String, ConfigError> {
        self.update_namespace(name, based_on, |_| Ok(value))
    }

    /// Saves a namespace on its existing revision with access to its raw fields.
    pub fn update_namespace(
        &self,
        name: &str,
        based_on: &str,
        update: impl FnOnce(Option<Value>) -> Result<Value, ConfigError>,
    ) -> Result<String, ConfigError> {
        check_namespace(name)?;
        let _guard = write_guard();
        self.check_workspace_edit()?;
        let file = self.namespace_file(name)?;
        let related = if bench_file(file) {
            &[BENCHES, LEGACY_BENCHES][..]
        } else {
            std::slice::from_ref(&file)
        };
        let mut current = based_on.to_owned();
        for name in related {
            current = with_revision_part(&current, name, &self.file_revision(name)?);
        }
        if related
            .iter()
            .any(|name| revision_part(&current, name) != revision_part(based_on, name))
        {
            return Err(ConfigError::Conflict { on_disk: current });
        }
        let mut namespaces = self.writable(file)?;
        let value = update(namespaces.remove(name))?;
        namespaces.insert(name.into(), value);
        let written = self.write_file(file, &namespaces)?;
        Ok(with_revision_part(&current, file, &written))
    }

    /// The configuration files this folder holds now, by name.
    fn files(&self) -> Result<BTreeMap<&'static str, Vec<u8>>, ConfigError> {
        let mut files = BTreeMap::new();
        for (name, _) in Self::active_files(Some(self.bench_file()?)) {
            if let Some(bytes) = self.read(name)? {
                files.insert(name, bytes);
            }
        }
        Ok(files)
    }

    /// Backs up every configuration file in one zip. A Bench filename conflict blocks export.
    pub fn export(&self, path: &Path) -> Result<(), ConfigError> {
        let _guard = write_guard();
        self.check_workspace_edit()?;
        let mut buffer = std::io::Cursor::new(Vec::new());
        {
            let mut archive = zip::ZipWriter::new(&mut buffer);
            let options = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored);
            for (name, bytes) in self.files()? {
                archive
                    .start_file(file_name(name), options)
                    .map_err(|e| ConfigError::Io(e.to_string()))?;
                archive.write_all(&bytes).map_err(io)?;
            }
            archive
                .finish()
                .map_err(|e| ConfigError::Io(e.to_string()))?;
        }
        write_atomic(path, &buffer.into_inner())
    }

    /// Replaces every configuration file with the ones in the zip at `path`.
    /// Nothing is run.
    pub fn import(&self, path: &Path, based_on: &str) -> Result<String, ConfigError> {
        let file = fs::File::open(path).map_err(io)?;
        let mut archive = zip::ZipArchive::new(file)
            .map_err(|e| ConfigError::Invalid(format!("The file is not a zip: {e}")))?;
        let mut files = BTreeMap::new();
        for (name, _) in FILES {
            let Ok(mut entry) = archive.by_name(&file_name(name)) else {
                continue;
            };
            let mut bytes = Vec::new();
            std::io::Read::read_to_end(&mut entry, &mut bytes).map_err(io)?;
            files.insert(*name, bytes);
        }
        self.replace_files(&files, based_on)
    }

    /// Replaces every configuration file with the ones in `folder`.
    /// Nothing is run.
    pub fn import_folder(&self, folder: &Path, based_on: &str) -> Result<String, ConfigError> {
        let files = ConfigStore::new(folder).files()?;
        self.replace_files(&files, based_on)
    }

    /// Writes `files` as they are, comments and all, removing the files they
    /// leave out, if every file is still at `based_on`. Every file is checked
    /// before anything is written.
    fn replace_files(
        &self,
        files: &BTreeMap<&'static str, Vec<u8>>,
        based_on: &str,
    ) -> Result<String, ConfigError> {
        if files.is_empty() {
            return Err(ConfigError::Invalid(
                "No Nimble configuration files were found there.".into(),
            ));
        }
        if files.contains_key(BENCHES) && files.contains_key(LEGACY_BENCHES) {
            return Err(ConfigError::BenchFileConflict);
        }
        for (name, bytes) in files {
            parse(name, bytes)?;
        }
        let _guard = write_guard();
        self.check_workspace_edit()?;
        let on_disk = self.current_revision()?;
        for (name, _) in FILES {
            if revision_part(&on_disk, name) != revision_part(based_on, name) {
                return Err(ConfigError::Conflict { on_disk });
            }
        }
        let previous_bench = self.bench_file()?;
        let incoming_bench = [BENCHES, LEGACY_BENCHES]
            .into_iter()
            .find(|name| files.contains_key(name));
        let replace_bench = incoming_bench.is_some_and(|name| name != previous_bench)
            && self.present(previous_bench)?;
        if replace_bench && self.is_link(previous_bench) {
            return Err(ConfigError::Invalid(format!(
                "Import would replace the linked {}. Use a folder with the same Bench filename.",
                file_name(previous_bench)
            )));
        }
        for (name, _) in FILES {
            if self.is_link(name) {
                resolve_link(&self.file(name))?;
            }
        }
        let mut combined = on_disk;
        for (name, _) in FILES {
            if replace_bench && *name == previous_bench {
                continue;
            }
            let file = self.file(name);
            match files.get(name) {
                Some(bytes) => {
                    let written = revision(Some(bytes.as_slice()));
                    let switching_name = replace_bench && Some(*name) == incoming_bench;
                    if switching_name {
                        write_atomic(&self.last_good(name), bytes)?;
                    }
                    write_atomic(&file, bytes)?;
                    if switching_name {
                        if let Err(error) = fs::remove_file(self.file(previous_bench)) {
                            let _ = fs::remove_file(&file);
                            return Err(io(error));
                        }
                        note_seen(&self.file(previous_bench), "none");
                        combined = with_revision_part(&combined, previous_bench, "none");
                    } else {
                        write_atomic(&self.last_good(name), bytes)?;
                    }
                    note_seen(&file, &written);
                    combined = with_revision_part(&combined, name, &written);
                }
                None => {
                    if self.is_link(name) {
                        // Keep a link as given: empty the file it points to.
                        let bytes = new_file(&self.schema(name)).into_bytes();
                        let written = revision(Some(bytes.as_slice()));
                        LAST_WRITTEN
                            .lock()
                            .unwrap_or_else(|p| p.into_inner())
                            .insert(file.clone(), written.clone());
                        write_atomic(&file, &bytes)?;
                        combined = with_revision_part(&combined, name, &written);
                    } else {
                        if file.exists() {
                            fs::remove_file(&file).map_err(io)?;
                        }
                        combined = with_revision_part(&combined, name, "none");
                    }
                }
            }
        }
        Ok(combined)
    }

    /// The text of the configuration file `name` and its revision, to open
    /// it for editing. A missing file reads as the text a new one starts with.
    pub fn read_text(&self, name: &str) -> Result<(String, String), ConfigError> {
        check_file(name)?;
        let _guard = write_guard();
        self.check_workspace_edit()?;
        match self.read(name)? {
            Some(bytes) => {
                let rev = revision(Some(bytes.as_slice()));
                let text =
                    String::from_utf8(bytes).map_err(|e| ConfigError::Invalid(e.to_string()))?;
                Ok((text, rev))
            }
            None => Ok((new_file(&self.schema(name)), revision(None))),
        }
    }

    /// Saves `text` as the configuration file `name`, exactly as written, if
    /// it has no problems and the file is still at `based_on` (the file's own
    /// revision from [`Self::read_text`]). The problems are returned instead
    /// when there are any; the configuration's revision when it was saved.
    pub fn save_text(
        &self,
        name: &str,
        text: &str,
        based_on: &str,
    ) -> Result<Result<String, Vec<TextError>>, ConfigError> {
        check_file(name)?;
        let errors = check_text(name, text);
        if !errors.is_empty() {
            return Ok(Err(errors));
        }
        let _guard = write_guard();
        self.check_workspace_edit()?;
        let on_disk = self.file_revision(name)?;
        if on_disk != based_on {
            return Err(ConfigError::Conflict { on_disk });
        }
        if bench_file(name) {
            let other = if name == BENCHES {
                LEGACY_BENCHES
            } else {
                BENCHES
            };
            if self.present(other)? {
                return Err(ConfigError::BenchFileConflict);
            }
        }
        let bytes = text.as_bytes();
        let written = revision(Some(bytes));
        LAST_WRITTEN
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(self.file(name), written);
        write_atomic(&self.file(name), bytes)?;
        write_atomic(&self.last_good(name), bytes)?;
        Ok(Ok(self.current_revision()?))
    }

    /// Whether a config file is linked into this folder.
    pub fn is_link(&self, name: &str) -> bool {
        fs::symlink_metadata(self.file(name)).is_ok_and(|m| m.file_type().is_symlink())
    }

    /// Renames an existing v1 recipe file with its bytes intact. A Stow link
    /// must be renamed by its owner so the source and link agree.
    pub fn rename_bench_file(&self, based_on: &str) -> Result<(), ConfigError> {
        let _guard = write_guard();
        self.check_workspace_edit()?;
        let on_disk = self.current_revision()?;
        if revision_part(&on_disk, LEGACY_BENCHES) != revision_part(based_on, LEGACY_BENCHES)
            || revision_part(&on_disk, BENCHES) != revision_part(based_on, BENCHES)
        {
            return Err(ConfigError::Conflict { on_disk });
        }
        if self.bench_file()? != LEGACY_BENCHES {
            return Err(ConfigError::Invalid(
                "There is no workspaces.toml to rename.".into(),
            ));
        }
        if self.is_link(LEGACY_BENCHES) {
            return Err(ConfigError::Invalid(
                "Rename a linked workspaces.toml in your dotfiles and update its link.".into(),
            ));
        }
        let bytes = self
            .read(LEGACY_BENCHES)?
            .ok_or(ConfigError::Conflict { on_disk })?;
        parse(LEGACY_BENCHES, &bytes)?;
        let old = self.file(LEGACY_BENCHES);
        let new = self.file(BENCHES);
        // A hard link claims the new name without overwriting a file created
        // after the revision check. Both names refer to the original bytes.
        fs::hard_link(&old, &new).map_err(io)?;
        if let Err(error) = fs::remove_file(&old) {
            let _ = fs::remove_file(&new);
            return Err(io(error));
        }
        let _ = write_atomic(&self.last_good(BENCHES), &bytes);
        note_seen(&old, "none");
        note_seen(&new, &revision(Some(&bytes)));
        Ok(())
    }

    /// Moves to `to`. Files `to` already holds are used as they are; only
    /// the missing ones are copied there.
    pub fn relocate(&self, to: &Path) -> Result<ConfigStore, ConfigError> {
        let target = ConfigStore {
            folder: to.to_path_buf(),
            local: self.local.clone(),
        };
        let _guard = write_guard();
        self.check_workspace_edit()?;
        let from = Self::active_files(Some(self.bench_file()?));
        let target_benches = target.bench_file()?;
        for (name, _) in from {
            if (bench_file(name) && target.present(target_benches)?) || target.present(name)? {
                continue;
            }
            if let Some(bytes) = self.read(name)? {
                write_atomic(&target.file(name), &bytes)?;
            }
        }
        drop(_guard);
        target.load()?;
        Ok(target)
    }
}

/// One file in a Workspace edit, with its bytes before and after, so replay
/// can finish the edit, undo it or recognise a change made outside Nimble.
#[derive(Serialize, Deserialize)]
struct WorkspaceWrite {
    name: String,
    /// `None` when the file did not exist.
    before: Option<Vec<u8>>,
    after: Vec<u8>,
}

/// An unfinished Workspace edit. It lives in this computer's own data folder
/// beside the parked-window journal, never in a shared configuration folder.
#[derive(Serialize, Deserialize)]
struct WorkspaceIntent {
    folder: PathBuf,
    writes: Vec<WorkspaceWrite>,
}

const WORKSPACE_EDITS: &str = "workspace-edit.json";
const RECOVERY_JOURNAL: &str = "desk-recovery.json";

/// Why Nimble last undid or set aside an unfinished Workspace edit.
static EDIT_NOTICE: Mutex<Option<String>> = Mutex::new(None);

/// Why Nimble last undid or set aside an unfinished Workspace edit, for the
/// editor to show until the next Workspace edit succeeds.
pub(crate) fn workspace_edit_notice() -> Option<String> {
    EDIT_NOTICE
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone()
}

fn set_edit_notice(notice: Option<String>) {
    *EDIT_NOTICE.lock().unwrap_or_else(|p| p.into_inner()) = notice;
}

/// How an unfinished Workspace edit is settled.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Replay {
    /// After a crash: finish it, or undo it when it cannot finish.
    Finish,
    /// While running: undo it, since memory still holds the old state.
    Undo,
}

/// Which of its two versions a file in an unfinished edit holds now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Holds {
    Before,
    After,
    Outside,
}

#[cfg(test)]
thread_local! {
    /// Durable writes to allow, then how many to fail, to test faults.
    static WRITE_FAULTS: std::cell::Cell<Option<(usize, usize)>> = const { std::cell::Cell::new(None) };
}

/// Lets `allowed` durable writes on this thread succeed, then fails the
/// next `failures`; `None` stops the faults.
#[cfg(test)]
pub(crate) fn fail_durable_writes(faults: Option<(usize, usize)>) {
    WRITE_FAULTS.with(|cell| cell.set(faults));
}

#[cfg(test)]
fn write_fault() -> bool {
    WRITE_FAULTS.with(|cell| match cell.get() {
        None | Some((0, 0)) => {
            cell.set(None);
            false
        }
        Some((0, failures)) => {
            cell.set(Some((0, failures - 1)));
            true
        }
        Some((allowed, failures)) => {
            cell.set(Some((allowed - 1, failures)));
            false
        }
    })
}

fn edit_file_label(name: &str) -> String {
    if name == RECOVERY_JOURNAL {
        "The parked-window record".into()
    } else {
        file_name(name)
    }
}

impl ConfigStore {
    /// Whether an unfinished Workspace edit is waiting to be settled.
    pub(crate) fn has_workspace_edit(&self) -> bool {
        self.local
            .as_ref()
            .is_some_and(|local| fs::symlink_metadata(local.join(WORKSPACE_EDITS)).is_ok())
    }

    /// Settles an unfinished Workspace edit before anything reads or saves,
    /// so a partial edit is never served. While Nimble runs, memory holds the
    /// old state, so the edit is undone. Only a failure to write the old
    /// files back keeps it waiting, and the next read tries again.
    fn check_workspace_edit(&self) -> Result<(), ConfigError> {
        let Some(local) = &self.local else {
            return Ok(());
        };
        if !self.has_workspace_edit() {
            return Ok(());
        }
        let notice = settle_workspace_edit(local, Replay::Undo)?;
        if notice.is_some() {
            set_edit_notice(notice);
        }
        Ok(())
    }

    /// Settles an edit interrupted by a crash, at startup before the manager
    /// opens the parked-window journal. It finishes the edit, or undoes it
    /// when it cannot. A file changed outside Nimble since keeps that change.
    /// Returns why the edit was undone or set aside.
    pub(crate) fn recover_workspace_edit(&self) -> Result<Option<String>, ConfigError> {
        let Some(local) = &self.local else {
            return Ok(None);
        };
        let _guard = write_guard();
        let notice = settle_workspace_edit(local, Replay::Finish)?;
        if notice.is_some() {
            set_edit_notice(notice.clone());
        }
        Ok(notice)
    }

    fn workspace_path(&self, name: &str, data: &Path) -> Result<PathBuf, ConfigError> {
        if name == RECOVERY_JOURNAL {
            return Ok(data.join(RECOVERY_JOURNAL));
        }
        check_file(name)?;
        Ok(self.file(name))
    }

    fn found(&self, write: &WorkspaceWrite, data: &Path) -> Holds {
        match self
            .workspace_path(&write.name, data)
            .and_then(|path| read_optional(&path))
        {
            Ok(current) if current == write.before => Holds::Before,
            Ok(Some(current)) if current == write.after => Holds::After,
            // An unreadable file is treated as changed outside Nimble and left alone.
            _ => Holds::Outside,
        }
    }

    /// Writes every file still at its old version. A file at neither version
    /// is a conflict.
    fn finish_workspace_edit(
        &self,
        data: &Path,
        writes: &[WorkspaceWrite],
        mut after_write: impl FnMut() -> Result<(), ConfigError>,
    ) -> Result<(), ConfigError> {
        for write in writes {
            let path = self.workspace_path(&write.name, data)?;
            let current = read_optional(&path)?;
            if current.as_deref() == Some(write.after.as_slice()) {
                continue;
            }
            if current != write.before {
                return Err(ConfigError::Conflict {
                    on_disk: revision(current.as_deref()),
                });
            }
            note_seen(&path, &revision(Some(&write.after)));
            write_durable(&path, &write.after)?;
            after_write()?;
        }
        for write in writes.iter().filter(|write| write.name != RECOVERY_JOURNAL) {
            // The last good copy is only a fallback, so a failure here keeps the edit.
            let _ = write_atomic(&self.last_good(&write.name), &write.after);
        }
        Ok(())
    }

    /// Puts back the old version of every file that holds the new one. A
    /// file changed outside Nimble is left as it is.
    fn undo_workspace_edit(
        &self,
        data: &Path,
        writes: &[WorkspaceWrite],
    ) -> Result<(), ConfigError> {
        let mut failure = None;
        for write in writes {
            if self.found(write, data) != Holds::After {
                continue;
            }
            let path = self.workspace_path(&write.name, data)?;
            let result = match &write.before {
                Some(before) => {
                    note_seen(&path, &revision(Some(before)));
                    write_durable(&path, before).map(|()| {
                        if write.name != RECOVERY_JOURNAL {
                            let _ = write_atomic(&self.last_good(&write.name), before);
                        }
                    })
                }
                None => {
                    note_seen(&path, &revision(None));
                    fs::remove_file(&path).map_err(io)
                }
            };
            if let Err(error) = result {
                failure.get_or_insert(error);
            }
        }
        failure.map_or(Ok(()), Err)
    }

    /// Checks that every file in an edit can be replaced before recording
    /// the edit, so a read-only file or folder refuses the edit up front.
    fn check_writable(&self, data: &Path, writes: &[WorkspaceWrite]) -> Result<(), ConfigError> {
        for write in writes {
            let refused = || {
                ConfigError::Io(format!(
                    "{} can't be written. Check that it and its folder aren't read-only.",
                    edit_file_label(&write.name)
                ))
            };
            let target = resolve_link(&self.workspace_path(&write.name, data)?)?;
            // Replacing a read-only file fails on Windows; elsewhere only the folder matters.
            #[cfg(windows)]
            if fs::metadata(&target).is_ok_and(|metadata| metadata.permissions().readonly()) {
                return Err(refused());
            }
            let folder = target.parent().unwrap_or(Path::new("."));
            fs::create_dir_all(folder).map_err(|_| refused())?;
            let probe = folder.join(format!(
                ".{}.{}.{}.probe",
                target
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("nimble"),
                std::process::id(),
                TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
            ));
            fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&probe)
                .map_err(|_| refused())?;
            let _ = fs::remove_file(&probe);
        }
        Ok(())
    }

    /// Checks and edits the relevant files together. `data` is this
    /// computer's own data folder, holding the parked-window journal and the
    /// record of the edit. The record is the commit point: an edit that fails
    /// after it is undone at once, and startup settles one cut short by a
    /// crash before the configuration or the journal is read.
    pub(crate) fn edit_workspaces(
        &self,
        based_on: &str,
        related: &[&str],
        data: &Path,
        rename: Option<(&str, &str)>,
        edit: impl FnOnce(&mut BTreeMap<String, Value>) -> Result<(), ConfigError>,
        prepare: impl FnOnce() -> Result<Option<Vec<u8>>, ConfigError>,
    ) -> Result<String, ConfigError> {
        let _guard = write_guard();
        self.check_workspace_edit()?;
        let on_disk = self.current_revision()?;
        let files: Vec<_> = related
            .iter()
            .map(|name| self.namespace_file(name))
            .collect::<Result<_, _>>()?;
        let stale = |name| revision_part(&on_disk, name) != revision_part(based_on, name);
        if files.iter().any(|name| stale(name))
            || (files.iter().any(|name| bench_file(name))
                && [BENCHES, LEGACY_BENCHES].into_iter().any(stale))
        {
            return Err(ConfigError::Conflict { on_disk });
        }
        let mut before = BTreeMap::new();
        for name in &files {
            before.extend(self.writable(name)?);
        }
        let mut after = before.clone();
        edit(&mut after)?;
        let mut writes = Vec::new();
        for &name in &files {
            let namespaces = held(name);
            if namespaces
                .iter()
                .all(|key| before.get(*key) == after.get(*key))
            {
                continue;
            }
            let old = self.read(name)?;
            let mut existing = old
                .clone()
                .map(String::from_utf8)
                .transpose()
                .map_err(|error| ConfigError::Invalid(error.to_string()))?;
            if name == "tiling" {
                existing =
                    existing.map(|text| align_workspace_tables(text, after.get("desks"), rename));
            }
            if name == "settings"
                && let Some((old, new)) = rename
                && old != new
            {
                existing = existing.map(|text| align_override_keys(text, old, new));
            }
            let text = render(name, &self.schema(name), existing.as_deref(), &after)?;
            writes.push(WorkspaceWrite {
                name: name.into(),
                before: old,
                after: text.into_bytes(),
            });
            resolve_link(&self.file(name))?;
        }
        let journal = data.join(RECOVERY_JOURNAL);
        if let Some(after) = prepare()? {
            writes.push(WorkspaceWrite {
                name: RECOVERY_JOURNAL.into(),
                before: read_optional(&journal)?,
                after,
            });
        }
        if writes.is_empty() {
            return Ok(on_disk);
        }
        for write in &writes {
            let current = read_optional(&self.workspace_path(&write.name, data)?)?;
            if current != write.before {
                return Err(ConfigError::Conflict {
                    on_disk: revision(current.as_deref()),
                });
            }
        }
        let latest = self.current_revision()?;
        let benches = files.iter().copied().find(|name| bench_file(name));
        if files
            .iter()
            .any(|name| revision_part(&latest, name) != revision_part(&on_disk, name))
            || (benches.is_some() && Some(self.bench_file()?) != benches)
        {
            return Err(ConfigError::Conflict { on_disk: latest });
        }
        self.check_writable(data, &writes)?;
        let intent = WorkspaceIntent {
            folder: self.folder.clone(),
            writes,
        };
        if let Err(error) = self.commit_workspace_edit(data, &intent, || Ok(())) {
            // Memory still holds the old state, so put the old files back.
            // If that fails too, the record stays and the next read retries.
            let _ = settle_workspace_edit(data, Replay::Undo);
            return Err(error);
        }
        set_edit_notice(None);
        self.current_revision()
    }

    fn commit_workspace_edit(
        &self,
        data: &Path,
        intent: &WorkspaceIntent,
        after_write: impl FnMut() -> Result<(), ConfigError>,
    ) -> Result<(), ConfigError> {
        let record =
            serde_json::to_vec(intent).map_err(|error| ConfigError::Invalid(error.to_string()))?;
        write_durable(&data.join(WORKSPACE_EDITS), &record)?;
        self.finish_workspace_edit(data, &intent.writes, after_write)?;
        fs::remove_file(data.join(WORKSPACE_EDITS)).map_err(io)
    }
}

/// Settles the unfinished Workspace edit recorded in `local`, if any. It is
/// finished (with [`Replay::Finish`]) or undone, and the record removed. A
/// file changed outside Nimble keeps that change while the rest is undone.
/// Returns why the edit was undone or set aside. Only a failure to put the
/// old files back keeps the record, so nothing is left half-applied.
fn settle_workspace_edit(local: &Path, replay: Replay) -> Result<Option<String>, ConfigError> {
    let record = local.join(WORKSPACE_EDITS);
    let bytes = match fs::read(&record) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(io(error)),
    };
    let Ok(intent) = serde_json::from_slice::<WorkspaceIntent>(&bytes) else {
        fs::remove_file(&record).map_err(io)?;
        return Ok(Some(
            "Nimble set aside an unreadable record of an unfinished Workspace edit. Check your Workspaces."
                .into(),
        ));
    };
    let store = ConfigStore::new(&intent.folder);
    let found: Vec<_> = intent
        .writes
        .iter()
        .map(|write| store.found(write, local))
        .collect();
    // Recovering parked windows rewrites the journal, so only the
    // configuration files can have changed outside Nimble.
    let outside: Vec<_> = intent
        .writes
        .iter()
        .zip(&found)
        .filter(|(write, found)| **found == Holds::Outside && write.name != RECOVERY_JOURNAL)
        .map(|(write, _)| file_name(&write.name))
        .collect();
    let notice = if found.iter().all(|found| *found == Holds::Before) {
        // Nothing was written yet.
        None
    } else if !outside.is_empty() {
        store.undo_workspace_edit(local, &intent.writes)?;
        Some(format!(
            "{} changed outside Nimble before a Workspace edit finished. Nimble kept that change and undid the rest of the edit. Check your Workspaces.",
            outside.join(", ")
        ))
    } else if replay == Replay::Finish && !found.contains(&Holds::Outside) {
        match store.finish_workspace_edit(local, &intent.writes, || Ok(())) {
            Ok(()) => None,
            Err(error) => {
                store.undo_workspace_edit(local, &intent.writes)?;
                Some(format!(
                    "Nimble could not finish an interrupted Workspace edit, so it undid it. {error}"
                ))
            }
        }
    } else {
        store.undo_workspace_edit(local, &intent.writes)?;
        Some("Nimble undid a Workspace edit that could not finish.".into())
    };
    fs::remove_file(&record).map_err(io)?;
    Ok(notice)
}

/// A file's bytes, or `None` when there is no file (not even a dangling link).
fn read_optional(path: &Path) -> Result<Option<Vec<u8>>, ConfigError> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error)
            if error.kind() == std::io::ErrorKind::NotFound
                && matches!(fs::symlink_metadata(path), Err(e) if e.kind() == std::io::ErrorKind::NotFound) =>
        {
            Ok(None)
        }
        Err(error) => Err(io(error)),
    }
}

fn write_durable(path: &Path, bytes: &[u8]) -> Result<(), ConfigError> {
    #[cfg(test)]
    if write_fault() {
        return Err(ConfigError::Io("simulated write failure".into()));
    }
    let target = resolve_link(path)?;
    write_atomic(path, bytes)?;
    #[cfg(unix)]
    if let Some(folder) = target.parent() {
        fs::File::open(folder)
            .and_then(|directory| directory.sync_all())
            .map_err(io)?;
    }
    #[cfg(not(unix))]
    let _ = target;
    Ok(())
}

/// Align named entries before the general TOML merge so comments follow
/// their Workspace even when the position or name changes.
fn align_workspace_tables(
    text: String,
    desks: Option<&Value>,
    rename: Option<(&str, &str)>,
) -> String {
    let Some(named) = desks.and_then(|desks| desks["named"].as_array()) else {
        return text;
    };
    let Ok(mut doc) = text.parse::<DocumentMut>() else {
        return text;
    };
    let key = if doc.contains_key("workspaces") {
        "workspaces"
    } else {
        "desks"
    };
    let Some(item) = doc.get_mut(key).and_then(|desks| desks.get_mut("named")) else {
        return text;
    };
    let old_name = |row: &Value| {
        let name = row["name"].as_str().unwrap_or_default();
        rename
            .filter(|(_, new)| *new == name)
            .map_or(name.to_owned(), |(old, _)| old.to_owned())
    };
    if let Some(tables) = item.as_array_of_tables_mut() {
        let mut rows = BTreeMap::new();
        for table in tables.iter() {
            if let Some(name) = table.get("name").and_then(Item::as_str) {
                rows.insert(name, table.clone());
            }
        }
        let entries = named
            .iter()
            .map(|row| {
                rows.remove(old_name(row).as_str())
                    .unwrap_or_else(new_table_entry)
            })
            .collect::<Vec<_>>();
        *tables = place_workspace_tables(entries);
        return if named.is_empty() {
            *item = toml_edit::value(toml_edit::Array::new());
            doc.to_string()
        } else {
            // Empty placeholder tables have no fields to render. Fill in the
            // edited fields before re-parsing the aligned document.
            let values = to_toml(&Value::Array(named.clone())).expect("named rows are TOML");
            merge_item(item, &values, 2);
            doc.to_string()
        };
    }
    if let Some(array) = item.as_array_mut() {
        let mut rows = BTreeMap::new();
        for entry in array.iter() {
            if let Some(name) = entry
                .as_inline_table()
                .and_then(|table| table.get("name"))
                .and_then(toml_edit::Value::as_str)
            {
                rows.insert(name.to_owned(), entry.clone());
            }
        }
        array.clear();
        for row in named {
            let fields = to_toml(row).expect("a named row is TOML");
            if let Some(mut entry) = rows.remove(&old_name(row)) {
                merge_value(&mut entry, &fields);
                array.push_formatted(entry);
            } else {
                array.push(new_value(&fields));
            }
        }
        return doc.to_string();
    }
    text
}

/// Keep Workspace headers in their original part of the document when their
/// order changes. Each moved row carries its own comments and nested tables.
fn place_workspace_tables(mut entries: Vec<Table>) -> ArrayOfTables {
    let mut positions: Vec<_> = entries.iter().filter_map(Table::position).collect();
    if !positions.is_sorted() {
        positions.sort_unstable();
        for (table, position) in entries
            .iter_mut()
            .filter(|table| table.position().is_some())
            .zip(positions.iter().copied())
        {
            clear_positions(table);
            table.set_position(Some(position));
        }
    }

    let mut previous = positions.first().copied();
    let mut result = ArrayOfTables::new();
    for mut table in entries {
        if table.position().is_some() {
            previous = last_table_position(&table);
        } else {
            // Unpositioned tables otherwise inherit whichever section the
            // serializer visited last, which can be outside Workspaces.
            table.set_position(previous);
        }
        result.push(table);
    }
    result
}

/// A new sibling can share this position and follow the row's last child.
fn last_table_position(table: &Table) -> Option<isize> {
    table.iter().fold(table.position(), |position, (_, item)| {
        let child = match item {
            Item::Table(table) => last_table_position(table),
            Item::ArrayOfTables(tables) => tables.iter().filter_map(last_table_position).max(),
            _ => None,
        };
        position.max(child)
    })
}

/// Moves the TOML key's comments along with a renamed display override.
fn align_override_keys(text: String, old: &str, new: &str) -> String {
    let Ok(mut doc) = text.parse::<DocumentMut>() else {
        return text;
    };
    let spelling = if doc.contains_key("workspaceDisplays") {
        "workspaceDisplays"
    } else {
        "deskDisplays"
    };
    if let Some(displays) = doc.get_mut(spelling).and_then(Item::as_table_like_mut)
        && let Some(key) = displays.key(old)
    {
        let renamed = toml_edit::Key::new(new)
            .with_leaf_decor(key.leaf_decor().clone())
            .with_dotted_decor(key.dotted_decor().clone());
        if let Some(value) = displays.remove(old) {
            displays.entry_format(&renamed).or_insert(value);
        }
    }
    doc.to_string()
}

/// Where the chosen folder is remembered, in the app's own config folder.
pub const LOCATION_FILE: &str = "config-location.json";

#[derive(Debug, Serialize, Deserialize)]
struct Location {
    folder: PathBuf,
}

/// The chosen configuration folder, or `default` when none was chosen.
pub fn read_location(app_config: &Path, default: &Path) -> PathBuf {
    fs::read(app_config.join(LOCATION_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice::<Location>(&b).ok())
        .map_or_else(|| default.to_path_buf(), |l| l.folder)
}

/// Remembers the chosen configuration folder.
pub fn write_location(app_config: &Path, folder: &Path) -> Result<(), ConfigError> {
    let bytes = serde_json::to_vec(&Location {
        folder: folder.to_path_buf(),
    })
    .map_err(|e| ConfigError::Invalid(e.to_string()))?;
    write_atomic(&app_config.join(LOCATION_FILE), &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn store() -> (tempfile::TempDir, ConfigStore) {
        let dir = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(dir.path());
        (dir, store)
    }

    #[test]
    fn problems_are_reported_only_for_the_files_asked_about() {
        let (_dir, store) = store();
        fs::write(store.file("leaders"), "version = 1\n").unwrap();
        fs::write(store.file("tiling"), "version = 1\n").unwrap();
        store.load().unwrap();
        fs::write(store.file("leaders"), "version = 1\n[leaders\n").unwrap();
        assert_eq!(
            store
                .problem_with(&["desks", "workspace", "settings"])
                .unwrap(),
            None
        );
        assert!(
            store
                .problem_with(&["leader"])
                .unwrap()
                .unwrap()
                .contains("leaders.toml")
        );
        fs::write(store.file("tiling"), "version = 1\n[hooks\n").unwrap();
        let problem = store.problem_with(&["desks", "tiling"]).unwrap().unwrap();
        assert!(problem.contains("tiling.toml"));
        assert_eq!(Some(problem), store.problem_with(&["tiling"]).unwrap());
    }

    /// A rename across the three files and the parked-window journal, set up
    /// at its old versions.
    fn rename_edit(store: &ConfigStore, local: &Path) -> WorkspaceIntent {
        let mut writes = Vec::new();
        for (name, before, after) in [
            (
                "tiling",
                "[workspaces]\nnamed = [{ name = 'Code' }]\n",
                "[workspaces]\nnamed = [{ name = 'Review' }]\n",
            ),
            (
                "benches",
                "profiles = [{ id = 'dev', landingWorkspace = 'Code' }]\n",
                "profiles = [{ id = 'dev', landingWorkspace = 'Review' }]\n",
            ),
            (
                "settings",
                "[workspaceDisplays]\nCode = 'DELL'\n",
                "[workspaceDisplays]\nReview = 'DELL'\n",
            ),
            (
                RECOVERY_JOURNAL,
                r#"[1,{"entries":[{"desk":"Code","identity":{"pid":123,"number":5},"parked":{"x":999,"y":900}}],"pending":[]}]"#,
                r#"[1,{"entries":[{"desk":"Review","identity":{"pid":123,"number":5},"parked":{"x":999,"y":900}}],"pending":[]}]"#,
            ),
        ] {
            let path = store.workspace_path(name, local).unwrap();
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, before).unwrap();
            writes.push(WorkspaceWrite {
                name: name.into(),
                before: Some(before.as_bytes().to_vec()),
                after: after.as_bytes().to_vec(),
            });
        }
        WorkspaceIntent {
            folder: store.folder().to_path_buf(),
            writes,
        }
    }

    /// Commits `intent` and stops the process after `files` replacements.
    fn crash_after(store: &ConfigStore, local: &Path, intent: &WorkspaceIntent, files: usize) {
        let mut written = 0;
        let _lock = write_guard();
        let result = store.commit_workspace_edit(local, intent, || {
            written += 1;
            if written == files {
                Err(ConfigError::Io("simulated process interruption".into()))
            } else {
                Ok(())
            }
        });
        assert!(result.is_err());
    }

    fn holds(store: &ConfigStore, local: &Path, intent: &WorkspaceIntent) -> Vec<Holds> {
        intent
            .writes
            .iter()
            .map(|write| store.found(write, local))
            .collect()
    }

    #[test]
    fn workspace_rename_replays_after_each_interrupted_write_with_window_geometry_intact() {
        for interrupt_at in 1..=4 {
            let (dir, store) = store();
            let local = tempfile::tempdir().unwrap();
            let intent = rename_edit(&store, local.path());
            crash_after(&store, local.path(), &intent, interrupt_at);
            assert!(local.path().join(WORKSPACE_EDITS).exists());
            assert!(
                !dir.path().join(WORKSPACE_EDITS).exists(),
                "the record stays on this computer"
            );
            let reopened = ConfigStore::new(dir.path()).with_local(local.path());
            assert!(reopened.has_workspace_edit());
            assert_eq!(reopened.recover_workspace_edit().unwrap(), None);
            assert_eq!(reopened.recover_workspace_edit().unwrap(), None);
            assert!(!reopened.has_workspace_edit());
            assert_eq!(
                holds(&reopened, local.path(), &intent),
                [Holds::After; 4],
                "interrupted after {interrupt_at}"
            );
            assert_eq!(
                fs::read(store.last_good("tiling")).unwrap(),
                intent.writes[0].after
            );
        }
    }

    #[test]
    fn a_read_while_running_undoes_an_unfinished_edit_instead_of_serving_part_of_it() {
        for interrupt_at in 1..=4 {
            let (dir, store) = store();
            let local = tempfile::tempdir().unwrap();
            let intent = rename_edit(&store, local.path());
            crash_after(&store, local.path(), &intent, interrupt_at);
            let running = ConfigStore::new(dir.path()).with_local(local.path());
            let desks = running.peek_namespace("desks").unwrap().unwrap();
            assert_eq!(desks["named"][0]["name"], "Code");
            assert!(!running.has_workspace_edit());
            assert_eq!(holds(&running, local.path(), &intent), [Holds::Before; 4]);
        }
    }

    #[test]
    fn replay_keeps_an_outside_change_and_undoes_the_rest() {
        for outside in ["tiling", "settings"] {
            let (dir, store) = store();
            let local = tempfile::tempdir().unwrap();
            let intent = rename_edit(&store, local.path());
            // tiling.toml and the Bench file were replaced before the crash.
            crash_after(&store, local.path(), &intent, 2);
            let pulled = "[workspaces]\nnamed = [{ name = 'Pulled' }]\n# from dotfiles\n";
            fs::write(store.file(outside), pulled).unwrap();
            let reopened = ConfigStore::new(dir.path()).with_local(local.path());
            let notice = reopened.recover_workspace_edit().unwrap().unwrap();
            assert!(notice.contains(&format!("{outside}.toml changed outside Nimble")));
            assert!(!reopened.has_workspace_edit());
            assert_eq!(fs::read_to_string(store.file(outside)).unwrap(), pulled);
            for (write, found) in intent
                .writes
                .iter()
                .zip(holds(&reopened, local.path(), &intent))
            {
                if write.name != outside {
                    assert!(found == Holds::Before, "{} is undone", write.name);
                }
            }
            assert!(reopened.load().is_ok(), "the configuration opens again");
        }
    }

    #[test]
    fn replay_discards_an_edit_that_wrote_nothing() {
        let (dir, store) = store();
        let local = tempfile::tempdir().unwrap();
        let intent = rename_edit(&store, local.path());
        write_durable(
            &local.path().join(WORKSPACE_EDITS),
            &serde_json::to_vec(&intent).unwrap(),
        )
        .unwrap();
        let reopened = ConfigStore::new(dir.path()).with_local(local.path());
        assert_eq!(reopened.recover_workspace_edit().unwrap(), None);
        assert!(!reopened.has_workspace_edit());
        assert_eq!(holds(&reopened, local.path(), &intent), [Holds::Before; 4]);

        fs::write(local.path().join(WORKSPACE_EDITS), "not json").unwrap();
        assert!(reopened.recover_workspace_edit().unwrap().is_some());
        assert!(!reopened.has_workspace_edit());
    }

    #[test]
    fn replay_retries_while_nothing_can_be_written_then_finishes() {
        let (dir, store) = store();
        let local = tempfile::tempdir().unwrap();
        let intent = rename_edit(&store, local.path());
        crash_after(&store, local.path(), &intent, 2);
        let reopened = ConfigStore::new(dir.path()).with_local(local.path());
        fail_durable_writes(Some((0, usize::MAX)));
        assert!(reopened.recover_workspace_edit().is_err());
        assert!(
            reopened.has_workspace_edit(),
            "the record waits for a retry"
        );
        fail_durable_writes(None);
        assert_eq!(reopened.recover_workspace_edit().unwrap(), None);
        assert_eq!(holds(&reopened, local.path(), &intent), [Holds::After; 4]);
    }

    #[cfg(unix)]
    fn read_only_link(store: &ConfigStore, name: &str, root: &Path) -> Option<PathBuf> {
        use std::os::unix::fs::PermissionsExt;
        let locked = root.join("locked");
        fs::create_dir_all(&locked).unwrap();
        let target = locked.join(file_name(name));
        fs::rename(store.file(name), &target).unwrap();
        std::os::unix::fs::symlink(&target, store.file(name)).unwrap();
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o555)).unwrap();
        // Root can write anywhere, so the folder would not be read-only.
        if fs::File::create(locked.join("probe")).is_ok() {
            fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
            return None;
        }
        Some(locked)
    }

    #[cfg(unix)]
    fn unlock(locked: &Path) {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(locked, fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn replay_undoes_an_edit_when_a_file_stays_unwritable() {
        let (dir, store) = store();
        let local = tempfile::tempdir().unwrap();
        let intent = rename_edit(&store, local.path());
        crash_after(&store, local.path(), &intent, 2);
        let Some(locked) = read_only_link(&store, "settings", local.path()) else {
            return;
        };
        let reopened = ConfigStore::new(dir.path()).with_local(local.path());
        let notice = reopened.recover_workspace_edit().unwrap().unwrap();
        unlock(&locked);
        assert!(notice.contains("could not finish"), "{notice}");
        assert!(!reopened.has_workspace_edit());
        assert_eq!(holds(&reopened, local.path(), &intent), [Holds::Before; 4]);
        assert!(store.file("settings").is_symlink());
    }

    #[cfg(unix)]
    #[test]
    fn a_read_only_file_refuses_a_workspace_edit_before_it_is_recorded() {
        let (dir, store) = store();
        let local = tempfile::tempdir().unwrap();
        let intent = rename_edit(&store, local.path());
        let Some(locked) = read_only_link(&store, "settings", local.path()) else {
            return;
        };
        let store = ConfigStore::new(dir.path()).with_local(local.path());
        let result = store.edit_workspaces(
            &store.current_revision().unwrap(),
            &["desks", "settings"],
            local.path(),
            None,
            |values| {
                values.insert(
                    "desks".into(),
                    serde_json::json!({"named": [{"name": "Mail"}]}),
                );
                values.insert("settings".into(), serde_json::json!({"textScale": 100}));
                Ok(())
            },
            || Ok(None),
        );
        unlock(&locked);
        let error = result.unwrap_err().to_string();
        assert!(error.contains("settings.toml can't be written"), "{error}");
        assert!(!store.has_workspace_edit());
        assert_eq!(holds(&store, local.path(), &intent), [Holds::Before; 4]);
    }

    #[test]
    fn workspace_table_edits_round_trip_with_blank_lines() {
        let (_dir, store) = store();
        let local = tempfile::tempdir().unwrap();
        let start = "version = 1\n\n[workspaces]\nmode = 'focus'\n\n\
                     # Status bar\n[hooks]\nworkspaceChanged = 'one'\n";
        let code = "\n\n# For development\n[[workspaces.named]]\nname = 'Code'\n";
        let notes = "\n[[workspaces.named]]\nname = 'Notes'\n\n\
                     [[workspaces.named.enter]]\ncommand = 'true' # keep\n";
        let mail = "\n[[workspaces.named]]\nname = \"Mail\"\n";
        let end = "\n# End of file\n";
        let original = format!("{start}{code}{notes}{end}");
        fs::write(store.file("tiling"), &original).unwrap();

        let save = |named: Value| {
            store
                .edit_workspaces(
                    &store.current_revision().unwrap(),
                    &["desks"],
                    local.path(),
                    None,
                    |namespaces| {
                        namespaces.get_mut("desks").unwrap()["named"] = named;
                        Ok(())
                    },
                    || Ok(None),
                )
                .unwrap();
            fs::read_to_string(store.file("tiling")).unwrap()
        };
        let code_row = json!({"name": "Code"});
        let notes_row = json!({"name": "Notes", "enter": [{"command": "true"}]});
        let mail_row = json!({"name": "Mail"});
        assert_eq!(
            save(json!([code_row, mail_row, notes_row])),
            format!("{start}{code}{mail}{notes}{end}")
        );
        assert_eq!(
            save(json!([mail_row, code_row, notes_row])),
            format!("{start}{mail}{code}{notes}{end}")
        );
        assert_eq!(save(json!([code_row, notes_row])), original);
    }

    #[test]
    fn a_failed_edit_is_undone_at_once_or_on_the_next_read() {
        let (dir, _) = store();
        let local = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(dir.path()).with_local(local.path());
        let intent = rename_edit(&store, local.path());
        let rename = |store: &ConfigStore| {
            store.edit_workspaces(
                &store.current_revision().unwrap(),
                &["desks"],
                local.path(),
                None,
                |values| {
                    values.insert(
                        "desks".into(),
                        serde_json::json!({"named": [{"name": "Mail"}]}),
                    );
                    Ok(())
                },
                || Ok(Some(intent.writes[3].after.clone())),
            )
        };
        // The record and tiling.toml are written, then the journal fails.
        fail_durable_writes(Some((2, 1)));
        assert!(rename(&store).is_err());
        assert!(!store.has_workspace_edit(), "undone at once");
        assert_eq!(holds(&store, local.path(), &intent), [Holds::Before; 4]);

        // Undoing fails too, so the record waits and reads keep retrying.
        fail_durable_writes(Some((2, usize::MAX)));
        assert!(rename(&store).is_err());
        assert!(store.has_workspace_edit());
        assert!(store.peek_namespace("desks").is_err());
        fail_durable_writes(None);
        let desks = store.peek_namespace("desks").unwrap().unwrap();
        assert_eq!(desks["named"][0]["name"], "Code");
        assert!(!store.has_workspace_edit());
        assert_eq!(holds(&store, local.path(), &intent), [Holds::Before; 4]);
    }

    fn legacy_fixture() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/workspace-names")
    }

    #[test]
    fn v1_folder_and_zip_import_and_export_with_their_original_names_and_bytes() {
        let fixture = legacy_fixture();
        let (dir, store) = store();
        let mut rev = store.import_folder(&fixture.join("v1"), "none").unwrap();
        let via_folder = store.load().unwrap().document;
        assert_eq!(
            via_folder.namespaces["workspace"]["profiles"][0]["id"],
            "bench-code"
        );
        assert_eq!(via_folder.namespaces["desks"]["named"][0]["name"], "Code");
        assert_eq!(
            via_folder.namespaces["leader"]["leaders"][0]["items"][0]["profileId"],
            "bench-code"
        );

        rev = store.import(&fixture.join("v1.zip"), &rev).unwrap();
        assert_eq!(store.load().unwrap().document, via_folder);
        let output = dir.path().join("export.zip");
        store.export(&output).unwrap();
        let mut archived = zip::ZipArchive::new(fs::File::open(output).unwrap()).unwrap();
        // computers.toml, which v1 kept, is no longer part of a configuration.
        assert_eq!(archived.len(), 3);
        for file in ["workspaces", "tiling", "leaders"] {
            let name = file_name(file);
            let mut bytes = Vec::new();
            std::io::Read::read_to_end(&mut archived.by_name(&name).unwrap(), &mut bytes).unwrap();
            assert_eq!(bytes, fs::read(fixture.join("v1").join(name)).unwrap());
        }
        assert!(!store.file(BENCHES).exists());

        // Explicit migration is byte for byte and changes the optimistic revision.
        store.rename_bench_file(&rev).unwrap();
        assert!(!store.file(LEGACY_BENCHES).exists());
        assert_eq!(
            fs::read(store.file(BENCHES)).unwrap(),
            fs::read(fixture.join("v1/workspaces.toml")).unwrap()
        );
        assert_eq!(store.load().unwrap().document, via_folder);
        assert!(matches!(
            store.save_namespace("workspace", json!({}), &rev),
            Err(ConfigError::Conflict { .. })
        ));
        fs::rename(store.file(BENCHES), store.file(LEGACY_BENCHES)).unwrap();
        assert_eq!(store.load().unwrap().document, via_folder);

        let (canonical_dir, canonical) = self::store();
        fs::write(canonical.file(BENCHES), "version = 1\nprofiles = []").unwrap();
        let rev = store.current_revision().unwrap();
        let rev = store.import_folder(canonical_dir.path(), &rev).unwrap();
        assert!(!store.file(LEGACY_BENCHES).exists());
        assert!(store.file(BENCHES).exists());
        store.import(&fixture.join("v1.zip"), &rev).unwrap();
        assert!(!store.file(BENCHES).exists());
        assert_eq!(store.load().unwrap().document, via_folder);
    }

    #[test]
    fn mixed_bench_filenames_fail_without_replacing_either_file() {
        let (dir, store) = store();
        let (_other_dir, other) = self::store();
        fs::write(store.file(BENCHES), "version = 1").unwrap();
        fs::write(store.file(LEGACY_BENCHES), "version = 1").unwrap();
        fs::write(store.file("settings"), "theme = 'dark'").unwrap();
        fs::write(store.file("tiling"), "inner = 8").unwrap();
        let mut snapshot = store.load().unwrap();
        assert_eq!(
            snapshot.bench_error,
            Some(ConfigError::BenchFileConflict.to_string())
        );
        assert_eq!(snapshot.document.namespaces["tiling"]["inner"], 8);
        assert!(!snapshot.document.namespaces.contains_key("workspace"));
        assert_eq!(store.peek().unwrap(), snapshot.document);
        assert!(store.peek_namespace("workspace").is_err());
        assert!(
            store
                .save_namespace("workspace", json!({}), &snapshot.revision)
                .is_err()
        );

        snapshot.document.namespaces.get_mut("tiling").unwrap()["inner"] = json!(10);
        store.save(&snapshot.document, &snapshot.revision).unwrap();
        assert_eq!(
            store.peek_namespace("tiling").unwrap().unwrap()["inner"],
            10
        );
        let exported = dir.path().join("export.zip");
        assert_eq!(store.export(&exported), Err(ConfigError::BenchFileConflict));
        assert!(!exported.exists());
        fs::write(&exported, b"previous backup").unwrap();
        assert_eq!(store.export(&exported), Err(ConfigError::BenchFileConflict));
        assert_eq!(fs::read(&exported).unwrap(), b"previous backup");
        for file in [BENCHES, LEGACY_BENCHES] {
            assert_eq!(fs::read_to_string(store.file(file)).unwrap(), "version = 1");
        }
        assert!(other.import_folder(dir.path(), "none").is_err());

        let output = dir.path().join("mixed.zip");
        let mut zip = zip::ZipWriter::new(fs::File::create(&output).unwrap());
        for name in [BENCHES, LEGACY_BENCHES] {
            zip.start_file(file_name(name), zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(b"version = 1").unwrap();
        }
        zip.finish().unwrap();
        assert!(other.import(&output, "none").is_err());
        assert!(!other.file(BENCHES).exists());
    }

    #[test]
    fn alias_pairs_are_rejected_in_their_declaring_tables() {
        for (name, text) in [
            ("tiling", "[workspaces]\n[desks]"),
            (
                "tiling",
                "[hooks]\ndeskChanged = 'one'\nworkspaceChanged = 'two'",
            ),
            ("settings", "deskDisplays = {}\nworkspaceDisplays = {}"),
            (
                BENCHES,
                "[[profiles]]\nlandingWorkspace = 'one'\nlandingDesk = 'two'",
            ),
            (
                LEGACY_BENCHES,
                "[[profiles]]\n[[profiles.layouts]]\n[[profiles.layouts.placements]]\nworkspace = 'one'\ndesk = 'two'",
            ),
        ] {
            let errors = check_text(name, text);
            assert!(errors[0].message.contains("Use only one"), "{errors:?}");
        }
    }

    #[test]
    fn tiling_gap_namespace_round_trips_both_shapes_with_comments() {
        let (_dir, store) = store();
        let text = r#"version = 1
inner = 8 # same on both axes
outer = 10

[[displays]]
name = 'HISENSE'
inner = { vertical = 12 } # room between rows

[[displays]]
name = 'Built-in'
inner.horizontal = 4 # keep dotted spelling
"#;
        let revision = store.save_text("tiling", text, "none").unwrap().unwrap();
        let mut namespace = store.load().unwrap().document.namespaces["tiling"].clone();
        assert_eq!(namespace["inner"], 8);
        assert_eq!(namespace["displays"][0]["inner"], json!({"vertical": 12}));
        assert_eq!(namespace["displays"][1]["inner"], json!({"horizontal": 4}));

        let revision = store
            .save_namespace("tiling", namespace.clone(), &revision)
            .unwrap();
        assert_eq!(store.read_text("tiling").unwrap().0, text);

        namespace["inner"] = json!(10);
        namespace["displays"][0]["inner"]["vertical"] = json!(14);
        namespace["displays"][1]["inner"]["horizontal"] = json!(6);
        let revision = store
            .save_namespace("tiling", namespace.clone(), &revision)
            .unwrap();
        let edited = text
            .replace("inner = 8", "inner = 10")
            .replace("vertical = 12", "vertical = 14")
            .replace("horizontal = 4", "horizontal = 6");
        assert_eq!(store.read_text("tiling").unwrap().0, edited);
        assert_eq!(
            store.peek_namespace("tiling").unwrap(),
            Some(namespace.clone())
        );

        namespace["inner"] = json!({"horizontal": 10, "vertical": 16});
        store
            .save_namespace("tiling", namespace.clone(), &revision)
            .unwrap();
        let (saved, _) = store.read_text("tiling").unwrap();
        assert!(
            saved.contains("inner = { horizontal = 10, vertical = 16 } # same on both axes"),
            "{saved}"
        );
        assert_eq!(store.peek_namespace("tiling").unwrap(), Some(namespace));
    }

    #[cfg(unix)]
    #[test]
    fn setup_screen_saves_keep_unedited_keys_hooks_gaps_and_links() {
        let (dir, store) = store();
        let dotfiles = dir.path().join("dotfiles");
        fs::create_dir_all(&dotfiles).unwrap();
        let text = r#"version = 1
inner = { horizontal = 8, vertical = 12 } # gaps
outer = 10

[shortcuts.direct]
"Alt+J" = "focus left" # window keys stay
"Alt+1" = "workspace-switch Code"
"Alt+Shift+1" = "workspace-send-and-follow Code"
"Alt+Return" = { run = "open -a Terminal" }

[shortcuts.service]
R = "reload"

[hooks]
workspaceChanged = "sketchybar --trigger nimble" # bar
"#;
        fs::write(dotfiles.join("tiling.toml"), text).unwrap();
        std::os::unix::fs::symlink(dotfiles.join("tiling.toml"), store.file("tiling")).unwrap();
        let revision = store.current_revision().unwrap();
        let mut namespace = store.peek_namespace("tiling").unwrap().unwrap();
        // What the Keys and Events screens send: one new key pair, one
        // rebound key and the other hook.
        let direct = namespace["shortcuts"]["direct"].as_object_mut().unwrap();
        direct.insert("Alt+2".into(), json!("workspace-switch Web"));
        direct.insert("Alt+Shift+2".into(), json!("workspace-send-and-follow Web"));
        direct.insert("Alt+1".into(), json!("workspace-switch Mail"));
        namespace["hooks"]["focusChanged"] = json!("echo $NIMBLE_FOCUSED_APP");
        let revision = store
            .save_namespace("tiling", namespace.clone(), &revision)
            .unwrap();
        assert!(store.is_link("tiling"));
        let saved = fs::read_to_string(dotfiles.join("tiling.toml")).unwrap();
        assert_eq!(
            saved,
            text.replace("switch Code\"", "switch Mail\"")
                .replace(
                    "{ run = \"open -a Terminal\" }\n",
                    "{ run = \"open -a Terminal\" }\n\"Alt+2\" = \"workspace-switch Web\"\n\"Alt+Shift+2\" = \"workspace-send-and-follow Web\"\n"
                )
                .replace("# bar\n", "# bar\nfocusChanged = \"echo $NIMBLE_FOCUSED_APP\"\n")
        );
        // Reloading gives back exactly what was saved.
        assert_eq!(
            store.peek_namespace("tiling").unwrap(),
            Some(namespace.clone())
        );
        // An unchanged save writes the same bytes.
        store
            .save_namespace("tiling", namespace, &revision)
            .unwrap();
        assert_eq!(
            fs::read_to_string(dotfiles.join("tiling.toml")).unwrap(),
            saved
        );
    }

    #[test]
    fn new_display_gaps_are_written_inline() {
        let (_dir, store) = store();
        let text = "version = 1
outer = 10

[[displays]]
name = 'HISENSE' # main
";
        let revision = store.save_text("tiling", text, "none").unwrap().unwrap();
        let mut namespace = store.peek_namespace("tiling").unwrap().unwrap();
        namespace["displays"][0]["inner"] = json!({"vertical": 16});
        namespace["displays"][0]["outer"] = json!({"top": 50});
        namespace["displays"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id": "37D8832A", "inner": {"horizontal": 4}}));
        store
            .save_namespace("tiling", namespace.clone(), &revision)
            .unwrap();
        let saved = store.read_text("tiling").unwrap().0;
        assert_eq!(
            saved,
            format!(
                "{text}inner = {{ vertical = 16 }}\nouter = {{ top = 50 }}\n\n\
                 [[displays]]\nid = \"37D8832A\"\ninner = {{ horizontal = 4 }}\n"
            )
        );
        assert_eq!(store.peek_namespace("tiling").unwrap(), Some(namespace));
    }

    #[test]
    fn removing_a_named_display_keeps_the_next_one_s_comments() {
        let (_dir, store) = store();
        let text = "version = 1

# Left screen
[[displays]]
name = 'DELL' # by name
inner = 4

# Right screen
[[displays]]
name = 'HISENSE' # by name
inner = 6 # tight
";
        let revision = store.save_text("tiling", text, "none").unwrap().unwrap();
        let mut namespace = store.peek_namespace("tiling").unwrap().unwrap();
        namespace["displays"].as_array_mut().unwrap().remove(0);
        let revision = store
            .save_namespace("tiling", namespace.clone(), &revision)
            .unwrap();
        assert_eq!(
            store.read_text("tiling").unwrap().0,
            "version = 1

# Right screen
[[displays]]
name = 'HISENSE' # by name
inner = 6 # tight
"
        );
        // A renamed entry keeps its comments where it is.
        namespace["displays"][0]["name"] = json!("HISENSE 55");
        store
            .save_namespace("tiling", namespace.clone(), &revision)
            .unwrap();
        let saved = store.read_text("tiling").unwrap().0;
        assert!(saved.contains("# Right screen"), "{saved}");
        assert!(saved.contains("inner = 6 # tight"), "{saved}");
        assert_eq!(store.peek_namespace("tiling").unwrap(), Some(namespace));
    }

    #[test]
    fn linking_separate_gaps_writes_one_clean_assignment() {
        let (_dir, store) = store();
        let text = "version = 1
outer = 10

[inner] # gaps in points
horizontal = 8 # columns
vertical = 12 # rows

[[displays]]
name = 'HISENSE'
inner.horizontal = 4 # dotted
inner.vertical = 6
";
        let revision = store.save_text("tiling", text, "none").unwrap().unwrap();
        let mut namespace = store.peek_namespace("tiling").unwrap().unwrap();
        namespace["inner"] = json!(5);
        namespace["displays"][0]["inner"] = json!(7);
        let revision = store
            .save_namespace("tiling", namespace.clone(), &revision)
            .unwrap();
        assert_eq!(
            store.read_text("tiling").unwrap().0,
            "version = 1
outer = 10
inner = 5 # gaps in points

[[displays]]
name = 'HISENSE'
inner = 7
"
        );
        assert_eq!(
            store.peek_namespace("tiling").unwrap(),
            Some(namespace.clone())
        );

        // And back to separate values, on the same lines.
        namespace["inner"] = json!({"horizontal": 5, "vertical": 9});
        namespace["displays"][0]["inner"] = json!({"vertical": 3});
        store
            .save_namespace("tiling", namespace.clone(), &revision)
            .unwrap();
        assert_eq!(
            store.read_text("tiling").unwrap().0,
            "version = 1
outer = 10
inner = { horizontal = 5, vertical = 9 } # gaps in points

[[displays]]
name = 'HISENSE'
inner = { vertical = 3 }
"
        );
        assert_eq!(store.peek_namespace("tiling").unwrap(), Some(namespace));
    }

    #[test]
    fn tiling_gap_edits_keep_the_existing_table_header_and_comments() {
        let (_dir, store) = store();
        let text = "version = 1

[inner] # gaps in points
horizontal = 8 # columns
vertical = 12 # rows
";
        let revision = store.save_text("tiling", text, "none").unwrap().unwrap();
        let mut namespace = store.peek_namespace("tiling").unwrap().unwrap();
        namespace["inner"]["horizontal"] = json!(6);
        store
            .save_namespace("tiling", namespace, &revision)
            .unwrap();
        assert_eq!(
            store.read_text("tiling").unwrap().0,
            text.replace("= 8", "= 6")
        );
    }

    #[test]
    fn canonical_raw_toml_loads_and_ordinary_edits_keep_its_spelling() {
        let (_dir, store) = store();
        let tiling = "[workspaces]\nmode = 'focus'\n[hooks]\nworkspaceChanged = 'one' # keep\n[shortcuts.direct]\n'Alt+1' = 'workspace-switch 1'\n";
        let rev = store.save_text("tiling", tiling, "none").unwrap().unwrap();
        assert_eq!(store.read_text("tiling").unwrap().0, tiling);
        let parsed = store.peek().unwrap();
        let config =
            crate::tiling::TilingConfig::from_namespace(parsed.namespaces.get("tiling")).unwrap();
        assert_eq!(config.hooks.desk_changed.as_deref(), Some("one"));
        assert_eq!(
            config.shortcuts.direct["Alt+1"],
            "workspace-switch 1".into()
        );
        store
            .save_namespace("desks", json!({"mode": "isolated"}), &rev)
            .unwrap();
        let (saved, _) = store.read_text("tiling").unwrap();
        assert!(saved.contains("workspaceChanged = 'one' # keep"), "{saved}");
        assert!(saved.contains("[workspaces]"), "{saved}");
        assert!(!saved.contains("[desks]"), "{saved}");

        let displays = "workspaceDisplays = { Code = 'DELL' }\n";
        store
            .save_text("settings", displays, "none")
            .unwrap()
            .unwrap();
        assert_eq!(
            super::super::settings::resolve(&store, "deskDisplays"),
            Some(json!({"Code":"DELL"}))
        );
        super::super::settings::save(&store, "deskDisplays", json!({"Code":"built-in"})).unwrap();
        assert!(
            store
                .read_text("settings")
                .unwrap()
                .0
                .contains("workspaceDisplays")
        );
    }

    #[test]
    fn ui_edits_keep_legacy_spellings_in_existing_files_without_a_desk_table() {
        let fixture =
            include_str!("../../tests/fixtures/workspace-names/v1-tiling-without-desks.toml");
        for (before, expected_table, expected_hook) in [
            (Some(fixture), "[desks]", "deskChanged"),
            (Some("version = 1\ninner = 8\n"), "[desks]", "deskChanged"),
            (
                Some("[hooks]\ndeskChanged = 'true'\n"),
                "[desks]",
                "deskChanged",
            ),
            (
                Some("[shortcuts.service]\nD = 'workspace-next'\n"),
                "[workspaces]",
                "workspaceChanged",
            ),
            (None, "[workspaces]", "workspaceChanged"),
        ] {
            let (_dir, store) = store();
            if let Some(text) = before {
                fs::write(store.file("tiling"), text).unwrap();
            }
            let mut snapshot = store.load().unwrap();
            let namespaces = &mut snapshot.document.namespaces;
            namespaces.insert("desks".into(), json!({"mode": "focus"}));
            let tiling = namespaces
                .entry("tiling".into())
                .or_insert_with(|| json!({}));
            tiling["hooks"] = json!({"deskChanged": "true"});
            store.save(&snapshot.document, &snapshot.revision).unwrap();
            let (saved, _) = store.read_text("tiling").unwrap();
            assert!(saved.contains(expected_table), "{saved}");
            assert!(saved.contains(expected_hook), "{saved}");
        }

        let (_dir, store) = store();
        fs::write(store.file("settings"), "deskDisplays = { Code = 'DELL' }").unwrap();
        super::super::settings::save(&store, "deskDisplays", json!({"Code":"built-in"})).unwrap();
        let (saved, _) = store.read_text("settings").unwrap();
        assert!(saved.contains("deskDisplays"), "{saved}");
        assert!(!saved.contains("workspaceDisplays"), "{saved}");

        let (_dir, store) = self::store();
        super::super::settings::save(&store, "deskDisplays", json!({"Code":"built-in"})).unwrap();
        let (saved, _) = store.read_text("settings").unwrap();
        // A new file takes the Workspace spelling.
        assert!(saved.contains("workspaceDisplays"), "{saved}");
    }

    #[test]
    fn broken_or_unreadable_legacy_file_recovers_using_its_own_last_good() {
        let (_dir, store) = store();
        let original = fs::read(legacy_fixture().join("v1/workspaces.toml")).unwrap();
        let path = store.file(LEGACY_BENCHES);
        fs::write(&path, original).unwrap();
        let saved = store.load().unwrap().document;
        fs::write(
            &path,
            b"version = 1\n[[profiles]]\nlandingWorkspace='one'\nlandingDesk='two'",
        )
        .unwrap();
        assert_eq!(store.load().unwrap().document, saved);
        assert!(
            store
                .load()
                .unwrap()
                .recovered_from
                .unwrap()
                .contains("workspaces.toml")
        );
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        let recovered = store.load().unwrap();
        assert_eq!(recovered.document, saved);
        assert!(
            recovered
                .recovered_from
                .unwrap()
                .contains("workspaces.toml")
        );
        assert!(
            store
                .save_namespace("workspace", json!({}), &recovered.revision)
                .is_err()
        );
        assert!(!store.file(BENCHES).exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_legacy_bench_file_keeps_its_link_and_refuses_rename_and_opposite_import() {
        let (_dir, store) = store();
        let (source, fresh) = self::store();
        let original = source.path().join("linked-recipes.toml");
        fs::copy(legacy_fixture().join("v1/workspaces.toml"), &original).unwrap();
        let link = store.file(LEGACY_BENCHES);
        std::os::unix::fs::symlink(&original, &link).unwrap();
        let snapshot = store.load().unwrap();
        let mut benches = snapshot.document.namespaces["workspace"].clone();
        benches["profiles"][0]["name"] = json!("Edited");
        let rev = store
            .save_namespace("workspace", benches, &snapshot.revision)
            .unwrap();
        assert_eq!(fs::read_link(&link).unwrap(), original);
        assert!(
            fs::read_to_string(&original)
                .unwrap()
                .contains("landingDesk = \"Code\" # Keep")
        );
        assert!(store.rename_bench_file(&rev).is_err());
        fs::write(fresh.file(BENCHES), "version = 1").unwrap();
        assert!(store.import_folder(source.path(), &rev).is_err());
        assert!(!store.file(BENCHES).exists());
        fs::remove_file(&original).unwrap();
        assert!(
            store
                .save_text(LEGACY_BENCHES, "version = 1", "unreadable")
                .is_err()
        );
        assert_eq!(fs::read_link(&link).unwrap(), original);
    }

    #[test]
    fn each_namespace_lives_in_its_own_file() {
        let (dir, store) = store();
        let rev = store
            .save_namespace("leader", json!({"items": []}), "none")
            .unwrap();
        let rev = store
            .save_namespace("tiling", json!({"inner": 4}), &rev)
            .unwrap();
        store
            .save_namespace("desks", json!({"named": [{"name": "1"}]}), &rev)
            .unwrap();
        let tiling = fs::read_to_string(dir.path().join("tiling.toml")).unwrap();
        assert!(tiling.starts_with("#:schema ./tiling.schema.json\nversion = 1\n"));
        assert!(tiling.contains("inner = 4"));
        assert!(tiling.contains("[[desks.named]]"));
        assert!(dir.path().join("leaders.toml").exists());
        assert!(!dir.path().join("workspaces.toml").exists());
        let document = store.peek().unwrap();
        assert_eq!(document.namespaces["tiling"], json!({"inner": 4}));
        assert_eq!(
            document.namespaces["desks"],
            json!({"named": [{"name": "1"}]})
        );
    }

    #[test]
    fn saves_keep_comments_and_omit_unset_values() {
        let (dir, store) = store();
        fs::write(
            dir.path().join("settings.toml"),
            "# My settings\nversion = 1\n# Big text\ntextSize = 2 # kept\ntheme = \"dark\"\n",
        )
        .unwrap();
        let rev = store.load().unwrap().revision;
        store
            .save_namespace(
                "settings",
                json!({"textSize": 2, "theme": "light", "unset": null}),
                &rev,
            )
            .unwrap();
        let text = fs::read_to_string(dir.path().join("settings.toml")).unwrap();
        assert!(text.contains("# My settings"));
        assert!(text.contains("# Big text\ntextSize = 2 # kept"));
        assert!(text.contains("theme = \"light\""));
        assert!(!text.contains("unset"));
    }

    #[test]
    fn leaders_are_saved_as_flat_chords_and_keep_comments() {
        let (dir, store) = store();
        let leaders = json!({"leaders": [{"id": "main", "name": "Main", "items": [
            {"type": "submenu", "key": "o", "label": "Open", "items": [
                {"type": "workspace", "key": "w", "label": "W", "profileId": "p", "mode": "launch"}
            ]}
        ]}]});
        store
            .save_namespace("leader", leaders.clone(), "none")
            .unwrap();
        let path = dir.path().join("leaders.toml");
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("[leaders.main.keys]"), "{text}");
        assert!(text.contains("\"o w\" = {"), "{text}");
        fs::write(
            &path,
            text.replace("[leaders.main.keys]", "# My keys\n[leaders.main.keys]"),
        )
        .unwrap();
        let rev = store.load().unwrap().revision;
        let mut renamed = leaders.clone();
        renamed["leaders"][0]["name"] = json!("Renamed");
        store
            .save_namespace("leader", renamed.clone(), &rev)
            .unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("# My keys"), "{text}");
        assert_eq!(store.peek().unwrap().namespaces["leader"], renamed);
    }

    #[test]
    fn array_of_tables_entries_match_by_id() {
        let (dir, store) = store();
        fs::write(
            dir.path().join("workspaces.toml"),
            "version = 1\n\n# First\n[[profiles]]\nid = \"a\"\nname = \"A\"\n\n# Second\n[[profiles]]\nid = \"b\"\nname = \"B\"\n",
        )
        .unwrap();
        let rev = store.load().unwrap().revision;
        store
            .save_namespace(
                "workspace",
                json!({"profiles": [{"id": "b", "name": "B2"}, {"id": "a", "name": "A"}]}),
                &rev,
            )
            .unwrap();
        let text = fs::read_to_string(dir.path().join("workspaces.toml")).unwrap();
        let b = text.find("# Second").unwrap();
        let a = text.find("# First").unwrap();
        assert!(b < a, "{text}");
        assert!(text.contains("name = \"B2\""));
    }

    #[test]
    fn peeking_reads_the_files_without_writing_a_backup() {
        let (dir, store) = store();
        assert_eq!(store.peek().unwrap(), ConfigDocument::default());
        fs::write(dir.path().join("tiling.toml"), "version = 1\ninner = 4\n").unwrap();
        assert_eq!(
            store.peek().unwrap().namespaces["tiling"],
            json!({"inner": 4})
        );
        assert!(!dir.path().join(last_good_name("tiling")).exists());
        fs::write(dir.path().join("tiling.toml"), "inner = ").unwrap();
        assert!(store.peek().is_err());
    }

    #[test]
    fn saving_another_namespace_keeps_the_desk_configuration() {
        let (dir, store) = store();
        fs::write(
            dir.path().join("tiling.toml"),
            "version = 1\n[[desks.named]]\nname = \"1\"\n",
        )
        .unwrap();
        let based_on = store.load().unwrap().revision;
        store
            .save_namespace("tiling", json!({"inner": 2}), &based_on)
            .unwrap();
        let document = store.peek().unwrap();
        assert_eq!(
            document.namespaces["desks"],
            json!({"named":[{"name":"1"}]})
        );
        assert_eq!(document.namespaces["tiling"], json!({"inner": 2}));
    }

    #[test]
    fn a_folder_is_new_until_something_is_saved_or_recovered() {
        let (dir, store) = store();
        assert!(store.is_new());
        store.save_namespace("leader", json!({}), "none").unwrap();
        assert!(!store.is_new());
        fs::remove_file(dir.path().join("leaders.toml")).unwrap();
        assert!(!store.is_new());
        fs::remove_file(dir.path().join(last_good_name("leaders"))).unwrap();
        assert!(store.is_new());
    }

    #[test]
    fn a_missing_folder_is_an_empty_document() {
        let (_dir, store) = store();
        let snapshot = store.load().unwrap();
        assert_eq!(snapshot.revision, store.current_revision().unwrap());
        assert_eq!(revision_part(&snapshot.revision, "leaders"), "none");
        assert!(snapshot.document.namespaces.is_empty());
    }

    #[test]
    fn saving_one_namespace_keeps_the_others() {
        let (_dir, store) = store();
        let rev = store
            .save_namespace("leader", json!({"a": 1}), "none")
            .unwrap();
        let rev = store
            .save_namespace("workspace", json!({"profiles": [1]}), &rev)
            .unwrap();
        let doc = store.load().unwrap();
        assert_eq!(doc.revision, rev);
        assert_eq!(doc.document.namespaces["leader"], json!({"a": 1}));
        assert_eq!(
            doc.document.namespaces["workspace"],
            json!({"profiles": [1]})
        );
    }

    #[test]
    fn an_outside_edit_conflicts_only_with_saves_to_that_file() {
        let (dir, store) = store();
        let rev = store
            .save_namespace("leader", json!({"a": 1}), "none")
            .unwrap();
        fs::write(dir.path().join("leaders.toml"), "version = 1\na = 2\n").unwrap();
        let error = store
            .save_namespace("leader", json!({"a": 3}), &rev)
            .unwrap_err();
        assert!(matches!(error, ConfigError::Conflict { .. }));
        assert_eq!(
            store.load().unwrap().document.namespaces["leader"],
            json!({"a": 2})
        );
        let saved = store.save_namespace("settings", json!({"b": 1}), &rev);
        assert!(saved.is_ok());
        assert_ne!(saved.unwrap(), store.current_revision().unwrap());
    }

    #[test]
    fn two_saves_on_one_revision_give_one_success_and_one_conflict() {
        let (_dir, store) = store();
        let rev = store
            .save_namespace("leader", json!({"n": 0}), "none")
            .unwrap();
        let results: Vec<_> = (0..8)
            .map(|i| {
                let store = store.clone();
                let rev = rev.clone();
                std::thread::spawn(move || {
                    store.save_namespace("leader", json!({"n": i + 1}), &rev)
                })
            })
            .collect::<Vec<_>>()
            .into_iter()
            .map(|t| t.join().unwrap())
            .collect();
        assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
        assert!(
            results
                .iter()
                .filter_map(|r| r.as_ref().err())
                .all(|e| matches!(e, ConfigError::Conflict { .. }))
        );
    }

    #[test]
    fn a_broken_file_recovers_its_last_good_copy() {
        let (dir, store) = store();
        let rev = store
            .save_namespace("leader", json!({"v": "good"}), "none")
            .unwrap();
        store
            .save_namespace("settings", json!({"s": 1}), &rev)
            .unwrap();
        fs::write(dir.path().join("leaders.toml"), "v = ").unwrap();
        let snapshot = store.load().unwrap();
        assert!(
            snapshot
                .recovered_from
                .is_some_and(|m| m.contains("leaders.toml"))
        );
        assert_eq!(snapshot.document.namespaces["leader"], json!({"v": "good"}));
        assert_eq!(snapshot.document.namespaces["settings"], json!({"s": 1}));
    }

    #[test]
    fn a_broken_file_is_refused_rather_than_overwritten() {
        let (dir, store) = store();
        let rev = store
            .save_namespace("leader", json!({"v": "good"}), "none")
            .unwrap();
        let path = dir.path().join("leaders.toml");
        let good = fs::read_to_string(&path).unwrap();
        let broken = format!("{good}# Mine\nbroken = = \n");
        let line = good.lines().count() + 2;
        fs::write(&path, &broken).unwrap();

        let snapshot = store.load().unwrap();
        let recovered = snapshot.recovered_from.unwrap();
        assert!(
            recovered.starts_with(&format!(
                "leaders.toml has a mistake on line {line}, column "
            )),
            "{recovered}"
        );
        assert!(!recovered.contains('\n'), "{recovered}");
        assert_eq!(snapshot.document.namespaces["leader"], json!({"v": "good"}));

        // Every way of saving leaves the file, comment and all, as it is.
        let refused = store.save_namespace("leader", json!({"v": "mine"}), &snapshot.revision);
        assert!(
            matches!(&refused, Err(ConfigError::Broken(p)) if p == &recovered),
            "{refused:?}"
        );
        assert!(
            refused
                .unwrap_err()
                .to_string()
                .contains("Fix it in your editor")
        );
        assert!(matches!(
            store.modify_namespace("leader", |_| {}),
            Err(ConfigError::Broken(_))
        ));
        let mut document = ConfigDocument::default();
        document
            .namespaces
            .insert("settings".into(), json!({"s": 1}));
        assert!(matches!(
            store.save(&document, &snapshot.revision),
            Err(ConfigError::Broken(_))
        ));
        assert_eq!(fs::read_to_string(&path).unwrap(), broken);
        assert!(!dir.path().join("settings.toml").exists());

        // Fixed outside Nimble, it saves again.
        fs::write(&path, format!("{good}# Mine\n")).unwrap();
        let rev = with_revision_part(&rev, "leaders", &store.file_revision("leaders").unwrap());
        store
            .save_namespace("leader", json!({"v": "mine"}), &rev)
            .unwrap();
        assert!(fs::read_to_string(&path).unwrap().contains("# Mine"));
    }

    #[test]
    fn a_complaint_points_at_the_value_it_quotes() {
        let text = "#:schema ./leaders.schema.json\nversion = 1\n\n[leaders]\n\n# My main leader\n[leaders.main]\nhelpDelayMs = 2000\nhelpMode = \"delayedx\"\nname = \"Main\" # inline\n\n[leaders.main.trigger]\nholdMs = 300\nkey = \"\"\nmode = \"shortcut\"\n";
        let errors = check_text("leaders", text);
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!((errors[0].line, errors[0].column), (9, 12), "{errors:?}");
        assert!(errors[0].message.contains("delayedx"));
        assert_eq!(quoted("missing field `name`"), None);
        assert_eq!(
            quoted("invalid type: string \"x\", expected u32"),
            Some("x")
        );
        assert_eq!(
            locate(
                "a = 1\n[t]\nb = -5\nc = \"-5\"\n",
                "t",
                "invalid value: integer `-5`"
            ),
            Some((3, 5))
        );
        assert_eq!(
            locate(
                "a = 1\n[t]\nfoo = 1\n",
                "",
                "unknown field `foo`, expected `bar`"
            ),
            Some((3, 1))
        );
    }

    #[test]
    fn unknown_namespaces_and_newer_versions_are_refused() {
        let (dir, store) = store();
        assert!(matches!(
            store.save_namespace("other", json!(1), "none"),
            Err(ConfigError::UnknownNamespace(_))
        ));
        fs::write(dir.path().join("settings.toml"), "version = 99\n").unwrap();
        assert_eq!(store.load().unwrap_err(), ConfigError::NewerVersion(99));
    }

    #[test]
    fn relocating_copies_only_the_missing_files() {
        let (_dir, store) = store();
        let rev = store
            .save_namespace("leader", json!({"a": 1}), "none")
            .unwrap();
        store
            .save_namespace("workspace", json!({"b": 2}), &rev)
            .unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        fs::write(
            elsewhere.path().join("leaders.toml"),
            "version = 1\na = \"theirs\"\n",
        )
        .unwrap();
        let moved = store.relocate(elsewhere.path()).unwrap();
        let doc = moved.load().unwrap().document;
        assert_eq!(doc.namespaces["leader"], json!({"a": "theirs"}));
        assert_eq!(doc.namespaces["workspace"], json!({"b": 2}));
    }

    #[test]
    fn export_then_import_round_trips_every_file_with_its_comments() {
        let (dir, store) = store();
        let rev = store
            .save_namespace("leader", json!({"a": 1}), "none")
            .unwrap();
        store
            .save_namespace("workspace", json!({"b": 2}), &rev)
            .unwrap();
        let commented = "# Mine\nversion = 1\nc = 3\n";
        fs::write(dir.path().join("settings.toml"), commented).unwrap();
        let file = dir.path().join("export.zip");
        store.export(&file).unwrap();
        let (fresh_dir, fresh) = self::store();
        fs::write(fresh_dir.path().join("tiling.toml"), "version = 1\n").unwrap();
        let rev = fresh.current_revision().unwrap();
        fresh.import(&file, &rev).unwrap();
        assert_eq!(
            fresh.load().unwrap().document,
            store.load().unwrap().document
        );
        assert!(!fresh_dir.path().join("tiling.toml").exists());
        assert_eq!(
            fs::read_to_string(fresh_dir.path().join("settings.toml")).unwrap(),
            commented
        );
    }

    #[test]
    fn a_folder_imports_and_a_broken_file_imports_nothing() {
        let (dir, store) = store();
        let source = tempfile::tempdir().unwrap();
        fs::write(source.path().join("leaders.toml"), "version = 1\na = 1\n").unwrap();
        let rev = store.current_revision().unwrap();
        let rev = store.import_folder(source.path(), &rev).unwrap();
        assert_eq!(store.peek().unwrap().namespaces["leader"], json!({"a": 1}));
        fs::write(source.path().join("settings.toml"), "broken = ").unwrap();
        assert!(matches!(
            store.import_folder(source.path(), &rev),
            Err(ConfigError::Invalid(_))
        ));
        assert!(!dir.path().join("settings.toml").exists());
        let empty = tempfile::tempdir().unwrap();
        assert!(store.import_folder(empty.path(), &rev).is_err());
    }

    #[test]
    fn text_problems_name_their_line_and_column() {
        assert!(check_text("leaders", "version = 1\n").is_empty());
        let errors = check_text("leaders", "version = 1\n[leaders.main]\nname = \n");
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].line, 3);
        let errors = check_text("settings", "# top\nversion = 7\n");
        assert_eq!((errors[0].line, errors[0].column), (2, 1));
        assert!(errors[0].message.contains("newer Nimble"));
        assert_eq!(line_column("ab\ncdé", 7), (2, 4));
    }

    #[test]
    fn text_saves_keep_the_text_and_check_its_revision() {
        let (dir, store) = store();
        let (text, rev) = store.read_text("settings").unwrap();
        assert!(text.starts_with("#:schema ./settings.schema.json"));
        assert!(store.save_text("settings", "x = ", &rev).unwrap().is_err());
        assert!(!dir.path().join("settings.toml").exists());
        let mine = "# Mine\nversion = 1\nx = 1\n";
        store.save_text("settings", mine, &rev).unwrap().unwrap();
        assert_eq!(
            fs::read_to_string(dir.path().join("settings.toml")).unwrap(),
            mine
        );
        assert!(matches!(
            store.save_text("settings", mine, &rev),
            Err(ConfigError::Conflict { .. })
        ));
        assert!(store.read_text("nimble").is_err());
    }

    #[test]
    fn text_that_its_feature_cannot_read_is_a_problem() {
        let missing_action = "version = 1\n[leaders.main]\nname = \"Main\"\n[leaders.main.keys]\n\"o b\" = { type = \"action\" }\n";
        let errors = check_text("leaders", missing_action);
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(errors[0].line, 1);
        let (dir, store) = store();
        let (_, rev) = store.read_text("leaders").unwrap();
        assert!(
            store
                .save_text("leaders", missing_action, &rev)
                .unwrap()
                .is_err()
        );
        assert!(!dir.path().join(last_good_name("leaders")).exists());
        let errors = check_text("tiling", "version = 1\ninner = 4\n[desks]\nnamed = 3\n");
        assert_eq!(errors.len(), 1, "{errors:?}");
        // The complaint quotes the value, so it points at it.
        assert_eq!((errors[0].line, errors[0].column), (4, 9), "{errors:?}");
    }

    #[test]
    fn a_broken_file_does_not_stop_peeking_another() {
        let (dir, store) = store();
        fs::write(dir.path().join("tiling.toml"), "version = 1\ninner = 4\n").unwrap();
        fs::write(dir.path().join("leaders.toml"), "broken = ").unwrap();
        assert_eq!(
            store.peek_namespace("tiling").unwrap(),
            Some(json!({"inner": 4}))
        );
        assert_eq!(store.peek_namespace("desks").unwrap(), None);
        assert!(store.peek_namespace("leader").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn importing_without_a_linked_file_keeps_its_link() {
        let (dir, store) = store();
        let dotfiles = tempfile::tempdir().unwrap();
        let real = dotfiles.path().join("workspaces.toml");
        fs::write(&real, "version = 1\nprofiles = []\n").unwrap();
        let link = dir.path().join("workspaces.toml");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let source = tempfile::tempdir().unwrap();
        fs::write(source.path().join("leaders.toml"), "version = 1\n").unwrap();
        let rev = store.current_revision().unwrap();
        store.import_folder(source.path(), &rev).unwrap();
        assert!(
            fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(
            fs::read_to_string(&real).unwrap(),
            new_file("./workspaces.schema.json")
        );
    }

    #[test]
    fn last_good_copies_live_in_the_local_data_folder_not_the_configuration() {
        let dir = tempfile::tempdir().unwrap();
        let local = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(dir.path()).with_local(local.path());
        store
            .save_namespace("leader", json!({"leaders": []}), "none")
            .unwrap();
        assert!(store.last_good("leaders").starts_with(local.path()));
        assert!(store.last_good("leaders").exists());
        assert!(!dir.path().join(last_good_name("leaders")).exists());
        // Each configuration folder has its own, so switching folders keeps them apart.
        let elsewhere = tempfile::tempdir().unwrap();
        let other = ConfigStore::new(elsewhere.path()).with_local(local.path());
        assert_ne!(store.last_good("leaders"), other.last_good("leaders"));
        assert!(other.is_new());
        assert!(!store.is_new());
        // A broken file recovers from it.
        fs::write(store.file("leaders"), "version = ").unwrap();
        assert!(store.load().unwrap().recovered_from.is_some());
    }

    #[test]
    fn revisions_name_every_file() {
        let combined = with_revision_part("", "tiling", "abc");
        assert_eq!(
            combined,
            "leaders=none;benches=none;workspaces=none;tiling=abc;settings=none"
        );
        assert_eq!(revision_part(&combined, "tiling"), "abc");
        assert_eq!(revision_part("none", "tiling"), "none");
    }

    #[test]
    fn the_default_folder_is_dot_config_nimble_in_home() {
        assert_eq!(
            default_folder(Path::new("/home/me")),
            Path::new("/home/me").join(".config").join("nimble")
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_symlinked_folder_is_used_as_given() {
        let home = tempfile::tempdir().unwrap();
        let dotfiles = tempfile::tempdir().unwrap();
        fs::create_dir(home.path().join(".config")).unwrap();
        let linked = default_folder(home.path());
        std::os::unix::fs::symlink(dotfiles.path(), &linked).unwrap();
        let store = ConfigStore::new(&linked);
        store.save_namespace("leader", json!({}), "none").unwrap();
        assert_eq!(store.folder(), linked);
        assert!(
            fs::symlink_metadata(&linked)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert!(dotfiles.path().join("leaders.toml").exists());
        assert!(config_written_as_given(&store));
    }

    #[cfg(unix)]
    fn config_written_as_given(store: &ConfigStore) -> bool {
        last_written(&store.file("leaders")).is_some()
    }

    #[cfg(unix)]
    #[test]
    fn saving_a_symlinked_file_keeps_the_link() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("real.toml");
        fs::write(&target, b"old").unwrap();
        let link = dir.path().join("link.toml");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        write_atomic(&link, b"new").unwrap();
        assert!(
            fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(fs::read(&target).unwrap(), b"new");
    }

    #[test]
    fn the_chosen_folder_is_remembered() {
        let dir = tempfile::tempdir().unwrap();
        let default = dir.path().join("default");
        assert_eq!(read_location(dir.path(), &default), default);
        write_location(dir.path(), Path::new("/somewhere")).unwrap();
        assert_eq!(
            read_location(dir.path(), &default),
            PathBuf::from("/somewhere")
        );
    }
}
