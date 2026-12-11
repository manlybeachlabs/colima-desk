//! `desk_core`: The live engine: Docker over unix, SSH and TLS, kubectl, Colima, discovery, the backend store, connections, the agent client, fleet actions.
//!
//! Each module is owned by one v0.3 job (see `docs/backlog/v0.3/plan.md` in the ops repo); add code only in your own module.

pub mod agent;
pub mod backend;
pub mod colima;
pub mod connections;
pub mod discover;
pub mod docker;
pub mod fleet;
pub mod install;
pub mod kube;
pub mod spawn;
pub mod ssh;
