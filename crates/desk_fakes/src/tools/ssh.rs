// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! `fake-ssh`: a stand-in for `ssh` that needs no bash and no `nc` (the Rust twin of `tools/fake-ssh/fake-ssh`, same variables and texts).
//! It never opens a network connection and never reads `~/.ssh`.
//!
//! FAKE_SSH_MODE: `ok` (default: act like a host that answers) or the name of a golden text (`host-key-unknown`, `auth-failed`, `refused`, ...).
//! In mode ok the engine is the first of FAKE_SSH_ENGINE (a shell command whose stdin and stdout are the stream), FAKE_SSH_SOCKET (the unix
//! socket of a running fake engine, bridged), or the remote command run locally. FAKE_SSH_LOG gets the arguments, one per line.
//! It refuses `StrictHostKeyChecking=no|off|accept-new` (exit 2): the app must never accept a host key for the person.

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::process::{Command, Stdio};

const GOLDEN: [(&str, &str); 12] = [
    (
        "auth-failed",
        include_str!("../../../../fixtures/golden/ssh/auth-failed.txt"),
    ),
    (
        "changed-key",
        include_str!("../../../../fixtures/golden/ssh/changed-key.txt"),
    ),
    (
        "closed-by-host",
        include_str!("../../../../fixtures/golden/ssh/closed-by-host.txt"),
    ),
    (
        "docker-daemon-down",
        include_str!("../../../../fixtures/golden/ssh/docker-daemon-down.txt"),
    ),
    (
        "docker-missing-bash",
        include_str!("../../../../fixtures/golden/ssh/docker-missing-bash.txt"),
    ),
    (
        "docker-missing-sh",
        include_str!("../../../../fixtures/golden/ssh/docker-missing-sh.txt"),
    ),
    (
        "docker-missing-zsh",
        include_str!("../../../../fixtures/golden/ssh/docker-missing-zsh.txt"),
    ),
    (
        "docker-permission-denied",
        include_str!("../../../../fixtures/golden/ssh/docker-permission-denied.txt"),
    ),
    (
        "refused",
        include_str!("../../../../fixtures/golden/ssh/refused.txt"),
    ),
    (
        "resolve",
        include_str!("../../../../fixtures/golden/ssh/resolve.txt"),
    ),
    (
        "timeout",
        include_str!("../../../../fixtures/golden/ssh/timeout.txt"),
    ),
    (
        "unknown-hostkey",
        include_str!("../../../../fixtures/golden/ssh/unknown-hostkey.txt"),
    ),
];

fn fail(message: &str, code: i32) -> i32 {
    eprintln!("{message}");
    code
}

pub fn main() -> i32 {
    run(std::env::args().skip(1).collect())
}

