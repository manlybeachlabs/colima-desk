//! Connections: the stored hosts and clusters, what the Add connection sheet picks from, and the activity log
//! (CON-005, CON-006, CON-008; `docs/test-cases-connections-store.md`).
//!
//! * [`store`]: `connections.json`, atomic, versioned, shared with `cdesk`, no secrets in it;
//! * [`ssh_config`], [`kubeconfig`], [`docker_contexts`]: the pick lists, read from files, never from the owner's real home in tests;
//! * [`activity`]: the append-only, capped log of remote actions;
//! * [`live`]: [`LiveConnections`], the [`desk_model::Connections`] client over all of the above, with Test behind a trait until the
//!   transports land.
//!
//! The secrets (a TLS key passphrase, a pasted token) are not here: they go through `desk_platform::secrets::SecretStore`
//! (`desk_core` does not depend on `desk_platform`; the app passes both to the sheet's save step).

pub mod activity;
pub mod docker_contexts;
pub mod kubeconfig;
pub mod live;
pub mod ssh_config;
pub mod store;

pub use activity::ActivityLog;
pub use live::{ConnectionTester, Environment, Known, LiveConnections, NoTester};
pub use store::ConnectionStore;

#[cfg(test)]
mod tests;
