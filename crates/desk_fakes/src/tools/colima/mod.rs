// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! `fake-colima`: the `colima` command line (list, status, start, stop, restart, delete, ssh, version) over a private `COLIMA_HOME`, with
//! the machines of a world file. The same command lines, flags, outputs and log lines as Colima 0.10.3 (and as the Swift fake). A machine
//! that runs has a fake Docker daemon (`fake-dockerd`) on its `docker.sock`. Linked under the names `limactl`, `krunkit`, `brew` and `docker`
//! it answers as those tools do (the engine capability and the install steps), see `tools.rs`.
//!
//! Environment: FAKE_COLIMA_SCENARIO (the world), FAKE_COLIMA_ENGINE_SCENARIO, FAKE_COLIMA_SPEED=fast|real (default fast),
//! FAKE_COLIMA_FAIL=<command>:<message>[;...] (with FAKE_COLIMA_FAIL_STEP=download|vm|docker), FAKE_COLIMA_FIRST_CREATE=<seconds>,
//! FAKE_COLIMA_UNPACK, FAKE_COLIMA_K3S_SECONDS, FAKE_COLIMA_DOCKER_DELAY=<seconds>, FAKE_COLIMA_LIST_DELAY=<seconds>, FAKE_COLIMA_TTY=1,
//! FAKE_DOCKERD_PATH, FAKE_DOCKER_DESKTOP.

mod daemon;
mod flags;
mod state;
mod tools;

use daemon::*;
use flags::*;
use state::*;
use std::fs;
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::time::Duration;

fn speed_real() -> bool {
    env("FAKE_COLIMA_SPEED").as_deref() == Some("real")
}

/// Waits `seconds` at real speed, `fast` seconds otherwise.
fn pause(seconds: f64, fast: f64) {
    let t = if speed_real() { seconds } else { fast };
    if t > 0.0 {
        std::thread::sleep(Duration::from_secs_f64(t));
    }
}

/// FAKE_COLIMA_FAIL=<command>:<message>[;<command>:<message>...]
fn scripted_failure(command: &str) -> Option<String> {
    let raw = env("FAKE_COLIMA_FAIL")?;
    raw.split(';').find_map(|spec| {
        let (c, m) = spec.split_once(':')?;
        (c == command).then(|| m.to_string())
    })
}

