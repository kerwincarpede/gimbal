use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::config::{ConfigError, ConfigStore};
use super::settings::SETTINGS;

pub const KNOWN_DISPLAYS: &str = "knownDisplays";

const MAX_TEXT: usize = 512;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct KnownDisplay {
    pub id: String,
    pub name: String,
}

#[derive(Default)]
pub struct Noted {
    folder: Option<PathBuf>,
    names: BTreeMap<String, String>,
}

fn usable(text: &str) -> Option<&str> {
    let text = text.trim();
    (!text.is_empty() && text.chars().count() <= MAX_TEXT && !text.chars().any(char::is_control))
        .then_some(text)
}

fn connected(displays: &Value) -> Vec<(String, String)> {
    displays
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|display| {
            let id = usable(display["id"].as_str()?)?;
            let name = usable(display["name"].as_str()?)?;
            Some((id.to_owned(), name.to_owned()))
        })
        .collect()
}

fn names_in(settings: Option<&Value>) -> BTreeMap<String, String> {
    settings
        .and_then(|settings| settings.get(KNOWN_DISPLAYS))
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter_map(|(id, name)| Some((id.clone(), name.as_str()?.to_owned())))
        .collect()
}

fn saved(store: &ConfigStore) -> Result<BTreeMap<String, String>, ConfigError> {
    Ok(names_in(store.read_namespace(SETTINGS)?.as_ref()))
}

fn missing(names: &BTreeMap<String, String>, wanted: &[(String, String)], replace: bool) -> bool {
    wanted.iter().any(|(id, name)| match names.get(id) {
        Some(old) => replace && old != name,
        None => true,
    })
}

fn write(
    store: &ConfigStore,
    change: impl FnOnce(&mut BTreeMap<String, String>),
) -> Result<BTreeMap<String, String>, ConfigError> {
    let mut result = BTreeMap::new();
    store.modify_namespace(SETTINGS, |current| {
        let mut settings = match current.take() {
            Some(Value::Object(fields)) => fields,
            _ => Map::new(),
        };
        let mut names = names_in(Some(&Value::Object(settings.clone())));
        change(&mut names);
        if names.is_empty() {
            settings.remove(KNOWN_DISPLAYS);
        } else {
            settings.insert(KNOWN_DISPLAYS.into(), json!(names));
        }
        result = names;
        *current = Some(Value::Object(settings));
    })?;
    Ok(result)
}

impl Noted {
    fn fresh(&self, store: &ConfigStore) -> bool {
        self.folder.as_deref() == Some(store.folder())
    }

    fn keep(&mut self, store: &ConfigStore, names: BTreeMap<String, String>) {
        self.folder = Some(store.folder().to_path_buf());
        self.names = names;
    }

    fn merge(
        &mut self,
        store: &ConfigStore,
        wanted: Vec<(String, String)>,
        replace: bool,
    ) -> Result<bool, ConfigError> {
        if wanted.is_empty() || (self.fresh(store) && !missing(&self.names, &wanted, replace)) {
            return Ok(false);
        }
        let names = saved(store)?;
        if !missing(&names, &wanted, replace) {
            self.keep(store, names);
            return Ok(false);
        }
        let names = write(store, |names| {
            for (id, name) in wanted {
                if replace || !names.contains_key(&id) {
                    names.insert(id, name);
                }
            }
        })?;
        self.keep(store, names);
        Ok(true)
    }

    pub fn note(&mut self, store: &ConfigStore, displays: &Value) -> Result<bool, ConfigError> {
        self.merge(store, connected(displays), true)
    }

    pub fn adopt(
        &mut self,
        store: &ConfigStore,
        earlier: &[KnownDisplay],
    ) -> Result<bool, ConfigError> {
        let wanted = earlier
            .iter()
            .filter_map(|display| {
                Some((
                    usable(&display.id)?.to_owned(),
                    usable(&display.name)?.to_owned(),
                ))
            })
            .collect();
        self.merge(store, wanted, false)
    }

    pub fn forget(&mut self, store: &ConfigStore, id: &str) -> Result<bool, ConfigError> {
        let names = saved(store)?;
        if !names.contains_key(id) {
            self.keep(store, names);
            return Ok(false);
        }
        let names = write(store, |names| {
            names.remove(id);
        })?;
        self.keep(store, names);
        Ok(true)
    }

