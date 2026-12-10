//! ssh: the pure parts of the SSH transport: parsing a destination, building the `ssh` command line, and turning what `ssh` says on
//! standard error into plain errors (unknown host key, refused credentials, unreachable host, timeout, no Docker on the host).
//!
//! The process and the byte stream are in `docker::transport::ssh` ([`transport`] below); nothing here starts a process.
//! The app never reads keys and never accepts a host key for the person: `ssh` does the first, the person does the second in a
//! terminal (see [`terminal_command`]). Never `StrictHostKeyChecking=no`.

use desk_model::{DeskError, ErrorCode};
use std::path::{Path, PathBuf};

/// The transport itself lives with the other transports; it is declared here so `docker/transport/mod.rs` stays untouched.
#[path = "../docker/transport/ssh.rs"]
pub mod transport;
pub use transport::SshTransport;

/// Where to connect: `[user@]host[:port]`, an `ssh://[user@]host[:port][/socket]` URL, or an alias of `~/.ssh/config`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SshEndpoint {
    /// `[user@]host`, exactly what is given to `ssh`.
    pub destination: String,
    pub port: Option<u16>,
    /// The Docker socket on the host when it is not the default one (`/run/user/1000/docker.sock`).
    pub socket: Option<String>,
}

impl SshEndpoint {
    /// Parses what a person types or a Docker context holds. A destination that starts with `-` or holds a space is refused: it
    /// would reach `ssh` as an option.
    pub fn parse(text: &str) -> Result<Self, DeskError> {
        let invalid = |why: &str| {
            DeskError::new(
                ErrorCode::InvalidInput,
                format!("\"{text}\" is not an SSH address: {why}"),
            )
            .with_recovery("Use the form user@host or user@host:port")
        };
        let mut rest = text.trim();
        let mut from_url = false;
        if let Some(stripped) = rest.strip_prefix("ssh://") {
            rest = stripped;
            from_url = true;
        }
        let mut socket = None;
        if from_url {
            if let Some((authority, path)) = rest.split_once('/') {
                if !path.is_empty() {
                    socket = Some(format!("/{path}"));
                }
                rest = authority;
            }
        }
        if rest.is_empty() {
            return Err(invalid("it is empty"));
        }
        if rest.starts_with('-') || rest.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(invalid("it holds a space or starts with a dash"));
        }
        let (destination, port) = split_port(rest).map_err(|why| invalid(&why))?;
        if destination.is_empty() || destination.ends_with('@') {
            return Err(invalid("the host is missing"));
        }
        Ok(Self {
            destination,
            port,
            socket,
        })
    }

    pub fn with_socket(mut self, socket: impl Into<String>) -> Self {
        self.socket = Some(socket.into());
        self
    }

    /// The host without the user, for messages.
    pub fn host(&self) -> &str {
        self.destination
            .rsplit_once('@')
            .map_or(self.destination.as_str(), |(_, h)| h)
    }

    /// `ssh://user@host:port`, for logs and the connection list.
    pub fn describe(&self) -> String {
        let mut out = format!("ssh://{}", self.destination);
        if let Some(port) = self.port {
            out.push_str(&format!(":{port}"));
        }
        if let Some(socket) = &self.socket {
            out.push_str(socket);
        }
        out
    }
}

/// `host:port` (a bracketed IPv6 address `[::1]:22` too). A bare IPv6 address with several colons has no port.
fn split_port(text: &str) -> Result<(String, Option<u16>), String> {
    let (user, host) = match text.rsplit_once('@') {
        Some((u, h)) => (Some(u), h),
        None => (None, text),
    };
    let with_user = |h: &str| match user {
        Some(u) => format!("{u}@{h}"),
        None => h.to_string(),
    };
    if let Some(inner) = host.strip_prefix('[') {
        let (addr, after) = inner.split_once(']').ok_or("the ] is missing")?;
        return match after.strip_prefix(':') {
            Some(p) => Ok((with_user(addr), Some(parse_port(p)?))),
            None if after.is_empty() => Ok((with_user(addr), None)),
            None => Err("text after the ]".into()),
        };
    }
    if host.matches(':').count() == 1 {
        let (h, p) = host.split_once(':').unwrap_or((host, ""));
        return Ok((with_user(h), Some(parse_port(p)?)));
    }
    Ok((with_user(host), None))
}

