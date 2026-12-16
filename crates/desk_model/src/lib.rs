//! `desk_model`: Colima Desk's domain types and client traits. No GPUI, no I/O.
//!
//! * The domain types are the Rust counterparts of `Sources/DeskKit/Domain/*.swift`, with the same fields and words, plus the v0.3
//!   types for targets above machines: [`Target`], [`TargetId`], [`TargetKind`], [`DockerEndpoint`], [`SshDestination`],
//!   [`Capabilities`], [`Reachability`], [`Connection`] and [`ActivityEntry`]. Everything has serde; field names are snake_case.
//! * The client traits live in [`clients`] (the call style is written down there). The fake implementation is `desk_fakes`.
//! * Times are UTC ([`Timestamp`]).

pub mod clients;
pub mod container;
pub mod engine_names;
pub mod error;
pub mod install;
pub mod kube;
pub mod kube_more;
pub mod machine;
pub mod migration;
pub mod notify;
pub mod operation;
pub mod resources;
pub mod settings;
pub mod target;

pub use clients::*;
pub use container::*;
pub use error::*;
pub use install::*;
pub use kube::*;
pub use kube_more::*;
pub use machine::*;
pub use migration::*;
pub use notify::*;
pub use operation::*;
pub use resources::*;
pub use settings::*;
pub use target::*;

/// A moment in UTC, serialized as RFC 3339 text.
pub type Timestamp = chrono::DateTime<chrono::Utc>;
