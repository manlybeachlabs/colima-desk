// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! How a step becomes a process: the command line of every kind of step (pure, tested without running anything), and the runner that
//! starts it, streams its lines and stops it. A terminal step opens the person's terminal program and waits for a status file.

use crate::ssh::SshEndpoint;
use desk_model::{
    AdminRoute, DeskError, DeskResult, ErrorCode, InstallEvent, InstallPlanStep, StepRun, TargetId,
};
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// A process to start: the program, its arguments and the text for its standard input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecSpec {
    pub program: String,
    pub args: Vec<String>,
    pub stdin: Option<String>,
}

/// What a step does on the host: a process, or a terminal for the person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Launch {
    Process(ExecSpec),
    /// `command` runs in a terminal window; the page waits for its end.
    Terminal {
        command: String,
    },
}

/// The `ssh` arguments to run `remote_command` on the target (BatchMode: it never asks a question; `tty` is for the terminal step).
pub fn ssh_args(endpoint: &SshEndpoint, tty: bool, remote_command: &str) -> Vec<String> {
    let mut args: Vec<String> = vec![];
    if tty {
        args.push("-t".into());
    } else {
        args.extend(["-o".into(), "BatchMode=yes".into()]);
    }
    args.extend(["-o".into(), "ConnectTimeout=10".into()]);
    if let Some(p) = endpoint.port {
        args.push("-p".into());
        args.push(p.to_string());
    }
    args.push(endpoint.destination.clone());
    args.push(remote_command.to_string());
    args
}

/// The SSH endpoint a target id names (`docker/ssh://deploy@nas:2222`); `None` for this computer.
pub fn endpoint_of(target: Option<&TargetId>) -> DeskResult<Option<SshEndpoint>> {
    let Some(t) = target else { return Ok(None) };
    let id = t.as_str();
    let Some(rest) = id.strip_prefix("docker/") else {
        return Ok(None);
    };
    if rest.starts_with("ssh://") {
        return SshEndpoint::parse(rest).map(Some);
    }
    Ok(None)
}

