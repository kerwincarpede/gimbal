//! Installation-local opt-in; never read from or exported with configuration.

use std::path::Path;

const FILE: &str = "resume-window-management-at-login.json";

pub(super) fn read(folder: &Path) -> bool {
    std::fs::read(folder.join(FILE))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<bool>(&bytes).ok())
        .unwrap_or(false)
}

pub(super) fn save(folder: &Path, enabled: bool) -> Result<bool, String> {
    let bytes = serde_json::to_vec(&enabled).map_err(|error| error.to_string())?;
    crate::runtime::config::write_atomic(&folder.join(FILE), &bytes)
        .map_err(|error| error.to_string())?;
    Ok(enabled)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_off_and_round_trips_without_a_computer_name() {
        let folder = tempfile::tempdir().unwrap();
        assert!(!read(folder.path()));
        assert!(save(folder.path(), true).unwrap());
        assert!(read(folder.path()));
        assert!(!save(folder.path(), false).unwrap());
        assert!(!read(folder.path()));
        assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 1);
    }

    #[test]
    fn installations_remain_independent_and_shared_configuration_is_untouched() {
        let folder = tempfile::tempdir().unwrap();
        let shared = folder.path().join("configuration");
        let first = folder.path().join("first-installation");
        let second = folder.path().join("second-installation");
        std::fs::create_dir(&shared).unwrap();
        std::fs::write(shared.join("settings.toml"), "# shared settings\n").unwrap();
        save(&first, true).unwrap();
        assert!(read(&first));
        assert!(!read(&second));
        assert_eq!(
            std::fs::read_to_string(shared.join("settings.toml")).unwrap(),
            "# shared settings\n"
        );
        assert!(!shared.join("computers.toml").exists());
    }

    #[test]
    fn unreadable_or_malformed_preferences_never_enable_management() {
        let folder = tempfile::tempdir().unwrap();
        for invalid in ["", "{", "\"true\"", "1", "null"] {
            std::fs::write(folder.path().join(FILE), invalid).unwrap();
            assert!(!read(folder.path()), "{invalid}");
        }
        std::fs::remove_file(folder.path().join(FILE)).unwrap();
        std::fs::create_dir(folder.path().join(FILE)).unwrap();
        assert!(!read(folder.path()));
        assert!(save(folder.path(), true).is_err());
    }
}