fn parse_port(text: &str) -> Result<u16, String> {
    match text.parse::<u16>() {
        Ok(p) if p > 0 => Ok(p),
        _ => Err(format!("\"{text}\" is not a port")),
    }
}

/// How the engine is reached on the host.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RemoteCommand {
    /// `docker system dial-stdio` (what `docker -H ssh://` runs).
    #[default]
    DockerDialStdio,
    /// `nc -U <socket>`, for a host that has the socket but no `docker` command.
    NetcatSocket,
}

/// What differs between runs of the transport.
#[derive(Debug, Clone)]
pub struct SshOptions {
    /// The `ssh` program (`ssh` on `PATH`; tests give a fake).
    pub program: PathBuf,
    /// The app's own directory for ControlMaster sockets (`<app dir>/cm-%C`). `None` turns multiplexing off.
    pub control_dir: Option<PathBuf>,
    /// Seconds ssh waits for the TCP connection (`ConnectTimeout`).
    pub connect_timeout_secs: u32,
    pub remote: RemoteCommand,
}

impl Default for SshOptions {
    fn default() -> Self {
        Self {
            program: PathBuf::from("ssh"),
            control_dir: None,
            connect_timeout_secs: 10,
            remote: RemoteCommand::default(),
        }
    }
}

/// A control socket path is a unix socket path: about 104 bytes at most, and ssh adds `.` and 16 random characters while it binds.
const CONTROL_PATH_LIMIT: usize = 100;

/// The control path pattern, or `None` when the directory is so deep that the socket could not be bound (then no multiplexing).
pub fn control_path(dir: &Path) -> Option<String> {
    let pattern = format!("{}/cm-%C", dir.display());
    // `%C` is a 40-character hash; ssh adds a dot and 16 characters.
    let expanded = pattern.len() - 2 + 40 + 17;
    (expanded <= CONTROL_PATH_LIMIT && !pattern.contains(char::is_whitespace)).then_some(pattern)
}

/// The arguments for `ssh` (the program name is not part of it).
pub fn build_args(endpoint: &SshEndpoint, options: &SshOptions) -> Vec<String> {
    let mut args: Vec<String> = Vec::new();
    let mut opt = |value: String| {
        args.push("-o".into());
        args.push(value);
    };
    // Never ask a question: no passphrase prompt, no host key prompt. Unknown keys are refused and read as a plain error.
    opt("BatchMode=yes".into());
    opt(format!("ConnectTimeout={}", options.connect_timeout_secs));
    opt("ServerAliveInterval=15".into());
    opt("ServerAliveCountMax=3".into());
    if let Some(pattern) = options.control_dir.as_deref().and_then(control_path) {
        opt("ControlMaster=auto".into());
        opt(format!("ControlPath={pattern}"));
        opt("ControlPersist=60".into());
    }
    if let Some(port) = endpoint.port {
        args.push("-p".into());
        args.push(port.to_string());
    }
    args.push(endpoint.destination.clone());
    match (options.remote, &endpoint.socket) {
        (RemoteCommand::NetcatSocket, socket) => {
            args.push("nc".into());
            args.push("-U".into());
            args.push(
                socket
                    .clone()
                    .unwrap_or_else(|| "/var/run/docker.sock".into()),
            );
        }
        (RemoteCommand::DockerDialStdio, Some(socket)) => {
            args.push("docker".into());
            args.push("--host".into());
            args.push(format!("unix://{socket}"));
            args.push("system".into());
            args.push("dial-stdio".into());
        }
        (RemoteCommand::DockerDialStdio, None) => {
            args.extend(["docker", "system", "dial-stdio"].map(String::from));
        }
    }
    args
}

/// The command the app's terminal runs so the person can accept an unknown host key themselves (`ssh -p 2222 user@host`).
pub fn terminal_command(endpoint: &SshEndpoint) -> String {
    match endpoint.port {
        Some(port) => format!("ssh -p {port} {}", endpoint.destination),
        None => format!("ssh {}", endpoint.destination),
    }
}

