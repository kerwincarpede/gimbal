#![cfg(unix)]

use std::{fs, path::Path, process::Command};

fn cli(binary: &Path, home: &Path, command: &str) -> std::process::Output {
    Command::new(binary)
        .arg(command)
        .env("HOME", home)
        .env_remove("APPIMAGE")
        .output()
        .unwrap()
}

#[test]
fn installed_command_can_reinstall_and_remove_its_own_link() {
    let home = tempfile::tempdir().unwrap();
    let binary = Path::new(env!("CARGO_BIN_EXE_nimble"));
    let installed = cli(binary, home.path(), "install-cli");
    assert!(installed.status.success(), "{installed:?}");
    let link = home.path().join(".local/bin/nimble");
    assert_eq!(link.canonicalize().unwrap(), binary.canonicalize().unwrap());
    let reinstalled = cli(&link, home.path(), "install-cli");
    assert!(reinstalled.status.success(), "{reinstalled:?}");
    let removed = cli(&link, home.path(), "uninstall-cli");
    assert!(removed.status.success(), "{removed:?}");
    assert!(fs::symlink_metadata(&link).is_err());
    assert!(binary.is_file());
}

#[test]
fn cli_preserves_an_unrelated_path_entry() {
    let home = tempfile::tempdir().unwrap();
    let binary = Path::new(env!("CARGO_BIN_EXE_nimble"));
    let link = home.path().join(".local/bin/nimble");
    fs::create_dir_all(link.parent().unwrap()).unwrap();
    fs::write(&link, "unrelated command").unwrap();
    for command in ["install-cli", "uninstall-cli"] {
        assert!(!cli(binary, home.path(), command).status.success());
        assert_eq!(fs::read_to_string(&link).unwrap(), "unrelated command");
    }
}