/// A login name that may stand for `$USER` in an argument (linux-S21: letters, digits, ".", "_" and "-", not starting with "-").
fn safe_user(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('-')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// How a step starts. `user` is this computer's login name (for `$USER` in an administrator argument).
pub fn launch_for(
    endpoint: Option<&SshEndpoint>,
    step: &InstallPlanStep,
    user: &str,
) -> DeskResult<Launch> {
    let stdin_script = |script: String| -> Launch {
        match endpoint {
            Some(e) => Launch::Process(ExecSpec {
                program: "ssh".into(),
                args: ssh_args(e, false, "sh -es"),
                stdin: Some(script),
            }),
            None => Launch::Process(ExecSpec {
                program: "sh".into(),
                args: vec!["-es".into()],
                stdin: Some(script),
            }),
        }
    };
    match &step.run {
        StepRun::AlreadyThere | StepRun::CopyOnly => Err(DeskError::new(
            ErrorCode::InvalidInput,
            "This step is only to copy; Colima Desk does not run it",
        )),
        StepRun::Script { script } => Ok(stdin_script(script.clone())),
        StepRun::Terminal { command } => Ok(Launch::Terminal {
            command: command.clone(),
        }),
        StepRun::Admin {
            program,
            args,
            route,
        } => match route {
            AdminRoute::Blocked => Err(DeskError::new(
                ErrorCode::PermissionDenied,
                "You cannot use sudo here, so this step is for an administrator",
            )),
            AdminRoute::Terminal => Ok(Launch::Terminal {
                command: step.command.clone(),
            }),
            AdminRoute::Pkexec => {
                // The program itself, never `sh -c`: the desktop's dialog names it.
                let mut a = vec![program.clone()];
                for arg in args {
                    if arg == "$USER" {
                        if !safe_user(user) {
                            return Err(DeskError::new(
                                ErrorCode::InvalidInput,
                                "Your login name has characters that are not safe in a command",
                            ));
                        }
                        a.push(user.to_string());
                    } else {
                        a.push(arg.clone());
                    }
                }
                Ok(Launch::Process(ExecSpec {
                    program: "pkexec".into(),
                    args: a,
                    stdin: None,
                }))
            }
            AdminRoute::SudoNoPassword => {
                let name = args
                    .iter()
                    .map(|a| {
                        if a == "$USER" {
                            "\"$USER\"".to_string()
                        } else {
                            a.clone()
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(" ");
                Ok(stdin_script(format!("sudo -n {program} {name}")))
            }
        },
    }
}

/// The error a failed step reads as, from what it printed last.
pub fn failure(code: Option<i32>, tail: &[String], via_ssh: bool) -> DeskError {
    let text = tail.join("\n").to_lowercase();
    let unreachable = text.contains("could not resolve host")
        || text.contains("curl: (6)")
        || text.contains("curl: (7)")
        || text.contains("curl: (28)")
        || text.contains("connection timed out");
    if via_ssh && code == Some(255) {
        return DeskError::new(
            ErrorCode::HostUnreachable,
            "The host could not be reached over SSH.",
        )
        .with_recovery("Check the connection, then press Retry.");
    }
    if unreachable {
        return DeskError::new(
            ErrorCode::HostUnreachable,
            "github.com could not be reached.",
        )
        .with_recovery("Check the network, then press Retry.");
    }
    if text.contains("failed")
        && (text.contains("sha256") || text.contains("checksum") || text.contains(": failed"))
    {
        return DeskError::new(
            ErrorCode::CommandFailed,
            "A download did not match its checksum, so nothing was installed.",
        )
        .with_recovery("Press Retry; if it happens again, the download was changed on the way.");
    }
    if code == Some(126) || code == Some(127) && text.contains("pkexec") {
        return DeskError::new(
            ErrorCode::PermissionDenied,
            "The administrator dialog was closed.",
        )
        .with_recovery("Press Retry and confirm the dialog.");
    }
    if text.contains("sudo") && text.contains("password") {
        return DeskError::new(
            ErrorCode::PermissionDenied,
            "sudo asks for a password here.",
        )
        .with_recovery("Run this step in a terminal, or ask an administrator.");
    }
    DeskError::new(ErrorCode::CommandFailed, "The command did not finish.")
        .with_recovery("Show Output has what it printed.")
}

/// The running step: its child (to stop it) and whether it was stopped on purpose.
#[derive(Default)]
pub struct Running {
    child: Mutex<Option<Child>>,
    stopped: Mutex<bool>,
}

impl Running {
    pub fn stop(&self) {
        *self.stopped.lock().unwrap() = true;
        if let Some(c) = self.child.lock().unwrap().as_mut() {
            let _ = c.kill();
        }
    }
    fn stopped(&self) -> bool {
        *self.stopped.lock().unwrap()
    }
    fn reset(&self) {
        *self.stopped.lock().unwrap() = false;
    }
}

/// The terminal programs tried, in order, and how each takes a command.
const TERMINALS: [(&str, &[&str]); 8] = [
    ("x-terminal-emulator", &["-e"]),
    ("gnome-terminal", &["--"]),
    ("konsole", &["-e"]),
    ("xfce4-terminal", &["-x"]),
    ("alacritty", &["-e"]),
    ("kitty", &[]),
    ("xterm", &["-e"]),
    ("foot", &[]),
];

fn find_program(name: &str) -> Option<PathBuf> {
    std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths)
            .map(|d| d.join(name))
            .find(|p| p.is_file())
    })
}

/// Runs `launch`, sending its lines as events; returns the end result. Blocking: call it on a thread of its own.
pub fn run_blocking(
    launch: Launch,
    via_ssh: bool,
    running: &Arc<Running>,
    emit: &dyn Fn(InstallEvent) -> bool,
) -> DeskResult<()> {
    running.reset();
    match launch {
        Launch::Process(spec) => run_process(spec, via_ssh, running, emit),
        Launch::Terminal { command } => run_terminal(&command, running, emit),
    }
}

fn run_process(
    spec: ExecSpec,
    via_ssh: bool,
    running: &Arc<Running>,
    emit: &dyn Fn(InstallEvent) -> bool,
) -> DeskResult<()> {
    let mut command = Command::new(&spec.program);
    command
        .args(&spec.args)
        .stdin(if spec.stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = crate::spawn::SpawnRetrying::spawn_retrying(&mut command).map_err(|e| {
        DeskError::new(
            ErrorCode::CommandFailed,
            format!("{} could not be started: {e}", spec.program),
        )
    })?;
    if let (Some(text), Some(mut stdin)) = (spec.stdin, child.stdin.take()) {
        use std::io::Write;
        std::thread::spawn(move || {
            let _ = stdin.write_all(text.as_bytes());
        });
    }
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    for pipe in [
        child
            .stdout
            .take()
            .map(|p| Box::new(p) as Box<dyn std::io::Read + Send>),
        child
            .stderr
            .take()
            .map(|p| Box::new(p) as Box<dyn std::io::Read + Send>),
    ]
    .into_iter()
    .flatten()
    {
        let tx = tx.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(pipe).split(b'\n').map_while(Result::ok) {
                for part in String::from_utf8_lossy(&line).split('\r') {
                    if !part.trim().is_empty() {
                        let _ = tx.send(part.to_string());
                    }
                }
            }
        });
    }
    drop(tx);
    *running.child.lock().unwrap() = Some(child);
    let mut tail: Vec<String> = vec![];
    let code = loop {
        while let Ok(line) = rx.try_recv() {
            tail.push(line.clone());
            if tail.len() > 20 {
                tail.remove(0);
            }
            if !emit(InstallEvent::Output(line)) {
                running.stop();
            }
        }
        let status = running
            .child
            .lock()
            .unwrap()
            .as_mut()
            .and_then(|c| c.try_wait().ok().flatten());
        if let Some(s) = status {
            // Lines that arrived while it ended.
            std::thread::sleep(Duration::from_millis(30));
            while let Ok(line) = rx.try_recv() {
                tail.push(line.clone());
                let _ = emit(InstallEvent::Output(line));
            }
            break s.code();
        }
        std::thread::sleep(Duration::from_millis(40));
    };
    *running.child.lock().unwrap() = None;
    if running.stopped() {
        return Err(DeskError::cancelled("The install was stopped"));
    }
    if code == Some(0) {
        Ok(())
    } else {
        Err(failure(code, &tail, via_ssh))
    }
}

