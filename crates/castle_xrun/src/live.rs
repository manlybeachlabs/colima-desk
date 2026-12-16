// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! `{"launch": {"backend": "live", "world": "busy-20"}}`: the app runs on its live clients over the fake tools (`fake-colima`, `fake-dockerd`,
//! `fake-kubectl`, `fake-ssh` of `desk_fakes`) in a private folder: its own HOME, PATH, `COLIMA_HOME`, `DOCKER_CONFIG`, `KUBECONFIG`,
//! settings and sockets. The person's Docker, Colima, Kubernetes and `~/.ssh` are never reached.
//!
//! Launch keys (all optional): `world` (the fake world the machines come from, default `busy-20`), `firstRunDone` (default true: the app
//! opens on its page, not on the first-run page), `speed` (`fast`, the default, or `real`), `env` (more variables for the app and the
//! tools), and `ssh`: `{"hosts": ["prod-1"], "world": "remote", "remote": "prod-1", "mode": "ok"}` makes the folder's `~/.ssh/config` list
//! those hosts and puts a `ssh` on PATH that is the fake one; `ok` mode reaches a fake engine (the world's connection `remote`), any other
//! mode (`host-key-unknown`, `auth-failed`, ...) fails the way a real one does.
//!
//! `connections` is a list of saved connections to start with (the JSON of `connections.json`; `$XRUN_DIR` in it is the private folder),
//! and `files` more files to write in the private folder (`{"kube/sbase.yaml": "<text>"}`).
//!
//! The fake tools are found next to the app binary (the same cargo `target` folder), or in `DESK_FAKES_DIR`.

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// A private fake environment: made by [`Live::prepare`], taken down (daemons stopped, folder removed) when dropped.
pub struct Live {
    pub dir: PathBuf,
    /// The variables the app gets.
    pub envs: Vec<(String, String)>,
    /// Variables the app must not inherit (a real engine's address, the person's agent).
    pub removed: Vec<&'static str>,
    children: Vec<Child>,
}

fn link(from: &Path, to: &Path) -> Result<(), String> {
    let _ = std::fs::remove_file(to);
    std::os::unix::fs::symlink(from, to)
        .map_err(|e| format!("cannot link {} to {}: {e}", from.display(), to.display()))
}

fn text<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(|x| x.as_str())
}

