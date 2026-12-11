// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The install page and what carries out an install step's request of the desktop. Owned by job J2; this is the stub.

use desk_state::install::InstallHostRequest;
use gpui::App;

/// Carries out what an install step asked of the desktop (`HostRequest::Install`, routed here by `runtime`): a terminal for a step that
/// needs a password. Returns whether it was carried out. The stub does nothing.
pub fn run_effect(_request: InstallHostRequest, _cx: &mut App) -> bool {
    false
}

/// Makes the connection clients reachable by the install view where the shell draws it inside a notice (Machines on an SSH host without
/// Colima), so it does not need the Machines page to be built. `Shell::new` calls it once. Owned by job J2; the stub keeps nothing.
pub fn provide(_clients: &desk_model::DeskClients, _cx: &mut App) {}
