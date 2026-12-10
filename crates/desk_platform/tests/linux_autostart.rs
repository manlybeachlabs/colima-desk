// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! Start at login against a temporary config folder and a mock Background portal (cases linux-S01..S04). The person's own
//! `~/.config/autostart` is never named.
#![cfg(target_os = "linux")]
mod support;

use desk_platform::linux::autostart::{Autostart, Way, DESKTOP_FILE};
use std::sync::{Arc, Mutex};
use support::{PrivateBus, TempDir};

fn command() -> Vec<String> {
    vec!["/opt/Colima Desk/colima-desk".into(), "--background".into()]
}

fn file_way(dir: &TempDir) -> Autostart {
    Autostart::with_way(
        Way::File {
            config_home: dir.path().to_path_buf(),
        },
        command(),
    )
}

#[test]
fn case_linux_s01_turning_it_on_writes_the_autostart_entry_and_off_removes_it() {
    let dir = TempDir::new("autostart");
    let a = file_way(&dir);
    let path = dir.path().join("autostart").join(DESKTOP_FILE);
    assert_eq!(a.path().as_deref(), Some(path.as_path()));
    assert_eq!(a.is_enabled(), Some(false));

    a.set_enabled(true).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.starts_with("[Desktop Entry]\n"), "{text}");
    assert!(
        text.contains("Exec=\"/opt/Colima Desk/colima-desk\" --background\n"),
        "{text}"
    );
    assert!(text.contains("Type=Application") && text.contains("Name=Colima Desk"));
    assert_eq!(a.is_enabled(), Some(true));
    // On again changes nothing; no temporary file is left behind.
    a.set_enabled(true).unwrap();
    let names: Vec<_> = std::fs::read_dir(dir.path().join("autostart"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert_eq!(names, vec![std::ffi::OsString::from(DESKTOP_FILE)]);

    a.set_enabled(false).unwrap();
    assert!(!path.exists());
    assert_eq!(a.is_enabled(), Some(false));
    a.set_enabled(false).unwrap(); // already off is not an error
}

#[test]
fn case_linux_s02_an_entry_the_desktop_turned_off_counts_as_off() {
    let dir = TempDir::new("autostart-off");
    let a = file_way(&dir);
    a.set_enabled(true).unwrap();
    let path = a.path().unwrap();
    let text = std::fs::read_to_string(&path).unwrap().replace(
        "X-GNOME-Autostart-enabled=true",
        "X-GNOME-Autostart-enabled=false",
    );
    std::fs::write(&path, text).unwrap();
    assert_eq!(a.is_enabled(), Some(false));
    // Turning it on again rewrites the entry as enabled.
    a.set_enabled(true).unwrap();
    assert_eq!(a.is_enabled(), Some(true));
}

#[test]
fn case_linux_s03_a_folder_that_cannot_be_written_is_a_plain_error() {
    let dir = TempDir::new("autostart-ro");
    // `autostart` is a file, so the folder cannot be made.
    std::fs::write(dir.path().join("autostart"), "x").unwrap();
    let e = file_way(&dir).set_enabled(true).unwrap_err();
    assert!(
        e.to_string().starts_with("Could not change Start at login"),
        "{e}"
    );
}

type Seen = Arc<Mutex<Vec<(bool, Vec<String>)>>>;
struct Portal(Seen);

#[zbus::interface(name = "org.freedesktop.portal.Background")]
impl Portal {
    fn request_background(
        &self,
        _parent: String,
        options: std::collections::HashMap<String, zbus::zvariant::OwnedValue>,
    ) -> zbus::zvariant::OwnedObjectPath {
        let autostart = options
            .get("autostart")
            .and_then(|v| bool::try_from(v.try_clone().ok()?).ok())
            .unwrap();
        let cmd = options
            .get("commandline")
            .and_then(|v| <Vec<String>>::try_from(v.try_clone().ok()?).ok())
            .unwrap_or_default();
        self.0.lock().unwrap().push((autostart, cmd));
        zbus::zvariant::OwnedObjectPath::try_from("/org/freedesktop/portal/desktop/request/1")
            .unwrap()
    }
}

#[test]
fn case_linux_s04_in_a_sandbox_the_background_portal_is_asked() {
    let bus = PrivateBus::start();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let _conn = futures_lite::future::block_on(async {
        zbus::connection::Builder::address(bus.address.as_str())
            .unwrap()
            .name("org.freedesktop.portal.Desktop")
            .unwrap()
            .serve_at("/org/freedesktop/portal/desktop", Portal(seen.clone()))
            .unwrap()
            .build()
            .await
            .unwrap()
    });
    let a = Autostart::with_way(
        Way::Portal {
            address: Some(bus.address.clone()),
        },
        command(),
    );
    assert_eq!(a.path(), None);
    assert_eq!(a.is_enabled(), None);
    a.set_enabled(true).unwrap();
    a.set_enabled(false).unwrap();
    let seen = seen.lock().unwrap();
    assert_eq!(seen[0], (true, command()));
    assert!(!seen[1].0);

    // No portal on the bus is a plain error.
    let empty = PrivateBus::start();
    let none = Autostart::with_way(
        Way::Portal {
            address: Some(empty.address.clone()),
        },
        command(),
    );
    let e = none.set_enabled(true).unwrap_err();
    assert!(
        e.to_string()
            .starts_with("Could not change Start at login through the desktop portal"),
        "{e}"
    );
}
