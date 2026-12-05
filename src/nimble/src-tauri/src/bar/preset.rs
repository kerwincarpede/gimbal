//! Bar presets: the read-only Default tuned in the Workspace Bar Studio and the
//! user's own copies. Numbers are stored as whole hundredths so the settings
//! stay `Eq` (tracking, which steps by 0.005 em, in ten-thousandths);
//! `src/bar/preset.ts` turns them back into studio units.
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// The name of the preset that ships with Nimble and cannot be changed.
pub const DEFAULT_NAME: &str = "Default";

/// The longest preset name the settings accept, in characters.
const NAME_LIMIT: usize = 40;

/// Every value the bar draws from. Keys match
/// `docs/design/workspace-bar-studio/settings.json`; see its README for units.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, schemars::JsonSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct Preset {
    /// `glass` or `black`.
    pub theme: String,
    /// `grouped`, `separate` (Single), `tray` or `tabs`.
    pub group: String,
    /// The notch extension: `black`, `glass` or `split`.
    pub sleeve: String,
    /// Glass text: `auto`, `light` or `dark`.
    pub ink: String,
    pub blur: i32,
    pub tint: i32,
    pub sat: i32,
    pub rim: i32,
    pub edge_a: i32,
    pub shadow: i32,
    pub spec: i32,
    pub pblur: i32,
    pub ptint: i32,
    pub cap_h: i32,
    pub cap_r: i32,
    pub gap: i32,
    pub cap_pad: i32,
    pub item_gap: i32,
    pub inset: i32,
    pub edge: i32,
    pub dividers: bool,
    pub panel_r: i32,
    pub flare: i32,
    pub sleeve_r: i32,
    pub sleeve_pad: i32,
    pub cam_pad: i32,
    pub slot: i32,
    pub slot_h: i32,
    pub slot_r: i32,
    /// The current Workspace marker: `pill`, `ring`, `bar` or `dot`.
    pub cur: String,
    pub ext_h: i32,
    pub ext_cam: bool,
    /// `geist`, `inter` or `sf`.
    pub font: String,
    pub size: i32,
    pub weight: i32,
    /// Ten-thousandths of an em, since the studio steps by 0.005.
    pub tracking: i32,
    /// `tabular` or `proportional`.
    pub nums: String,
    /// Multiplies every duration.
    pub speed: i32,
    pub bounce: i32,
    /// Milliseconds between capsules, in hundredths.
    pub stagger: i32,
    /// How a panel opens: `grow` from its capsule or `drop`.
    pub open: String,
    pub sweep: bool,
    pub intro: bool,
    /// Where a rail sits: `centre` or `top`, under the notch.
    pub rail_align: String,
    /// `notch`, `auto` or `left`.
    pub ws_place: String,
    /// Where the capsules sit: `edges` of the display, or `notch`, beside the
    /// Workspaces at the notch.
    pub cap_align: String,
}

/// Room below the capsules for their shadow and ring, in points. Matches
/// `SHADOW_ROOM` in `src/bar/preset.ts`.
pub const SHADOW_ROOM: f64 = 8.0;

/// Points from whole hundredths, clamped to the editor's range for that value
/// in `src/bar/preset.ts`, so the window and the drawing agree.
fn points(hundredths: i32, min: f64, max: f64) -> f64 {
    (f64::from(hundredths) / 100.0).clamp(min, max)
}

impl Preset {
    /// The points a top bar needs for these capsules: their gap from the top,
    /// their height and room for their shadow. Without a camera the notch tab
    /// can be taller than that.
    pub fn capsule_row(&self, notched: bool) -> f64 {
        let capsules = points(self.inset, 0.0, 12.0) + points(self.cap_h, 20.0, 36.0) + SHADOW_ROOM;
        if notched {
            capsules
        } else {
            capsules.max(points(self.ext_h, 24.0, 40.0))
        }
    }
}

/// Whole hundredths of a studio value.
const fn h(whole: i32) -> i32 {
    whole * 100
}

