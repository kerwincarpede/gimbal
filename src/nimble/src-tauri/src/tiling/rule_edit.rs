use serde::Deserialize;
use serde_json::{Value, json};

use super::rules::{AppPlacementRule, AppRule, TilingConfig};

pub const MAX_IDS: usize = 16;
const MAX_TEXT: usize = 512;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleChange {
    #[serde(default)]
    pub label: Option<String>,
    pub apps: Vec<AppRule>,
    pub rule: AppPlacementRule,
    #[serde(default)]
    pub remove: Vec<AppRule>,
}

fn checked_text(value: &str) -> Result<(), String> {
    if value.chars().count() > MAX_TEXT || value.chars().any(char::is_control) {
        return Err(format!(
            "Use at most {MAX_TEXT} characters without control characters for an app ID or name."
        ));
    }
    Ok(())
}

fn identity(rule: &AppRule) -> AppRule {
    let trim = |value: &Option<String>| value.as_deref().map(|value| value.trim().to_owned());
    AppRule {
        platform: rule.platform,
        bundle_id: trim(&rule.bundle_id),
        app_name: trim(&rule.app_name),
        exe: trim(&rule.exe),
        aumid: trim(&rule.aumid),
        desktop_id: trim(&rule.desktop_id),
        wm_class: trim(&rule.wm_class),
        label: None,
    }
}

