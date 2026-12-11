// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The fake world's installer: the probe answers from the world file's `probe` facts, the runner pretends to run steps. Owned by job
//! J2; this is the stub (every call of the `Install` client says "Not built yet").

use crate::World;
use desk_model::{Install, ProbeFacts};

impl Install for World {}

impl World {
    /// What the install probe finds on this world's host (the file's `probe` facts; every fact left out has its default).
    pub fn probe_facts(&self) -> ProbeFacts {
        self.with(|i| i.probe.clone())
    }
}