impl Default for Preset {
    /// The studio's Default preset.
    fn default() -> Self {
        Self {
            theme: "glass".into(),
            group: "grouped".into(),
            sleeve: "black".into(),
            ink: "auto".into(),
            blur: h(32),
            tint: 20,
            sat: 145,
            rim: 55,
            edge_a: 22,
            shadow: 70,
            spec: 50,
            pblur: h(40),
            ptint: 20,
            cap_h: h(32),
            cap_r: h(10),
            gap: h(6),
            cap_pad: h(3),
            item_gap: h(3),
            // Clear of the display's top edge.
            inset: h(6),
            // Clear of the dot macOS draws in the top corner while recording.
            edge: h(28),
            dividers: true,
            panel_r: h(16),
            flare: h(10),
            sleeve_r: h(12),
            sleeve_pad: h(7),
            cam_pad: h(8),
            slot: h(26),
            slot_h: h(22),
            slot_r: h(6),
            cur: "pill".into(),
            ext_h: h(32),
            ext_cam: false,
            font: "geist".into(),
            size: h(13),
            weight: h(500),
            tracking: 0,
            nums: "tabular".into(),
            speed: 150,
            bounce: h(1),
            stagger: h(40),
            open: "grow".into(),
            sweep: true,
            intro: true,
            rail_align: "centre".into(),
            ws_place: "notch".into(),
            cap_align: "edges".into(),
        }
    }
}

/// One preset as the settings page lists it. Mirrors `BarPresetEntry` in `src/bar/api.ts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub name: String,
    pub read_only: bool,
    pub values: Preset,
}

/// A change from the Bar page. Exactly one action applies; `select` may join any.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Change {
    /// Makes this preset the active one.
    pub select: Option<String>,
    /// Creates or replaces a user preset.
    pub save: Option<Saved>,
    /// Renames a user preset.
    pub rename: Option<Rename>,
    /// Deletes a user preset.
    pub delete: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Saved {
    pub name: String,
    pub values: Preset,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rename {
    pub from: String,
    pub to: String,
}

/// A user preset name, trimmed; `Default` and blank names are refused.
fn checked_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Name the preset.".into());
    }
    if name.eq_ignore_ascii_case(DEFAULT_NAME) {
        return Err("Default is read-only. Choose another name.".into());
    }
    if name.chars().count() > NAME_LIMIT {
        return Err(format!("Use {NAME_LIMIT} characters or fewer."));
    }
    Ok(name.to_string())
}

/// The active preset's values: a user preset by name, otherwise Default.
pub fn active(selected: &str, presets: &BTreeMap<String, Preset>) -> Preset {
    presets.get(selected).cloned().unwrap_or_default()
}

/// The active name the page shows: a saved user preset, otherwise Default.
pub fn active_name<'a>(selected: &'a str, presets: &BTreeMap<String, Preset>) -> &'a str {
    if presets.contains_key(selected) {
        selected
    } else {
        DEFAULT_NAME
    }
}

/// Default first, then the user presets by name.
pub fn entries(presets: &BTreeMap<String, Preset>) -> Vec<Entry> {
    std::iter::once(Entry {
        name: DEFAULT_NAME.into(),
        read_only: true,
        values: Preset::default(),
    })
    .chain(presets.iter().map(|(name, values)| Entry {
        name: name.clone(),
        read_only: false,
        values: values.clone(),
    }))
    .collect()
}

