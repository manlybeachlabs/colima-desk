//! The secrets trait: the few secrets SSH and kubeconfig do not cover (a TLS key passphrase, a pasted token) live in the operating
//! system's store, never in `connections.json`. This file is the trait only; the Secret Service (libsecret) client on Linux and the
//! Keychain on the Mac implement it later, each in its own platform module.
//!
//! A secret is a text under a key. The calls are blocking (the OS stores are), so a page calls them from a background task.

use std::collections::HashMap;
use std::sync::Mutex;

/// Why a secret call failed. The message is one plain sentence without a trailing period.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SecretError {
    /// There is no store to talk to (no Secret Service running, the Keychain is locked and refused).
    #[error("The system's secret store is not available: {0}")]
    Unavailable(String),
    /// The store refused this call (the person denied access).
    #[error("The system's secret store refused access: {0}")]
    Denied(String),
}

/// Get, set and delete a secret by key.
pub trait SecretStore: Send + Sync {
    /// The secret under `key`, or `None` when there is none.
    fn get(&self, key: &str) -> Result<Option<String>, SecretError>;
    /// Stores or replaces the secret under `key`.
    fn set(&self, key: &str, secret: &str) -> Result<(), SecretError>;
    /// Removes the secret under `key`. Removing a key that does not exist is not an error.
    fn delete(&self, key: &str) -> Result<(), SecretError>;
}

/// The key of one secret of a connection: `colima-desk/<target id>/<name>`, for example
/// `colima-desk/docker/tcp://build-1:2376/tls-key-passphrase`. Removing a connection deletes the keys it used.
pub fn connection_secret_key(target_id: &str, name: &str) -> String {
    format!("colima-desk/{target_id}/{name}")
}

/// A store in memory: for tests and for the demo world. Nothing is written anywhere.
#[derive(Default)]
pub struct MemorySecrets {
    items: Mutex<HashMap<String, String>>,
}

impl MemorySecrets {
    pub fn new() -> Self {
        Self::default()
    }
}

impl SecretStore for MemorySecrets {
    fn get(&self, key: &str) -> Result<Option<String>, SecretError> {
        Ok(self.items.lock().unwrap().get(key).cloned())
    }
    fn set(&self, key: &str, secret: &str) -> Result<(), SecretError> {
        self.items
            .lock()
            .unwrap()
            .insert(key.to_string(), secret.to_string());
        Ok(())
    }
    fn delete(&self, key: &str) -> Result<(), SecretError> {
        self.items.lock().unwrap().remove(key);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn case_cons_25_memory_store_get_set_delete() {
        let store = MemorySecrets::new();
        let key = connection_secret_key("docker/tcp://h:2376", "tls-key-passphrase");
        assert_eq!(store.get(&key).unwrap(), None);
        store.set(&key, "pw").unwrap();
        assert_eq!(store.get(&key).unwrap().as_deref(), Some("pw"));
        store.set(&key, "pw2").unwrap();
        assert_eq!(store.get(&key).unwrap().as_deref(), Some("pw2"));
        store.delete(&key).unwrap();
        store.delete(&key).unwrap();
        assert_eq!(store.get(&key).unwrap(), None);
    }
}