fn same_identity(left: &AppRule, right: &AppRule) -> bool {
    let (left, right) = (identity(left), identity(right));
    let exact = |a: &Option<String>, b: &Option<String>| a == b;
    let folded = |a: &Option<String>, b: &Option<String>| match (a, b) {
        (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
        (None, None) => true,
        _ => false,
    };
    left.effective_platform().is_some()
        && left.effective_platform() == right.effective_platform()
        && exact(&left.bundle_id, &right.bundle_id)
        && folded(&left.app_name, &right.app_name)
        && folded(&left.exe, &right.exe)
        && exact(&left.aumid, &right.aumid)
        && exact(&left.desktop_id, &right.desktop_id)
        && exact(&left.wm_class, &right.wm_class)
}

struct Checked {
    label: Option<String>,
    apps: Vec<AppRule>,
    remove: Vec<AppRule>,
}

impl RuleChange {
    fn checked(&self) -> Result<Checked, String> {
        if self.apps.is_empty() && self.remove.is_empty() {
            return Err("Choose an app for the rule.".into());
        }
        if self.apps.len() + self.remove.len() > MAX_IDS {
            return Err(format!("One app's rule can cover at most {MAX_IDS} IDs."));
        }
        let label = match self.label.as_deref().map(str::trim) {
            Some("") | None => None,
            Some(label) => {
                checked_text(label)?;
                Some(label.to_owned())
            }
        };
        let check = |rules: &[AppRule]| {
            rules
                .iter()
                .map(|rule| {
                    let rule = identity(rule);
                    rule.validate()?;
                    for value in [
                        &rule.bundle_id,
                        &rule.app_name,
                        &rule.exe,
                        &rule.aumid,
                        &rule.desktop_id,
                        &rule.wm_class,
                    ]
                    .into_iter()
                    .flatten()
                    {
                        checked_text(value)?;
                    }
                    Ok(rule)
                })
                .collect::<Result<Vec<_>, String>>()
        };
        Ok(Checked {
            label,
            apps: check(&self.apps)?,
            remove: check(&self.remove)?,
        })
    }

    pub fn apply(&self, namespace: Option<Value>) -> Result<Value, String> {
        let Checked {
            label,
            apps,
            remove,
        } = self.checked()?;
        let mut namespace = namespace.unwrap_or_else(|| json!({}));
        let fields = namespace
            .as_object_mut()
            .ok_or("The tiling settings are not a table.")?;
        let target = match self.rule {
            AppPlacementRule::UseWorkspaceLayout => None,
            AppPlacementRule::FloatOnWorkspace => Some("float"),
            AppPlacementRule::ExcludeFromManagement => Some("exclude"),
        };
        let mut kept = vec![false; apps.len()];
        for table in ["float", "exclude"] {
            let Some(list) = fields.get_mut(table) else {
                continue;
            };
            let list = list
                .as_array_mut()
                .ok_or_else(|| format!("[[{table}]] in tiling.toml is not a list of rules."))?;
            list.retain_mut(|entry| {
                let Ok(rule) = serde_json::from_value::<AppRule>(entry.clone()) else {
                    return true;
                };
                if remove.iter().any(|gone| same_identity(gone, &rule)) {
                    return false;
                }
                let Some(index) = apps.iter().position(|app| same_identity(app, &rule)) else {
                    return true;
                };
                if Some(table) != target || kept[index] {
                    return false;
                }
                kept[index] = true;
                if let (Some(label), Some(entry)) = (&label, entry.as_object_mut()) {
                    entry.insert("label".into(), json!(label));
                }
                true
            });
            if list.is_empty() {
                fields.remove(table);
            }
        }
        if let Some(table) = target {
            let added: Vec<Value> = apps
                .iter()
                .zip(&kept)
                .filter(|(_, kept)| !**kept)
                .map(|(app, _)| {
                    json!(AppRule {
                        label: label.clone(),
                        ..app.clone()
                    })
                })
                .collect();
            if !added.is_empty() {
                fields
                    .entry(table)
                    .or_insert_with(|| json!([]))
                    .as_array_mut()
                    .expect("the table was checked or just made")
                    .extend(added);
            }
        }
        TilingConfig::from_namespace(Some(&namespace)).map_err(|error| {
            format!("{error} Fix tiling.toml in your editor, then change the rule.")
        })?;
        Ok(namespace)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::action::Platform;

    fn bundle(id: &str) -> AppRule {
        AppRule {
            bundle_id: Some(id.into()),
            ..AppRule::default()
        }
    }

    fn change(label: &str, apps: Vec<AppRule>, rule: AppPlacementRule) -> RuleChange {
        RuleChange {
            label: Some(label.into()),
            apps,
            rule,
            remove: Vec::new(),
        }
    }

    use AppPlacementRule::{ExcludeFromManagement, FloatOnWorkspace, UseWorkspaceLayout};

    #[test]
    fn adds_both_ids_of_one_app_under_one_label() {
        let grabit = change(
            "Grab-it",
            vec![bundle("com.grabit.app"), bundle("com.grabit.helper")],
            ExcludeFromManagement,
        );
        let saved = grabit.apply(None).unwrap();
        assert_eq!(
            saved,
            json!({"exclude": [
                {"bundleId": "com.grabit.app", "label": "Grab-it"},
                {"bundleId": "com.grabit.helper", "label": "Grab-it"},
            ]})
        );
        let config = TilingConfig::from_namespace(Some(&saved)).unwrap();
        assert!(config.excludes_macos(Some("com.grabit.helper"), "Grab-it Helper"));
        assert!(!config.excludes_macos(Some("com.other"), "Grab-it"));
    }

    #[test]
    fn moving_a_float_to_exclude_keeps_other_rules_and_fields_in_place() {
        let before = json!({
            "inner": 6,
            "float": [
                {"bundleId": "com.apple.systempreferences"},
                {"bundleId": "com.jetbrains.rider", "label": "Rider"},
                {"appName": "Calculator"},
            ],
            "exclude": [{"bundleId": "com.bentobox.app"}],
        });
        let saved = change(
            "Rider",
            vec![bundle("com.jetbrains.rider")],
            ExcludeFromManagement,
        )
        .apply(Some(before))
        .unwrap();
        assert_eq!(
            saved,
            json!({
                "inner": 6,
                "float": [
                    {"bundleId": "com.apple.systempreferences"},
                    {"appName": "Calculator"},
                ],
                "exclude": [
                    {"bundleId": "com.bentobox.app"},
                    {"bundleId": "com.jetbrains.rider", "label": "Rider"},
                ],
            })
        );
    }

    #[test]
    fn use_workspace_layout_removes_the_rule_and_an_empty_table() {
        let before = json!({"float": [{"bundleId": " com.jetbrains.rider "}, {"bundleId": "com.jetbrains.rider"}]});
        let saved = change(
            "Rider",
            vec![bundle("com.jetbrains.rider")],
            UseWorkspaceLayout,
        )
        .apply(Some(before))
        .unwrap();
        assert_eq!(saved, json!({}));
    }

    #[test]
    fn a_rule_that_already_exists_is_kept_once_and_relabelled() {
        let before = json!({"float": [
            {"bundleId": "com.jetbrains.rider", "platform": "macos"},
            {"bundleId": "com.jetbrains.rider"},
        ]});
        let saved = change(
            "Rider",
            vec![bundle("com.jetbrains.rider")],
            FloatOnWorkspace,
        )
        .apply(Some(before))
        .unwrap();
        assert_eq!(
            saved,
            json!({"float": [{"bundleId": "com.jetbrains.rider", "platform": "macos", "label": "Rider"}]})
        );
    }

    #[test]
    fn removes_one_id_of_an_app_and_leaves_other_platforms_alone() {
        let before = json!({"exclude": [
            {"bundleId": "com.grabit.app", "label": "Grab-it"},
            {"bundleId": "com.grabit.helper", "label": "Grab-it"},
            {"exe": "grabit.exe", "label": "Grab-it"},
        ]});
        let saved = RuleChange {
            label: Some("Grab-it".into()),
            apps: vec![bundle("com.grabit.app")],
            rule: ExcludeFromManagement,
            remove: vec![bundle("com.grabit.helper")],
        }
        .apply(Some(before))
        .unwrap();
        assert_eq!(
            saved,
            json!({"exclude": [
                {"bundleId": "com.grabit.app", "label": "Grab-it"},
                {"exe": "grabit.exe", "label": "Grab-it"},
            ]})
        );
    }

    #[test]
    fn matches_names_and_executables_without_regard_to_case() {
        let before = json!({"float": [{"appName": "calculator"}], "exclude": [{"exe": "C:\\Tools\\GRAB.EXE"}]});
        let name = AppRule {
            app_name: Some("Calculator".into()),
            ..AppRule::default()
        };
        let exe = AppRule {
            exe: Some("c:\\tools\\grab.exe".into()),
            ..AppRule::default()
        };
        let saved = change("Calculator", vec![name], UseWorkspaceLayout)
            .apply(Some(before))
            .unwrap();
        let saved = change("Grab", vec![exe], UseWorkspaceLayout)
            .apply(Some(saved))
            .unwrap();
        assert_eq!(saved, json!({}));
    }

    #[test]
    fn keeps_rules_it_cannot_read_and_rules_for_other_apps() {
        let before = json!({"exclude": [{"bundleId": ""}, {"bundleId": "a", "exe": "b.exe"}, {"wmClass": "Rider"}]});
        let saved = change(
            "Rider",
            vec![bundle("com.jetbrains.rider")],
            UseWorkspaceLayout,
        )
        .apply(Some(before.clone()))
        .unwrap();
        assert_eq!(saved, before);
    }

    #[test]
    fn refuses_bad_requests() {
        let refuse = |change: RuleChange| change.apply(None).unwrap_err();
        assert_eq!(
            refuse(change("A", vec![], FloatOnWorkspace)),
            "Choose an app for the rule."
        );
        assert_eq!(
            refuse(change("A", vec![bundle("  ")], FloatOnWorkspace)),
            "An app rule identity cannot be empty."
        );
        let mixed = AppRule {
            bundle_id: Some("a".into()),
            exe: Some("a.exe".into()),
            ..AppRule::default()
        };
        assert_eq!(
            refuse(change("A", vec![mixed], FloatOnWorkspace)),
            "Each app rule must match a single platform."
        );
        let wrong = AppRule {
            platform: Some(Platform::Windows),
            ..bundle("a")
        };
        assert!(refuse(change("A", vec![wrong], FloatOnWorkspace)).contains("declared platform"));
        assert!(refuse(change("A", vec![bundle("a\nb")], FloatOnWorkspace)).contains("control"));
        assert!(refuse(change("A\u{7}", vec![bundle("a")], FloatOnWorkspace)).contains("control"));
        let many = (0..=MAX_IDS).map(|i| bundle(&format!("app.{i}"))).collect();
        assert!(refuse(change("A", many, FloatOnWorkspace)).contains("at most"));
        assert!(
            refuse(change(
                "A",
                vec![bundle(&"a".repeat(MAX_TEXT + 1))],
                FloatOnWorkspace
            ))
            .contains("512")
        );
    }

    #[test]
    fn refuses_to_write_settings_it_cannot_read() {
        let error = change("A", vec![bundle("a")], FloatOnWorkspace)
            .apply(Some(json!({"inner": "wide"})))
            .unwrap_err();
        assert!(error.contains("in your editor"), "{error}");
        let error = change("A", vec![bundle("a")], FloatOnWorkspace)
            .apply(Some(json!({"float": {"bundleId": "a"}})))
            .unwrap_err();
        assert_eq!(error, "[[float]] in tiling.toml is not a list of rules.");
        let error = change("A", vec![bundle("a")], FloatOnWorkspace)
            .apply(Some(json!(3)))
            .unwrap_err();
        assert_eq!(error, "The tiling settings are not a table.");
    }

    #[test]
    fn an_empty_label_is_not_written() {
        let saved = RuleChange {
            label: Some("  ".into()),
            ..change("", vec![bundle("a")], FloatOnWorkspace)
        }
        .apply(None)
        .unwrap();
        assert_eq!(saved, json!({"float": [{"bundleId": "a"}]}));
    }
}
