//! `deskd`: the Colima Desk agent. `deskd serve --stdio` answers the app's protocol (`desk_proto`) from one host's Docker, Kubernetes and
//! Colima, through the client traits of `desk_model` implemented in `desk_core`. Spec: `docs/spec-agent.md`.
//!
//! * [`services`]: which engines this host has (a set of optional client traits);
//! * [`agent`]: [`agent::HostAgent`], the `desk_proto::Agent` over those services;
//! * [`metrics`]: host CPU, memory and disk;
//! * [`ops`]: durable operations (state files, a worker that outlives the SSH session, reattaching);
//! * [`colima`]: Colima machines as operations on a remote host;
//! * [`env`]: finding the engines from the environment (`DOCKER_HOST`, `PATH`, `HOME`).

pub mod agent;
pub mod colima;
pub mod env;
pub mod metrics;
pub mod ops;
pub mod services;

/// The version in `deskd --version` and in hello.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
