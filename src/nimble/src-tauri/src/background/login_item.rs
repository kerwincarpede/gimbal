//! Preserve the existing macOS LaunchAgent when adding its first-launch marker.

use std::{path::Path, process::Command};

pub(super) const ARG: &str = "--nimble-login-item";

#[derive(serde::Deserialize)]
#[serde(rename_all = "PascalCase")]
struct LaunchAgent {
    label: String,
    program_arguments: Vec<String>,
}

fn plutil(path: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    let output = Command::new("/usr/bin/plutil")
        .args(args)
        .arg(path)
        .output()
        .map_err(|e| e.to_string())?;
    if output.status.success() {
        return Ok(output.stdout);
    }
    Err(format!(
        "Could not read or update the login item ({})",
        output.status
    ))
}

pub(super) fn mark_existing(path: &Path, label: &str) -> Result<(), String> {
    let before = std::fs::read(path).map_err(|e| e.to_string())?;
    let contents = plutil(path, &["-convert", "json", "-o", "-"])?;
    let agent: LaunchAgent = serde_json::from_slice(&contents).map_err(|e| e.to_string())?;
    let Some(executable) = agent.program_arguments.first() else {
        return Err("The login item does not specify a program.".into());
    };
    if agent.label != label || !Path::new(executable).is_absolute() {
        return Err("The login item has an unexpected label or program.".into());
    }
    if agent.program_arguments[1..].iter().any(|arg| arg == ARG) {
        return Ok(());
    }
    let updated = plutil(
        path,
        &["-insert", "ProgramArguments.1", "-string", ARG, "-o", "-"],
    )?;
    if std::fs::read(path).map_err(|e| e.to_string())? != before {
        return Err("The login item changed while Nimble was updating it.".into());
    }
    crate::runtime::config::write_atomic(path, &updated).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_the_existing_agent_once_without_changing_its_program_or_other_options() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("Nimble.plist");
        let original = br#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>Label</key><string>Nimble</string>
<key>ProgramArguments</key><array><string>/Applications/My Nimble.app/Contents/MacOS/nimble</string><string>--quiet</string></array>
<key>RunAtLoad</key><true/>
</dict></plist>"#;
        std::fs::write(&path, original).unwrap();

        assert!(mark_existing(&path, "Wrong label").is_err());
        assert_eq!(std::fs::read(&path).unwrap(), original);
        mark_existing(&path, "Nimble").unwrap();
        let updated = std::fs::read(&path).unwrap();
        let data = plutil(&path, &["-convert", "json", "-o", "-"]).unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&data).unwrap(),
            serde_json::json!({
                "Label": "Nimble",
                "ProgramArguments": ["/Applications/My Nimble.app/Contents/MacOS/nimble", ARG, "--quiet"],
                "RunAtLoad": true
            })
        );

        mark_existing(&path, "Nimble").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), updated);
    }

    #[test]
    fn missing_agent_is_never_created_by_migration() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("Nimble.plist");
        assert!(mark_existing(&path, "Nimble").is_err());
        assert!(!path.exists());
    }
}
