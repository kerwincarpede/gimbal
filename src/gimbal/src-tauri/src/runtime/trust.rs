//! Which commands the user has trusted to run.
//!
//! Trust is kept in the app's own data folder, outside the configuration
//! folder, keyed by each command's fingerprint. Imported or hand-edited
//! configuration therefore can never mark a command trusted, and editing a
//! command withdraws its trust. The executor checks this store itself; the
//! page cannot skip it.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use super::action::CommandSpec;
use super::config::{ConfigError, write_atomic};

/// The trust file's name in the app data folder.
pub const TRUST_FILE: &str = "trusted-commands.json";

/// The fingerprints of trusted commands.
#[derive(Debug, Default, Clone)]
pub struct TrustStore {
    path: Option<PathBuf>,
    trusted: BTreeSet<String>,
}

impl TrustStore {
    /// Loads the trust file from `folder`. A missing or broken file trusts
    /// nothing.
    pub fn load(folder: &Path) -> Self {
        let path = folder.join(TRUST_FILE);
        let trusted = fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Self {
            path: Some(path),
            trusted,
        }
    }

    /// Whether `command`, exactly as it is now, was trusted.
    pub fn is_trusted(&self, command: &CommandSpec) -> bool {
        self.trusted.contains(&command.fingerprint())
    }

    /// Trusts or stops trusting `command` and saves the change.
    pub fn set(&mut self, command: &CommandSpec, trusted: bool) -> Result<(), ConfigError> {
        let fingerprint = command.fingerprint();
        if trusted {
            self.trusted.insert(fingerprint);
        } else {
            self.trusted.remove(&fingerprint);
        }
        if let Some(path) = &self.path {
            let bytes = serde_json::to_vec(&self.trusted)
                .map_err(|e| ConfigError::Invalid(e.to_string()))?;
            write_atomic(path, &bytes)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::action::CommandMode;

    fn command(script: &str) -> CommandSpec {
        CommandSpec {
            mode: CommandMode::Shell {
                script: script.into(),
            },
            cwd: None,
            env: vec![],
            timeout_ms: 1000,
            max_output_bytes: 64,
        }
    }

    #[test]
    fn trust_persists_and_belongs_to_the_exact_command() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = TrustStore::load(dir.path());
        assert!(!store.is_trusted(&command("ls")));
        store.set(&command("ls"), true).unwrap();
        let reloaded = TrustStore::load(dir.path());
        assert!(reloaded.is_trusted(&command("ls")));
        assert!(!reloaded.is_trusted(&command("ls -la")));
    }

    #[test]
    fn revoking_trust_sticks() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = TrustStore::load(dir.path());
        store.set(&command("ls"), true).unwrap();
        store.set(&command("ls"), false).unwrap();
        assert!(!TrustStore::load(dir.path()).is_trusted(&command("ls")));
    }
}
