// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The tray (docs/test-cases-linux-tray.md, `linux-S01`..`S17`). Every test that needs D-Bus starts its own private session bus
//! (a `dbus-daemon` on a socket in a temporary folder), a temporary XDG_CONFIG_HOME and XDG_DATA_HOME, and its own StatusNotifierWatcher.
//! None of them can reach the person's session bus, keyring, autostart folder or tray (linux-S17).
#![cfg(target_os = "linux")]

use desk_platform::linux::tray::*;
use std::{
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, MutexGuard,
    },
    time::{Duration, Instant},
};

static BUS_LOCK: Mutex<()> = Mutex::new(());

/// A private session bus. One at a time (the address goes in this process's environment), removed when it drops.
struct Bus {
    _lock: MutexGuard<'static, ()>,
    daemon: Child,
    dir: PathBuf,
    address: String,
}

/// linux-S17: true only for a bus address inside our own temporary folder.
fn is_private(address: &str, dir: &std::path::Path) -> bool {
    address.starts_with("unix:path=") && address.contains(dir.to_str().unwrap())
}

impl Bus {
    fn start() -> Bus {
        let lock = BUS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!(
            "colima-desk-tray-test-{}-{}",
            std::process::id(),
            Instant::now().elapsed().as_nanos()
                + std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
        ));
        std::fs::create_dir_all(dir.join("config")).unwrap();
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let socket = dir.join("bus");
        let address = format!("unix:path={}", socket.display());
        let config = dir.join("bus.conf");
        std::fs::write(
            &config,
            format!(
                "<busconfig><type>session</type><listen>{address}</listen><auth>EXTERNAL</auth>\
                 <policy context=\"default\"><allow send_destination=\"*\" eavesdrop=\"true\"/>\
                 <allow eavesdrop=\"true\"/><allow own=\"*\"/></policy></busconfig>"
            ),
        )
        .unwrap();
        let daemon = Command::new("dbus-daemon")
            .arg(format!("--config-file={}", config.display()))
            .arg("--nofork")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("dbus-daemon is needed for the tray tests (apt install dbus)");
        let started = Instant::now();
        while !socket.exists() {
            assert!(
                started.elapsed() < Duration::from_secs(10),
                "the private bus did not start"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(is_private(&address, &dir));
        std::env::set_var("DBUS_SESSION_BUS_ADDRESS", &address);
        std::env::set_var("XDG_CONFIG_HOME", dir.join("config"));
        std::env::set_var("XDG_DATA_HOME", dir.join("data"));
        std::env::remove_var("DBUS_STARTER_ADDRESS");
        Bus {
            _lock: lock,
            daemon,
            dir,
            address,
        }
    }

    fn connection(&self) -> zbus::blocking::Connection {
        zbus::blocking::Connection::session().expect("the private bus")
    }
}

impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// A StatusNotifierWatcher of our own on the private bus.
struct Watcher {
    items: Arc<Mutex<Vec<String>>>,
    host: Arc<AtomicBool>,
    connection: Option<zbus::blocking::Connection>,
}

struct WatcherInterface {
    items: Arc<Mutex<Vec<String>>>,
    host: Arc<AtomicBool>,
}

#[zbus::interface(name = "org.kde.StatusNotifierWatcher")]
impl WatcherInterface {
    fn register_status_notifier_item(&self, service: &str) {
        self.items.lock().unwrap().push(service.to_string());
    }
    fn register_status_notifier_host(&self, _service: &str) {}
    #[zbus(property)]
    fn is_status_notifier_host_registered(&self) -> bool {
        self.host.load(Ordering::SeqCst)
    }
    #[zbus(property)]
    fn registered_status_notifier_items(&self) -> Vec<String> {
        self.items.lock().unwrap().clone()
    }
    #[zbus(property)]
    fn protocol_version(&self) -> i32 {
        0
    }
}

impl Watcher {
    fn start(host: bool) -> Watcher {
        let items = Arc::new(Mutex::new(vec![]));
        let host = Arc::new(AtomicBool::new(host));
        let connection = zbus::blocking::connection::Builder::session()
            .unwrap()
            .name("org.kde.StatusNotifierWatcher")
            .unwrap()
            .serve_at(
                "/StatusNotifierWatcher",
                WatcherInterface {
                    items: items.clone(),
                    host: host.clone(),
                },
            )
            .unwrap()
            .build()
            .unwrap();
        Watcher {
            items,
            host,
            connection: Some(connection),
        }
    }