pub fn run(args: Vec<String>) -> i32 {
    let var = |n: &str| std::env::var(n).ok().filter(|v| !v.is_empty());
    if let Some(log) = var("FAKE_SSH_LOG") {
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log)
        {
            for a in &args {
                let _ = writeln!(f, "{a}");
            }
        }
    }
    // Walk the arguments the way ssh does: options first (some take a value), then the destination, then the remote command.
    let (mut dest, mut remote) = (String::new(), Vec::<String>::new());
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            "-V" => {
                println!("OpenSSH_9.9p1 fake-ssh (not a real ssh)");
                return 0;
            }
            "-o" => {
                i += 1;
                let option = args.get(i).map(|s| s.to_lowercase()).unwrap_or_default();
                if [
                    "stricthostkeychecking=no",
                    "stricthostkeychecking=off",
                    "stricthostkeychecking=accept-new",
                ]
                .contains(&option.as_str())
                {
                    return fail(
                        &format!("fake-ssh: refused {}: the app must never accept a host key for the person", args[i]),
                        2,
                    );
                }
            }
            _ if a.len() == 2 && a.starts_with('-') && "bcDEeFIiJLlmOopQRSWw".contains(&a[1..]) => {
                i += 1
            }
            _ if a.starts_with('-') => {}
            _ => {
                dest = a.to_string();
                remote = args[i + 1..].to_vec();
                break;
            }
        }
        i += 1;
    }
    let mode = var("FAKE_SSH_MODE").unwrap_or_else(|| "ok".into());
    if mode != "ok" {
        let name = if mode == "host-key-unknown" {
            "unknown-hostkey".to_string()
        } else {
            mode
        };
        let Some((_, text)) = GOLDEN.iter().find(|(n, _)| *n == name) else {
            return fail(&format!("fake-ssh: unknown FAKE_SSH_MODE '{name}'"), 2);
        };
        let mut code = 255;
        for line in text.lines() {
            match line
                .strip_prefix("exit ")
                .and_then(|c| c.trim().parse::<i32>().ok())
            {
                Some(c) => code = c,
                None => eprintln!("{line}"),
            }
        }
        return code;
    }
    if dest.is_empty() {
        return fail("fake-ssh: no destination given", 2);
    }
    if let Some(engine) = var("FAKE_SSH_ENGINE") {
        return Command::new("bash")
            .args(["-c", &engine])
            .status()
            .map(|s| s.code().unwrap_or(1))
            .unwrap_or(1);
    }
    if let Some(socket) = var("FAKE_SSH_SOCKET") {
        // Only the Docker stream goes to the engine. Any other command is the app talking to the host's shell (the agent probe, a file
        // copy): the fake host is a Linux box with no agent installed, so those succeed with nothing, and the app falls back to Docker.
        if !remote.is_empty() && !remote.iter().any(|a| a.contains("dial-stdio")) {
            return fake_host_shell(&remote);
        }
        return bridge(&socket);
    }
    if let Some((program, rest)) = remote.split_first() {
        return Command::new(program)
            .args(rest)
            .stdin(Stdio::inherit())
            .status()
            .map(|s| s.code().unwrap_or(1))
            .unwrap_or(127);
    }
    fail("fake-ssh: no remote command and no engine", 2)
}

/// A host with no agent: the status script (`sh -s`, which asks `uname`) is answered, every other command reads its input and succeeds.
fn fake_host_shell(remote: &[String]) -> i32 {
    let command = remote.join(" ");
    // The agent is not installed: the shell says so, as it does for any missing program, and the app falls back to Docker over ssh.
    if let Some(program) = command
        .split_whitespace()
        .next()
        .filter(|p| p.contains("deskd"))
    {
        eprintln!("sh: 1: {program}: not found");
        return 127;
    }
    let mut input = String::new();
    let _ = std::io::stdin().read_to_string(&mut input);
    if command.contains("sh -s") && input.contains("uname -sm") {
        println!("system:Linux x86_64");
    }
    0
}

/// stdin and stdout of this process are the two directions of the engine's socket (what `nc -U` does).
fn bridge(path: &str) -> i32 {
    let Ok(stream) = UnixStream::connect(path) else {
        return fail(&format!("fake-ssh: cannot connect to {path}"), 1);
    };
    let Ok(mut write_half) = stream.try_clone() else {
        return 1;
    };
    std::thread::spawn(move || {
        let mut stdin = std::io::stdin().lock();
        let mut buf = [0u8; 16 * 1024];
        while let Ok(n) = stdin.read(&mut buf) {
            if n == 0 || write_half.write_all(&buf[..n]).is_err() {
                break;
            }
        }
        let _ = write_half.shutdown(std::net::Shutdown::Write);
    });
    let mut read_half = stream;
    let mut stdout = std::io::stdout().lock();
    let mut buf = [0u8; 16 * 1024];
    while let Ok(n) = read_half.read(&mut buf) {
        if n == 0 || stdout.write_all(&buf[..n]).is_err() || stdout.flush().is_err() {
            break;
        }
    }
    0
}