/// The ways to open a terminal window that runs `sh <script>`, in the order they are tried, on `os` (`std::env::consts::OS`):
/// on a Mac, Terminal through `open -a Terminal` and, should that fail, through AppleScript; elsewhere `$TERMINAL` when it is set, then
/// the usual terminal programs that `exists` finds (`x-terminal-emulator`, GNOME Terminal, Konsole...). Pure, for tests.
pub fn terminal_launchers(
    os: &str,
    script: &str,
    terminal_env: Option<&str>,
    exists: impl Fn(&str) -> bool,
) -> Vec<(String, Vec<String>)> {
    let owned = |v: &[&str]| v.iter().map(|a| a.to_string()).collect::<Vec<_>>();
    if os == "macos" {
        // AppleScript gets the script as one quoted word for `sh` inside a quoted AppleScript string.
        let word = format!("'{}'", script.replace('\'', "'\\''"));
        let line = format!("sh {word}")
            .replace('\\', "\\\\")
            .replace('"', "\\\"");
        return vec![
            ("open".into(), owned(&["-a", "Terminal", script])),
            (
                "osascript".into(),
                vec![
                    "-e".into(),
                    "tell application \"Terminal\"".into(),
                    "-e".into(),
                    "activate".into(),
                    "-e".into(),
                    format!("do script \"{line}\""),
                    "-e".into(),
                    "end tell".into(),
                ],
            ),
        ];
    }
    let mut out = vec![];
    if let Some(t) = terminal_env.map(str::trim).filter(|t| !t.is_empty()) {
        if exists(t) {
            out.push((t.to_string(), owned(&["-e", "sh", script])));
        }
    }
    for (name, flags) in TERMINALS {
        if exists(name) && !out.iter().any(|(p, _)| p == name) {
            let mut args = owned(flags);
            args.extend(["sh".to_string(), script.to_string()]);
            out.push((name.to_string(), args));
        }
    }
    out
}

/// A folder of our own for the scripts of terminal windows: made new (never one that was there, so no one else can have put a file in
/// it), readable by us only.
fn private_script_dir(prefix: &str) -> DeskResult<PathBuf> {
    let base = std::env::temp_dir();
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    for attempt in 0..16u32 {
        let dir = base.join(format!("{prefix}-{}-{stamp}-{attempt}", std::process::id()));
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        match builder.create(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => {
                return Err(DeskError::new(
                    ErrorCode::CommandFailed,
                    format!("No temporary folder: {e}"),
                ))
            }
        }
    }
    Err(DeskError::new(
        ErrorCode::CommandFailed,
        "No temporary folder",
    ))
}

