//! The SSH transport: `ssh [options] [user@]host docker system dial-stdio`, the stdin and stdout of that process are the byte stream.
//!
//! Counterpart of what `docker -H ssh://host` does. Each [`Transport::connect`] starts one `ssh`; with ControlMaster the second and
//! later ones reuse the first TCP connection and login (spike S1 in `docs/test-cases-ssh.md` has the numbers).
//!
//! `ssh` cannot say "I connected" before the engine speaks, so a failure shows when the first bytes are written or read: the stream
//! then waits for `ssh` to exit and turns its standard error into a plain error ([`crate::ssh::classify`]).

use crate::docker::errors;
use crate::docker::transport::{ByteStream, StreamHandle, Transport};
use crate::spawn::SpawnRetrying as _;
use crate::ssh::{build_args, classify, SshEndpoint, SshOptions};
use async_io::{Async, Timer};
use async_trait::async_trait;
use desk_model::{DeskError, DeskResult, ErrorCode};
use futures_lite::io::{AsyncReadExt, AsyncWriteExt};
use std::fs::File;
use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Opens Docker connections through `ssh`.
#[derive(Debug, Clone)]
pub struct SshTransport {
    endpoint: SshEndpoint,
    options: SshOptions,
}

impl SshTransport {
    pub fn new(endpoint: SshEndpoint) -> Self {
        Self {
            endpoint,
            options: SshOptions::default(),
        }
    }

    pub fn with_options(mut self, options: SshOptions) -> Self {
        self.options = options;
        self
    }

    /// The directory for the ControlMaster sockets (the app's own, never `~/.ssh`).
    pub fn with_control_dir(mut self, dir: impl Into<std::path::PathBuf>) -> Self {
        self.options.control_dir = Some(dir.into());
        self
    }

    pub fn with_program(mut self, program: impl Into<std::path::PathBuf>) -> Self {
        self.options.program = program.into();
        self
    }

    pub fn endpoint(&self) -> &SshEndpoint {
        &self.endpoint
    }

    /// The full command line, for logs and tests.
    pub fn command_line(&self) -> Vec<String> {
        let mut line = vec![self.options.program.display().to_string()];
        line.extend(build_args(&self.endpoint, &self.options));
        line
    }
}

#[async_trait]
impl Transport for SshTransport {
    async fn connect(&self) -> DeskResult<StreamHandle> {
        if let Some(dir) = &self.options.control_dir {
            prepare_control_dir(dir)?;
        }
        let mut command = Command::new(&self.options.program);
        command
            .args(build_args(&self.endpoint, &self.options))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command.spawn_retrying().map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                DeskError::new(
                    ErrorCode::CommandFailed,
                    "The ssh command is not installed on this computer",
                )
                .with_recovery("Install the OpenSSH client, then try again")
            } else {
                DeskError::new(ErrorCode::CommandFailed, format!("Cannot start ssh: {e}"))
            }
        })?;
        let wrap = |e: std::io::Error| {
            DeskError::new(ErrorCode::CommandFailed, format!("Cannot start ssh: {e}"))
        };
        let stdin = File::from(std::os::fd::OwnedFd::from(
            child.stdin.take().expect("piped stdin"),
        ));
        let stdout = File::from(std::os::fd::OwnedFd::from(
            child.stdout.take().expect("piped stdout"),
        ));
        let stderr = child.stderr.take().expect("piped stderr");
        let captured = Arc::new(Captured::default());
        {
            let captured = captured.clone();
            std::thread::spawn(move || captured.drain(stderr));
        }
        Ok(Arc::new(SshByteStream {
            stdin: Async::new(stdin).map_err(wrap)?,
            stdout: Async::new(stdout).map_err(wrap)?,
            child: Mutex::new(child),
            captured,
            closed: AtomicBool::new(false),
            endpoint: self.endpoint.clone(),
        }))
    }

    fn describe(&self) -> String {
        self.endpoint.describe()
    }
}

/// Makes the directory of control sockets, private to this user (ssh refuses a control socket in an open directory).
fn prepare_control_dir(dir: &std::path::Path) -> DeskResult<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(dir)
        .and_then(|_| std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)))
        .map_err(|e| {
            DeskError::new(
                ErrorCode::CommandFailed,
                format!("Cannot create {}: {e}", dir.display()),
            )
        })
}

