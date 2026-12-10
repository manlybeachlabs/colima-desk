// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! Fleet actions: one action on several targets at once (CON-007; `docs/spec-connections.md`, scenarios `connections-S33` and on).
//!
//! * [`FleetOp`]: what to run: prune images, pull an image, restart containers by name or label, check the connection;
//! * [`run`]: runs the op on every [`FleetTarget`], at most `limit` at a time, and reports each target's [`TargetState`] as it changes
//!   through the `on_event` function; it ends with the final state of every target. Dropping the future stops it; a [`CancelToken`]
//!   stops it from outside and marks what had not finished as cancelled;
//! * [`summarize`]: the one line under the list: "3 done, 1 failed: staging-2: Connection timed out after 10 s".
//!
//! The module talks to the targets only through the [`desk_model::DeskClients`] traits, so it runs the same on the fake world and on
//! the live engine, and it names no executor: it is one future that any executor (or `block_on`) can poll.

mod ops;
mod run;
mod summary;

pub use ops::{ContainerSelector, FleetOp};
pub use run::{
    run, CancelToken, FleetEvent, FleetRequest, FleetTarget, TargetState, DEFAULT_LIMIT,
};
pub use summary::{progress_line, summarize};

#[cfg(test)]
mod tests;