fn usage() -> ! {
    out(&format!(
        "Container runtimes on macOS with minimal setup (fake, version {FAKE_VERSION})

Usage:
  colima [command]

Available Commands:
  delete      delete and teardown Colima
  help        Help about any command
  list        list instances
  restart     restart Colima
  ssh         SSH into the VM
  start       start Colima
  status      show the status of Colima
  stop        stop Colima
  version     print the version of Colima

Flags:
  -h, --help               help for colima
  -p, --profile string     profile name, for multiple instances (default \"default\")
  -v, --verbose            enable verbose log
      --version            version for colima

"
    ));
    std::process::exit(0)
}

pub fn main() -> i32 {
    // Never hold a caller's pipe open.
    close_inherited_descriptors();
    let mut args = std::env::args();
    let invoked = args
        .next()
        .map(|a| {
            PathBuf::from(a)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default()
        })
        .unwrap_or_default();
    let argv: Vec<String> = args.collect();
    if ["limactl", "krunkit", "brew", "docker"].contains(&invoked.as_str()) {
        tools::run_engine_tool(&invoked, &argv);
    }
    let command = argv
        .iter()
        .find(|a| !a.starts_with('-'))
        .cloned()
        .or_else(|| {
            argv.contains(&"--version".to_string())
                .then(|| "version".to_string())
        });
    let Some(command) = command else {
        let _ = home();
        usage()
    };
    let _ = home(); // refuses to continue outside a private COLIMA_HOME
    let mut rest = argv.clone();
    if let Some(i) = rest.iter().position(|a| *a == command) {
        rest.remove(i);
    }
    // Scenario error: every command but version and help fails, as every call fails in the error world.
    if load_scenario() == "error" && !["version", "help", "--help"].contains(&command.as_str()) {
        die("fake colima fails every command (scenario error)", 1);
    }
    match command.as_str() {
        "version" => out(&format!(
            "colima version {FAKE_VERSION}\ngit commit: fake0000\n\nruntime: docker\narch: {}\nclient: v27.3.1\nserver: v27.3.1\n",
            host_arch()
        )),
        "help" | "--help" => usage(),
        "list" => cmd_list(&parse_flags(&rest, LIST, "list")),
        "status" => cmd_status(&parse_flags(&rest, STATUS, "status")),
        "start" => cmd_start(&parse_flags(&rest, START, "start")),
        "stop" => cmd_stop(&parse_flags(&rest, STOP, "stop"), false),
        "restart" => cmd_restart(&parse_flags(&rest, START, "restart")),
        "delete" => cmd_delete(&parse_flags(&rest, DELETE, "delete")),
        "ssh" => cmd_ssh(&parse_flags(&rest, NONE, "ssh")),
        _ => {
            err_raw(&format!("Error: unknown command \"{command}\" for \"colima\"\nRun 'colima --help' for usage.\n"));
            return 1;
        }
    }
    0
}

/// The profile: `-p`/`--profile`, or the first positional (`colima stop work`), as real Colima; both given and different is an error.
fn profile_of(f: &Flags) -> String {
    let norm = |n: String| {
        if n == "colima" {
            "default".to_string()
        } else {
            n
        }
    };
    let flag = f.string("profile").map(norm);
    let positional = f.positional.first().cloned().map(norm);
    if let (Some(a), Some(b)) = (&flag, &positional) {
        if a != b {
            die(&format!("profile given twice: --profile {a} and {b}"), 1);
        }
    }
    flag.or(positional).unwrap_or_else(|| "default".into())
}

fn fail_if_scripted(cmd: &str) {
    if let Some(m) = scripted_failure(cmd) {
        die(&m, 1);
    }
}

// ---- list ----

fn cmd_list(f: &Flags) {
    fail_if_scripted("list");
    // FAKE_COLIMA_LIST_DELAY=<seconds>: the real `colima list` takes a second or more while a machine starts (it asks Lima).
    if let Some(s) = env("FAKE_COLIMA_LIST_DELAY")
        .and_then(|r| r.parse::<f64>().ok())
        .filter(|s| *s > 0.0)
    {
        std::thread::sleep(Duration::from_secs_f64(s));
    }
    reconcile();
    let mut machines = with_lock(|| load_state().machines);
    machines.sort_by_key(|m| {
        if m.name == "default" {
            String::new()
        } else {
            m.name.clone()
        }
    });
    if f.bool("json") == Some(true) {
        for m in &machines {
            let mut pairs: Vec<(&str, serde_json::Value)> = vec![
                ("name", m.name.clone().into()),
                ("status", m.status.clone().into()),
                ("arch", m.arch.clone().into()),
                ("cpus", m.cpus.into()),
                ("memory", m.memory.into()),
                ("disk", m.disk.into()),
                ("runtime", m.runtime.clone().into()),
            ];
            if m.status == "Running" && m.network_address {
                pairs.push(("address", "192.168.106.2".into()));
            }
            out(&format!("{}\n", json_object(&pairs)));
        }
        return;
    }
    if machines.is_empty() {
        info("No instance found", None);
        return;
    }
    let mut rows = vec![[
        "PROFILE", "STATUS", "ARCH", "CPUS", "MEMORY", "DISK", "RUNTIME", "ADDRESS",
    ]
    .map(String::from)
    .to_vec()];
    for m in &machines {
        rows.push(vec![
            m.name.clone(),
            m.status.clone(),
            m.arch.clone(),
            m.cpus.to_string(),
            gib(m.memory),
            gib(m.disk),
            if m.kubernetes {
                format!("{}+k3s", m.runtime)
            } else {
                m.runtime.clone()
            },
            if m.status == "Running" && m.network_address {
                "192.168.106.2".into()
            } else {
                String::new()
            },
        ]);
    }
    let mut widths = [0usize; 8];
    for r in &rows {
        for (i, c) in r.iter().enumerate() {
            widths[i] = widths[i].max(c.chars().count());
        }
    }
    for r in &rows {
        let line: String = r
            .iter()
            .enumerate()
            .map(|(i, c)| format!("{c:<w$}", w = widths[i] + 4))
            .collect();
        out(&format!("{line}\n"));
    }
}

// ---- status ----

fn cmd_status(f: &Flags) {
    fail_if_scripted("status");
    reconcile();
    let p = profile_of(f);
    let Some(m) = find_machine(&p).filter(|m| m.status == "Running") else {
        die(&format!("{} is not running", display_name(&p)), 1)
    };
    let sock = format!("unix://{}", socket(&p).display());
    if f.bool("json") == Some(true) {
        let mut pairs: Vec<(&str, serde_json::Value)> = vec![
            ("display_name", display_name(&p).into()),
            ("driver", driver_name(&m).into()),
            ("arch", m.arch.clone().into()),
            ("runtime", m.runtime.clone().into()),
            ("mount_type", m.mount_type.clone().into()),
            ("docker_socket", sock.clone().into()),
            (
                "containerd_socket",
                format!("unix://{}/containerd.sock", profile_dir(&p).display()).into(),
            ),
        ];
        if m.network_address {
            pairs.push(("ip_address", "192.168.106.2".into()));
        }
        pairs.extend([
            ("kubernetes", m.kubernetes.into()),
            ("cpu", m.cpus.into()),
            ("memory", m.memory.into()),
            ("disk", m.disk.into()),
        ]);
        out(&format!("{}\n", json_object(&pairs)));
        return;
    }
    info(
        &format!("{} is running using {}", display_name(&p), driver_name(&m)),
        None,
    );
    info(&format!("arch: {}", m.arch), None);
    info(&format!("runtime: {}", m.runtime), None);
    info(&format!("mountType: {}", m.mount_type), None);
    if m.network_address {
        info("address: 192.168.106.2", None);
    }
    info(&format!("socket: {sock}"), None);
    if m.kubernetes {
        info("kubernetes: enabled", None);
    }
}

// ---- start / restart ----

fn parse_gib(s: &str, flag: &str) -> i64 {
    match s.parse::<f64>() {
        Ok(v) if v > 0.0 => (v * GIB as f64) as i64,
        _ => die(&format!("invalid value for --{flag}: {s}"), 1),
    }
}

fn normalize_arch(a: &str) -> String {
    match a {
        "host" => host_arch(),
        "arm64" | "aarch64" => "aarch64".into(),
        "amd64" | "x86_64" => "x86_64".into(),
        other => die(&format!("unsupported arch: {other}"), 1),
    }
}

/// Colima 0.10.3 `prepareConfig`: on an existing machine these fields keep their value (a warning, exit 0), and a disk cannot shrink.
fn apply(f: &Flags, m: &mut Machine, creating: bool) {
    let fixed = |flag: &str| {
        if creating || !f.has(flag) {
            return false;
        }
        log_line(
            "warning",
            &format!("'{flag}' cannot be updated after initial setup, discarded"),
            None,
        );
        true
    };
    if let Some(v) = f.string("cpus") {
        match v.parse::<u32>() {
            Ok(n) if n > 0 => m.cpus = n,
            _ => die(&format!("invalid value for --cpus: {v}"), 1),
        }
    }
    if let Some(v) = f.string("memory") {
        m.memory = parse_gib(&v, "memory");
    }
    if let Some(v) = f.string("disk") {
        let d = parse_gib(&v, "disk");
        if !creating && d < m.disk {
            log_line("warning", "disk size cannot be reduced, ignoring...", None);
        } else {
            m.disk = d;
        }
    }
    if let Some(v) = f.string("root-disk") {
        m.root_disk = parse_gib(&v, "root-disk");
    }
    if let Some(v) = f.string("vm-type") {
        if !["qemu", "vz", "krunkit"].contains(&v.as_str()) {
            die(
                &format!("invalid vm-type {v}: must be qemu, vz or krunkit"),
                1,
            );
        }
        if v == "krunkit" && f.bool("vz-rosetta") == Some(true) {
            die("--vz-rosetta is only for the vz VM type", 1);
        }
        if v == "krunkit" && creating && !tools::krunkit_on_path() {
            die("error starting vm: krunkit not found in PATH: install it with 'brew install krunkit'", 1);
        }
        if !fixed("vm-type") {
            m.vm_type = v.clone();
            if !f.has("mount-type") {
                m.mount_type = if v == "qemu" { "sshfs" } else { "virtiofs" }.into();
            }
            // Colima 0.10.3 passes 9p to Lima for any engine but vz unless sshfs is asked; Lima's krunkit driver refuses it.
            if v == "krunkit" && creating && f.string("mount-type").as_deref() != Some("sshfs") {
                die("field `mountType` must be `virtiofs` or `reverse-sshfs` for krunkit driver, got `9p`", 1);
            }
        }
    }
    if let Some(v) = f.string("runtime") {
        if !["docker", "containerd", "incus"].contains(&v.as_str()) {
            die(&format!("invalid runtime: {v}"), 1);
        }
        if !fixed("runtime") {
            m.runtime = v;
        }
    }
    if let Some(v) = f.bool("kubernetes") {
        m.kubernetes = v;
    }
    if let Some(v) = f.string("kubernetes-version") {
        m.kubernetes_version = v;
    }
    if let Some(v) = f.bool("vz-rosetta") {
        m.vz_rosetta = v;
    }
    if f.has("mount") {
        m.mounts = f
            .list("mount")
            .into_iter()
            .filter(|x| x != "none" && !x.is_empty())
            .collect();
    }
    if let Some(v) = f.string("mount-type") {
        if !["sshfs", "9p", "virtiofs"].contains(&v.as_str()) {
            die(&format!("invalid mount type: {v}"), 1);
        }
        if !fixed("mount-type") {
            m.mount_type = v;
        }
    }
    if let Some(v) = f.bool("network-address") {
        if creating || v || !m.network_address {
            m.network_address = v;
        } else {
            log_line(
                "warning",
                "'network-address' cannot be updated after initial setup, discarded",
                None,
            );
        }
    }
    if let Some(v) = f.string("arch") {
        let a = normalize_arch(&v);
        if !fixed("arch") {
            m.arch = a;
        }
    }
    if f.has("dns") {
        m.dns = f
            .list("dns")
            .into_iter()
            .filter(|x| !x.is_empty())
            .collect();
    }
    if f.has("env") {
        m.env = f
            .list("env")
            .into_iter()
            .filter(|x| !x.is_empty())
            .collect();
    }
    if let Some(v) = f.string("hostname") {
        m.hostname = v;
    }
    if let Some(v) = f.bool("ssh-agent") {
        m.ssh_agent = v;
    }
    if let Some(v) = f.string("port-forwarder") {
        if !["ssh", "grpc", "none"].contains(&v.as_str()) {
            die(&format!("invalid port forwarder: {v}"), 1);
        }
        m.port_forwarder = v;
    }
    if let Some(v) = f.string("model-runner") {
        m.model_runner = v != "false";
    }
}

fn cmd_start(f: &Flags) {
    let p = profile_of(f);
    let existing = find_machine(&p);
    if existing.as_ref().is_some_and(|m| m.status == "Running") {
        info(&format!("{} is already running", display_name(&p)), None);
        return;
    }
    info(&format!("starting {}", display_name(&p)), None);
    let creating = existing.is_none();
    let mut m = existing.unwrap_or_else(|| Machine::new(&p, &host_arch(), 2, 2 * GIB, 100 * GIB));
    apply(f, &mut m, creating);
    info(
        &format!(
            "runtime: {}{}",
            m.runtime,
            if m.kubernetes { "+k3s" } else { "" }
        ),
        None,
    );
    let activate = f.bool("activate").unwrap_or(true);
    // FAKE_COLIMA_FAIL=start:<message> fails the start. FAKE_COLIMA_FAIL_STEP=download|vm|docker lets the steps before it run first and then
    // fails, leaving what Colima leaves: after `download` a profile folder with its colima.yaml but no machine in `list`; after `vm` or
    // `docker` a machine that `list` shows Stopped (a half-made profile: a retry meets an existing profile).
    let failure = scripted_failure("start");
    let fail_step = env("FAKE_COLIMA_FAIL_STEP");
    let leave_half_made = |m: &Machine| {
        let mut half = m.clone();
        half.status = "Stopped".into();
        mutate(|s| {
            if !s.machines.iter().any(|x| x.name == p) {
                s.machines.push(half.clone());
            }
        });
        write_colima_yaml(&half, activate);
    };
    if let (Some(msg), None) = (&failure, &fail_step) {
        pause(2.0, 0.02);
        die(msg, 1);
    }
    // The first create of a profile downloads the Linux image (about 300 MB): a `downloading disk image` line, then a `\r` progress bar that
    // takes FAKE_COLIMA_FIRST_CREATE seconds (default 60) at real speed. Fast speed keeps the instant create (no download line).
    let first_create = creating && !with_lock(|| load_state().retained.contains(&p));
    if creating && first_create && speed_real() {
        info("downloading disk image ...", Some("vm"));
        let secs = env("FAKE_COLIMA_FIRST_CREATE")
            .and_then(|v| v.parse().ok())
            .unwrap_or(60.0);
        let fail_at = (failure.is_some() && fail_step.as_deref() == Some("download")).then_some(40);
        download_bar(secs, fail_at, image_cache_file(&p));
        if let (Some(msg), Some("download")) = (&failure, fail_step.as_deref()) {
            write_colima_yaml(&m, activate);
            die(msg, 1);
        }
        // Colima unpacks and checks the image before its next line and prints nothing meanwhile.
        pause(
            env("FAKE_COLIMA_UNPACK")
                .and_then(|v| v.parse().ok())
                .unwrap_or(5.0),
            0.03,
        );
    } else if let (Some(msg), Some("download")) = (&failure, fail_step.as_deref()) {
        write_colima_yaml(&m, activate);
        pause(1.0, 0.02);
        die(msg, 1);
    }
    if creating {
        info("creating and starting ...", Some("vm"));
        // The profile is listed (Stopped) from the VM step on, as Colima does.
        if speed_real() {
            leave_half_made(&m);
        }
        pause(9.0, 0.03);
    } else {
        info("starting ...", Some("vm"));
        pause(4.0, 0.03);
    }
    if let (Some(msg), Some("vm")) = (&failure, fail_step.as_deref()) {
        leave_half_made(&m);
        die(msg, 1);
    }
    info("provisioning ...", Some(&m.runtime));
    // Colima makes the profile's Docker context while it provisions Docker, with the docker command's own two lines (no `time=`).
    if creating && m.runtime == "docker" {
        pause(1.0, 0.03);
        err_raw(&format!(
            "{}\nSuccessfully created context \"{}\"\n",
            context_name(&p),
            context_name(&p)
        ));
        pause(1.0, 0.03);
    } else {
        pause(2.0, 0.03);
    }
    if let (Some(msg), Some("docker")) = (&failure, fail_step.as_deref()) {
        leave_half_made(&m);
        die(msg, 1);
    }
    info("starting ...", Some(&m.runtime));
    pause(1.0, 0.03);
    if m.kubernetes {
        // Colima 0.10's k3s lines: the first time in a machine it downloads the k3s program and its images into its cache, loads the
        // images, then starts k3s and writes the kubeconfig.
        info("provisioning ...", Some("kubernetes"));
        pause(1.0, 0.03);
        let marker = profile_dir(&p).join("k3s-installed");
        if !marker.exists() {
            info("downloading and installing ...", Some("kubernetes"));
            k3s_download(
                env("FAKE_COLIMA_K3S_SECONDS")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(40.0),
            );
            info("loading oci images ...", Some("kubernetes"));
            pause(6.0, 0.03);
            let _ = fs::create_dir_all(profile_dir(&p));
            let _ = fs::write(&marker, "");
        }
        info("starting ...", Some("kubernetes"));
        pause(4.0, 0.03);
        info("updating config ...", Some("kubernetes"));
        pause(1.0, 0.03);
    }
    m.status = "Running".into();
    m.stopping = false;
    mutate(|s| {
        match s.machines.iter().position(|x| x.name == p) {
            Some(i) => s.machines[i] = m.clone(),
            None => s.machines.push(m.clone()),
        }
        s.retained.retain(|r| *r != p);
    });
    // Colima 0.10.3 `--save-config` (default true) persists the flags, `--activate` included, into the profile's colima.yaml.
    if f.bool("save-config").unwrap_or(true) {
        write_colima_yaml(&m, activate);
    }
    // FAKE_COLIMA_DOCKER_DELAY=<seconds>: the machine lists as Running this long before Docker answers.
    if let Some(d) = env("FAKE_COLIMA_DOCKER_DELAY")
        .and_then(|v| v.parse::<f64>().ok())
        .filter(|d| *d > 0.0)
    {
        std::thread::sleep(Duration::from_secs_f64(d));
    }
    start_daemon(&m);
    write_context(&p, activate);
    if m.kubernetes {
        write_kubeconfig(activate.then_some(p.as_str()));
    }
    info("done", None);
}

/// The image file the first create grows, like Colima's download into its cache: only in the private cache `DESK_COLIMA_CACHE_DIR`, never a
/// real cache; none without one.
fn image_cache_file(profile: &str) -> Option<PathBuf> {
    let dir = env("DESK_COLIMA_CACHE_DIR")?;
    let private = dir.starts_with("/tmp/dk-")
        || dir.starts_with("/tmp/dkt-")
        || dir.starts_with(&std::env::temp_dir().to_string_lossy().to_string());
    if !private || dir.contains("..") {
        return None;
    }
    let _ = fs::create_dir_all(&dir);
    Some(PathBuf::from(dir).join(format!("fake-image-{profile}.tmp")))
}

/// k3s as Colima downloads it into its cache: the program then the images, each growing as `<name>.downloading` and renamed when done,
/// sparse, only in the fake's private cache. Real speed takes `seconds`.
fn k3s_download(seconds: f64) {
    let files: [(&str, u64); 2] = [
        ("fake-k3s-arm64", 69_009_592),
        ("fake-k3s-airgap-images-arm64.tar.gz", 170_695_526),
    ];
    let total: u64 = files.iter().map(|f| f.1).sum();
    let dir = image_cache_file("k3s").and_then(|f| f.parent().map(|d| d.to_path_buf()));
    for (name, size) in files {
        let share = if speed_real() {
            seconds * size as f64 / total as f64
        } else {
            0.02
        };
        let Some(dir) = &dir else {
            std::thread::sleep(Duration::from_secs_f64(share));
            continue;
        };
        let (partial, done) = (dir.join(format!("{name}.downloading")), dir.join(name));
        let _ = fs::remove_file(&done);
        let frames = ((share * 4.0) as u64).max(2);
        if let Ok(file) = fs::File::create(&partial) {
            for i in 1..=frames {
                let _ = file.set_len(size * i / frames);
                std::thread::sleep(Duration::from_secs_f64(share / frames as f64));
            }
        }
        let _ = fs::rename(&partial, &done);
    }
}

/// The real image's size (Colima 0.10.3, aarch64): the fake's file grows to it, sparse (no disk used).
const IMAGE_BYTES: u64 = 332_354_401;

/// The image download as Lima prints it: carriage-return frames on stderr, no newline until the end. With `cache_file` the file grows with
/// the bar, the way Colima's partial download grows in its cache.
fn download_bar(seconds: f64, fail_at_percent: Option<u32>, cache_file: Option<PathBuf>) {
    let (total, frames, width) = (300.0_f64, ((seconds * 5.0) as u32).max(2), 30usize);
    let handle = cache_file.as_ref().and_then(|f| fs::File::create(f).ok());
    let tty = env("FAKE_COLIMA_TTY").as_deref() == Some("1");
    for i in 1..=frames {
        let percent = i as f64 / frames as f64 * 100.0;
        if let Some(h) = &handle {
            let _ = h.set_len((IMAGE_BYTES as f64 * percent / 100.0) as u64);
        }
        if let Some(stop) = fail_at_percent {
            if percent > f64::from(stop) {
                err_raw("\n");
                return;
            }
        }
        // Colima with no terminal (what the app gets) prints no bar at all; FAKE_COLIMA_TTY=1 prints Lima's terminal bar.
        if tty {
            let filled = (percent / 100.0 * width as f64) as usize;
            let bar = format!(
                "{}{}{}",
                "=".repeat(filled.saturating_sub(1)),
                if filled > 0 { ">" } else { "" },
                " ".repeat(width - filled)
            );
            err_raw(&format!(
                "\r{:.2} MiB / {:.2} MiB [{bar}] {:.2}%",
                total * percent / 100.0,
                total,
                percent
            ));
        }
        std::thread::sleep(Duration::from_secs_f64(seconds / f64::from(frames)));
    }
    err_raw("\n");
}

// ---- stop / restart / delete ----

fn cmd_stop(f: &Flags, quiet: bool) {
    let p = profile_of(f);
    fail_if_scripted("stop");
    let Some(m) = find_machine(&p).filter(|m| m.status == "Running") else {
        log_line(
            "warning",
            &format!("{} is not running", display_name(&p)),
            None,
        );
        return;
    };
    if !quiet {
        info(&format!("stopping {}", display_name(&p)), None);
    }
    // Marked stopping before the daemon goes, under the lock `list` reconciles under: a concurrent `list` never restarts it.
    mutate(|s| {
        if let Some(x) = s.machines.iter_mut().find(|x| x.name == p) {
            x.stopping = true;
        }
    });
    info("stopping ...", Some(&m.runtime));
    pause(1.0, 0.03);
    stop_daemon(&p);
    // Real Colima 0.10.3 removes the machine's Docker context when it stops (teardownContext); the next start writes it again.
    remove_context(&p);
    info("stopping ...", Some("vm"));
    pause(3.0, 0.03);
    with_lock(|| {
        let mut s = load_state();
        if let Some(x) = s.machines.iter_mut().find(|x| x.name == p) {
            x.status = "Stopped".into();
            x.stopping = false;
        }
        save_state(&s);
        stop_daemon(&p); // belt and braces: a machine that reads Stopped never keeps a daemon, a pid file or a socket
    });
    info("done", None);
}

fn cmd_restart(f: &Flags) {
    let p = profile_of(f);
    fail_if_scripted("restart");
    if find_machine(&p).is_none() {
        die(
            &format!("colima [profile={p}] has not been started before; run start first"),
            1,
        );
    }
    info(&format!("restarting {}", display_name(&p)), None);
    let mut stop_flags = Flags::default();
    stop_flags.values.insert("profile".into(), vec![p]);
    cmd_stop(&stop_flags, true);
    cmd_start(f);
}

fn cmd_delete(f: &Flags) {
    let p = profile_of(f);
    fail_if_scripted("delete");
    let Some(m) = find_machine(&p) else {
        die(&format!("colima [profile={p}] does not exist"), 1)
    };
    if f.bool("force") != Some(true) {
        out(&format!(
            "are you sure you want to delete {} and all settings? [y/N] ",
            display_name(&p)
        ));
        let mut answer = String::new();
        let _ = std::io::stdin().lock().read_line(&mut answer);
        let answer = answer.trim().to_lowercase();
        if answer != "y" && answer != "yes" {
            die("delete aborted", 1);
        }
    }
    info(&format!("deleting {}", display_name(&p)), None);
    if m.status == "Running" {
        info("stopping ...", Some(&m.runtime));
        stop_daemon(&p);
        pause(1.0, 0.03);
    }
    info("deleting ...", Some("vm"));
    pause(2.0, 0.03);
    remove_context(&p);
    let keep_data = f.bool("data") != Some(true);
    mutate(|s| {
        s.machines.retain(|x| x.name != p);
        if keep_data {
            if !s.retained.contains(&p) {
                s.retained.push(p.clone());
            }
        } else {
            s.retained.retain(|r| *r != p);
        }
    });
    if m.kubernetes {
        write_kubeconfig(None);
    }
    if keep_data {
        for name in ["docker.sock", "dockerd.pid"] {
            let _ = fs::remove_file(profile_dir(&p).join(name));
        }
    } else {
        let _ = fs::remove_dir_all(profile_dir(&p));
    }
    info("done", None);
}

// ---- ssh ----

fn cmd_ssh(f: &Flags) {
    fail_if_scripted("ssh");
    reconcile();
    let p = profile_of(f);
    let Some(m) = find_machine(&p).filter(|m| m.status == "Running") else {
        die(&format!("{} not running", display_name(&p)), 1)
    };
    let mut cmd = f.after_dashes.clone();
    if cmd.is_empty() {
        cmd = f.positional.clone();
    }
    let mut shell = tools::VmShell::new(m);
    if cmd.is_empty() {
        // Interactive: read lines from stdin until exit or EOF.
        let stdin = std::io::stdin();
        loop {
            out("colima:~$ ");
            let mut line = String::new();
            if stdin.lock().read_line(&mut line).unwrap_or(0) == 0 {
                break;
            }
            if let Some(code) = shell.run(line.trim_end_matches('\n')) {
                std::process::exit(code);
            }
        }
        std::process::exit(shell.last_exit);
    }
    let line = if ["sh", "bash", "/bin/sh", "/bin/bash"].contains(&cmd[0].as_str())
        && cmd.len() >= 3
        && cmd[1] == "-c"
    {
        cmd[2].clone()
    } else {
        cmd.join(" ")
    };
    let code = shell.run(&line);
    let _ = std::io::stdout().flush();
    std::process::exit(code.unwrap_or(shell.last_exit));
}
