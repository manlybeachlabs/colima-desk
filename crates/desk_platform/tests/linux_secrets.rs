// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Secret Service store against a real GNOME Keyring on a private bus (cases linux-S14, S15). One test body, because the bus address
//! is the process environment variable `oo7` reads.
#![cfg(target_os = "linux")]
mod support;

use desk_platform::linux::secrets::SecretServiceStore;
use desk_platform::secrets::{connection_secret_key, SecretError, SecretStore};

#[test]
fn case_linux_s14_s15_secrets_round_trip_through_the_keyring_and_fail_plainly_without_one() {
    // S15 first: a bus with no Secret Service at all is a plain error, and nothing is stored anywhere else.
    let empty = support::PrivateBus::start();
    std::env::set_var("DBUS_SESSION_BUS_ADDRESS", &empty.address);
    let store = SecretServiceStore::new();
    for result in [
        store.get("colima-desk/docker/x").map(|_| ()),
        store.set("colima-desk/docker/x", "s").map(|_| ()),
        store.delete("colima-desk/docker/x"),
    ] {
        match result {
            Err(SecretError::Unavailable(m)) => assert!(m.contains("no keyring answered"), "{m}"),
            other => panic!("expected Unavailable, got {other:?}"),
        }
    }
    drop(empty);

    let Some(keyring) = support::Keyring::start() else {
        panic!("gnome-keyring-daemon is not installed: the Secret Service cases cannot run (apt install gnome-keyring)");
    };
    std::env::set_var("DBUS_SESSION_BUS_ADDRESS", &keyring.bus.address);
    let key = connection_secret_key("docker/tcp://build-1:2376", "tls-key-passphrase");

    // S14 save, read back, replace, read back.
    assert_eq!(store.get(&key).unwrap(), None);
    store.set(&key, "hunter2 with spaces and é").unwrap();
    assert_eq!(
        store.get(&key).unwrap().as_deref(),
        Some("hunter2 with spaces and é")
    );
    store.set(&key, "second").unwrap();
    assert_eq!(store.get(&key).unwrap().as_deref(), Some("second"));

    // S14 another key is another secret; deleting one leaves the other; deleting what is not there is not an error.
    let other = connection_secret_key("docker", "token");
    store.set(&other, "t").unwrap();
    store.delete(&key).unwrap();
    assert_eq!(store.get(&key).unwrap(), None);
    assert_eq!(store.get(&other).unwrap().as_deref(), Some("t"));
    store.delete(&key).unwrap();

    // S14 a new store value (a restart of the app) reads what an earlier one wrote.
    assert_eq!(
        SecretServiceStore::new().get(&other).unwrap().as_deref(),
        Some("t")
    );
}
