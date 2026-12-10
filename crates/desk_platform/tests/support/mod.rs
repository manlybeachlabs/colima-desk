// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! A private D-Bus session for a test: its own `dbus-daemon`, listening in a temporary folder, with no service files, so nothing on the
//! person's desktop (their notification server, keyring or portal) is ever reached or started.
#![allow(dead_code)]

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};

static N: AtomicU32 = AtomicU32::new(0);

/// A temporary folder removed when dropped.
pub struct TempDir(pub PathBuf);

impl TempDir {
    pub fn new(label: &str) -> Self {
        let p = std::env::temp_dir().join(format!(
            "colima-desk-test-{label}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        std::fs::create_dir_all(&p).unwrap();
        Self(p)
    }
    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub struct PrivateBus {
    pub address: String,
    pub dir: TempDir,
    child: Child,
}

impl PrivateBus {
    pub fn start() -> Self {
        let dir = TempDir::new("bus");
        let config = dir.path().join("bus.conf");
        let socket = dir.path().join("bus");
        std::fs::write(
            &config,
            format!(
                "<busconfig><type>session</type><listen>unix:path={}</listen><auth>EXTERNAL</auth>\
                 <policy context=\"default\"><allow send_destination=\"*\" eavesdrop=\"true\"/><allow eavesdrop=\"true\"/>\
                 <allow own=\"*\"/></policy></busconfig>",
                socket.display()
            ),
        )
        .unwrap();
        let mut child = Command::new("dbus-daemon")
            .arg(format!("--config-file={}", config.display()))
            .args(["--nofork", "--print-address"])
            .stdout(Stdio::piped())
            .spawn()
            .expect("dbus-daemon must be installed to run these tests (package dbus-daemon)");
        let mut address = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut address)
            .unwrap();
        Self {
            address: address.trim().to_string(),
            dir,
            child,
        }
    }
}

impl Drop for PrivateBus {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A GNOME Keyring on a private bus, with an unlocked login keyring in a temporary folder. `None` when `gnome-keyring-daemon` is not
/// installed (the Secret Service tests then say so and stop; the CI image has it).
pub struct Keyring {
    pub bus: PrivateBus,
    env_dir: String,
}

impl Keyring {
    pub fn start() -> Option<Self> {
        if Command::new("gnome-keyring-daemon")
            .arg("--version")
            .output()
            .is_err()
        {
            return None;
        }
        let bus = PrivateBus::start();
        let home = bus.dir.path().join("home");
        let data = bus.dir.path().join("data");
        let run = bus.dir.path().join("run");
        for d in [&home, &data, &run] {
            std::fs::create_dir_all(d).unwrap();
        }
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&run, std::fs::Permissions::from_mode(0o700)).unwrap();
        let daemon = |args: &[&str], stdin: Option<&str>| {
            let mut c = Command::new("gnome-keyring-daemon");
            c.args(args)
                .env("DBUS_SESSION_BUS_ADDRESS", &bus.address)
                .env("HOME", &home)
                .env("XDG_DATA_HOME", &data)
                .env("XDG_RUNTIME_DIR", &run)
                .env_remove("GNOME_KEYRING_CONTROL")
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            let mut child = c.spawn().unwrap();
            if let Some(pw) = stdin {
                use std::io::Write;
                child
                    .stdin
                    .take()
                    .unwrap()
                    .write_all(pw.as_bytes())
                    .unwrap();
            }
            child.wait().unwrap();
        };
        // The way a login does it: hand over the password (creating the unlocked login keyring), then register on the bus.
        daemon(&["--login", "--components=secrets"], Some("test-password"));
        daemon(&["--start", "--components=secrets"], None);
        std::thread::sleep(std::time::Duration::from_millis(500));
        let env_dir = run.display().to_string();
        Some(Self { bus, env_dir })
    }
}

impl Drop for Keyring {
    /// Stops the keyring daemon this test started: the processes whose environment names this test's own runtime folder.
    fn drop(&mut self) {
        let needle = format!("XDG_RUNTIME_DIR={}", self.env_dir);
        if let Ok(procs) = std::fs::read_dir("/proc") {
            for p in procs.flatten() {
                let Ok(pid) = p.file_name().to_string_lossy().parse::<u32>() else {
                    continue;
                };
                if let Ok(env) = std::fs::read(p.path().join("environ")) {
                    if env.split(|b| *b == 0).any(|e| e == needle.as_bytes()) {
                        let _ = Command::new("kill").arg(pid.to_string()).status();
                    }
                }
            }
        }
    }
}