/// What `ssh` wrote on standard error, read by a thread so a full pipe never stops it.
#[derive(Default)]
struct Captured {
    text: Mutex<Vec<u8>>,
    done: AtomicBool,
}

const STDERR_LIMIT: usize = 16 * 1024;

impl Captured {
    fn drain(&self, mut stderr: impl Read) {
        let mut buffer = [0u8; 4096];
        while let Ok(n) = stderr.read(&mut buffer) {
            if n == 0 {
                break;
            }
            let mut text = self.text.lock().unwrap();
            let room = STDERR_LIMIT.saturating_sub(text.len());
            text.extend_from_slice(&buffer[..n.min(room)]);
        }
        self.done.store(true, Ordering::SeqCst);
    }

    fn snapshot(&self) -> String {
        String::from_utf8_lossy(&self.text.lock().unwrap()).into_owned()
    }
}

struct SshByteStream {
    stdin: Async<File>,
    stdout: Async<File>,
    child: Mutex<Child>,
    captured: Arc<Captured>,
    closed: AtomicBool,
    endpoint: SshEndpoint,
}

impl SshByteStream {
    /// `ssh` has stopped talking: wait (briefly) for its exit and its last words, and say why.
    async fn failure(&self) -> DeskError {
        let mut code = None;
        let mut exited = false;
        for _ in 0..100 {
            let status = self.child.lock().unwrap().try_wait();
            if let Ok(Some(status)) = status {
                code = status.code();
                exited = true;
                break;
            }
            Timer::after(Duration::from_millis(20)).await;
        }
        if !exited {
            let _ = self.child.lock().unwrap().kill();
            return errors::connection_closed();
        }
        // The pipe may still hold the last lines for a moment.
        for _ in 0..50 {
            if self.captured.done.load(Ordering::SeqCst) {
                break;
            }
            Timer::after(Duration::from_millis(10)).await;
        }
        let stderr = self.captured.snapshot();
        if code == Some(0) && stderr.trim().is_empty() {
            return errors::connection_closed();
        }
        classify(&self.endpoint, &stderr, code)
    }
}

#[async_trait]
impl ByteStream for SshByteStream {
    async fn send(&self, bytes: &[u8]) -> DeskResult<()> {
        if self.closed.load(Ordering::SeqCst) {
            return Err(errors::connection_closed());
        }
        let mut writer = &self.stdin;
        let written = match writer.write_all(bytes).await {
            Ok(()) => writer.flush().await,
            Err(e) => Err(e),
        };
        match written {
            Ok(()) => Ok(()),
            Err(_) if self.closed.load(Ordering::SeqCst) => Err(errors::connection_closed()),
            Err(_) => Err(self.failure().await),
        }
    }

    async fn receive(&self) -> DeskResult<Option<Vec<u8>>> {
        if self.closed.load(Ordering::SeqCst) {
            return Ok(None);
        }
        let mut buffer = vec![0u8; 64 * 1024];
        let mut reader = &self.stdout;
        match reader.read(&mut buffer).await {
            Ok(n) if n > 0 => {
                buffer.truncate(n);
                Ok(Some(buffer))
            }
            _ if self.closed.load(Ordering::SeqCst) => Ok(None),
            Ok(_) => {
                // End of stream. A clean exit with nothing on standard error is a normal end; anything else says why.
                match self.failure().await {
                    e if e.message == errors::connection_closed().message => {
                        let clean = matches!(
                            self.child.lock().unwrap().try_wait(),
                            Ok(Some(status)) if status.success()
                        );
                        if clean {
                            Ok(None)
                        } else {
                            Err(e)
                        }
                    }
                    e => Err(e),
                }
            }
            Err(_) => Err(self.failure().await),
        }
    }

    fn close(&self) {
        if !self.closed.swap(true, Ordering::SeqCst) {
            // Killing the client leaves the ControlMaster (and so the connection to the host) alone.
            let _ = self.child.lock().unwrap().kill();
        }
    }
}

impl Drop for SshByteStream {
    fn drop(&mut self) {
        self.close();
        let _ = self.child.lock().unwrap().wait();
    }
}
