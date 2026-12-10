// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! Opening links and files with a stand-in `xdg-open` and a mock OpenURI portal (cases linux-S05..S08). No browser starts.
#![cfg(target_os = "linux")]
mod support;

use desk_platform::linux::open::{OpenError, Opener};
use std::os::unix::fs::PermissionsExt;
use std::sync::{Arc, Mutex};
use support::{PrivateBus, TempDir};

/// A script that appends its arguments to `log` and exits with `code`.
fn fake_xdg_open(dir: &TempDir, code: i32) -> (Opener, std::path::PathBuf) {
    let log = dir.path().join("log");
    let script = dir.path().join("xdg-open");
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\nfor a in \"$@\"; do echo \"$a\" >> '{}'; done\nexit {code}\n",
            log.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    (Opener::Program(script.display().to_string()), log)
}

#[test]
fn case_linux_s05_a_link_goes_to_xdg_open_as_one_argument() {
    let dir = TempDir::new("open");
    let (o, log) = fake_xdg_open(&dir, 0);
    o.open_url("https://github.com/abiosoft/colima?a=1&b=$(touch${IFS}pwned);`id`")
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(&log).unwrap(),
        "https://github.com/abiosoft/colima?a=1&b=$(touch${IFS}pwned);`id`\n"
    );
    assert!(
        !std::path::Path::new("pwned").exists(),
        "no shell ran the target"
    );
}

#[test]
fn case_linux_s06_only_web_links_and_real_paths_are_opened() {
    let dir = TempDir::new("open-refuse");
    let (o, log) = fake_xdg_open(&dir, 0);
    for bad in [
        "javascript:alert(1)",
        "file:///etc/passwd",
        "-h",
        "ftp://x/y",
        "https://a b/c",
    ] {
        assert!(
            matches!(o.open_url(bad), Err(OpenError::NotALink(_))),
            "{bad}"
        );
    }
    assert!(matches!(
        o.open_path(std::path::Path::new("relative/x")),
        Err(OpenError::NoSuchPath(_))
    ));
    assert!(matches!(
        o.open_path(&dir.path().join("missing")),
        Err(OpenError::NoSuchPath(_))
    ));
    assert!(!log.exists(), "nothing reached xdg-open");
    o.open_path(dir.path()).unwrap();
    assert_eq!(
        std::fs::read_to_string(&log).unwrap().trim(),
        dir.path().display().to_string()
    );
}

#[test]
fn case_linux_s07_a_missing_or_failing_xdg_open_is_a_plain_error() {
    let dir = TempDir::new("open-fail");
    let (o, _) = fake_xdg_open(&dir, 3);
    let e = o.open_url("https://example.com").unwrap_err();
    assert!(e.to_string().starts_with("Could not open it: "), "{e}");
    let none = Opener::Program(dir.path().join("nope").display().to_string());
    assert_eq!(
        none.open_url("https://example.com"),
        Err(OpenError::NoXdgOpen)
    );
}

struct Portal(Arc<Mutex<Vec<String>>>);

#[zbus::interface(name = "org.freedesktop.portal.OpenURI")]
impl Portal {
    #[zbus(name = "OpenURI")]
    fn open_uri(
        &self,
        _parent: String,
        uri: String,
        _options: std::collections::HashMap<String, zbus::zvariant::OwnedValue>,
    ) -> zbus::zvariant::OwnedObjectPath {
        self.0.lock().unwrap().push(uri);
        zbus::zvariant::OwnedObjectPath::try_from("/org/freedesktop/portal/desktop/request/2")
            .unwrap()
    }
}

#[test]
fn case_linux_s08_in_a_sandbox_the_openuri_portal_gets_the_link_and_a_file_uri() {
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
    let o = Opener::Portal {
        address: Some(bus.address.clone()),
    };
    o.open_url("https://example.com/a").unwrap();
    let dir = TempDir::new("open portal dir");
    o.open_path(dir.path()).unwrap();
    let seen = seen.lock().unwrap();
    assert_eq!(seen[0], "https://example.com/a");
    assert!(
        seen[1].starts_with("file:///tmp/colima-desk-test-open%20portal%20dir-"),
        "{}",
        seen[1]
    );
}
