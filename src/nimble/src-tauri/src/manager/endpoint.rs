//! Version 1 uses newline-delimited JSON over a socket inside a private directory.

use super::{
    Manager,
    command_log::{Code, Source, Verb},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    env, fs,
    io::{self, BufRead, BufReader, Read, Write},
    os::unix::{
        fs::{DirBuilderExt, FileTypeExt, MetadataExt},
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::Duration,
};

fn directory() -> io::Result<PathBuf> {
    let home = env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or_else(|| io::Error::other("HOME must be an absolute directory"))?;
    Ok(home.join(".nimble-ipc"))
}

fn private(dir: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(dir)?;
    // SAFETY: geteuid reads a process attribute without arguments.
    if !metadata.is_dir()
        || metadata.mode() & 0o077 != 0
        || metadata.uid() != unsafe { libc::geteuid() }
    {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Nimble's IPC directory must be private and owned by this login",
        ));
    }
    Ok(())
}

fn listen(dir: &Path) -> io::Result<(UnixListener, fs::File)> {
    match fs::DirBuilder::new().mode(0o700).create(dir) {
        Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e),
        _ => {}
    }
    private(dir)?;
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("host.lock"))?;
    lock.try_lock().map_err(io::Error::other)?;
    let socket = dir.join("v1.sock");
    match fs::symlink_metadata(&socket) {
        Ok(meta) if meta.file_type().is_socket() => fs::remove_file(&socket)?,
        Ok(_) => return Err(io::Error::other("Unrelated file at Nimble socket path")),
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    Ok((UnixListener::bind(socket)?, lock))
}

pub(super) fn host(manager: Arc<Manager>, before_serving: impl FnOnce()) -> io::Result<()> {
    let (listener, lock) = listen(&directory()?)?;
    before_serving();
    thread::spawn(move || {
        let _lock = lock;
        let clients = Arc::new(AtomicUsize::new(0));
        for stream in listener.incoming().flatten() {
            if clients.load(Ordering::Relaxed) >= 64 {
                continue;
            }
            let manager = manager.clone();
            let clients = clients.clone();
            clients.fetch_add(1, Ordering::Relaxed);
            thread::spawn(move || {
                let _ = serve(stream, &manager);
                clients.fetch_sub(1, Ordering::Relaxed);
            });
        }
    });
    Ok(())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Request {
    version: u64,
    command: String,
    target: Option<String>,
    #[serde(default)]
    no_wrap: bool,
}

fn write_json(output: &mut impl Write, value: &Value) -> io::Result<()> {
    serde_json::to_writer(&mut *output, value)?;
    output.write_all(b"\n")?;
    output.flush()
}

fn serve(mut stream: UnixStream, manager: &Manager) -> io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;
    let mut line = String::new();
    BufReader::new(&stream).take(1024).read_line(&mut line)?;
    let request = serde_json::from_str::<Request>(&line)
        .ok()
        .filter(|_| line.ends_with('\n'));
    let Some(req) = request else {
        return write_json(&mut stream, &json!({"version":1,"error":"invalidRequest"}));
    };
    if req.version != 1 {
        return write_json(
            &mut stream,
            &json!({"version":1,"error":"incompatibleVersion"}),
        );
    }
    if req.no_wrap && !crate::tiling::actions::desk_steps(&req.command) {
        return write_json(&mut stream, &json!({"version":1,"error":"invalidRequest"}));
    }
    if req.target.is_some()
        && crate::tiling::actions::desk_verb(&req.command).is_some()
        && !crate::tiling::actions::desk_needs_name(&req.command)
    {
        return write_json(&mut stream, &json!({"version":1,"error":"invalidRequest"}));
    }
    struct Subscription<'a>(&'a AtomicUsize);
    impl Drop for Subscription<'_> {
        fn drop(&mut self) {
            self.0.fetch_sub(1, Ordering::Relaxed);
        }
    }
    let _subscription = (req.command == "subscribe").then(|| {
        manager.subscribers.fetch_add(1, Ordering::Relaxed);
        if let Some(tx) = manager.events.get() {
            let _ = tx.send(super::Event::Wake);
        }
        Subscription(&manager.subscribers)
    });
    manager.refresh();
    let action = match req.command.as_str() {
        "restore" | "bring-all-back" => Some(manager.recover(req.command == "bring-all-back")),
        "bench-switch" | "bench-back" | "bench-reapply" => {
            Some(manager.bench_command(&req.command, req.target.as_deref()))
        }
        command => crate::tiling::actions::desk_verb(command).map(|verb| {
            crate::bar::release_keyboard();
            let result = manager.desk_command(verb, req.target.as_deref(), req.no_wrap);
            // Report the focus the command left, not the one before it.
            manager.refresh();
            result
        }),
    };
    let mut state = manager.state.lock().unwrap();
    if let Some(action) = crate::tiling::actions::Action::parse(&req.command) {
        drop(state);
        let (response, rx) = std::sync::mpsc::channel();
        let result = manager
            .events
            .get()
            .ok_or("Manager is starting.")
            .and_then(|tx| {
                tx.send(super::Event::Command(action, response))
                    .map_err(|_| "Manager stopped.")?;
                rx.recv().map_err(|_| "Manager stopped.")
            });
        let result = match result {
            Ok(result) => {
                manager.log_outcome(Source::Cli, action.into(), &result);
                result
            }
            Err(error) => {
                manager.log_command(Source::Cli, action.into(), Code::Unavailable);
                Err(error.to_string())
            }
        };
        let mut reply = manager.state.lock().unwrap().snapshot();
        if let Err(e) = result {
            reply["error"] = json!(e);
        }
        return write_json(&mut stream, &reply);
    }
    if let Some(result) = action {
        let mut reply = state.snapshot();
        drop(state);
        if let Some(verb) = Verb::from_cli(&req.command) {
            manager.log_outcome(Source::Cli, verb, &result);
        }
        if let Err(error) = result {
            reply["error"] = json!(error);
        }
        return write_json(&mut stream, &reply);
    }
    match req.command.as_str() {
        "status" | "snapshot" | "subscribe" => {}
        "enable" | "disable" | "pause" | "resume" => {
            drop(state);
            let result = match req.command.as_str() {
                "enable" => manager.management(true),
                "disable" => manager.management(false),
                "pause" => {
                    manager.pause(true);
                    Ok(())
                }
                _ => {
                    manager.pause(false);
                    Ok(())
                }
            };
            if let Some(verb) = Verb::from_cli(&req.command) {
                manager.log_outcome(Source::Cli, verb, &result);
            }
            let mut reply = manager.state.lock().unwrap().snapshot();
            if let Err(error) = result {
                reply["error"] = json!(error);
            }
            return write_json(&mut stream, &reply);
        }
        _ => {
            drop(state);
            return write_json(&mut stream, &json!({"version":1,"error":"unknownCommand"}));
        }
    }
    loop {
        let revision = state.revision;
        let snapshot = state.snapshot();
        drop(state);
        write_json(&mut stream, &snapshot)?;
        if req.command != "subscribe" {
            return Ok(());
        }
        let current = manager.state.lock().unwrap();
        // Recheck the revision under the lock, including changes made during the write.
        // A periodic full snapshot detects a subscriber that quietly disconnected.
        state = manager
            .changed
            .wait_timeout_while(current, Duration::from_secs(30), |s| s.revision == revision)
            .unwrap()
            .0;
    }
}