    pub fn list(store: &ConfigStore) -> Vec<KnownDisplay> {
        let mut known: Vec<KnownDisplay> = saved(store)
            .unwrap_or_default()
            .into_iter()
            .map(|(id, name)| KnownDisplay { id, name })
            .collect();
        known.sort_by(|a, b| {
            a.name
                .to_lowercase()
                .cmp(&b.name.to_lowercase())
                .then_with(|| a.id.cmp(&b.id))
        });
        known
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn displays(pairs: &[(&str, &str)]) -> Value {
        json!(
            pairs
                .iter()
                .map(|(id, name)| json!({"id": id, "name": name}))
                .collect::<Vec<_>>()
        )
    }

    fn file(store: &ConfigStore) -> String {
        std::fs::read_to_string(store.folder().join("settings.toml")).unwrap_or_default()
    }

    #[test]
    fn connected_names_are_saved_by_id_only_when_new_or_changed() {
        let dir = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(dir.path());
        super::super::settings::save(&store, "textScale", json!(110)).unwrap();
        let mut noted = Noted::default();
        assert!(
            noted
                .note(&store, &displays(&[("1", "Built-in"), ("H1", "HISENSE")]))
                .unwrap()
        );
        let first = file(&store);
        assert!(first.contains("textScale = 110"), "{first}");
        assert!(first.contains("HISENSE"), "{first}");
        assert!(
            !noted
                .note(&store, &displays(&[("H1", "HISENSE"), ("1", "Built-in")]))
                .unwrap()
        );
        assert!(!noted.note(&store, &displays(&[("H1", "HISENSE")])).unwrap());
        assert!(
            !noted
                .note(&store, &json!([{"id": "", "name": "x"}]))
                .unwrap()
        );
        assert!(!noted.note(&store, &json!(null)).unwrap());
        assert!(
            noted
                .note(&store, &displays(&[("H1", "HISENSE 55")]))
                .unwrap()
        );
        assert_eq!(
            Noted::list(&store),
            [
                KnownDisplay {
                    id: "1".into(),
                    name: "Built-in".into()
                },
                KnownDisplay {
                    id: "H1".into(),
                    name: "HISENSE 55".into()
                },
            ]
        );
        assert_eq!(
            super::super::settings::resolve(&store, "textScale"),
            Some(json!(110))
        );
    }

    #[test]
    fn earlier_names_fill_gaps_without_replacing_saved_ones() {
        let dir = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(dir.path());
        let mut noted = Noted::default();
        noted.note(&store, &displays(&[("H1", "HISENSE")])).unwrap();
        let earlier = [
            KnownDisplay {
                id: "H1".into(),
                name: "Old name".into(),
            },
            KnownDisplay {
                id: "LG".into(),
                name: "LG UltraFine".into(),
            },
            KnownDisplay {
                id: "bad".into(),
                name: "line\nbreak".into(),
            },
        ];
        assert!(noted.adopt(&store, &earlier).unwrap());
        assert!(!noted.adopt(&store, &earlier).unwrap());
        assert_eq!(
            Noted::list(&store)
                .into_iter()
                .map(|d| (d.id, d.name))
                .collect::<Vec<_>>(),
            [
                ("H1".to_owned(), "HISENSE".to_owned()),
                ("LG".to_owned(), "LG UltraFine".to_owned())
            ]
        );
    }

    #[test]
    fn forgetting_removes_one_name_and_the_key_once_empty() {
        let dir = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(dir.path());
        let mut noted = Noted::default();
        noted
            .note(&store, &displays(&[("1", "Built-in"), ("H1", "HISENSE")]))
            .unwrap();
        assert!(noted.forget(&store, "H1").unwrap());
        assert!(!noted.forget(&store, "H1").unwrap());
        assert_eq!(Noted::list(&store).len(), 1);
        assert!(
            noted.note(&store, &displays(&[("H1", "HISENSE")])).unwrap(),
            "a forgotten display that connects again is saved again"
        );
        noted.forget(&store, "H1").unwrap();
        noted.forget(&store, "1").unwrap();
        assert!(!file(&store).contains(KNOWN_DISPLAYS), "{}", file(&store));
        assert!(Noted::list(&store).is_empty());
    }

    #[test]
    fn a_new_configuration_folder_saves_the_names_again() {
        let first = tempfile::tempdir().unwrap();
        let second = tempfile::tempdir().unwrap();
        let mut noted = Noted::default();
        let one = ConfigStore::new(first.path());
        noted.note(&one, &displays(&[("H1", "HISENSE")])).unwrap();
        let two = ConfigStore::new(second.path());
        assert!(noted.note(&two, &displays(&[("H1", "HISENSE")])).unwrap());
        assert_eq!(Noted::list(&two).len(), 1);
    }
}
