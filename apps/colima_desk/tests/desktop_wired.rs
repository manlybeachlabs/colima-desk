// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The desktop services as the app wires them, against a private D-Bus session (its own `dbus-daemon` in a temporary folder, with no service
//! files), so nothing on the person's desktop (their notification server, keyring, tray or portal) is reached or started.
//!
//! This is Linux: on a system without desktop services (`Desktop::current` is the unsupported one) the test says so and passes.
//! Where `dbus-daemon` is not installed it says that and passes; set `COLIMA_DESK_REQUIRE_DBUS=1` (the gate on the Linux box) to make that a
//! failure.

use colima_desk::alerts;
use desk_platform::host::{Alert, Desktop, Options, Sent};
use futures_lite::future::block_on;
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

struct PrivateBus {
    address: String,
    dir: PathBuf,
    child: Child,
}

impl PrivateBus {
    fn start() -> Option<Self> {
        let have = Command::new("dbus-daemon")
            .arg("--version")
            .stdout(Stdio::null())
            .status()
            .is_ok();
        if !have {
            assert!(
                std::env::var("COLIMA_DESK_REQUIRE_DBUS").is_err(),
                "dbus-daemon is not installed"
            );
            eprintln!("SKIPPED: dbus-daemon is not installed");
            return None;
        }
        // A short folder: a unix socket path is limited to about 100 bytes.
        let dir = std::env::temp_dir().join(format!("cd-bus-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("bus.conf");
        let socket = dir.join("bus");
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
            .unwrap();
        let mut address = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut address)
            .unwrap();
        Some(Self {
            address: address.trim().to_string(),
            dir,
            child,
        })
    }
}

impl Drop for PrivateBus {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[derive(Default)]
struct Seen {
    calls: Vec<(String, String, Vec<String>)>,
}

struct Mock(Arc<Mutex<Seen>>);

#[zbus::interface(name = "org.freedesktop.Notifications")]
impl Mock {
    #[allow(clippy::too_many_arguments)]
    fn notify(
        &self,
        _app: String,
        _replaces: u32,
        _icon: String,
        summary: String,
        body: String,
        actions: Vec<String>,
        _hints: HashMap<String, zbus::zvariant::OwnedValue>,
        _timeout: i32,
    ) -> u32 {
        self.0.lock().unwrap().calls.push((summary, body, actions));
        7
    }
    fn get_capabilities(&self) -> Vec<String> {
        vec!["actions".into(), "body".into()]
    }
    #[zbus(property)]
    fn inhibited(&self) -> bool {
        false
    }
}

#[test]
fn case_wire_110_a_news_alert_reaches_a_private_notification_bus_and_its_button_comes_back() {
    let desktop_here = Desktop::current(Options::default());
    if !desktop_here.has_tray_service {
        eprintln!("SKIPPED: this system has no desktop services yet");
        return;
    }
    let Some(bus) = PrivateBus::start() else {
        return;
    };
    let seen = Arc::new(Mutex::new(Seen::default()));
    let conn = block_on(async {
        zbus::connection::Builder::address(bus.address.as_str())
            .unwrap()
            .name("org.freedesktop.Notifications")
            .unwrap()
            .serve_at("/org/freedesktop/Notifications", Mock(seen.clone()))
            .unwrap()
            .build()
            .await
            .unwrap()
    });
    let desktop = Desktop::current(Options {
        bus_address: Some(bus.address.clone()),
        ..Options::default()
    });
    let clicked = Arc::new(Mutex::new(vec![]));
    let heard = clicked.clone();
    let handles = alerts::deliver(
        &desktop,
        vec![Alert::new("default stopped", "It is no longer running.")
            .with_action("machines", "Open")],
        Arc::new(move |key| heard.lock().unwrap().push(key)),
    );
    // The person presses the button: the server announces it.
    let until = Instant::now() + Duration::from_secs(10);
    while seen.lock().unwrap().calls.is_empty() {
        assert!(
            Instant::now() < until,
            "the notification never reached the bus"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    block_on(conn.emit_signal(
        None::<&str>,
        "/org/freedesktop/Notifications",
        "org.freedesktop.Notifications",
        "ActionInvoked",
        &(7u32, "machines".to_string()),
    ))
    .unwrap();
    for handle in handles {
        assert_eq!(handle.join().unwrap(), Sent::Shown);
    }
    let calls = seen.lock().unwrap();
    assert_eq!(calls.calls[0].0, "default stopped");
    assert_eq!(calls.calls[0].2, vec!["machines", "Open"]);
    assert_eq!(clicked.lock().unwrap().as_slice(), ["machines"]);
    assert_eq!(alerts::page_of("machines"), Some(desk_ui::PageId::Machines));
}
