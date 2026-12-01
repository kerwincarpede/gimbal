//! Version 1 uses newline-delimited JSON over a socket inside a private directory.

use super::Manager;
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

pub(super) fn host(manager: Arc<Manager>) -> io::Result<()> {
    let (listener, lock) = listen(&directory()?)?;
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
struct Request {
    version: u64,
    command: String,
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
    struct Subscription<'a>(&'a AtomicUsize);
    impl Drop for Subscription<'_> {
        fn drop(&mut self) {
            self.0.fetch_sub(1, Ordering::Relaxed);
        }
    }
    let _subscription = (req.command == "subscribe").then(|| {
        manager.subscribers.fetch_add(1, Ordering::Relaxed);
        Subscription(&manager.subscribers)
    });
    manager.refresh();
    let mut state = manager.state.lock().unwrap();
    if let Some(action) = crate::tiling::actions::Action::parse(&req.command) {
        drop(state);
        let (response, rx) = std::sync::mpsc::channel();
        let result = manager
            .events
            .get()
            .ok_or("Manager is starting.".to_string())
            .and_then(|tx| {
                tx.send(super::Event::Command(action, response))
                    .map_err(|_| "Manager stopped.".to_string())?;
                rx.recv().map_err(|_| "Manager stopped.".to_string())?
            });
        let mut reply = manager.state.lock().unwrap().snapshot();
        if let Err(e) = result {
            reply["error"] = json!(e);
        }
        return write_json(&mut stream, &reply);
    }
    match req.command.as_str() {
        "status" | "snapshot" | "subscribe" => {}
        "enable" | "disable" => {
            let enable = req.command == "enable";
            if enable
                && (!state.observation.supported
                    || state.observation.conflict.is_some()
                    || !state.observation.permission)
            {
                let mut reply = state.snapshot();
                reply["error"] = json!(if !state.observation.supported {
                    "unsupported"
                } else if state.observation.conflict.is_some() {
                    "conflict"
                } else {
                    "permissionRequired"
                });
                drop(state);
                return write_json(&mut stream, &reply);
            }
            if state.requested != enable || (!enable && state.paused) {
                state.requested = enable;
                // Disabling ends a pause, so the next enable tiles at once.
                state.paused &= enable;
                state.revision += 1;
                manager.changed.notify_all();
            }
        }
        "pause" | "resume" => {
            let pause = req.command == "pause";
            if state.paused != pause {
                state.paused = pause;
                state.revision += 1;
                manager.changed.notify_all();
            }
        }
        "restore" => {
            // The manager loop moves the windows back on its next tick.
            state.restore = true;
            state.requested = false;
            state.paused = false;
            state.revision += 1;
            manager.changed.notify_all();
        }
        _ => {
            drop(state);
            return write_json(&mut stream, &json!({"version":1,"error":"unknownCommand"}));
        }
    }
    if !matches!(req.command.as_str(), "status" | "snapshot" | "subscribe")
        && let Some(tx) = manager.events.get()
    {
        let _ = tx.send(super::Event::Wake);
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

pub(super) fn client(command: &str) -> Result<(), String> {
    let dir = directory().map_err(stopped)?;
    private(&dir).map_err(stopped)?;
    let mut stream = UnixStream::connect(dir.join("v1.sock")).map_err(stopped)?;
    let io_error = |e: io::Error| e.to_string();
    stream
        .set_read_timeout(Some(Duration::from_secs(45)))
        .map_err(io_error)?;
    write_json(&mut stream, &json!({"version":1,"command":command})).map_err(io_error)?;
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
        let (mut client, server) = UnixStream::pair().unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        thread::spawn(move || {
            let _ = serve(server, &manager);
        });
        write_json(&mut client, &json!({"version":version,"command":command})).unwrap();
        BufReader::new(client)
    }
    fn response(client: &mut BufReader<UnixStream>) -> Value {
        let mut line = String::new();
        client.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap()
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
        assert_eq!(enabled, response(&mut request(manager, 1, "subscribe")));
    }
    #[test]
    fn disable_releases_ownership_and_notifies_subscribers_once() {
        let manager = manager();
        let mut subscriber = request(manager.clone(), 1, "subscribe");
        assert_eq!(response(&mut subscriber)["ownership"], "disabled");
        let enabled = response(&mut request(manager.clone(), 1, "enable"));
        assert_eq!(enabled["ownership"], "manager");
        assert_eq!(response(&mut subscriber), enabled);
        let disabled = response(&mut request(manager.clone(), 1, "disable"));
        assert_eq!(disabled["ownership"], "disabled");
        assert_eq!(disabled["enabled"], false);
        assert_eq!(disabled["revision"], 2);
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
        assert!(manager.state.lock().unwrap().restore);
        response(&mut request(manager.clone(), 1, "pause"));
        let disabled = response(&mut request(manager, 1, "disable"));
        assert_eq!(disabled["paused"], false);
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
}
