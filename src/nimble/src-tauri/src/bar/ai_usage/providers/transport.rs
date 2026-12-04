//! Bounded, non-interactive I/O. Never surface provider payloads, CLI output or credentials in errors.

use std::ffi::{OsStr, OsString};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, sync_channel};
use std::time::{Duration, Instant};

use serde_json::Value;

use super::Error;
use crate::runtime::executor::command_search_path;

const MAX_RESPONSE: u64 = 1024 * 1024;
const HTTP_TIMEOUT: Duration = Duration::from_secs(10);

pub(super) fn command(program: &str) -> Command {
    let mut command = Command::new(program);
    command
        .env(
            "PATH",
            tool_path(
                std::env::var_os("PATH").as_deref(),
                std::env::var_os("HOME").as_deref(),
            ),
        )
        .current_dir("/private/tmp");
    command
}

fn tool_path(inherited: Option<&OsStr>, home: Option<&OsStr>) -> OsString {
    // A relative or empty PATH entry would look for the tool inside the shared /private/tmp.
    let search = command_search_path(inherited, home);
    std::env::join_paths(std::env::split_paths(&search).filter(|path| path.is_absolute()))
        .expect("joining a subset of PATH entries")
}

pub(super) fn http_status(code: u16) -> Error {
    match code {
        401 | 403 => Error::SignIn,
        429 => Error::RateLimited,
        _ => Error::Http(code),
    }
}

fn connection_error(error: reqwest::Error) -> Error {
    if error.is_timeout() {
        Error::TimedOut
    } else {
        Error::Unavailable
    }
}

