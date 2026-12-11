// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The install flow's state (design `ux1-design`, O2): the plan, the step that runs, the output. Owned by job J2. The root holds one
//! [`InstallState`] (`RootState::install`) and routes [`InstallAction`] to [`reduce`]; Step 0 only fixes the names, so both are empty.

use crate::Effect;

/// The install flow of the window. Empty until J2 builds it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct InstallState {}

/// What happens in the install flow. Empty until J2 builds it.
#[derive(Debug, Clone, PartialEq)]
pub enum InstallAction {}

/// What an install step asks of the desktop through `deps.host` (`HostRequest::Install`): carried out on the window's thread by
/// `desk_ui::install::run_effect`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallHostRequest {
    /// A step that needs a password runs in a terminal window (`ssh -t …` or `sudo …`), and the page waits for its result.
    OpenTerminal { command: String },
}

/// The install reducer.
pub fn reduce(_state: &mut InstallState, action: InstallAction) -> Vec<Effect<InstallAction>> {
    match action {}
}
