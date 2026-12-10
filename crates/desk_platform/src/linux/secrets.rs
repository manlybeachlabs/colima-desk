// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! linux::secrets: [`SecretStore`](crate::secrets::SecretStore) over the freedesktop Secret Service (the protocol libsecret speaks,
//! served by GNOME Keyring, KWallet and KeePassXC), through the pure-Rust `oo7` client: no C library, no `libsecret` at build time.
//!
//! One secret is one item with the attributes `application=colima-desk` and `key=<key>` (the key is
//! `colima-desk/<target id>/<name>`, see `connection_secret_key`). When no Secret Service answers, every call fails with
//! [`SecretError::Unavailable`] and a sentence that says what to do; nothing falls back to a file.

use crate::secrets::{SecretError, SecretStore};
use oo7::{Error, Keyring};
use std::collections::HashMap;

/// The attribute value every item of the app carries, so other programs' items are never touched.
pub const APPLICATION: &str = "colima-desk";

/// The Secret Service store. It holds no connection: each call connects, so a keyring started later is found, and a keyring that
/// stops is reported on the next call.
#[derive(Clone, Copy, Debug, Default)]
pub struct SecretServiceStore;

impl SecretServiceStore {
    pub fn new() -> Self {
        Self
    }
}

fn attributes(key: &str) -> HashMap<&str, &str> {
    HashMap::from([("application", APPLICATION), ("key", key)])
}

/// A short account of a failure, in words a person can act on (no error codes).
fn describe(error: &Error) -> SecretError {
    use oo7::dbus::Error as D;
    match error {
        Error::DBus(D::Dismissed) => SecretError::Denied("the unlock prompt was dismissed".into()),
        Error::DBus(D::ZBus(_)) => no_keyring(error),
        Error::DBus(D::Service(_)) if error.to_string().contains("not provided by any") => no_keyring(error),
        Error::DBus(D::NotFound(_)) => SecretError::Unavailable(
            "the keyring has no default collection; open Passwords and Keys (Seahorse) and create one".into(),
        ),
        other => SecretError::Unavailable(other.to_string()),
    }
}

fn no_keyring(e: &Error) -> SecretError {
    SecretError::Unavailable(format!(
        "no keyring answered; start GNOME Keyring, KWallet or KeePassXC with the Secret Service turned on ({e})"
    ))
}

fn block<T>(f: impl std::future::Future<Output = Result<T, Error>>) -> Result<T, SecretError> {
    futures_lite::future::block_on(f).map_err(|e| describe(&e))
}

impl SecretStore for SecretServiceStore {
    fn get(&self, key: &str) -> Result<Option<String>, SecretError> {
        block(async {
            let keyring = Keyring::new().await?;
            keyring.unlock().await?;
            let items = keyring.search_items(&attributes(key)).await?;
            match items.first() {
                None => Ok(None),
                Some(item) => {
                    let secret = item.secret().await?;
                    Ok(Some(
                        String::from_utf8_lossy(secret.as_bytes()).into_owned(),
                    ))
                }
            }
        })
    }

    fn set(&self, key: &str, secret: &str) -> Result<(), SecretError> {
        block(async {
            let keyring = Keyring::new().await?;
            keyring.unlock().await?;
            keyring
                .create_item(
                    &format!("Colima Desk: {key}"),
                    &attributes(key),
                    secret,
                    true,
                )
                .await?;
            Ok(())
        })
    }

    fn delete(&self, key: &str) -> Result<(), SecretError> {
        block(async {
            let keyring = Keyring::new().await?;
            keyring.unlock().await?;
            keyring.delete(&attributes(key)).await
        })
    }
}
