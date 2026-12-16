// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The fake daemon of a machine (fake-dockerd on the machine's socket), its Docker context, the kubeconfig and `colima.yaml`.

use super::state::*;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

fn sleep_ms(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

/// Where fake-dockerd is: FAKE_DOCKERD_PATH, next to this program, or on PATH.
pub fn dockerd_binary() -> Option<PathBuf> {
    let executable = |p: &Path| p.is_file();
    if let Some(p) = env("FAKE_DOCKERD_PATH")
        .map(PathBuf::from)
        .filter(|p| executable(p))
    {
        return Some(p);
    }
    if let Ok(exe) = std::env::current_exe() {
        let real = exe.canonicalize().unwrap_or(exe);
        if let Some(sibling) = real
            .parent()
            .map(|d| d.join("fake-dockerd"))
            .filter(|p| executable(p))
        {
            return Some(sibling);
        }
    }
    std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .map(|d| d.join("fake-dockerd"))
        .find(|p| executable(p))
}

pub fn read_pid(profile: &str) -> Option<u32> {
    fs::read_to_string(pid_file(profile))
        .ok()?
        .trim()
        .parse()
        .ok()
}

fn process_alive(pid: u32) -> bool {
    Command::new("kill")
        .args(["-0", &pid.to_string()])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

pub fn daemon_alive(profile: &str) -> bool {
    read_pid(profile).is_some_and(process_alive) && socket(profile).exists()
}

/// The fake has no Lima host agent: fake-dockerd (a harmless process of the fake machine, alive while it runs) stands in, so the Stats tab has a
/// real process to read.
fn write_host_agent_pid(profile: &str, pid: u32) {
    let file = host_agent_pid_file(profile);
    if let Some(dir) = file.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let _ = fs::write(file, format!("{pid}\n"));
}

/// Starts a daemon in its own process group with stdin on /dev/null and stdout and stderr in `log`.
pub fn spawn_detached(program: &Path, args: &[String], log: &Path) -> Option<u32> {
    use std::os::unix::process::CommandExt;
    let file = fs::File::create(log).ok()?;
    let child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(file.try_clone().ok()?)
        .stderr(file)
        .process_group(0)
        .spawn()
        .ok()?;
    Some(child.id())
}

pub fn start_daemon(m: &Machine) {
    if daemon_alive(&m.name) {
        if let Some(pid) = read_pid(&m.name) {
            if !host_agent_pid_file(&m.name).exists() {
                write_host_agent_pid(&m.name, pid);
            }
        }
        return;
    }
    let Some(bin) = dockerd_binary() else {
        die(
            "fake-dockerd not found next to fake-colima (set FAKE_DOCKERD_PATH)",
            1,
        )
    };
    let dir = profile_dir(&m.name);
    let _ = fs::create_dir_all(&dir);
    let _ = fs::remove_file(socket(&m.name));
    let scenario = engine_scenario();
    let args: Vec<String> = [
        "--socket",
        &socket(&m.name).to_string_lossy(),
        "--scenario",
        &scenario,
        "--profile",
        &m.name,
        "--cpus",
        &m.cpus.to_string(),
        "--memory",
        &m.memory.to_string(),
        "--state",
        &dir.join("engine-state.json").to_string_lossy(),
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let Some(pid) = spawn_detached(&bin, &args, &dir.join("dockerd.log")) else {
        die("could not start fake-dockerd", 1)
    };
    let _ = fs::write(pid_file(&m.name), format!("{pid}\n"));
    write_host_agent_pid(&m.name, pid);
    for _ in 0..200 {
        if socket(&m.name).exists() {
            return;
        }
        sleep_ms(50);
    }
    die(
        &format!(
            "fake docker daemon did not come up (see {}/dockerd.log)",
            dir.display()
        ),
        1,
    )
}

/// The world the machines' engines run: the one of the home, or FAKE_COLIMA_ENGINE_SCENARIO (busy-20 machines over an `error` engine).
fn engine_scenario() -> String {
    // No lock: the callers may hold it, and the state file is replaced atomically.
    let scenario = load_state().scenario;
    if scenario == "empty" {
        return scenario;
    }
    env("FAKE_COLIMA_ENGINE_SCENARIO").unwrap_or(scenario)
}

pub fn stop_daemon(profile: &str) {
    if let Some(pid) = read_pid(profile) {
        let _ = Command::new("kill")
            .args(["-TERM", &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        for _ in 0..60 {
            if !process_alive(pid) {
                break;
            }
            sleep_ms(50);
        }
    }
    let _ = fs::remove_file(pid_file(profile));
    let _ = fs::remove_file(host_agent_pid_file(profile));
    let _ = fs::remove_file(socket(profile));
}

/// Machines marked Running get their daemon back if it is gone (the env was restarted). The check and the start hold the state lock, so a
/// `colima stop` (which marks the machine stopping under the same lock before it kills the daemon) can never be undone halfway.
pub fn reconcile() {
    let state = with_lock(|| {
        let s = load_state();
        for m in s
            .machines
            .iter()
            .filter(|m| m.status == "Running" && !m.stopping && !daemon_alive(&m.name))
            // FAKE_DOCKER_NO_RESPAWN=1: a dockerd that died after it ran (its pid file is left) stays dead, as Docker in a real machine
            // that stopped answering (containers-list-S64); a start still brings it up.
            .filter(|m| env("FAKE_DOCKER_NO_RESPAWN").is_none() || !pid_file(&m.name).exists())
        {
            start_daemon(m);
        }
        // Real Colima writes the machine's Docker context when it starts and removes it when it stops: a seeded RUNNING machine has its
        // context (never made current), a stopped one has none.
        if let Some(cfg) = docker_config_dir() {
            for m in s
                .machines
                .iter()
                .filter(|m| m.status == "Running" && !m.stopping)
            {
                if !context_dir(&cfg, &context_name(&m.name))
                    .join("meta.json")
                    .exists()
                {
                    write_context(&m.name, false);
                }
            }
        }
        s
    });
    if state.machines.iter().any(|m| m.kubernetes) {
        if let Some(k) = kubeconfig_path() {
            if !k.exists() {
                write_kubeconfig(None);
            }
        }
    }
    reconcile_docker_desktop();
    reconcile_extra_contexts();
}

// ---- Docker Desktop stand-in (Migrate from Docker Desktop) ----

/// FAKE_DOCKER_DESKTOP=1: a second fake dockerd (the `busy-20` world's `default` engine; start the app on a world whose machine has less, so there is something to copy) stands for Docker Desktop, with its `desktop-linux` context in the
/// private DOCKER_CONFIG; =stopped: the context only. FAKE_DOCKER_DESKTOP_FAIL=<name>: that image, volume or container cannot be read from it.
fn reconcile_docker_desktop() {
    let Some(mode) = env("FAKE_DOCKER_DESKTOP").filter(|m| m != "0") else {
        return;
    };
    let Some(cfg) = docker_config_dir() else {
        return;
    };
    let dir = cfg.parent().unwrap_or(Path::new("/")).join("desktop");
    let socket = dir.join("docker.sock");
    let _ = fs::create_dir_all(&dir);
    let folder = context_dir(&cfg, "desktop-linux");
    if !folder.join("meta.json").exists() {
        let _ = fs::create_dir_all(&folder);
        let meta = serde_json::json!({"Name": "desktop-linux", "Metadata": {"Description": "Docker Desktop"},
            "Endpoints": {"docker": {"Host": format!("unix://{}", socket.display()), "SkipTLSVerify": false}}});
        let _ = fs::write(folder.join("meta.json"), meta.to_string());
    }
    if mode == "stopped" {
        return;
    }
    let pid_path = dir.join("dockerd.pid");
    let alive = fs::read_to_string(&pid_path)
        .ok()
        .and_then(|t| t.trim().parse::<u32>().ok())
        .is_some_and(process_alive);
    if alive && socket.exists() {
        return;
    }
    let Some(bin) = dockerd_binary() else { return };
    let _ = fs::remove_file(&socket);
    let mut args: Vec<String> = [
        "--socket",
        &socket.to_string_lossy(),
        "--scenario",
        "busy-20",
        "--profile",
        "default",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    if let Some(fail) = env("FAKE_DOCKER_DESKTOP_FAIL") {
        args.extend(["--fail".into(), fail]);
    }
    let Some(pid) = spawn_detached(&bin, &args, &dir.join("dockerd.log")) else {
        return;
    };
    let _ = fs::write(&pid_path, format!("{pid}\n"));
    for _ in 0..100 {
        if socket.exists() {
            return;
        }
        sleep_ms(50);
    }
}

// ---- Other Docker engines on the computer (first run, owner round 4) ----

/// FAKE_EXTRA_CONTEXTS=kiri:running,arcbox,orbstack: more Docker contexts in the private DOCKER_CONFIG, as the owner's computer has (OrbStack, Kiri,
/// ArcBox next to Colima). Each name gets a context on `<folder>/extra/<name>/docker.sock`; one marked `:running` gets a fake dockerd there
/// (the `busy-20` world's `default` engine), the others have a context and nothing answering. `colima` (or `colima-<machine>`) is Colima's
/// own context for that machine: it points at the machine's socket in COLIMA_HOME and starts nothing. Names are made of letters, digits, `-` and `_`.
fn reconcile_extra_contexts() {
    let Some(list) = env("FAKE_EXTRA_CONTEXTS") else {
        return;
    };
    let Some(cfg) = docker_config_dir() else {
        return;
    };
    let base = cfg.parent().unwrap_or(Path::new("/")).join("extra");
    for item in list.split(',').map(str::trim).filter(|i| !i.is_empty()) {
        let (name, running) = match item.split_once(':') {
            Some((n, mode)) => (n, mode == "running"),
            None => (item, false),
        };
        if name.is_empty()
            || !name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            continue;
        }
        // `colima` and `colima-<machine>` are Colima's own context names: the context points at that machine's socket in COLIMA_HOME,
        // as the one Colima writes does (the machine's socket is there while it runs; nothing is started here).
        let machine = match name {
            "colima" => Some("default"),
            n => n.strip_prefix("colima-").filter(|m| !m.is_empty()),
        };
        let dir = base.join(name);
        let socket = match (machine, private_dir("COLIMA_HOME", ".colima")) {
            (Some(m), Some(home)) => home.join(m).join("docker.sock"),
            _ => dir.join("docker.sock"),
        };
        let folder = context_dir(&cfg, name);
        if machine.is_some() {
            write_extra_context_meta(&folder, name, &socket);
            continue;
        }
        let _ = fs::create_dir_all(&dir);
        write_extra_context_meta(&folder, name, &socket);
        if !running {
            continue;
        }
        let pid_path = dir.join("dockerd.pid");
        let alive = fs::read_to_string(&pid_path)
            .ok()
            .and_then(|t| t.trim().parse::<u32>().ok())
            .is_some_and(process_alive);
        if alive && socket.exists() {
            continue;
        }
        let Some(bin) = dockerd_binary() else { return };
        let _ = fs::remove_file(&socket);
        let args: Vec<String> = [
            "--socket",
            &socket.to_string_lossy(),
            "--scenario",
            "busy-20",
            "--profile",
            "default",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let Some(pid) = spawn_detached(&bin, &args, &dir.join("dockerd.log")) else {
            continue;
        };
        let _ = fs::write(&pid_path, format!("{pid}\n"));
        for _ in 0..100 {
            if socket.exists() {
                break;
            }
            sleep_ms(50);
        }
    }
}

/// The context `name` on `socket`, written once.
fn write_extra_context_meta(folder: &Path, name: &str, socket: &Path) {
    if folder.join("meta.json").exists() {
        return;
    }
    let _ = fs::create_dir_all(folder);
    let meta = serde_json::json!({"Name": name, "Metadata": {"Description": name},
        "Endpoints": {"docker": {"Host": format!("unix://{}", socket.display()), "SkipTLSVerify": false}}});
    let _ = fs::write(folder.join("meta.json"), meta.to_string());
}

// ---- Docker contexts (private DOCKER_CONFIG only) ----

pub fn docker_config_dir() -> Option<PathBuf> {
    private_dir("DOCKER_CONFIG", ".docker")
}

pub fn context_dir(cfg: &Path, name: &str) -> PathBuf {
    let hash: String = Sha256::digest(name.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    cfg.join("contexts").join("meta").join(hash)
}

fn read_json(path: &Path) -> serde_json::Map<String, serde_json::Value> {
    fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

pub fn write_context(profile: &str, activate: bool) {
    let Some(cfg) = docker_config_dir() else {
        log_line(
            "warning",
            "DOCKER_CONFIG is not a private folder; Docker context left alone",
            None,
        );
        return;
    };
    let name = context_name(profile);
    let dir = context_dir(&cfg, &name);
    let _ = fs::create_dir_all(&dir);
    let meta = serde_json::json!({"Name": name, "Metadata": {"Description": "colima"},
        "Endpoints": {"docker": {"Host": format!("unix://{}", socket(profile).display()), "SkipTLSVerify": false}}});
    let _ = fs::write(dir.join("meta.json"), meta.to_string());
    if activate {
        let path = cfg.join("config.json");
        let mut obj = read_json(&path);
        obj.insert("currentContext".into(), name.into());
        let _ = fs::write(path, serde_json::to_string_pretty(&obj).unwrap_or_default());
    }
}

/// The context's folder goes, and `currentContext` when it named this context (docker's `context rm --force`).
pub fn remove_context(profile: &str) {
    let Some(cfg) = docker_config_dir() else {
        return;
    };
    let _ = fs::remove_dir_all(context_dir(&cfg, &context_name(profile)));
    let path = cfg.join("config.json");
    let mut obj = read_json(&path);
    if obj.get("currentContext").and_then(|v| v.as_str()) == Some(context_name(profile).as_str()) {
        obj.remove("currentContext");
        let _ = fs::write(path, serde_json::to_string_pretty(&obj).unwrap_or_default());
    }
}

// ---- kubeconfig (private KUBECONFIG only) ----

pub fn kubeconfig_path() -> Option<PathBuf> {
    let raw = env("KUBECONFIG")?;
    let first = raw.split(':').next().unwrap_or("").to_string();
    let path = PathBuf::from(first);
    let real = std::env::home_dir().unwrap_or_default().join(".kube");
    let canon = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    (!(canon(&path) == canon(&real) || canon(&path).starts_with(canon(&real)))).then_some(path)
}

/// Rewrites the private kubeconfig with one context per Kubernetes machine.
pub fn write_kubeconfig(current: Option<&str>) {
    let Some(path) = kubeconfig_path() else {
        return;
    };
    let state = with_lock(load_state);
    let ks: Vec<&Machine> = state.machines.iter().filter(|m| m.kubernetes).collect();
    let previous = fs::read_to_string(&path).ok().and_then(|t| {
        t.lines().find_map(|l| {
            l.strip_prefix("current-context:")
                .map(|v| v.trim().to_string())
        })
    });
    let mut y = String::from("apiVersion: v1\nkind: Config\npreferences: {}\nclusters:\n");
    for m in &ks {
        let c = context_name(&m.name);
        y.push_str(&format!("- cluster:\n    server: https://127.0.0.1:6443\n    insecure-skip-tls-verify: true\n  name: {c}\n"));
    }
    y.push_str("contexts:\n");
    for m in &ks {
        let c = context_name(&m.name);
        y.push_str(&format!(
            "- context:\n    cluster: {c}\n    user: {c}\n  name: {c}\n"
        ));
    }
    y.push_str("users:\n");
    for m in &ks {
        y.push_str(&format!(
            "- name: {}\n  user:\n    token: fake\n",
            context_name(&m.name)
        ));
    }
    let cur = current
        .map(context_name)
        .or_else(|| previous.filter(|p| ks.iter().any(|m| context_name(&m.name) == *p)))
        .or_else(|| ks.first().map(|m| context_name(&m.name)));
    if let Some(cur) = cur {
        y.push_str(&format!("current-context: {cur}\n"));
    }
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let _ = fs::write(path, y);
}

// ---- colima.yaml (what the real Colima writes on every start) ----

/// Writes `$COLIMA_HOME/<profile>/colima.yaml` with the subset of Colima 0.10's template the app reads.
pub fn write_colima_yaml(m: &Machine, auto_activate: bool) {
    let num = |bytes: i64| {
        let v = bytes as f64 / GIB as f64;
        if v == v.round() {
            format!("{}", v as i64)
        } else {
            format!("{v:.1}")
        }
    };
    let list = |items: &[String], indent: &str| {
        if items.is_empty() {
            " []".to_string()
        } else {
            format!(
                "\n{}",
                items
                    .iter()
                    .map(|i| format!("{indent}- {i}"))
                    .collect::<Vec<_>>()
                    .join("\n")
            )
        }
    };
    let env_block = if m.env.is_empty() {
        " {}".to_string()
    } else {
        let lines: Vec<String> = m
            .env
            .iter()
            .map(|pair| {
                let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
                format!("  {k}: \"{v}\"")
            })
            .collect();
        format!("\n{}", lines.join("\n"))
    };
    let mounts = if m.mounts.is_empty() {
        " []".to_string()
    } else {
        let lines: Vec<String> = m
            .mounts
            .iter()
            .map(|spec| {
                let writable = spec.ends_with(":w");
                let location = spec.strip_suffix(":w").unwrap_or(spec);
                format!("  - location: {location}\n    writable: {writable}")
            })
            .collect();
        format!("\n{}", lines.join("\n"))
    };
    let yaml = format!(
        "# Written by fake-colima (the subset of Colima's colima.yaml the app reads).\n\
cpu: {cpu}\ndisk: {disk}\nmemory: {memory}\narch: {arch}\nruntime: {runtime}\nhostname: \"{hostname}\"\n\
kubernetes:\n  enabled: {k8s}\n  version: {k8sv}\nautoActivate: {auto}\n\
network:\n  address: {address}\n  dns:{dns}\nforwardAgent: {agent}\nvmType: {vm}\nportForwarder: {pf}\nrosetta: {rosetta}\n\
mountType: {mount}\nmounts:{mounts}\nenv:{env}\nrootDisk: {root}\n",
        cpu = m.cpus,
        disk = num(m.disk),
        memory = num(m.memory),
        arch = m.arch,
        runtime = m.runtime,
        hostname = m.hostname,
        k8s = m.kubernetes,
        k8sv = m.kubernetes_version,
        auto = auto_activate,
        address = m.network_address,
        dns = list(&m.dns, "    "),
        agent = m.ssh_agent,
        vm = m.vm_type,
        pf = m.port_forwarder,
        rosetta = m.vz_rosetta,
        mount = m.mount_type,
        env = env_block,
        root = num(m.root_disk),
    );
    let dir = profile_dir(&m.name);
    let _ = fs::create_dir_all(&dir);
    let _ = fs::write(dir.join("colima.yaml"), yaml);
}

/// Closes every inherited descriptor above stderr (a test harness may leak its pipes into us), so a daemon never holds a caller's pipe open.
pub fn close_inherited_descriptors() {
    use std::os::fd::{FromRawFd, OwnedFd};
    let Ok(dir) = fs::read_dir("/dev/fd") else {
        return;
    };
    let fds: Vec<i32> = dir
        .flatten()
        .filter_map(|e| e.file_name().to_string_lossy().parse::<i32>().ok())
        .filter(|fd| *fd > 2)
        .collect();
    for fd in fds {
        if Path::new(&format!("/dev/fd/{fd}")).exists() {
            // SAFETY: the descriptor was inherited and nothing in this process uses it.
            drop(unsafe { OwnedFd::from_raw_fd(fd) });
        }
    }
}
