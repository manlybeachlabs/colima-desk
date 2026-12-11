// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The live installer: probes a host (this computer or an SSH host), plans the steps and runs them. Owned by job J2; this is the stub
//! the apps wire in until it is built (every call says "Not built yet").

use desk_model::Install;

/// The live `Install` client.
#[derive(Debug, Clone, Copy, Default)]
pub struct LiveInstall;

impl Install for LiveInstall {}