/// Opens the person's terminal on `command` (a line for `sh`), with the PATH, KUBECONFIG and HOME of `env`. The script removes itself
/// as it starts.
pub fn open_in_terminal(
    command: &str,
    env: &std::collections::BTreeMap<String, String>,
) -> DeskResult<()> {
    let dir = private_script_dir("colima-desk-shell")?;
    let script = dir.join("shell.sh");
    let mut text =
        String::from("#!/bin/sh\nrm -f \"$0\"\nrmdir \"$(dirname \"$0\")\" 2>/dev/null\n");
    for key in ["PATH", "KUBECONFIG", "HOME"] {
        if let Some(v) = env.get(key) {
            text.push_str(&format!("export {key}='{}'\n", v.replace('\'', "'\\''")));
        }
    }
    text.push_str(&format!("exec {command}\n"));
    std::fs::write(&script, text)
        .map_err(|e| DeskError::new(ErrorCode::CommandFailed, format!("No temporary file: {e}")))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700));
    }
    let script_text = script.display().to_string();
    let terminal = std::env::var("TERMINAL").ok();
    let launchers = terminal_launchers(
        std::env::consts::OS,
        &script_text,
        terminal.as_deref(),
        |name| find_program(name).is_some(),
    );
    let mac = std::env::consts::OS == "macos";
    let launched = launchers.iter().any(|(program, args)| {
        let mut c = Command::new(program);
        c.args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if mac {
            // `open` and `osascript` hand the window to Terminal and end: their status says whether it worked.
            c.status().is_ok_and(|s| s.success())
        } else {
            match c.spawn() {
                Ok(mut child) => {
                    // The terminal lives on its own; a thread reaps it when it ends.
                    std::thread::spawn(move || {
                        let _ = child.wait();
                    });
                    true
                }
                Err(_) => false,
            }
        }
    });
    if !launched {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(DeskError::new(
            ErrorCode::CommandFailed,
            "No terminal program was found to open.",
        )
        .with_recovery(format!("Run it yourself: {command}")));
    }
    Ok(())
}

fn run_terminal(
    command: &str,
    running: &Arc<Running>,
    emit: &dyn Fn(InstallEvent) -> bool,
) -> DeskResult<()> {
    let dir = std::env::temp_dir().join(format!("colima-desk-install-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| {
        DeskError::new(
            ErrorCode::CommandFailed,
            format!("No temporary folder: {e}"),
        )
    })?;
    let status = dir.join("status");
    let _ = std::fs::remove_file(&status);
    let script = dir.join("run.sh");
    let text = format!(
        "#!/bin/sh\n{command}\ncode=$?\necho $code > '{}'\necho\necho \"Colima Desk goes on by itself. This window can be closed.\"\nsleep 2\nexit $code\n",
        status.display()
    );
    std::fs::write(&script, text)
        .map_err(|e| DeskError::new(ErrorCode::CommandFailed, format!("No temporary file: {e}")))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700));
    }
    let mut launched = false;
    if std::env::consts::OS == "macos" {
        launched = Command::new("open")
            .args(["-a", "Terminal"])
            .arg(&script)
            .spawn()
            .is_ok();
    } else {
        for (name, flags) in TERMINALS {
            if find_program(name).is_some() {
                let mut c = Command::new(name);
                c.args(flags).arg("sh").arg(&script);
                if c.spawn().is_ok() {
                    launched = true;
                    break;
                }
            }
        }
    }
    if !launched {
        return Err(DeskError::new(
            ErrorCode::CommandFailed,
            "No terminal program was found to open.",
        )
        .with_recovery("Run the command yourself, then press Check Again."));
    }
    let _ = emit(InstallEvent::Output(
        "Waiting for the terminal window…".into(),
    ));
    let started = Instant::now();
    loop {
        if running.stopped() {
            return Err(DeskError::cancelled("The install was stopped"));
        }
        if let Ok(code) = std::fs::read_to_string(&status) {
            let _ = std::fs::remove_dir_all(&dir);
            return if code.trim() == "0" {
                Ok(())
            } else {
                Err(DeskError::new(
                    ErrorCode::CommandFailed,
                    "The command in the terminal did not finish.",
                )
                .with_recovery("Look at the terminal window for why, then press Retry."))
            };
        }
        if started.elapsed() > Duration::from_secs(30 * 60) {
            return Err(DeskError::new(
                ErrorCode::Timeout,
                "The terminal was not finished in half an hour.",
            ));
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}
