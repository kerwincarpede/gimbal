//! Maps public TOML spellings onto the existing runtime vocabulary.

use std::collections::BTreeSet;

use toml::{Table, Value};

use super::config::{ConfigError, LEGACY_BENCHES};

const HOOK: (&str, &str) = ("workspaceChanged", "deskChanged");
const DISPLAYS: (&str, &str) = ("workspaceDisplays", "deskDisplays");
const LANDING: (&str, &str) = ("landingWorkspace", "landingDesk");
const SLOT: (&str, &str) = ("workspace", "desk");

/// Treat the two spellings as one field on read. Each visit is scoped to
/// its declaring table, so a Bench ID, workspace name or unknown setting
/// that happens to match a spelling is never rewritten.
pub(super) fn read_aliases(name: &str, root: &mut Table) -> Result<(), ConfigError> {
    visit(name, root, None, |table, _, (canonical, legacy)| {
        if let Some(value) = table.remove(canonical) {
            if table.contains_key(legacy) {
                return Err(ConfigError::Invalid(format!(
                    "Use only one of `{canonical}` and `{legacy}` in {name}.toml."
                )));
            }
            table.insert(legacy.into(), value);
        }
        Ok(())
    })
}

/// Keep existing spellings and default unmarked files to the legacy format.
pub(super) fn file_spelling(name: &str, root: &mut Table, before: Option<&Table>) {
    let legacy_file = match name {
        LEGACY_BENCHES => true,
        "tiling" => before.is_some_and(legacy_tiling),
        "computers" => before.is_some_and(legacy_computers),
        _ => false,
    };
    let keep_desks = before.map_or(legacy_file, |old| {
        old.contains_key("desks") || (!old.contains_key("workspaces") && legacy_file)
    });
    if name == "tiling"
        && !keep_desks
        && let Some(value) = root.remove("desks")
    {
        root.insert("workspaces".into(), value);
    }
    let _: Result<(), std::convert::Infallible> =
        visit(name, root, before, |table, old, (canonical, legacy)| {
            let keep_legacy = old.map_or(legacy_file, |old| {
                old.contains_key(legacy) || (!old.contains_key(canonical) && legacy_file)
            });
            if !keep_legacy && let Some(value) = table.remove(legacy) {
                table.insert(canonical.into(), value);
            }
            Ok(())
        });
}

fn legacy_tiling(before: &Table) -> bool {
    let hooks = table(Some(before), "hooks");
    let shortcuts = table(Some(before), "shortcuts");
    let uses = |prefix| {
        ["direct", "service"]
            .into_iter()
            .filter_map(|kind| table(shortcuts, kind))
            .flat_map(|keys| keys.values())
            .filter_map(Value::as_str)
            .filter_map(|binding| binding.split_whitespace().next())
            .any(|verb| {
                verb.starts_with(prefix) && crate::tiling::actions::desk_verb(verb).is_some()
            })
    };
    let legacy = before.contains_key("desks")
        || hooks.is_some_and(|hooks| hooks.contains_key(HOOK.1))
        || uses("desk-");
    let canonical = before.contains_key("workspaces")
        || hooks.is_some_and(|hooks| hooks.contains_key(HOOK.0))
        || uses("workspace-");
    legacy || !canonical
}

fn legacy_computers(before: &Table) -> bool {
    let uses = |name: &str| {
        before
            .values()
            .filter_map(Value::as_table)
            .any(|entry| entry.contains_key(name))
    };
    uses(DISPLAYS.1) || !uses(DISPLAYS.0)
}

fn table<'a>(parent: Option<&'a Table>, key: &str) -> Option<&'a Table> {
    parent?.get(key)?.as_table()
}

fn entries<'a>(
    current: &'a mut Table,
    before: Option<&'a Table>,
    field: &str,
    same: fn(&Table, &Table) -> bool,
) -> impl Iterator<Item = (&'a mut Table, Option<&'a Table>)> {
    let old = before.and_then(|t| t.get(field)).and_then(Value::as_array);
    current
        .get_mut(field)
        .and_then(Value::as_array_mut)
        .into_iter()
        .flatten()
        .filter_map(Value::as_table_mut)
        .map(move |entry| {
            let previous = old
                .into_iter()
                .flatten()
                .filter_map(Value::as_table)
                .find(|old| same(entry, old));
            (entry, previous)
        })
}

fn same_id(entry: &Table, other: &Table) -> bool {
    entry
        .get("id")
        .is_some_and(|id| other.get("id") == Some(id))
}

/// The display set, together with the platform, identifies a saved layout.
pub(super) fn display_set(value: &Value) -> Option<BTreeSet<&str>> {
    value.as_array()?.iter().map(Value::as_str).collect()
}

fn same_layout(entry: &Table, other: &Table) -> bool {
    let topology = entry.get("displays").and_then(display_set);
    entry.get("platform") == other.get("platform")
        && topology.is_some()
        && topology == other.get("displays").and_then(display_set)
}

fn visit<E>(
    name: &str,
    root: &mut Table,
    before: Option<&Table>,
    mut alias: impl FnMut(&mut Table, Option<&Table>, (&str, &str)) -> Result<(), E>,
) -> Result<(), E> {
    match name {
        "tiling" => {
            if let Some(hooks) = root.get_mut("hooks").and_then(Value::as_table_mut) {
                alias(hooks, table(before, "hooks"), HOOK)?;
            }
        }
        "computers" => {
            for (computer, settings) in root {
                if let Some(settings) = settings.as_table_mut() {
                    alias(settings, table(before, computer), DISPLAYS)?;
                }
            }
        }
        "benches" | LEGACY_BENCHES => {
            for (profile, old_profile) in entries(root, before, "profiles", same_id) {
                alias(profile, old_profile, LANDING)?;
                for (layout, old_layout) in entries(profile, old_profile, "layouts", same_layout) {
                    for (slot, old_slot) in entries(layout, old_layout, "placements", same_id) {
                        alias(slot, old_slot, SLOT)?;
                    }
                }
            }
        }
        _ => {}
    }
    Ok(())
}