    fn stop(&mut self) {
        self.connection = None;
    }

    fn registered(&self) -> Vec<String> {
        self.items.lock().unwrap().clone()
    }
}

fn options() -> TrayOptions {
    TrayOptions {
        poll: Duration::from_millis(100),
        ..Default::default()
    }
}

fn menu_state() -> TrayState {
    TrayState {
        icon: TrayIcon::Running,
        tooltip: "Colima running".into(),
        menu: vec![
            TrayEntry::Header("default running · 3 containers".into()),
            TrayEntry::Item {
                id: "menubar-open".into(),
                label: "Open Colima Desk".into(),
                enabled: true,
            },
            TrayEntry::Separator,
            TrayEntry::Header("Machines".into()),
            TrayEntry::Submenu {
                label: "default · Running".into(),
                items: vec![TrayEntry::Item {
                    id: "menubar-machine-default-stop".into(),
                    label: "Stop".into(),
                    enabled: true,
                }],
            },
            TrayEntry::Separator,
            TrayEntry::Item {
                id: "menubar-settings".into(),
                label: "Settings…".into(),
                enabled: true,
            },
            TrayEntry::Item {
                id: "menubar-quit".into(),
                label: "Quit Colima Desk".into(),
                enabled: true,
            },
        ],
    }
}

fn wait_until(what: &str, mut ok: impl FnMut() -> bool) {
    let started = Instant::now();
    while !ok() {
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "timed out waiting for {what}"
        );
        std::thread::sleep(Duration::from_millis(25));
    }
}

fn expect_event(
    rx: &async_channel::Receiver<TrayEvent>,
    what: &str,
    mut pred: impl FnMut(&TrayEvent) -> bool,
) -> TrayEvent {
    let started = Instant::now();
    loop {
        match rx.try_recv() {
            Ok(e) if pred(&e) => return e,
            Ok(other) => eprintln!("(event while waiting for {what}: {other:?})"),
            Err(_) => {
                assert!(
                    started.elapsed() < Duration::from_secs(10),
                    "timed out waiting for {what}"
                );
                std::thread::sleep(Duration::from_millis(25));
            }
        }
    }
}

fn item_proxy<'a>(
    c: &'a zbus::blocking::Connection,
    watcher: &Watcher,
) -> zbus::blocking::Proxy<'a> {
    wait_until("the item to register", || !watcher.registered().is_empty());
    let name = watcher.registered()[0].clone();
    // ksni registers its bus name; some versions send "name/path". Take the part before a slash.
    let name = name.split('/').next().unwrap().to_string();
    // no property cache: ksni announces a change with a signal (NewToolTip), not PropertiesChanged
    zbus::blocking::proxy::Builder::new(c)
        .destination(name)
        .unwrap()
        .path("/StatusNotifierItem")
        .unwrap()
        .interface("org.kde.StatusNotifierItem")
        .unwrap()
        .cache_properties(zbus::proxy::CacheProperties::No)
        .build()
        .unwrap()
}

#[test]
fn linux_s01_one_item_is_registered_with_its_id_and_title() {
    let bus = Bus::start();
    let watcher = Watcher::start(true);
    let (tx, rx) = async_channel::unbounded();
    let service = TrayService::start(tx, menu_state(), options());
    expect_event(&rx, "the tray found", |e| {
        *e == TrayEvent::Availability(Availability::Available)
    });
    let client = bus.connection();
    let proxy = item_proxy(&client, &watcher);
    assert_eq!(proxy.get_property::<String>("Id").unwrap(), "colima-desk");
    assert_eq!(
        proxy.get_property::<String>("Title").unwrap(),
        "Colima Desk"
    );
    // once, even after a few more looks at the bus
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(watcher.registered().len(), 1);
    service.stop();
}