/// Applies a change to the active name and the user presets.
pub fn apply(
    change: Change,
    selected: &mut String,
    presets: &mut BTreeMap<String, Preset>,
) -> Result<(), String> {
    if let Some(saved) = change.save {
        let name = checked_name(&saved.name)?;
        presets.insert(name, saved.values);
    }
    if let Some(rename) = change.rename {
        let to = checked_name(&rename.to)?;
        if to != rename.from && presets.contains_key(&to) {
            return Err(format!("A preset named {to} already exists."));
        }
        let values = presets
            .remove(&rename.from)
            .ok_or_else(|| format!("There is no preset named {}.", rename.from))?;
        presets.insert(to.clone(), values);
        if *selected == rename.from {
            *selected = to;
        }
    }
    if let Some(name) = change.delete {
        if presets.remove(&name).is_none() {
            return Err(format!("There is no preset named {name}."));
        }
        if *selected == name {
            selected.clear();
        }
    }
    if let Some(name) = change.select {
        *selected = if presets.contains_key(&name) {
            name
        } else {
            String::new()
        };
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Change, DEFAULT_NAME, Preset, Rename, Saved, active, active_name, apply, entries};
    use serde_json::{Value, json};
    use std::collections::BTreeMap;

    fn studio_default() -> Value {
        let text = include_str!("../../../../../docs/design/workspace-bar-studio/settings.json");
        serde_json::from_str::<Value>(text).unwrap()["default"].clone()
    }

    #[test]
    fn the_default_preset_matches_the_studio() {
        let mut studio = studio_default();
        // Nimble keeps the side capsules clear of the dot macOS draws while
        // recording, and adds where the capsules sit.
        studio["edge"] = json!(28);
        studio["inset"] = json!(6);
        studio["capAlign"] = json!("edges");
        let ours = serde_json::to_value(Preset::default()).unwrap();
        let studio = studio.as_object().unwrap();
        let ours = ours.as_object().unwrap();
        assert_eq!(studio.len(), ours.len());
        for (key, value) in studio {
            let stored = &ours[key];
            match value {
                Value::Number(number) => {
                    let scale = if key == "tracking" { 10_000.0 } else { 100.0 };
                    let whole = (number.as_f64().unwrap() * scale).round() as i64;
                    assert_eq!(stored.as_i64(), Some(whole), "{key}");
                }
                other => assert_eq!(stored, other, "{key}"),
            }
        }
    }

    #[test]
    fn the_capsule_row_fits_the_preset() {
        assert_eq!(Preset::default().capsule_row(true), 46.0);
        let tall = Preset {
            cap_h: 3600,
            inset: 1200,
            ..Preset::default()
        };
        assert_eq!(tall.capsule_row(true), 56.0);
        // Without a camera, a tall notch tab sets the row.
        let tab = Preset {
            ext_h: 4000,
            cap_h: 2000,
            inset: 0,
            ..Preset::default()
        };
        assert_eq!(tab.capsule_row(false), 40.0);
        assert_eq!(tab.capsule_row(true), 28.0);
        // Values outside the editor's ranges are clamped as the bar draws them.
        let typed = Preset {
            cap_h: 28,
            inset: 5000,
            ..Preset::default()
        };
        assert_eq!(typed.capsule_row(true), 12.0 + 20.0 + 8.0);
    }

    #[test]
    fn a_partial_preset_fills_from_default() {
        let parsed: Preset =
            serde_json::from_value(json!({"theme": "black", "capH": 2800})).unwrap();
        assert_eq!(parsed.theme, "black");
        assert_eq!(parsed.cap_h, 2800);
        assert_eq!(parsed.ws_place, Preset::default().ws_place);
    }

    #[test]
    fn default_is_read_only_and_listed_first() {
        let mut presets = BTreeMap::new();
        let mut selected = String::new();
        let saved = |name: &str| Change {
            save: Some(Saved {
                name: name.into(),
                values: Preset::default(),
            }),
            ..Change::default()
        };
        assert!(apply(saved("default"), &mut selected, &mut presets).is_err());
        assert!(apply(saved("  "), &mut selected, &mut presets).is_err());
        apply(saved(" Mine "), &mut selected, &mut presets).unwrap();
        let listed = entries(&presets);
        assert_eq!(listed[0].name, DEFAULT_NAME);
        assert!(listed[0].read_only);
        assert_eq!(listed[1].name, "Mine");
        assert!(!listed[1].read_only);
    }

    #[test]
    fn presets_can_be_selected_renamed_and_deleted() {
        let mut presets = BTreeMap::new();
        let mut selected = String::new();
        let black = Preset {
            theme: "black".into(),
            ..Preset::default()
        };
        apply(
            Change {
                save: Some(Saved {
                    name: "Night".into(),
                    values: black.clone(),
                }),
                select: Some("Night".into()),
                ..Change::default()
            },
            &mut selected,
            &mut presets,
        )
        .unwrap();
        assert_eq!(active(&selected, &presets), black);
        assert_eq!(active_name(&selected, &presets), "Night");

        apply(
            Change {
                rename: Some(Rename {
                    from: "Night".into(),
                    to: "Dark".into(),
                }),
                ..Change::default()
            },
            &mut selected,
            &mut presets,
        )
        .unwrap();
        assert_eq!(selected, "Dark");
        assert_eq!(active(&selected, &presets).theme, "black");

        apply(
            Change {
                delete: Some("Dark".into()),
                ..Change::default()
            },
            &mut selected,
            &mut presets,
        )
        .unwrap();
        assert!(selected.is_empty());
        assert_eq!(active(&selected, &presets), Preset::default());
        assert_eq!(active_name(&selected, &presets), DEFAULT_NAME);
    }

    #[test]
    fn renaming_onto_another_preset_or_selecting_a_missing_one_is_safe() {
        let mut presets = BTreeMap::from([
            ("A".to_string(), Preset::default()),
            ("B".to_string(), Preset::default()),
        ]);
        let mut selected = "A".to_string();
        let onto = Change {
            rename: Some(Rename {
                from: "A".into(),
                to: "B".into(),
            }),
            ..Change::default()
        };
        assert!(apply(onto, &mut selected, &mut presets).is_err());
        let missing = Change {
            select: Some("Gone".into()),
            ..Change::default()
        };
        apply(missing, &mut selected, &mut presets).unwrap();
        assert!(selected.is_empty());
        let unknown = Change {
            delete: Some("Gone".into()),
            ..Change::default()
        };
        assert!(apply(unknown, &mut selected, &mut presets).is_err());
    }
}