fn stopped(error: io::Error) -> String {
    if matches!(
        error.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
    ) {
        "Nimble host is stopped. Start the desktop app.".into()
    } else {
        format!("Could not reach Nimble: {error}")
    }
}

fn connect(dir: &Path) -> Result<UnixStream, String> {
    private(dir).map_err(stopped)?;
    UnixStream::connect(dir.join("v1.sock")).map_err(stopped)
}

pub(super) fn client(command: &str, target: Option<&str>, no_wrap: bool) -> Result<(), String> {
    let mut stream = connect(&directory().map_err(stopped)?)?;
    let io_error = |e: io::Error| e.to_string();
    stream
        .set_read_timeout(Some(Duration::from_secs(45)))
        .map_err(io_error)?;
    let mut request = json!({"version":1,"command":command,"target":target});
    if no_wrap {
        request["noWrap"] = json!(true);
    }
    write_json(&mut stream, &request).map_err(io_error)?;
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    loop {
        line.clear();
        if reader.read_line(&mut line).map_err(io_error)? == 0 {
            return Err("Nimble host disconnected.".into());
        }
        let response: Value = serde_json::from_str(&line).map_err(|e| e.to_string())?;
        if response["version"] != 1 {
            return Err("Incompatible Nimble protocol version.".into());
        }
        let mut output = io::stdout().lock();
        output
            .write_all(line.as_bytes())
            .and_then(|()| output.flush())
            .map_err(io_error)?;
        if let Some(error) = response["error"].as_str() {
            return Err(error.into());
        }
        if command != "subscribe" {
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manager::Observation;
    fn manager() -> Arc<Manager> {
        Arc::new(Manager::new(|| Observation {
            supported: true,
            permission: true,
            conflict: None,
            focused: None,
            displays: json!([]),
        }))
    }
    fn request(manager: Arc<Manager>, version: u64, command: &str) -> BufReader<UnixStream> {
        target_request(manager, version, command, None)
    }
    fn target_request(
        manager: Arc<Manager>,
        version: u64,
        command: &str,
        target: Option<&str>,
    ) -> BufReader<UnixStream> {
        desk_request(manager, version, command, target, false)
    }
    fn desk_request(
        manager: Arc<Manager>,
        version: u64,
        command: &str,
        target: Option<&str>,
        no_wrap: bool,
    ) -> BufReader<UnixStream> {
        let (mut client, server) = UnixStream::pair().unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        thread::spawn(move || {
            let _ = serve(server, &manager);
        });
        let mut req = json!({"version":version,"command":command,"target":target});
        if no_wrap {
            req["noWrap"] = json!(true);
        }
        write_json(&mut client, &req).unwrap();
        BufReader::new(client)
    }
    fn response(client: &mut BufReader<UnixStream>) -> Value {
        let mut line = String::new();
        client.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap()
    }
    #[test]
    fn workspace_verbs_and_v1_subscription_fields_match_their_legacy_names() {
        let manager = manager();
        let status = response(&mut request(manager.clone(), 1, "snapshot"));
        let mut subscription = request(manager.clone(), 1, "subscribe");
        assert_eq!(response(&mut subscription), status);
        assert_eq!(status.get("focusedWindowAppName"), Some(&Value::Null));
        assert_eq!(status.get("focusedWindowBundleId"), Some(&Value::Null));
        for (canonical, legacy) in [
            ("workspaces", "desks"),
            ("workspaceMode", "deskMode"),
            ("workspaceFallbackReason", "deskFallbackReason"),
            ("workspaceError", "deskError"),
        ] {
            assert_eq!(status[canonical], status[legacy]);
            assert!(status.get(canonical).is_some());
        }
        assert_eq!(
            status["capabilities"]["workspaces"],
            status["capabilities"]["desks"]
        );
        for command in ["workspace-next", "desk-next"] {
            assert_eq!(
                response(&mut request(manager.clone(), 1, command))["error"],
                "disabled"
            );
        }
    }

    #[test]
    fn cli_desk_and_queued_window_failures_only_reach_the_caller() {
        let manager = manager();
        manager.state.lock().unwrap().key_action_error = Some("Earlier key refusal.".into());
        manager.state.lock().unwrap().shortcut_error = Some("Cannot register Alt+1: held".into());
        let direct = response(&mut request(manager.clone(), 1, "workspace-next"));
        assert_eq!(direct["error"], "disabled");
        assert_eq!(direct["keyActionError"], "Earlier key refusal.");
        assert_eq!(direct["shortcutError"], "Cannot register Alt+1: held");

        let (tx, rx) = std::sync::mpsc::channel();
        assert!(manager.events.set(tx).is_ok());
        let mut client = request(manager.clone(), 1, "toggle-float");
        let super::super::Event::Command(action, reply) =
            rx.recv_timeout(Duration::from_secs(2)).unwrap()
        else {
            panic!("expected a window command");
        };
        let result = manager.window_action(action, &Default::default());
        manager.complete_command(result, Some(reply));
        let queued = response(&mut client);
        assert_eq!(
            queued["error"],
            "Enable and resume the window manager first."
        );
        assert_eq!(queued["keyActionError"], direct["keyActionError"]);
        assert_eq!(queued["shortcutError"], direct["shortcutError"]);
        assert!(
            response(&mut request(manager, 1, "status"))
                .get("error")
                .is_none()
        );
    }

    #[test]
    fn diagnostics_log_direct_and_queued_outcomes_once_without_arguments_or_errors() {
        let folder = tempfile::tempdir().unwrap();
        let mut manager = manager();
        Arc::get_mut(&mut manager).unwrap().command_log = Some(
            super::super::command_log::Log::new(folder.path().into(), "0.4.0".into()),
        );

        let mut refused =
            target_request(manager.clone(), 1, "desk-switch", Some("private workspace"));
        assert_eq!(response(&mut refused)["error"], "disabled");
        let mut offline = request(manager.clone(), 1, "move left");
        assert_eq!(response(&mut offline)["error"], "Manager is starting.");
        let (tx, rx) = std::sync::mpsc::channel();
        manager.events.set(tx).unwrap();
        let mut action = request(manager.clone(), 1, "move right");
        let super::super::Event::Command(window_action, reply) =
            rx.recv_timeout(Duration::from_secs(2)).unwrap()
        else {
            panic!("expected a window command");
        };
        manager.complete_window_command(
            window_action,
            Err("private app and title".into()),
            Some(reply),
        );
        assert_eq!(response(&mut action)["error"], "private app and title");

        assert_eq!(
            response(&mut request(manager.clone(), 1, "enable"))["ownership"],
            "manager"
        );
        response(&mut request(manager.clone(), 1, "status"));

        let contents = fs::read_to_string(folder.path().join("commands.jsonl")).unwrap();
        let entries: Vec<_> = contents
            .lines()
            .map(|line| {
                let data: Value = serde_json::from_str(line).unwrap();
                json!([data["source"], data["verb"], data["result"]])
            })
            .collect();
        assert_eq!(
            entries,
            [
                json!(["cli", "workspace-switch", "refused"]),
                json!(["cli", "move", "unavailable"]),
                json!(["cli", "move", "refused"]),
                json!(["cli", "enable", "ok"]),
            ]
        );
        for private in [
            "private",
            "disabled",
            "right",
            "left",
            "Manager is starting",
        ] {
            assert!(!contents.contains(private), "{contents}");
        }
    }

    #[test]
    fn failed_diagnostic_writes_leave_cli_results_unchanged() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("not-a-folder");
        fs::write(&path, "keep this file").unwrap();
        let mut manager = manager();
        Arc::get_mut(&mut manager).unwrap().command_log = Some(
            super::super::command_log::Log::new(path.clone(), "0.4.0".into()),
        );
        assert_eq!(
            response(&mut request(manager.clone(), 1, "workspace-next"))["error"],
            "disabled"
        );
        assert_eq!(
            response(&mut request(manager, 1, "enable"))["ownership"],
            "manager"
        );
        assert_eq!(fs::read_to_string(path).unwrap(), "keep this file");
    }

    #[test]
    fn subscribers_start_with_a_snapshot_and_reconnect_at_the_current_revision() {
        let manager = manager();
        let mut first = request(manager.clone(), 1, "subscribe");
        let mut second = request(manager.clone(), 1, "subscribe");
        assert_eq!(response(&mut first)["revision"], 0);
        assert_eq!(response(&mut second)["revision"], 0);
        let enabled = response(&mut request(manager.clone(), 1, "enable"));
        assert_eq!(enabled["ownership"], "manager");
        assert_eq!(enabled, response(&mut first));
        assert_eq!(enabled, response(&mut second));
        drop(first);
        // The subscribe request's own refresh runs the hiding check, which
        // adds the fake's fallback reason, so the snapshot is one revision on.
        let latest = response(&mut request(manager.clone(), 1, "subscribe"));
        assert_eq!(latest["ownership"], "manager");
        assert_eq!(
            latest["revision"],
            enabled["revision"].as_u64().unwrap() + 1
        );
        assert_eq!(
            latest["workspaceFallbackReason"],
            "Hiding Workspaces is unavailable on this system."
        );
        assert_eq!(latest, response(&mut request(manager, 1, "status")));
    }
    #[test]
    fn disable_releases_ownership_and_notifies_subscribers_once() {
        let manager = manager();
        let mut subscriber = request(manager.clone(), 1, "subscribe");
        assert_eq!(response(&mut subscriber)["ownership"], "disabled");
        let enabled = response(&mut request(manager.clone(), 1, "enable"));
        assert_eq!(enabled["ownership"], "manager");
        assert_eq!(response(&mut subscriber), enabled);
        // Settle the fake's fallback reason first, so the disable makes one change.
        let settled = response(&mut request(manager.clone(), 1, "status"));
        assert_eq!(
            settled["workspaceFallbackReason"],
            "Hiding Workspaces is unavailable on this system."
        );
        assert_eq!(response(&mut subscriber), settled);
        let disabled = response(&mut request(manager.clone(), 1, "disable"));
        assert_eq!(disabled["ownership"], "disabled");
        assert_eq!(disabled["enabled"], false);
        assert_eq!(disabled["revision"], 3);
        assert_eq!(response(&mut subscriber), disabled);
        assert_eq!(response(&mut request(manager, 1, "disable")), disabled);
    }
    #[test]
    fn clients_receive_version_conflict_and_unsupported_errors() {
        let environment = Arc::new(std::sync::Mutex::new(
            manager().state.lock().unwrap().observation.clone(),
        ));
        let observed = environment.clone();
        let manager = Arc::new(Manager::new(move || observed.lock().unwrap().clone()));
        assert_eq!(
            response(&mut request(manager.clone(), 2, "enable"))["error"],
            "incompatibleVersion"
        );
        environment.lock().unwrap().conflict = Some("yabai".into());
        let denied = response(&mut request(manager.clone(), 1, "enable"));
        assert_eq!(denied["error"], "conflict");
        assert_eq!(denied["enabled"], false);
        environment.lock().unwrap().supported = false;
        assert_eq!(
            response(&mut request(manager, 1, "enable"))["error"],
            "unsupported"
        );
    }
    #[test]
    fn pause_resume_and_restore_change_tiling_state_once() {
        let manager = manager();
        let enabled = response(&mut request(manager.clone(), 1, "enable"));
        assert_eq!(enabled["paused"], false);
        assert_eq!(enabled["capabilities"]["tiling"], true);
        let paused = response(&mut request(manager.clone(), 1, "pause"));
        assert_eq!(paused["paused"], true);
        assert_eq!(paused["ownership"], "manager");
        assert!(!manager.state.lock().unwrap().tiling());
        assert_eq!(response(&mut request(manager.clone(), 1, "pause")), paused);
        let resumed = response(&mut request(manager.clone(), 1, "resume"));
        assert_eq!(resumed["paused"], false);
        assert!(manager.state.lock().unwrap().tiling());
        let restored = response(&mut request(manager.clone(), 1, "restore"));
        assert_eq!(restored["enabled"], false);
        assert_eq!(restored["ownership"], "disabled");
        assert_eq!(restored["tiledWindows"], 0);
        response(&mut request(manager.clone(), 1, "pause"));
        let disabled = response(&mut request(manager, 1, "disable"));
        assert_eq!(disabled["paused"], false);
    }

    fn displays() -> Value {
        json!([
            {"id":"a","name":"HISENSE","primary":true,"appKitScreenIndex":0,
              "workArea":{"x":0,"y":0,"width":800,"height":500}},
            {"id":"b","name":"Laptop","builtIn":true,"primary":false,"appKitScreenIndex":1,
              "workArea":{"x":800,"y":0,"width":800,"height":500}}
        ])
    }

    #[test]
    fn subscriber_receives_new_appkit_indices_even_when_names_and_focus_are_unchanged() {
        let display_list = Arc::new(std::sync::Mutex::new(displays()));
        let observed = display_list.clone();
        let manager = Arc::new(Manager::new(move || Observation {
            supported: true,
            permission: true,
            conflict: None,
            focused: None,
            displays: observed.lock().unwrap().clone(),
        }));
        let mut reader = request(manager.clone(), 1, "subscribe");
        let before = response(&mut reader);
        assert_eq!(before["desks"][5]["appKitScreenIndex"], 1);
        {
            let mut list = display_list.lock().unwrap();
            list[0]["appKitScreenIndex"] = json!(1);
            list[1]["appKitScreenIndex"] = json!(0);
        }
        manager.refresh();
        let after = response(&mut reader);
        assert_eq!(after["revision"], 1);
        assert_eq!(after["desks"][5]["displayId"], "b");
        assert_eq!(after["desks"][5]["appKitScreenIndex"], 0);
    }

    #[test]
    fn a_subscriber_gets_live_window_apps_alongside_desk_selection() {
        use crate::tiling::{Desktop, FocusedWindowApp, Move, Observed, Rect, Tiler, WindowId};

        struct FocusDesktop(Arc<AtomicUsize>);
        impl Desktop for FocusDesktop {
            fn windows(&mut self) -> Result<Vec<Observed>, String> {
                Ok(vec![
                    Observed {
                        id: 1,
                        bundle_id: Some("app.editor".into()),
                        app_name: "Editor".into(),
                        frame: Rect {
                            x: 0,
                            y: 0,
                            width: 500,
                            height: 400,
                        },
                    },
                    Observed {
                        id: 2,
                        bundle_id: Some("app.mail".into()),
                        app_name: "Mail".into(),
                        frame: Rect {
                            x: 800,
                            y: 0,
                            width: 500,
                            height: 400,
                        },
                    },
                ])
            }

            fn focused(&self) -> Result<WindowId, String> {
                match self.0.load(Ordering::Relaxed) {
                    id @ (1 | 2) => Ok(id as WindowId),
                    _ => Err("No eligible focused window.".into()),
                }
            }

            fn focused_window_app(&self) -> Option<FocusedWindowApp> {
                let (window, name, bundle_id) = match self.0.load(Ordering::Relaxed) {
                    1 => (Some(1), "Editor", Some("app.editor".into())),
                    2 => (Some(2), "Mail", Some("app.mail".into())),
                    3 => (None, "Unmanaged App", None),
                    _ => return None,
                };
                Some(FocusedWindowApp {
                    window,
                    name: Some(name.into()),
                    bundle_id,
                })
            }

            fn apply(&mut self, _: &[Move]) {}
        }

        let focus = Arc::new(AtomicUsize::new(1));
        let manager = Arc::new(Manager::new(|| Observation {
            supported: true,
            permission: true,
            conflict: None,
            focused: Some("app.frontmost".into()),
            displays: displays(),
        }));
        *manager.tiler.lock().unwrap() = Tiler::new(Box::new(FocusDesktop(focus.clone())));
        let mut config = crate::tiling::TilingConfig::default();
        let settings = crate::tiling::TilingConfig::from_namespace(Some(&json!({
            "float": [{"bundleId": "app.mail"}]
        })))
        .unwrap();
        let read_settings = || Ok(settings.clone());
        let disabled = response(&mut request(manager.clone(), 1, "status"));
        assert_eq!(disabled["ownership"], "disabled");
        assert_eq!(disabled["focusedWindowAppName"], "Editor");
        response(&mut request(manager.clone(), 1, "enable"));
        manager.tick(true, &mut config, read_settings);

        let mut reader = request(manager.clone(), 1, "subscribe");
        let first = response(&mut reader);
        let selected = |snapshot: &Value, flag: &str| {
            snapshot["desks"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|desk| desk[flag] == true)
                .map(|desk| desk["name"].clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(selected(&first, "active"), [json!("1"), json!("6")]);
        assert_eq!(selected(&first, "focused"), [json!("1")]);
        assert_eq!(first["focusedWindowAppName"], "Editor");
        assert_eq!(first["focusedWindowBundleId"], "app.editor");
        assert_eq!(first["focusedApp"], "app.frontmost");

        focus.store(2, Ordering::Relaxed);
        manager.tick(true, &mut config, read_settings);
        let floating = response(&mut reader);
        assert_eq!(selected(&floating, "active"), [json!("1"), json!("6")]);
        assert_eq!(selected(&floating, "focused"), [json!("6")]);
        assert_eq!(floating["focusedWindowAppName"], "Mail");
        assert_eq!(floating["focusedWindowBundleId"], "app.mail");
        assert_eq!(floating["tiledWindows"], 1);

        focus.store(3, Ordering::Relaxed);
        manager.tick(true, &mut config, read_settings);
        let unmanaged = response(&mut reader);
        assert_eq!(selected(&unmanaged, "focused"), [json!("6")]);
        assert_eq!(unmanaged["focusedWindowAppName"], "Unmanaged App");
        assert_eq!(unmanaged.get("focusedWindowBundleId"), Some(&Value::Null));
        assert_eq!(unmanaged["focusedApp"], "app.frontmost");

        focus.store(0, Ordering::Relaxed);
        manager.tick(true, &mut config, read_settings);
        let no_window = response(&mut reader);
        assert_eq!(no_window["desks"][5]["lastFocusedWindow"], 2);
        assert_eq!(no_window.get("focusedWindowAppName"), Some(&Value::Null));
        assert_eq!(no_window.get("focusedWindowBundleId"), Some(&Value::Null));
        assert_eq!(no_window["focusedApp"], "app.frontmost");

        focus.store(1, Ordering::Relaxed);
        manager.tick(true, &mut config, read_settings);
        let editor = response(&mut reader);
        assert_eq!(editor["focusedWindowAppName"], "Editor");
        assert_eq!(selected(&editor, "focused"), [json!("1")]);

        let empty = response(&mut target_request(
            manager.clone(),
            1,
            "desk-switch",
            Some("7"),
        ));
        assert_eq!(selected(&empty, "focused"), [json!("7")]);
        assert_eq!(focus.load(Ordering::Relaxed), 1);
        assert_eq!(empty["desks"][6]["lastFocusedWindow"], Value::Null);
        assert_eq!(empty.get("focusedWindowAppName"), Some(&Value::Null));
        assert_eq!(empty.get("focusedWindowBundleId"), Some(&Value::Null));
        assert_eq!(empty["focusedApp"], "app.frontmost");
        assert_eq!(response(&mut reader), empty);

        manager.tick(true, &mut config, read_settings);
        drop(reader);
        assert_eq!(response(&mut request(manager.clone(), 1, "status")), empty);
        assert_eq!(response(&mut request(manager, 1, "subscribe")), empty);
    }

    #[test]
    fn a_config_only_display_override_refreshes_the_subscriber() {
        let builtin_override = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let use_builtin = builtin_override.clone();
        let manager = Arc::new(Manager::with_config(
            || Observation {
                supported: true,
                permission: true,
                conflict: None,
                focused: None,
                displays: displays(),
            },
            move || {
                let config = super::super::desks::Config::legacy();
                Ok(if use_builtin.load(Ordering::Relaxed) {
                    config.with_displays(Some(&json!({"2": "built-in"})))
                } else {
                    config
                })
            },
            Box::new(super::super::TestDesktop),
        ));
        let mut reader = request(manager.clone(), 1, "subscribe");
        let initial = response(&mut reader);
        assert_eq!(initial["desks"][1]["displayId"], "a");
        builtin_override.store(true, Ordering::Relaxed);
        manager.tick(true, &mut Default::default(), || Ok(Default::default()));
        let updated = response(&mut reader);
        assert_eq!(updated["desks"][1]["displayId"], "b");
        assert_eq!(updated["displays"], initial["displays"]);
        assert_eq!(
            updated["focusedWindowAppName"],
            initial["focusedWindowAppName"]
        );
        assert_eq!(
            updated["revision"],
            initial["revision"].as_u64().unwrap() + 1
        );
    }

    #[test]
    fn connecting_to_an_unavailable_host_reports_how_to_restart_it() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("ipc");
        let expected = "Nimble host is stopped. Start the desktop app.";
        assert_eq!(connect(&dir).unwrap_err(), expected);
        let (listener, lock) = listen(&dir).unwrap();
        drop((listener, lock));
        assert_eq!(connect(&dir).unwrap_err(), expected);
    }

    #[test]
    fn ten_cli_switches_focus_distinct_same_app_windows_with_zero_recipe_starts() {
        use crate::tiling::{Desktop, Move, Observed, Rect, Tiler, WindowId};
        struct SameApp(Arc<AtomicUsize>);
        impl Desktop for SameApp {
            fn windows(&mut self) -> Result<Vec<Observed>, String> {
                Ok((1..=3)
                    .map(|id| Observed {
                        id,
                        app_name: "Editor".into(),
                        bundle_id: Some("app.editor".into()),
                        frame: Rect {
                            x: if id == 3 { 820 } else { 20 },
                            y: 20,
                            width: 100,
                            height: 50,
                        },
                    })
                    .collect())
            }
            fn apply(&mut self, moves: &[Move]) {
                assert!(moves.is_empty());
            }
            fn focused(&self) -> Result<WindowId, String> {
                Ok(self.0.load(Ordering::SeqCst) as WindowId)
            }
            fn focus(&self, id: WindowId) -> Result<(), String> {
                self.0.store(id as usize, Ordering::SeqCst);
                Ok(())
            }
        }
        let focused = Arc::new(AtomicUsize::new(1));
        let manager = Arc::new(Manager::new(|| Observation {
            supported: true,
            permission: true,
            conflict: None,
            focused: Some("app.editor".into()),
            displays: displays(),
        }));
        *manager.tiler.lock().unwrap() = Tiler::new(Box::new(SameApp(focused.clone())));
        let command =
            |name, target| response(&mut target_request(manager.clone(), 1, name, target));
        assert_eq!(command("desk-next", None)["error"], "disabled");
        command("enable", None);
        let sent = command("desk-send-and-follow", Some("2"));
        assert_eq!(sent["desks"][1]["lastFocusedWindow"], 1);
        for i in 0..10 {
            let (desk, id) = if i % 2 == 0 { ("1", 2) } else { ("2", 1) };
            let snap = command("desk-switch", Some(desk));
            assert!(snap.get("error").is_none());
            assert_eq!(focused.load(Ordering::SeqCst), id);
            assert_eq!(snap["desks"][5]["active"], true);
            assert_eq!(snap["desks"][5]["displayId"], "b");
        }
        assert_eq!(manager.state.lock().unwrap().recipe_starts, 0);
    }

    #[test]
    fn stale_socket_is_replaced_after_its_owner_exits() {
        let base = tempfile::tempdir().unwrap();
        let dir = base.path().join("private");
        let live = listen(&dir).unwrap();
        assert!(listen(&dir).is_err());
        assert!(UnixStream::connect(dir.join("v1.sock")).is_ok());
        drop(live);
        assert!(listen(&dir).is_ok());
    }

    #[test]
    fn bench_cli_commands_run_without_locking_state_or_needing_tiler_support() {
        let calls = Arc::new(std::sync::Mutex::new(Vec::new()));
        let recorded = calls.clone();
        let mgr_ref: Arc<std::sync::OnceLock<std::sync::Weak<Manager>>> =
            Arc::new(std::sync::OnceLock::new());
        let weak = mgr_ref.clone();
        let manager = Arc::new(
            Manager::new(|| Observation {
                supported: false,
                permission: false,
                conflict: None,
                focused: None,
                displays: json!([]),
            })
            .with_bench(move |command, target| {
                // Verify endpoint::serve does not hold `manager.state` while running
                // `bench_command`, because real workspace execution locks it via `recipe`.
                if let Some(m) = weak.get().and_then(|w| w.upgrade()) {
                    m.recipe(true);
                    m.recipe(false);
                }
                recorded
                    .lock()
                    .unwrap()
                    .push((command.to_string(), target.map(str::to_string)));
                if command == "bench-switch" && target.is_none() {
                    return Err("Name the bench to switch to.".into());
                }
                if target == Some("Missing") {
                    return Err("No bench named Missing exists.".into());
                }
                Ok(())
            }),
        );
        let _ = mgr_ref.set(Arc::downgrade(&manager));

        let switched = response(&mut target_request(
            manager.clone(),
            1,
            "bench-switch",
            Some("Work"),
        ));
        assert_eq!(switched["ownership"], "unsupported");
        assert!(switched.get("error").is_none());
        assert!(
            response(&mut target_request(manager.clone(), 1, "bench-back", None))
                .get("error")
                .is_none()
        );
        assert!(
            response(&mut target_request(
                manager.clone(),
                1,
                "bench-reapply",
                None
            ))
            .get("error")
            .is_none()
        );
        assert_eq!(
            response(&mut target_request(
                manager.clone(),
                1,
                "bench-switch",
                Some("Missing")
            ))["error"],
            "No bench named Missing exists."
        );
        assert_eq!(
            response(&mut target_request(
                manager.clone(),
                1,
                "bench-switch",
                None
            ))["error"],
            "Name the bench to switch to."
        );

        assert_eq!(
            *calls.lock().unwrap(),
            [
                ("bench-switch".into(), Some("Work".into())),
                ("bench-back".into(), None),
                ("bench-reapply".into(), None),
                ("bench-switch".into(), Some("Missing".into())),
                ("bench-switch".into(), None),
            ]
        );
    }

    #[test]
    fn desk_step_requests_respect_no_wrap_and_reject_unsupported_arguments() {
        use crate::tiling::{Desktop, Move, Observed, Tiler};
        struct EmptyDesktop;
        impl Desktop for EmptyDesktop {
            fn windows(&mut self) -> Result<Vec<Observed>, String> {
                Ok(Vec::new())
            }
            fn apply(&mut self, _moves: &[Move]) {}
        }
        let manager = Arc::new(Manager::new(|| Observation {
            supported: true,
            permission: true,
            conflict: None,
            focused: None,
            displays: displays(),
        }));
        *manager.tiler.lock().unwrap() = Tiler::new(Box::new(EmptyDesktop));
        let focused_desk = |snap: &Value| {
            snap["desks"]
                .as_array()
                .unwrap()
                .iter()
                .find(|desk| desk["focused"] == true)
                .map(|desk| desk["name"].as_str().unwrap().to_owned())
        };
        response(&mut request(manager.clone(), 1, "enable"));
        assert_eq!(
            focused_desk(&response(&mut request(manager.clone(), 1, "status"))).as_deref(),
            Some("1")
        );

        // Bounded previous at the first Workspace stays on 1 with no error,
        // for both canonical workspace-* and legacy desk-* spellings.
        for verb in ["workspace-previous", "desk-previous"] {
            let at_start = response(&mut desk_request(manager.clone(), 1, verb, None, true));
            assert!(at_start.get("error").is_none(), "{verb}");
            assert_eq!(focused_desk(&at_start).as_deref(), Some("1"), "{verb}");
        }

        // Stepping forward with workspace-next and noWrap advances normally.
        let stepped = response(&mut desk_request(
            manager.clone(),
            1,
            "workspace-next",
            None,
            true,
        ));
        assert!(stepped.get("error").is_none());
        assert_eq!(focused_desk(&stepped).as_deref(), Some("2"));

        // Wrapping remains the default without noWrap.
        response(&mut target_request(
            manager.clone(),
            1,
            "workspace-switch",
            Some("7"),
        ));
        for verb in ["workspace-next", "desk-next"] {
            let stopped = response(&mut desk_request(manager.clone(), 1, verb, None, true));
            assert!(stopped.get("error").is_none(), "{verb}");
            assert_eq!(focused_desk(&stopped).as_deref(), Some("7"), "{verb}");
        }
        let wrapped = response(&mut request(manager.clone(), 1, "workspace-next"));
        assert!(wrapped.get("error").is_none());
        assert_eq!(focused_desk(&wrapped).as_deref(), Some("1"));
        let wrapped_back = response(&mut request(manager.clone(), 1, "desk-previous"));
        assert!(wrapped_back.get("error").is_none());
        assert_eq!(focused_desk(&wrapped_back).as_deref(), Some("7"));

        // Unsupported arguments and combined strings are rejected.
        for verb in ["workspace-back", "desk-back", "status"] {
            assert_eq!(
                response(&mut desk_request(manager.clone(), 1, verb, None, true))["error"],
                "invalidRequest",
                "{verb}"
            );
        }
        for verb in ["workspace-next", "desk-next"] {
            assert_eq!(
                response(&mut target_request(manager.clone(), 1, verb, Some("2")))["error"],
                "invalidRequest",
                "{verb}"
            );
        }
        for bad in ["workspace-next --no-wrap", "desk-next --wrap"] {
            assert_eq!(
                response(&mut request(manager.clone(), 1, bad))["error"],
                "unknownCommand",
                "{bad}"
            );
        }
    }
}
