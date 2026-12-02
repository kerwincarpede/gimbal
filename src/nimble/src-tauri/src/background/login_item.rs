//! Preserve the existing macOS LaunchAgent when adding its first-launch marker.

use std::{path::Path, process::Command};

pub(super) const ARG: &str = "--nimble-login-item";

pub(super) fn is_job_process(label: &str) -> bool {
    Command::new("/bin/launchctl")
        .arg("list")
        .output()
        .ok()
        .filter(|output| output.status.success())
        .is_some_and(|output| job_has_pid(&output.stdout, label, std::process::id()))
}

fn job_has_pid(list: &[u8], label: &str, pid: u32) -> bool {
    let pid = pid.to_string();
    String::from_utf8_lossy(list).lines().any(|line| {
        let mut fields = line.splitn(3, '\t');
        fields.next() == Some(pid.as_str()) && fields.nth(1) == Some(label)
    })
}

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
    fn a_relaunch_cannot_inherit_the_login_jobs_identity() {
        let jobs = b"PID\tStatus\tLabel\n41\t0\tNimble\n42\t0\tapplication.nimble.42\n";
        assert!(job_has_pid(jobs, "Nimble", 41));
        assert!(!job_has_pid(jobs, "Nimble", 42));
        assert!(!job_has_pid(b"-\t0\tNimble\n", "Nimble", 42));
        assert!(!job_has_pid(b"42\t0\tOther Nimble\n", "Nimble", 42));
    }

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
