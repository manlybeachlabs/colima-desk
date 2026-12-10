// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! What fake-colima answers when it is linked as another tool (`limactl`, `krunkit`, `brew`, `docker`), and the canned VM shell behind
//! `colima ssh`.
//!
//! Knobs: FAKE_LIMA_KRUNKIT=0 (`limactl info` lists no krunkit driver), FAKE_KRUNKIT=ok|missing (missing: the linked `krunkit` fails
//! `--version` until the fake brew installs it), FAKE_BREW_FAIL=1|<formula> (the fake `brew install` fails after its first lines),
//! FAKE_BREW_SPEED=real (about a second per output line). The fake `brew install <formula>...` installs `colima`, `docker` and `krunkit`
//! (links to this program) into the fake bin folder.

use super::daemon::*;
use super::state::*;
use std::fs;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The folder the fake tools live in (fake-colima's link folder: `<fake dir>/bin`).
fn fake_bin_folder() -> PathBuf {
    let invoked = std::env::args().next().unwrap_or_default();
    if invoked.contains('/') {
        return Path::new(&invoked)
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default();
    }
    std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .find(|d| d.join(&invoked).is_file())
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_default())
}

const KRUNKIT_MARKER: &str = ".krunkit-installed";

pub fn run_engine_tool(name: &str, args: &[String]) -> ! {
    match name {
        "limactl" => {
            if args.first().map(String::as_str) != Some("info") {
                die("fake limactl: only `limactl info` is answered", 1);
            }
            let types: &[&str] = if env("FAKE_LIMA_KRUNKIT").as_deref() == Some("0") {
                &["qemu", "vz"]
            } else {
                &["krunkit", "qemu", "vz"]
            };
            let list: Vec<String> = types.iter().map(|t| format!("\"{t}\"")).collect();
            out(&format!(
                "{{\"version\":\"2.3.0\",\"vmTypes\":[{}],\"defaultTemplate\":{{}}}}\n",
                list.join(",")
            ));
            std::process::exit(0)
        }
        "krunkit" => {
            if !krunkit_installed() {
                die("krunkit: not installed (fake, FAKE_KRUNKIT=missing)", 127);
            }
            if args.iter().any(|a| a == "--version" || a == "-V") {
                out("krunkit 1.3.2\n");
                std::process::exit(0)
            }
            die("fake krunkit: only --version is answered", 1)
        }
        "docker" => {
            // The fake docker command: only `docker --version` (the tools check); it exists only where env.sh or the fake brew linked it.
            if matches!(args.first().map(String::as_str), Some("--version" | "-v")) {
                out("Docker version 28.5.1, build fake\n");
                std::process::exit(0)
            }
            fake_docker_context_command(args);
            die(
                "fake docker: only `docker --version`, `docker context show` and `docker ps` / `docker info` / `docker compose ls` are answered",
                1,
            )
        }
        "brew" => run_fake_brew(args),
        _ => die(&format!("fake tool {name} is not known"), 1),
    }
}

fn krunkit_installed() -> bool {
    env("FAKE_KRUNKIT").as_deref() != Some("missing")
        || fake_bin_folder().join(KRUNKIT_MARKER).exists()
}

/// Real Colima fails a krunkit start when the krunkit program is missing.
pub fn krunkit_on_path() -> bool {
    std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .filter(|d| d.join("krunkit").is_file())
        .any(|d| {
            env("FAKE_KRUNKIT").as_deref() != Some("missing") || d.join(KRUNKIT_MARKER).exists()
        })
}

/// The lines of the fake `brew install <formula>` (Homebrew 4's shape).
fn brew_lines(formula: &str) -> Vec<&'static str> {
    match formula {
        "krunkit" => vec![
            "==> Tapping slp/krunkit",
            "==> Fetching downloads for: krunkit",
            "==> Fetching dependencies for slp/krunkit/krunkit: libkrun-efi, virglrenderer",
            "==> Pouring libkrun-efi--1.19.4.arm64_sequoia.bottle.tar.gz",
            "==> Pouring krunkit--1.3.2.arm64_sequoia.bottle.tar.gz",
            "🍺  /opt/homebrew/Cellar/krunkit/1.3.2: 9 files, 1.4MB",
        ],
        "colima" => vec![
            "==> Fetching downloads for: colima",
            "==> Fetching dependencies for colima: lima",
            "==> Pouring lima--2.0.1.arm64_tahoe.bottle.tar.gz",
            "==> Pouring colima--0.10.3.arm64_tahoe.bottle.tar.gz",
            "🍺  /opt/homebrew/Cellar/colima/0.10.3: 11 files, 31.2MB",
        ],
        "docker" => vec![
            "==> Fetching downloads for: docker",
            "==> Fetching dependencies for docker: docker-completion",
            "==> Pouring docker-completion--28.5.1.all.bottle.tar.gz",
            "==> Pouring docker--28.5.1.arm64_tahoe.bottle.tar.gz",
            "🍺  /opt/homebrew/Cellar/docker/28.5.1: 13 files, 39.8MB",
        ],
        _ => vec![],
    }
}

