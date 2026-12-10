//! Running one command on a host through `ssh`.
//!
//! The install is a few short commands (detect, check, copy, verify, finish). Each is one `ssh host <command>`; with the ControlMaster of
//! [`SshOptions`] they share one login. The command goes to the remote shell as one string, as `ssh` does with its arguments joined.

use crate::spawn::SpawnRetrying as _;
use crate::ssh::{build_args, classify, SshEndpoint, SshOptions};
use async_trait::async_trait;
use desk_model::{DeskError, DeskResult, ErrorCode};
use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// What a remote command printed and how it ended.
#[derive(Debug, Clone, Default)]
pub struct Output {
    /// `None` when the process was killed by a signal.
    pub code: Option<i32>,
    pub stdout: Vec<u8>,
    pub stderr: String,
}

impl Output {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.stdout).into_owned()
    }
    pub fn success(&self) -> bool {
        self.code == Some(0)
    }
}

/// A host the app can run commands on.
#[async_trait]
pub trait Remote: Send + Sync {
    /// The host, as a person reads it (`dev@box`).
    fn describe(&self) -> String;
    /// Runs `command` in the remote shell, with `stdin` as its input (then closed). A failure of `ssh` itself (unknown host key, refused login,
    /// unreachable host) is an `Err` in plain words; a command that fails is an `Ok` with its exit code.
    async fn run(&self, command: &str, stdin: Vec<u8>, timeout: Duration) -> DeskResult<Output>;
}

/// [`Remote`] over the `ssh` program.
#[derive(Debug, Clone)]
pub struct SshRemote {
    endpoint: SshEndpoint,
    options: SshOptions,
}

impl SshRemote {
    pub fn new(endpoint: SshEndpoint, options: SshOptions) -> Self {
        Self { endpoint, options }
    }

    pub fn endpoint(&self) -> &SshEndpoint {
        &self.endpoint
    }

    pub fn shared(self) -> Arc<dyn Remote> {
        Arc::new(self)
    }

    /// The arguments of `ssh` for a remote command (the program name is not part of it).
    pub fn args_for(&self, command: &[&str]) -> Vec<String> {
        let mut args = build_args(&self.endpoint, &self.options);
        // `build_args` ends with the Docker command; keep what comes up to the destination and put ours after it.
        if let Some(at) = args.iter().rposition(|a| *a == self.endpoint.destination) {
            args.truncate(at + 1);
        }
        args.extend(command.iter().map(|s| s.to_string()));
        args
    }

    /// Makes the folder of control sockets (private to the user) before `ssh` starts.
    pub fn prepare(&self) -> DeskResult<()> {
        make_control_dir(&self.options)
    }

    pub fn program(&self) -> &std::path::Path {
        &self.options.program
    }
}

/// The error when `ssh` is not there or cannot start.
pub(crate) fn spawn_error(e: &std::io::Error) -> DeskError {
    if e.kind() == std::io::ErrorKind::NotFound {
        DeskError::new(
            ErrorCode::CommandFailed,
            "The ssh command is not installed on this computer",
        )
        .with_recovery("Install the OpenSSH client, then try again")
    } else {
        DeskError::new(ErrorCode::CommandFailed, format!("Cannot start ssh: {e}"))
    }
}

pub(crate) fn make_control_dir(options: &SshOptions) -> DeskResult<()> {
    use std::os::unix::fs::PermissionsExt;
    if let Some(dir) = &options.control_dir {
        std::fs::create_dir_all(dir)
            .and_then(|_| std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)))
            .map_err(|e| {
                DeskError::new(
                    ErrorCode::CommandFailed,
                    format!("Cannot create {}: {e}", dir.display()),
                )
            })?;
    }
    Ok(())
}

#[async_trait]
impl Remote for SshRemote {
    fn describe(&self) -> String {
        self.endpoint.destination.clone()
    }

    async fn run(&self, command: &str, stdin: Vec<u8>, timeout: Duration) -> DeskResult<Output> {
        make_control_dir(&self.options)?;
        let args = self.args_for(&[command]);
        let program = self.options.program.clone();
        let (tx, rx) = async_channel::bounded(1);
        std::thread::spawn(move || {
            let _ = tx.send_blocking(run_blocking(&program, &args, stdin, timeout));
        });
        let output = rx.recv().await.map_err(|_| {
            DeskError::new(
                ErrorCode::CommandFailed,
                "The ssh command stopped unexpectedly",
            )
        })??;
        // 255 is ssh's own failure; a killed ssh has no code.
        if output.code == Some(255) || output.code.is_none() {
            return Err(classify(&self.endpoint, &output.stderr, output.code));
        }
        Ok(output)
    }
}

fn run_blocking(
    program: &std::path::Path,
    args: &[String],
    stdin: Vec<u8>,
    timeout: Duration,
) -> DeskResult<Output> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn_retrying()
        .map_err(|e| spawn_error(&e))?;
    let mut input = child.stdin.take().expect("piped stdin");
    let mut out = child.stdout.take().expect("piped stdout");
    let mut err = child.stderr.take().expect("piped stderr");
    // Three threads so no pipe fills while another is waited on. A command that stops reading its input early (a failed `cat`) breaks the
    // pipe: that is not an error of ours, its exit code says what happened.
    let writer = std::thread::spawn(move || {
        let _ = input.write_all(&stdin);
    });
    let stdout = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = out.read_to_end(&mut bytes);
        bytes
    });
    let stderr = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = err.read_to_end(&mut bytes);
        bytes
    });
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) if started.elapsed() > timeout => {
                let _ = child.kill();
                let _ = child.wait();
                break Err(
                    DeskError::new(ErrorCode::Timeout, "The host did not answer in time")
                        .with_recovery(
                            "Check that the host is on and the network is up, then try again",
                        ),
                );
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(10)),
            Err(e) => {
                break Err(DeskError::new(
                    ErrorCode::CommandFailed,
                    format!("ssh stopped unexpectedly: {e}"),
                ))
            }
        }
    };
    let _ = writer.join();
    let stdout = stdout.join().unwrap_or_default();
    let stderr = stderr.join().unwrap_or_default();
    let status = status?;
    Ok(Output {
        code: status.code(),
        stdout,
        stderr: String::from_utf8_lossy(&stderr).into_owned(),
    })
}