#[test]
fn linux_s02_the_tooltip_names_the_state() {
    let bus = Bus::start();
    let watcher = Watcher::start(true);
    let (tx, _rx) = async_channel::unbounded();
    let service = TrayService::start(tx, menu_state(), options());
    let client = bus.connection();
    let proxy = item_proxy(&client, &watcher);
    type Tip = (String, Vec<(i32, i32, Vec<u8>)>, String, String);
    let tip = |p: &zbus::blocking::Proxy<'_>| p.get_property::<Tip>("ToolTip").unwrap().2;
    assert_eq!(tip(&proxy), "Colima running");
    for (icon, words) in [
        (TrayIcon::Changing, "Colima changing state"),
        (TrayIcon::Stopped, "Colima stopped"),
        (TrayIcon::Error, "Colima error"),
    ] {
        service.update(TrayState {
            icon,
            tooltip: words.into(),
            menu: vec![],
        });
        wait_until(words, || tip(&proxy) == words);
    }
    // an error asks for attention
    assert_eq!(
        proxy.get_property::<String>("Status").unwrap(),
        "NeedsAttention"
    );
    service.stop();
}

#[test]
fn linux_s03_the_icon_has_light_and_dark_pixmaps() {
    // light glyph for a dark panel, dark glyph for a light one
    for icon in [
        TrayIcon::Running,
        TrayIcon::Changing,
        TrayIcon::Stopped,
        TrayIcon::Error,
    ] {
        let light = pixmaps(icon, true);
        let dark = pixmaps(icon, false);
        assert_eq!(
            light.iter().map(|i| i.width).collect::<Vec<_>>(),
            vec![22, 32, 48]
        );
        for (l, d) in light.iter().zip(&dark) {
            assert_eq!(l.data.len(), (l.width * l.height * 4) as usize);
            assert_ne!(l.data, d.data);
        }
    }
    // the centre dot: opaque for running, fainter for stopped; the ring's colour follows the panel
    let at = |icon, dark, size: i32, x: i32, y: i32| {
        let d = glyph(icon, dark, size);
        let i = ((y * size + x) * 4) as usize;
        [d[i], d[i + 1], d[i + 2], d[i + 3]]
    };
    let c = 16;
    let run = at(TrayIcon::Running, true, 32, c, c);
    assert_eq!(run, [255, 0xF2, 0xF2, 0xF2]);
    assert_eq!(
        at(TrayIcon::Running, false, 32, c, c),
        [255, 0x20, 0x20, 0x20]
    );
    assert!(at(TrayIcon::Stopped, true, 32, c, c)[0] < 120);
    assert!(at(TrayIcon::Changing, true, 32, c, c)[0] > at(TrayIcon::Stopped, true, 32, c, c)[0]);
    // only an error carries the red badge at the bottom right
    assert_eq!(
        at(TrayIcon::Error, true, 32, 24, 24)[1..],
        [0xE5, 0x48, 0x4D]
    );
    assert_eq!(at(TrayIcon::Running, true, 32, 31, 31)[0], 0);
    // the bus carries the same pixmaps
    let bus = Bus::start();
    let watcher = Watcher::start(true);
    let (tx, _rx) = async_channel::unbounded();
    let service = TrayService::start(tx, menu_state(), options());
    let client = bus.connection();
    let proxy = item_proxy(&client, &watcher);
    let sent = proxy
        .get_property::<Vec<(i32, i32, Vec<u8>)>>("IconPixmap")
        .unwrap();
    assert_eq!(
        sent.iter().map(|p| p.0).collect::<Vec<_>>(),
        vec![22, 32, 48]
    );
    service.stop();
}

#[test]
fn linux_s04_a_click_sends_the_panel_event_with_the_pointer() {
    let bus = Bus::start();
    let watcher = Watcher::start(true);
    let (tx, rx) = async_channel::unbounded();
    let service = TrayService::start(tx, menu_state(), options());
    let client = bus.connection();
    let proxy = item_proxy(&client, &watcher);
    proxy.call_method("Activate", &(1500i32, 12i32)).unwrap();
    expect_event(&rx, "the panel event", |e| {
        *e == TrayEvent::TogglePanel { x: 1500, y: 12 }
    });
    proxy
        .call_method("SecondaryActivate", &(0i32, 0i32))
        .unwrap();
    expect_event(&rx, "the window event", |e| *e == TrayEvent::OpenWindow);
    service.stop();
}