/// Turns what `ssh` (or the remote shell) wrote on standard error, and its exit code, into a plain error.
///
/// `exit_code` is `None` when the process was killed by a signal. Docker's own words win over ssh's: "permission denied" from the
/// Docker socket is not a failed login.
pub fn classify(endpoint: &SshEndpoint, stderr: &str, exit_code: Option<i32>) -> DeskError {
    let lower = stderr.to_lowercase();
    let has = |needle: &str| lower.contains(needle);
    let host = endpoint.host();

    if has("permission denied while trying to connect to the docker")
        || has("connect: permission denied")
    {
        return DeskError::new(
            ErrorCode::PermissionDenied,
            format!("You are not allowed to use Docker on {host}"),
        )
        .with_recovery("On the host, add the user to the docker group, then sign in again");
    }
    if has("cannot connect to the docker daemon") || has("is the docker daemon running") {
        return DeskError::new(
            ErrorCode::DockerUnreachable,
            format!("Docker is not running on {host}"),
        )
        .with_recovery("Start Docker on the host, then try again");
    }
    if has("remote host identification has changed") {
        return DeskError::new(
            ErrorCode::HostKeyUnknown,
            format!("The host key of {host} has changed"),
        )
        .with_recovery(format!(
            "Someone may be intercepting the connection. If you expected the change, remove the old key with ssh-keygen -R {host}, then run {} in a terminal",
            terminal_command(endpoint)
        ));
    }
    if has("host key verification failed") || has("host key is known") {
        return DeskError::new(
            ErrorCode::HostKeyUnknown,
            format!("{host} is not a known host yet"),
        )
        .with_recovery(format!(
            "Open a terminal, run {} and accept the host key yourself, then try again",
            terminal_command(endpoint)
        ));
    }
    if has("permission denied")
        || has("too many authentication failures")
        || has("no supported authentication methods")
        || has("authentication failed")
        || has("no more authentication methods")
    {
        return DeskError::new(
            ErrorCode::AuthFailed,
            format!("{host} refused the login"),
        )
        .with_recovery(
            "Check the user name and that your key is loaded (ssh-add), then try again. Colima Desk never asks for a password",
        );
    }
    if has("timed out") || has("timeout") {
        return DeskError::new(ErrorCode::Timeout, format!("{host} did not answer in time"))
            .with_recovery("Check that the host is on and the network is up, then try again");
    }
    let docker_missing = (has("docker") && (has("not found") || has("no such file")))
        || has("no such file or directory") && has("docker.sock")
        || exit_code == Some(127);
    if docker_missing {
        return DeskError::new(
            ErrorCode::DockerMissing,
            format!("Docker is not installed on {host}"),
        )
        .with_recovery("Install Docker on the host, or choose a different socket path");
    }
    if has("could not resolve hostname")
        || has("name or service not known")
        || has("nodename nor servname")
        || has("connection refused")
        || has("no route to host")
        || has("network is unreachable")
        || has("host is down")
        || has("connection reset")
        || has("connection closed by")
        || has("kex_exchange_identification")
        || has("broken pipe")
    {
        return DeskError::new(
            ErrorCode::HostUnreachable,
            format!("Cannot reach {host}: {}", first_line(stderr)),
        )
        .with_recovery("Check the address and that the host is on, then try again");
    }
    let detail = first_line(stderr);
    if detail.is_empty() {
        return DeskError::new(
            ErrorCode::HostUnreachable,
            format!("The connection to {host} closed unexpectedly"),
        )
        .with_recovery("Try again");
    }
    DeskError::new(
        ErrorCode::CommandFailed,
        format!("ssh to {host} failed: {detail}"),
    )
}

/// The first non-empty line without the `ssh:` prefix, for the message.
fn first_line(text: &str) -> String {
    let line = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with("Warning: Permanently added"))
        .unwrap_or("");
    line.strip_prefix("ssh: ").unwrap_or(line).to_string()
}