impl Live {
    /// `stamp` makes the folder's name unique; `bin` is the app binary (the fake tools are searched next to it).
    pub fn prepare(stamp: &str, launch: &Value, bin: &Path) -> Result<Live, String> {
        let fakes = std::env::var_os("DESK_FAKES_DIR")
            .map(PathBuf::from)
            .or_else(|| bin.parent().map(Path::to_path_buf))
            .ok_or("no folder for the fake tools")?;
        let tool = |name: &str| {
            let p = fakes.join(name);
            p.is_file().then_some(p).ok_or_else(|| {
                format!("the fake tool {name} is not in {} (cargo build -p desk_fakes; or set DESK_FAKES_DIR)", fakes.display())
            })
        };
        let dir = PathBuf::from(format!("/tmp/dk-xrun-{stamp}"));
        let _ = std::fs::remove_dir_all(&dir);
        let (home, run, bindir) = (dir.join("home"), dir.join("run"), dir.join("bin"));
        for d in [
            &home,
            &run,
            &bindir,
            &dir.join("colima"),
            &dir.join("docker"),
            &dir.join("kube"),
            &dir.join("config"),
        ] {
            std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
        }
        let world = text(launch, "world").unwrap_or("busy-20").to_string();
        let colima = tool("fake-colima")?;
        for name in ["colima", "docker", "limactl", "krunkit", "brew"] {
            if name == "colima" && world.starts_with("no-colima") {
                continue;
            }
            link(&colima, &bindir.join(name))?;
        }
        link(&tool("fake-kubectl")?, &bindir.join("kubectl"))?;
        link(&tool("fake-dockerd")?, &bindir.join("fake-dockerd"))?;
        let mut envs: Vec<(String, String)> = vec![];
        let mut set = |k: &str, v: String| envs.push((k.to_string(), v));
        let mut children = Vec::new();
        // The tools are found first in the private folder; the system ones stay behind for sh, nc and the like.
        set("PATH", format!("{}:/usr/bin:/bin", bindir.display()));
        set("HOME", home.display().to_string());
        set("XDG_RUNTIME_DIR", run.display().to_string());
        set(
            "XDG_CONFIG_HOME",
            home.join(".config").display().to_string(),
        );
        set(
            "COLIMA_DESK_CONFIG_DIR",
            dir.join("config").display().to_string(),
        );
        set("COLIMA_HOME", dir.join("colima").display().to_string());
        set("DOCKER_CONFIG", dir.join("docker").display().to_string());
        set("KUBECONFIG", dir.join("kube/config").display().to_string());
        set("COLIMA_PATH", bindir.join("colima").display().to_string());
        set("DESK_NO_DEFAULT_COLIMA", "1".into());
        set("DESK_TOOLS_DIR", bindir.display().to_string());
        set(
            "DESK_SYSTEM_DOCKER_SOCKET",
            dir.join("no-system-docker.sock").display().to_string(),
        );
        set(
            "DESK_COLIMA_CACHE_DIR",
            dir.join("cache/colima/caches").display().to_string(),
        );
        set("DESK_FAKE_HUB", "canned".into());
        set(
            "FAKE_DOCKERD_PATH",
            bindir.join("fake-dockerd").display().to_string(),
        );
        set("FAKE_DOCKER_SCENARIO", world.clone());
        set("FAKE_COLIMA_SCENARIO", world.clone());
        set("FAKE_KUBE_SCENARIO", world.clone());
        set(
            "FAKE_COLIMA_SPEED",
            text(launch, "speed").unwrap_or("fast").to_string(),
        );
        set("FAKE_DOCKER_TICK", "0.3".into());
        if launch
            .get("firstRunDone")
            .and_then(|b| b.as_bool())
            .unwrap_or(true)
        {
            std::fs::write(
                dir.join("config/settings.json"),
                r#"{"first_run_done": true}"#,
            )
            .map_err(|e| e.to_string())?;
        }
        // `files`: more files in the private folder (`{"kube/other.yaml": "<text>"}`), for a kubeconfig of a saved connection.
        if let Some(files) = launch.get("files").and_then(|f| f.as_object()) {
            for (name, body) in files {
                if name.starts_with('/') || name.contains("..") {
                    return Err(format!(
                        "files: {name} must be a path inside the run's folder"
                    ));
                }
                let path = dir.join(name);
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                std::fs::write(&path, body.as_str().unwrap_or_default())
                    .map_err(|e| format!("{}: {e}", path.display()))?;
            }
        }
        // `connections`: saved connections to start with (the same JSON as in `connections.json`), so the page has rows and its toolbar.
        // `$XRUN_DIR` in them is the run's private folder (a kubeconfig written by `files`).
        if let Some(list) = launch.get("connections").filter(|c| c.is_array()) {
            let file = serde_json::json!({"version": 1, "connections": list})
                .to_string()
                .replace("$XRUN_DIR", &dir.display().to_string());
            std::fs::write(dir.join("config/connections.json"), file).map_err(|e| e.to_string())?;
        }
        if let Some(ssh) = launch.get("ssh") {
            let hosts: Vec<&str> = ssh
                .get("hosts")
                .and_then(|h| h.as_array())
                .map(|a| a.iter().filter_map(|h| h.as_str()).collect())
                .unwrap_or_default();
            std::fs::create_dir_all(home.join(".ssh")).map_err(|e| e.to_string())?;
            let config: String = hosts
                .iter()
                .map(|h| format!("Host {h}\n  HostName {h}.example.test\n  User deploy\n"))
                .collect();
            std::fs::write(home.join(".ssh/config"), config).map_err(|e| e.to_string())?;
            link(&tool("fake-ssh")?, &bindir.join("ssh"))?;
            let mode = text(ssh, "mode").unwrap_or("ok");
            set("FAKE_SSH_MODE", mode.to_string());
            set(
                "FAKE_SSH_LOG",
                dir.join("ssh-args.log").display().to_string(),
            );
            if mode == "ok" {
                // The host's engine: a fake daemon on a socket in the folder; fake-ssh pipes the app's `docker system dial-stdio` to it.
                let socket = dir.join("ssh-engine.sock");
                let mut command = Command::new(tool("fake-dockerd")?);
                command
                    .arg("--socket")
                    .arg(&socket)
                    .arg("--scenario")
                    .arg(text(ssh, "world").unwrap_or("remote"))
                    .arg("--remote")
                    .arg(
                        text(ssh, "remote")
                            .or(hosts.first().copied())
                            .unwrap_or("prod-1"),
                    )
                    .env("FAKE_DOCKER_TICK", "0.3")
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null());
                children.push(
                    command
                        .spawn()
                        .map_err(|e| format!("fake-dockerd for the SSH host did not start: {e}"))?,
                );
                let until = Instant::now() + Duration::from_secs(10);
                while !socket.exists() {
                    if Instant::now() > until {
                        return Err("the fake engine of the SSH host did not come up".into());
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
                set("FAKE_SSH_SOCKET", socket.display().to_string());
            }
        }
        if let Some(extra) = launch.get("env").and_then(|e| e.as_object()) {
            for (k, v) in extra {
                envs.retain(|(name, _)| name != k);
                envs.push((k.clone(), v.as_str().unwrap_or_default().to_string()));
            }
        }
        // The other engines' contexts (FAKE_EXTRA_CONTEXTS) are written when fake-colima runs; with no Colima installed nothing runs it,
        // so it runs once here (as `colima list` would), and kiri's context and engine are there as on a computer without Colima.
        if world.starts_with("no-colima") && envs.iter().any(|(k, _)| k == "FAKE_EXTRA_CONTEXTS") {
            let mut once = Command::new(&colima);
            once.arg("list")
                .env_clear()
                .envs(envs.iter().map(|(k, v)| (k.as_str(), v.as_str())))
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            let _ = once.status();
        }
        Ok(Live {
            dir,
            envs,
            removed: vec!["DOCKER_HOST", "DOCKER_CONTEXT", "SSH_AUTH_SOCK"],
            children,
        })
    }
}

impl Live {
    /// `{"killDockerd": "default"}`: the fake dockerd of that machine of this run dies (SIGKILL, by the pid file in the run's own
    /// `COLIMA_HOME`): Docker in a running machine that stops answering. Nothing outside the run's folder is touched.
    pub fn kill_dockerd(&self, machine: &str) -> Result<(), String> {
        if machine.is_empty() || machine.contains('/') || machine.contains("..") {
            return Err(format!(
                "killDockerd needs a machine name, not \"{machine}\""
            ));
        }
        let file = self.dir.join("colima").join(machine).join("dockerd.pid");
        let pid = std::fs::read_to_string(&file)
            .ok()
            .and_then(|t| t.trim().parse::<u32>().ok())
            .ok_or_else(|| format!("no dockerd pid in {}", file.display()))?;
        // Only a fake-dockerd of this run's folder.
        let cmdline = std::fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
        let cmdline = String::from_utf8_lossy(&cmdline).replace('\0', " ");
        if !cmdline.contains("fake-dockerd") {
            return Err(format!(
                "the pid {pid} of {} is not a fake-dockerd ({cmdline})",
                file.display()
            ));
        }
        let ok = Command::new("kill")
            .args(["-KILL", &pid.to_string()])
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if ok {
            Ok(())
        } else {
            Err(format!("kill {pid} failed"))
        }
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        for c in &mut self.children {
            let _ = c.kill();
            let _ = c.wait();
        }
        // The fake daemons of the machines (they leave by themselves when their socket is gone; this is sooner).
        if let Ok(machines) = std::fs::read_dir(self.dir.join("colima")) {
            for m in machines.flatten() {
                if let Some(pid) = std::fs::read_to_string(m.path().join("dockerd.pid"))
                    .ok()
                    .and_then(|t| t.trim().parse::<u32>().ok())
                {
                    let _ = Command::new("kill")
                        .args(["-TERM", &pid.to_string()])
                        .stderr(Stdio::null())
                        .status();
                }
            }
        }
        // Anything else started inside the folder (a port-forward).
        let _ = Command::new("pkill")
            .args(["-f", &format!("{}/", self.dir.display())])
            .stderr(Stdio::null())
            .status();
        // DESK_XRUN_KEEP=1 leaves the folder (logs, saved state) to look at after a failure.
        if std::env::var("DESK_XRUN_KEEP").is_err() {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }
}