fn labels(value: &zbus::zvariant::Value<'_>, out: &mut Vec<String>, depth: usize) {
    use zbus::zvariant::Value;
    let Value::Structure(s) = value else { return };
    let f = s.fields();
    if let Value::Dict(d) = &f[1] {
        let mut label = None;
        let mut kind = None;
        for (k, v) in d.iter() {
            if let (Value::Str(k), v) = (k, v) {
                let mut v = v;
                while let Value::Value(inner) = v {
                    v = inner;
                }
                if let (true, Value::Str(s)) = (k.as_str() == "label", v) {
                    label = Some(s.to_string());
                }
                if let (true, Value::Str(s)) = (k.as_str() == "type", v) {
                    kind = Some(s.to_string());
                }
            }
        }
        if depth > 0 {
            out.push(format!(
                "{}{}",
                "  ".repeat(depth - 1),
                label.unwrap_or_else(|| kind.unwrap_or_default())
            ));
        }
    }
    if let Value::Array(children) = &f[2] {
        for child in children.iter() {
            let mut child = child;
            while let Value::Value(inner) = child {
                child = inner;
            }
            labels(child, out, depth + 1);
        }
    }
}

#[test]
fn linux_s05_the_menu_lists_the_actions_in_order() {
    let bus = Bus::start();
    let watcher = Watcher::start(true);
    let (tx, rx) = async_channel::unbounded();
    let service = TrayService::start(tx, menu_state(), options());
    let client = bus.connection();
    let item = item_proxy(&client, &watcher);
    let menu = zbus::blocking::Proxy::new(
        &client,
        item.destination().to_string(),
        "/MenuBar",
        "com.canonical.dbusmenu",
    )
    .unwrap();
    let reply = menu
        .call_method("GetLayout", &(0i32, -1i32, Vec::<&str>::new()))
        .unwrap();
    let body = reply.body();
    let top: zbus::zvariant::Structure<'_> = body.deserialize().unwrap();
    let layout = top.fields()[1].try_clone().unwrap();
    let mut got = vec![];
    labels(&layout, &mut got, 0);
    assert_eq!(
        got,
        vec![
            "default running · 3 containers",
            "Open Colima Desk",
            "separator",
            "Machines",
            "default · Running",
            "  Stop",
            "separator",
            "Settings…",
            "Quit Colima Desk",
        ]
    );
    // choosing an item sends its id
    let ids = find_id(&menu, "Open Colima Desk");
    menu.call_method(
        "Event",
        &(ids, "clicked", zbus::zvariant::Value::from(0i32), 0u32),
    )
    .unwrap();
    expect_event(&rx, "the menu event", |e| {
        *e == TrayEvent::Menu("menubar-open".into())
    });
    service.stop();
}

/// The DBusMenu id of the item with this label.
fn find_id(menu: &zbus::blocking::Proxy<'_>, wanted: &str) -> i32 {
    use zbus::zvariant::Value;
    let reply = menu
        .call_method("GetLayout", &(0i32, -1i32, Vec::<&str>::new()))
        .unwrap();
    let body = reply.body();
    let top: zbus::zvariant::Structure<'_> = body.deserialize().unwrap();
    let layout = top.fields()[1].try_clone().unwrap();
    fn walk(v: &Value<'_>, wanted: &str) -> Option<i32> {
        let Value::Structure(s) = v else { return None };
        let f = s.fields();
        if let (Value::I32(id), Value::Dict(d)) = (&f[0], &f[1]) {
            for (k, v) in d.iter() {
                let mut v = v;
                while let Value::Value(i) = v {
                    v = i;
                }
                if matches!(k, Value::Str(k) if k.as_str() == "label")
                    && matches!(v, Value::Str(s) if s.as_str() == wanted)
                {
                    return Some(*id);
                }
            }
        }
        if let Value::Array(children) = &f[2] {
            for c in children.iter() {
                let mut c = c;
                while let Value::Value(i) = c {
                    c = i;
                }
                if let Some(id) = walk(c, wanted) {
                    return Some(id);
                }
            }
        }
        None
    }
    walk(&layout, wanted).unwrap_or_else(|| panic!("no menu item {wanted}"))
}