fn run_fake_brew(args: &[String]) -> ! {
    let formulas: Vec<&String> = args
        .iter()
        .skip(1)
        .filter(|a| !a.starts_with('-'))
        .collect();
    if args.first().map(String::as_str) != Some("install") || formulas.is_empty() {
        die("fake brew: only `brew install <formula>...` is answered", 1);
    }
    if let Some(unknown) = formulas
        .iter()
        .find(|f| !["colima", "docker", "krunkit"].contains(&f.as_str()))
    {
        die(
            &format!("Error: No available formula with the name \"{unknown}\". (fake brew knows colima, docker, krunkit)"),
            1,
        );
    }
    let real = env("FAKE_BREW_SPEED").as_deref() == Some("real");
    let fail = env("FAKE_BREW_FAIL").unwrap_or_default();
    let folder = fake_bin_folder();
    let invoked = std::env::args().next().unwrap_or_default();
    let me = if invoked.contains('/') {
        PathBuf::from(&invoked)
    } else {
        folder.join("brew")
    };
    let me = me.canonicalize().unwrap_or(me);
    for formula in formulas {
        let lines = brew_lines(formula);
        for (i, line) in lines.iter().take(lines.len().saturating_sub(1)).enumerate() {
            out(&format!("{line}\n"));
            let seconds = if real {
                0.9
            } else if env("FAKE_COLIMA_SPEED").as_deref() == Some("real") {
                0.6
            } else {
                0.15
            };
            std::thread::sleep(Duration::from_secs_f64(seconds));
            if i == 1 && (fail == "1" || fail.split(',').any(|f| f == formula)) {
                err_raw(&format!(
                    "Error: {formula}: Failed to download resource (fake)\n"
                ));
                std::process::exit(1);
            }
        }
        // The fake tool appears next to the fake tools (a link to this program) and answers from now on.
        let target = folder.join(formula);
        if formula != "krunkit" || !target.is_file() {
            let _ = fs::remove_file(&target);
            if let Err(e) = std::os::unix::fs::symlink(&me, &target) {
                die(&format!("fake brew: {e}"), 1);
            }
        }
        if formula == "krunkit" {
            let _ = fs::write(folder.join(KRUNKIT_MARKER), "");
        }
        out(&format!("{}\n", lines.last().copied().unwrap_or("")));
    }
    std::process::exit(0)
}

