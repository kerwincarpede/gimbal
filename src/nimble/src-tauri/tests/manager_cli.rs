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

#[test]
fn desk_commands_check_their_desk_name_before_reaching_nimble() {
    let home = tempfile::tempdir().unwrap();
    let binary = Path::new(env!("CARGO_BIN_EXE_nimble"));
    let run = |args: &[&str]| {
        Command::new(binary)
            .args(args)
            .env("HOME", home.path())
            .env_remove("APPIMAGE")
            .output()
            .unwrap()
    };
    for args in [
        &["desk-switch"][..],
        &["desk-send-and-follow"],
        &["desk-next", "2"],
        &["desk-next", "--wrap"],
        &["desk-previous", "--wrap"],
        &["desk-next", "--no-wrap", "2"],
        &["desk-previous", "--no-wrap", "--no-wrap"],
        &["desk-back", "1"],
        &["desk-back", "--no-wrap"],
        &["desk-switch", "1", "--no-wrap"],
        &["workspace-switch"],
        &["workspace-next", "2"],
        &["workspace-next", "--wrap"],
        &["workspace-previous", "--wrap"],
        &["workspace-next", "--no-wrap", "2"],
        &["workspace-previous", "--no-wrap", "--no-wrap"],
        &["workspace-back", "--no-wrap"],
        &["workspace-switch", "1", "--no-wrap"],
    ] {
        let output = run(args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("Invalid arguments"),
            "{args:?}"
        );
    }
    // A well-formed command reaches the endpoint, which is not running here.
    for args in [
        &["desk-switch", "1"][..],
        &["desk-previous"],
        &["desk-next"],
        &["desk-previous", "--no-wrap"],
        &["desk-next", "--no-wrap"],
        &["workspace-switch", "1"],
        &["workspace-previous"],
        &["workspace-next"],
        &["workspace-previous", "--no-wrap"],
        &["workspace-next", "--no-wrap"],
    ] {
        let output = run(args);
        assert_eq!(output.status.code(), Some(1), "{args:?}");
        assert!(String::from_utf8_lossy(&output.stderr).contains("stopped"));
    }
}

#[test]
fn cli_prints_command_refusals_and_exits_with_status_one() {
    use std::{
        io::{BufRead, BufReader, Write},
        os::unix::{fs::DirBuilderExt, net::UnixListener},
    };

    let home = tempfile::tempdir().unwrap();
    let private = home.path().join(".nimble-ipc");
    fs::DirBuilder::new().mode(0o700).create(&private).unwrap();
    let listener = UnixListener::bind(private.join("v1.sock")).unwrap();
    let host = std::thread::spawn(move || {
        for (command, error) in [
            ("desk-switch", "Unknown Workspace."),
            ("toggle-float", "Editor is excluded."),
        ] {
            let (mut stream, _) = listener.accept().unwrap();
            let mut line = String::new();
            BufReader::new(&stream).read_line(&mut line).unwrap();
            let request: serde_json::Value = serde_json::from_str(&line).unwrap();
            assert_eq!(request["command"], command);
            writeln!(
                stream,
                "{}",
                serde_json::json!({"version": 1, "error": error})
            )
            .unwrap();
        }
    });

    let binary = Path::new(env!("CARGO_BIN_EXE_nimble"));
    for (args, error) in [
        (&["workspace-switch", "Missing"][..], "Unknown Workspace."),
        (&["toggle-float"], "Editor is excluded."),
    ] {
        let output = Command::new(binary)
            .args(args)
            .env("HOME", home.path())
            .env_remove("APPIMAGE")
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        assert!(String::from_utf8_lossy(&output.stderr).contains(error));
    }
    host.join().unwrap();
}
