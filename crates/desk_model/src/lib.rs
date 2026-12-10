// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! `desk_model`: Colima Desk's domain types and client traits. No GPUI, no I/O.
//!
//! * The domain types are the Rust counterparts of `Sources/DeskKit/Domain/*.swift`, with the same fields and words, plus the v0.3
//!   types for targets above machines: [`Target`], [`TargetId`], [`TargetKind`], [`DockerEndpoint`], [`SshDestination`],
//!   [`Capabilities`], [`Reachability`], [`Connection`] and [`ActivityEntry`]. Everything has serde; field names are snake_case.
//! * The client traits live in [`clients`] (the call style is written down there). The fake implementation is `desk_fakes`.
//! * Times are UTC ([`Timestamp`]).

pub mod clients;
pub mod container;
pub mod error;
pub mod kube;
pub mod machine;
pub mod operation;
pub mod resources;
pub mod settings;
pub mod target;

pub use clients::*;
pub use container::*;
pub use error::*;
pub use kube::*;
pub use machine::*;
pub use operation::*;
pub use resources::*;
pub use settings::*;
pub use target::*;

/// A moment in UTC, serialized as RFC 3339 text.
pub type Timestamp = chrono::DateTime<chrono::Utc>;