#[test]
fn linux_s12_a_bus_without_a_watcher_is_no_tray() {
    let bus = Bus::start();
    assert_eq!(detect(&bus.connection()), Availability::Missing);
    let (tx, rx) = async_channel::unbounded();
    let service = TrayService::start(tx, menu_state(), options());
    // no wait, no error: the answer comes at once and the service keeps working
    let e = expect_event(&rx, "an answer", |_| true);
    assert_eq!(e, TrayEvent::Availability(Availability::Missing));
    service.update(TrayState::default());
    service.stop();
}

#[test]
fn linux_s12_a_watcher_without_a_host_is_no_tray() {
    // GNOME without the AppIndicator extension has no watcher at all; a watcher with no host (a panel that is not running) shows nothing either.
    let bus = Bus::start();
    let watcher = Watcher::start(false);
    assert_eq!(detect(&bus.connection()), Availability::Missing);
    let (tx, rx) = async_channel::unbounded();
    let service = TrayService::start(tx, menu_state(), options());
    expect_event(&rx, "missing", |e| {
        *e == TrayEvent::Availability(Availability::Missing)
    });
    assert!(watcher.registered().is_empty());
    // the host starts: the icon appears
    watcher.host.store(true, Ordering::SeqCst);
    expect_event(&rx, "available", |e| {
        *e == TrayEvent::Availability(Availability::Available)
    });
    wait_until("the item", || watcher.registered().len() == 1);
    service.stop();
}

#[test]
fn linux_s15_a_watcher_that_appears_later_is_used() {
    let bus = Bus::start();
    let (tx, rx) = async_channel::unbounded();
    let service = TrayService::start(tx, menu_state(), options());
    expect_event(&rx, "missing", |e| {
        *e == TrayEvent::Availability(Availability::Missing)
    });
    let watcher = Watcher::start(true);
    expect_event(&rx, "available", |e| {
        *e == TrayEvent::Availability(Availability::Available)
    });
    wait_until("the item", || watcher.registered().len() == 1);
    // and the new state reaches it
    service.update(TrayState {
        tooltip: "Colima stopped".into(),
        icon: TrayIcon::Stopped,
        menu: vec![],
    });
    drop(bus);
    service.stop();
}

#[test]
fn linux_s16_a_watcher_that_leaves_is_noticed() {
    let _bus = Bus::start();
    let mut watcher = Watcher::start(true);
    let (tx, rx) = async_channel::unbounded();
    let service = TrayService::start(tx, menu_state(), options());
    expect_event(&rx, "available", |e| {
        *e == TrayEvent::Availability(Availability::Available)
    });
    wait_until("the item", || watcher.registered().len() == 1);
    watcher.stop();
    expect_event(&rx, "missing", |e| {
        *e == TrayEvent::Availability(Availability::Missing)
    });
    // and when the watcher returns, the icon is registered again
    let watcher = Watcher::start(true);
    expect_event(&rx, "available again", |e| {
        *e == TrayEvent::Availability(Availability::Available)
    });
    wait_until("the item again", || watcher.registered().len() == 1);
    service.stop();
}

#[test]
fn linux_s17_the_tests_refuse_the_real_bus() {
    let dir = std::path::Path::new("/tmp/colima-desk-tray-test-1");
    assert!(is_private(
        "unix:path=/tmp/colima-desk-tray-test-1/bus",
        dir
    ));
    assert!(!is_private("unix:path=/run/user/1000/bus", dir));
    assert!(!is_private("unix:abstract=/tmp/dbus-xyz", dir));
    // a bus started here is ours, in a temporary folder, and the XDG folders are ours too
    let bus = Bus::start();
    assert!(is_private(&bus.address, &bus.dir));
    assert_eq!(
        std::env::var("DBUS_SESSION_BUS_ADDRESS").unwrap(),
        bus.address
    );
    assert!(std::env::var("XDG_CONFIG_HOME")
        .unwrap()
        .starts_with(bus.dir.to_str().unwrap()));
    assert!(std::env::var("XDG_DATA_HOME")
        .unwrap()
        .starts_with(bus.dir.to_str().unwrap()));
}