/// Where `docker` goes, read from the private DOCKER_CONFIG as the docker CLI reads it. `docker context show` prints the current context;
/// `docker ps` (and `info`, `compose ls`) on a Colima context connects to its socket and fails as docker does when nothing listens; on any
/// other context it says that engine answered: never a real socket, never a real engine.
fn fake_docker_context_command(args: &[String]) {
    let Some(cfg) = docker_config_dir() else {
        return;
    };
    let config: serde_json::Value = fs::read_to_string(cfg.join("config.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(serde_json::Value::Null);
    let named = env("DOCKER_CONTEXT")
        .or_else(|| {
            config
                .get("currentContext")
                .and_then(|v| v.as_str())
                .map(String::from)
        })
        .unwrap_or_else(|| "default".into());
    let first = args.first().map(String::as_str).unwrap_or("");
    if args.starts_with(&["context".to_string(), "show".to_string()]) {
        out(&format!("{named}\n"));
        std::process::exit(0);
    }
    if !(["ps", "info"].contains(&first)
        || args.starts_with(&["compose".to_string(), "ls".to_string()]))
    {
        return;
    }
    let meta_path = context_dir(&cfg, &named).join("meta.json");
    if named != "default" && !meta_path.exists() {
        die(&format!("context \"{named}\" does not exist"), 1);
    }
    if !(named == "colima" || named.starts_with("colima-")) {
        out(&format!("fake docker: {named} answered (not Colima)\n"));
        std::process::exit(0);
    }
    let meta: serde_json::Value = fs::read_to_string(&meta_path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(serde_json::Value::Null);
    let host = meta["Endpoints"]["docker"]["Host"]
        .as_str()
        .unwrap_or("")
        .to_string();
    let path = host.strip_prefix("unix://").unwrap_or(&host).to_string();
    if !private_socket(&path) || UnixStream::connect(&path).is_err() {
        die(
            &format!(
                "Cannot connect to the Docker daemon at {host}. Is the docker daemon running?"
            ),
            1,
        );
    }
    out(&format!("fake docker: {named} answered\n"));
    std::process::exit(0);
}

/// The socket is inside the private COLIMA_HOME or a private folder of the fakes: never a real one.
fn private_socket(path: &str) -> bool {
    let home = std::env::var("COLIMA_HOME").unwrap_or_default();
    path.starts_with("/tmp/dk-") || (!home.is_empty() && path.starts_with(&home))
}

/// The canned VM shell behind `colima ssh`: enough for the usage probe.
pub struct VmShell {
    machine: Machine,
    pub last_exit: i32,
}

fn tokens(s: &str) -> Vec<String> {
    let (mut out, mut cur, mut quote) = (Vec::new(), String::new(), None::<char>);
    for ch in s.chars() {
        match quote {
            Some(q) if ch == q => quote = None,
            Some(_) => cur.push(ch),
            None if ch == '\'' || ch == '"' => quote = Some(ch),
            None if ch == ' ' => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            None => cur.push(ch),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

impl VmShell {
    pub fn new(machine: Machine) -> Self {
        VmShell {
            machine,
            last_exit: 0,
        }
    }

    /// Returns an exit code when the shell should stop.
    pub fn run(&mut self, script: &str) -> Option<i32> {
        let m = self.machine.clone();
        for chain in script.split(';') {
            // `a || b`: b runs only when a failed.
            for (index, part) in chain.split("||").enumerate() {
                if index > 0 && self.last_exit == 0 {
                    break;
                }
                let line = part.trim().replace("2>/dev/null", "");
                let t = tokens(line.trim());
                let Some(cmd) = t.first() else { continue };
                let args = &t[1..];
                self.last_exit = 0;
                match cmd.as_str() {
                    "exit" => {
                        return Some(
                            args.first()
                                .and_then(|a| a.parse().ok())
                                .unwrap_or(self.last_exit),
                        )
                    }
                    "echo" => out(&format!("{}\n", args.join(" "))),
                    "nproc" => out(&format!("{}\n", m.cpus)),
                    "hostname" => {
                        let host = if m.hostname.is_empty() {
                            format!(
                                "colima{}",
                                if m.name == "default" {
                                    String::new()
                                } else {
                                    format!("-{}", m.name)
                                }
                            )
                        } else {
                            m.hostname.clone()
                        };
                        out(&format!("{host}\n"));
                    }
                    "whoami" => out("user\n"),
                    "uname" => out(if args.iter().any(|a| a == "-a") {
                        "Linux colima 6.8.0-51-generic #52-Ubuntu SMP PREEMPT_DYNAMIC aarch64 GNU/Linux\n"
                    } else {
                        "Linux\n"
                    }),
                    "cat" if args == ["/proc/uptime"] => out("3600.55 7000.10\n"),
                    "cat" if args == ["/proc/loadavg"] => out("0.52 0.41 0.37 2/412 8123\n"),
                    "cat" if args == ["/proc/meminfo"] => {
                        let kb = m.memory / 1024;
                        out(&format!(
                            "MemTotal:       {kb} kB\nMemFree:        {} kB\nMemAvailable:   {} kB\nBuffers:        {} kB\nCached:         {} kB\nSwapTotal:      0 kB\nSwapFree:       0 kB\n\n",
                            kb * 6 / 10,
                            kb * 7 / 10,
                            kb / 50,
                            kb / 10
                        ));
                    }
                    "df" => {
                        let total = m.disk;
                        let path = args
                            .iter()
                            .rev()
                            .find(|a| !a.starts_with('-'))
                            .cloned()
                            .unwrap_or_else(|| "/".into());
                        out("Filesystem     1-blocks      Used Available Capacity Mounted on\n");
                        if path.starts_with("/var/lib/docker") {
                            out(&format!(
                                "/dev/vdb1   {total}  {}  {}      20% /var/lib/docker\n",
                                total / 5,
                                total * 4 / 5
                            ));
                        } else {
                            out(&format!(
                                "/dev/vda1   {}  {}  {}      30% /\n",
                                m.root_disk,
                                m.root_disk * 3 / 10,
                                m.root_disk * 7 / 10
                            ));
                        }
                    }
                    "sudo" if args.len() >= 2 && args[0] == "k3s" && args[1] == "kubectl" => {
                        // The machine's own kubectl: fake-kubectl on this machine's context, replacing this process so output and
                        // signals reach it directly (a `logs -f` stops when ssh does).
                        if !m.kubernetes {
                            err_raw("sudo: k3s: command not found\n");
                            self.last_exit = 1;
                            continue;
                        }
                        exec_fake_kubectl(&args[2..], &context_name(&m.name));
                    }
                    other => {
                        err_raw(&format!("sh: {other}: not found\n"));
                        self.last_exit = 127;
                    }
                }
            }
        }
        None
    }
}

/// Replaces this process with fake-kubectl (next to this executable) for `colima ssh -- sudo k3s kubectl ...`.
fn exec_fake_kubectl(arguments: &[String], context: &str) -> ! {
    use std::os::unix::process::CommandExt;
    let mut folders: Vec<PathBuf> = vec![];
    if let Ok(exe) = std::env::current_exe() {
        let real = exe.canonicalize().unwrap_or(exe);
        folders.extend(real.parent().map(Path::to_path_buf));
    }
    folders.extend(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    ));
    let Some(path) = folders
        .iter()
        .map(|f| f.join("fake-kubectl"))
        .find(|p| p.is_file())
    else {
        err_raw("sudo: k3s: fake-kubectl not found\n");
        std::process::exit(127)
    };
    let error = std::process::Command::new(path)
        .arg("--context")
        .arg(context)
        .args(arguments)
        .exec();
    err_raw(&format!("sudo: could not run kubectl: {error}\n"));
    std::process::exit(126)
}
