// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! Notifications against a mock `org.freedesktop.Notifications` on a private bus (cases linux-S09..S13).
#![cfg(target_os = "linux")]
mod support;

use desk_platform::linux::notify::{Delivery, Held, Notification, Notifier, Reply};
use futures_lite::future::block_on;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use support::PrivateBus;

#[derive(Default)]
struct Seen {
    calls: Vec<(String, String, Vec<String>, u8)>,
}

struct Mock {
    seen: Arc<Mutex<Seen>>,
    caps: Vec<String>,
    inhibited: bool,
}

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
        hints: std::collections::HashMap<String, zbus::zvariant::OwnedValue>,
        _timeout: i32,
    ) -> u32 {
        let urgency = hints
            .get("urgency")
            .and_then(|v| u8::try_from(v.try_clone().ok()?).ok())
            .unwrap_or(99);
        self.seen
            .lock()
            .unwrap()
            .calls
            .push((summary, body, actions, urgency));
        7
    }
    fn get_capabilities(&self) -> Vec<String> {
        self.caps.clone()
    }
    #[zbus(property)]
    fn inhibited(&self) -> bool {
        self.inhibited
    }
}

fn serve(bus: &PrivateBus, caps: &[&str], inhibited: bool) -> (zbus::Connection, Arc<Mutex<Seen>>) {
    let seen = Arc::new(Mutex::new(Seen::default()));
    let mock = Mock {
        seen: seen.clone(),
        caps: caps.iter().map(|s| s.to_string()).collect(),
        inhibited,
    };
    let conn = block_on(async {
        zbus::connection::Builder::address(bus.address.as_str())
            .unwrap()
            .name("org.freedesktop.Notifications")
            .unwrap()
            .serve_at("/org/freedesktop/Notifications", mock)
            .unwrap()
            .build()
            .await
            .unwrap()
    });
    (conn, seen)
}

fn emit(
    conn: &zbus::Connection,
    signal: &str,
    body: &(u32, impl serde::Serialize + zbus::zvariant::Type),
) {
    block_on(conn.emit_signal(
        None::<&str>,
        "/org/freedesktop/Notifications",
        "org.freedesktop.Notifications",
        signal,
        body,
    ))
    .unwrap();
}

#[test]
fn case_linux_s09_a_notification_with_a_button_reaches_the_server_and_the_press_comes_back() {
    let bus = PrivateBus::start();
    let (conn, seen) = serve(&bus, &["actions", "body"], false);
    let notifier = Notifier::on_bus(bus.address.clone());
    let n = Notification::new("Machine default stopped", "It ran for 2 hours.")
        .action("open-machines", "Open Machines");
    let clicker = std::thread::spawn({
        let seen = seen.clone();
        move || {
            while seen.lock().unwrap().calls.is_empty() {
                std::thread::sleep(Duration::from_millis(20));
            }
            emit(&conn, "ActionInvoked", &(7u32, "open-machines".to_string()));
            conn
        }
    });
    let (delivery, reply) = notifier.send_and_wait(&n, Duration::from_secs(10)).unwrap();
    let _conn = clicker.join().unwrap();
    assert_eq!(delivery, Delivery::Sent(7));
    assert_eq!(reply, Reply::Action("open-machines".into()));
    let calls = seen.lock().unwrap();
    assert_eq!(calls.calls[0].0, "Machine default stopped");
    assert_eq!(calls.calls[0].2, vec!["open-machines", "Open Machines"]);
    assert_eq!(calls.calls[0].3, 1, "normal urgency");
}

#[test]
fn case_linux_s10_a_server_without_actions_gets_a_plain_notification() {
    let bus = PrivateBus::start();
    let (_conn, seen) = serve(&bus, &["body"], false);
    let notifier = Notifier::on_bus(bus.address.clone());
    let n = Notification::new("Done", "ok").action("open", "Open");
    assert_eq!(notifier.send(&n).unwrap(), Delivery::Sent(7));
    assert!(seen.lock().unwrap().calls[0].2.is_empty());
}

#[test]
fn case_linux_s11_dismissing_is_reported_and_silence_times_out() {
    let bus = PrivateBus::start();
    let (conn, seen) = serve(&bus, &["actions"], false);
    let notifier = Notifier::on_bus(bus.address.clone());
    let n = Notification::new("Hi", "there");
    let closer = std::thread::spawn({
        let seen = seen.clone();
        move || {
            while seen.lock().unwrap().calls.is_empty() {
                std::thread::sleep(Duration::from_millis(20));
            }
            emit(&conn, "NotificationClosed", &(7u32, 2u32));
            conn
        }
    });
    let (_, reply) = notifier.send_and_wait(&n, Duration::from_secs(10)).unwrap();
    let _conn = closer.join().unwrap();
    assert_eq!(reply, Reply::Closed(2));
    let (_, reply) = notifier
        .send_and_wait(&n, Duration::from_millis(200))
        .unwrap();
    assert_eq!(reply, Reply::TimedOut);
}

#[test]
fn case_linux_s12_do_not_disturb_holds_a_notification_back_from_the_app_and_from_the_desktop() {
    let bus = PrivateBus::start();
    let (_conn, seen) = serve(&bus, &["actions"], false);
    let notifier = Notifier::on_bus(bus.address.clone());
    notifier.set_do_not_disturb(true);
    assert_eq!(
        notifier.send(&Notification::new("x", "y")).unwrap(),
        Delivery::Suppressed(Held::AppDoNotDisturb)
    );
    assert!(seen.lock().unwrap().calls.is_empty());

    let bus2 = PrivateBus::start();
    let (_conn2, seen2) = serve(&bus2, &["actions"], true);
    let n2 = Notifier::on_bus(bus2.address.clone());
    assert_eq!(
        n2.send(&Notification::new("x", "y")).unwrap(),
        Delivery::Suppressed(Held::DesktopDoNotDisturb)
    );
    assert!(seen2.lock().unwrap().calls.is_empty());
}

#[test]
fn case_linux_s13_no_notification_service_is_a_plain_error() {
    let bus = PrivateBus::start();
    let notifier = Notifier::on_bus(bus.address.clone());
    let e = notifier.send(&Notification::new("x", "y")).unwrap_err();
    assert!(
        e.to_string()
            .starts_with("No notification service is running"),
        "{e}"
    );
}