/// Executes a fixed HTTPS request without redirecting a user's login.
pub(super) fn get(url: &str, token: &str, headers: &[(&str, &str)]) -> Result<Value, Error> {
    tauri::async_runtime::block_on(async {
        if rustls::crypto::CryptoProvider::get_default().is_none() {
            let _ = rustls::crypto::ring::default_provider().install_default();
        }
        let client = reqwest::Client::builder()
            .user_agent("Nimble")
            .https_only(true)
            .redirect(reqwest::redirect::Policy::none())
            .timeout(HTTP_TIMEOUT)
            .build()
            .map_err(connection_error)?;
        let mut request = client.get(url).bearer_auth(token);
        for &(name, value) in headers {
            request = request.header(name, value);
        }
        let mut response = request.send().await.map_err(connection_error)?;
        if !response.status().is_success() {
            return Err(http_status(response.status().as_u16()));
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(connection_error)? {
            if bytes.len() + chunk.len() > MAX_RESPONSE as usize {
                return Err(Error::InvalidResponse);
            }
            bytes.extend_from_slice(&chunk);
        }
        serde_json::from_slice(&bytes).map_err(|_| Error::InvalidResponse)
    })
}

pub(super) struct Process(Child);

impl Process {
    fn start(command: &mut Command, stdin: Stdio, stderr: Stdio) -> Result<Self, Error> {
        command
            .stdin(stdin)
            .stdout(Stdio::piped())
            .stderr(stderr)
            .process_group(0)
            .spawn()
            .map(Self)
            .map_err(|error| {
                if error.kind() == std::io::ErrorKind::NotFound {
                    Error::Missing
                } else {
                    Error::Unavailable
                }
            })
    }

    pub(super) fn rpc(command: &mut Command) -> Result<(Self, Receiver<Vec<u8>>), Error> {
        let mut process = Self::start(command, Stdio::piped(), Stdio::null())?;
        let output = process.0.stdout.take().ok_or(Error::Unavailable)?;
        let (send, receive) = sync_channel(16);
        std::thread::spawn(move || {
            let mut output = BufReader::new(output);
            loop {
                let mut line = Vec::new();
                match (&mut output)
                    .take(MAX_RESPONSE + 1)
                    .read_until(b'\n', &mut line)
                {
                    Ok(n) if n > 0 && n as u64 <= MAX_RESPONSE => {
                        if send.send(line).is_err() {
                            break;
                        }
                    }
                    _ => break,
                }
            }
        });
        Ok((process, receive))
    }

    pub(super) fn send(&mut self, message: &Value) -> Result<(), Error> {
        let input = self.0.stdin.as_mut().ok_or(Error::Unavailable)?;
        serde_json::to_writer(&mut *input, message).map_err(|_| Error::Unavailable)?;
        input.write_all(b"\n").map_err(|_| Error::Unavailable)
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        if !matches!(self.0.try_wait(), Ok(Some(_))) {
            // SAFETY: the process leads its own group. A negative PID signals that group.
            unsafe { libc::kill(-(self.0.id() as libc::pid_t), libc::SIGKILL) };
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

pub(super) fn receive<T>(output: &Receiver<T>, deadline: Instant) -> Result<T, Error> {
    let remaining = deadline
        .checked_duration_since(Instant::now())
        .ok_or(Error::TimedOut)?;
    output.recv_timeout(remaining).map_err(|error| match error {
        RecvTimeoutError::Timeout => Error::TimedOut,
        RecvTimeoutError::Disconnected => Error::Unavailable,
    })
}

fn capture_pipe(pipe: impl Read + Send + 'static) -> Receiver<Result<Vec<u8>, Error>> {
    let (send, output) = sync_channel(1);
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let result = pipe
            .take(MAX_RESPONSE + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| Error::Unavailable)
            .and_then(|n| {
                if n as u64 > MAX_RESPONSE {
                    Err(Error::InvalidResponse)
                } else {
                    Ok(bytes)
                }
            });
        let _ = send.send(result);
    });
    output
}

fn cli_error(stdout: &[u8], stderr: &[u8]) -> Error {
    // Inspect diagnostics only to classify them. Never surface raw CLI output.
    for output in [stderr, stdout] {
        let lower = String::from_utf8_lossy(output).to_ascii_lowercase();
        if lower
            .split(|ch: char| !ch.is_ascii_alphanumeric())
            .any(|word| word == "429")
            || lower.contains("resource_exhausted")
            || lower.contains("too many requests")
            || lower.contains("rate limit")
        {
            return Error::RateLimited;
        }
    }
    Error::SignIn
}

/// Gets stdout from a CLI, never forwarding stdout or stderr to Nimble's logs.
pub(super) fn capture(command: &mut Command, timeout: Duration) -> Result<Vec<u8>, Error> {
    let deadline = Instant::now() + timeout;
    let mut process = Process::start(command, Stdio::null(), Stdio::piped())?;
    let output = capture_pipe(process.0.stdout.take().ok_or(Error::Unavailable)?);
    let error = capture_pipe(process.0.stderr.take().ok_or(Error::Unavailable)?);
    let bytes = receive(&output, deadline)??;
    let diagnostics = receive(&error, deadline)??;
    loop {
        match process.0.try_wait().map_err(|_| Error::Unavailable)? {
            Some(status) => {
                return if status.success() {
                    Ok(bytes)
                } else {
                    Err(cli_error(&bytes, &diagnostics))
                };
            }
            None if Instant::now() >= deadline => return Err(Error::TimedOut),
            None => std::thread::sleep(Duration::from_millis(10)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_statuses_without_echoing_requests_or_body() {
        assert_eq!(http_status(401), Error::SignIn);
        assert_eq!(http_status(403), Error::SignIn);
        assert_eq!(http_status(429), Error::RateLimited);
        assert_eq!(http_status(307), Error::Http(307));
    }

    #[test]
    fn uses_absolute_search_paths_from_finder_and_the_terminal() {
        let home = Some(OsStr::new("/Users/test"));
        let inherited = Some(OsStr::new("/custom/bin::.:relative/bin:/usr/bin"));
        let path = tool_path(inherited, home);
        let directories: Vec<_> = std::env::split_paths(&path).collect();
        assert!(directories.iter().all(|directory| directory.is_absolute()));
        assert_eq!(directories[0], std::path::Path::new("/custom/bin"));
        assert_eq!(directories[1], std::path::Path::new("/usr/bin"));
        assert!(directories.contains(&"/opt/homebrew/bin".into()));
        assert!(directories.contains(&"/Users/test/.local/bin".into()));
    }

    #[test]
    fn classifies_cli_failures_without_showing_diagnostics() {
        assert_eq!(
            capture(
                command("/bin/sh").args(["-c", "printf 'HTTP 429: too many requests' >&2; exit 1"]),
                Duration::from_secs(2)
            ),
            Err(Error::RateLimited)
        );
        assert_eq!(
            cli_error(br#"{"error":{"status":"RESOURCE_EXHAUSTED"}}"#, b""),
            Error::RateLimited
        );
        assert_eq!(
            cli_error(b"", b"sign-in required (HTTP 403)"),
            Error::SignIn
        );
    }

    #[test]
    fn captures_a_command_and_times_out_if_stdout_never_closes() {
        assert_eq!(
            capture(command("/bin/echo").arg("ready"), Duration::from_secs(2)),
            Ok(b"ready\n".to_vec())
        );
        assert_eq!(
            capture(command("/bin/sleep").arg("10"), Duration::from_millis(100)),
            Err(Error::TimedOut)
        );
    }
}
