// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The install page (spec `docs/spec-install-colima.md`) and what carries out an install step's request of the desktop. The state is
//! `desk_state::install`; [`InstallView`] holds it with an effect runner, as a page does, so the Machines page, the first run and a
//! notice on an SSH host each embed one.

mod view;

pub use view::{InstallView, InstallViewEvent};

use desk_model::DeskClients;
use desk_state::install::InstallHostRequest;
use gpui::{prelude::*, AnyElement, App, Global, Window};

/// The clients the install view uses where the shell draws it inside a notice (Machines on an SSH host without Colima): the Machines
/// page is not built there, so nothing else could hand them over.
#[derive(Clone)]
struct InstallClients(DeskClients);
impl Global for InstallClients {}

/// Makes the clients reachable by [`host_notice`]. `Shell::new` calls it once.
pub fn provide(clients: &DeskClients, cx: &mut App) {
    cx.set_global(InstallClients(clients.clone()));
}

/// Carries out what an install step asked of the desktop (`HostRequest::Install`, routed here by `runtime`). The live installer opens its
/// terminals itself, so nothing sends this today; it returns whether it was carried out.
pub fn run_effect(_request: InstallHostRequest, _cx: &mut App) -> bool {
    false
}

/// The install page for the SSH host `name`, in place of the notice "this host has no Colima". Kept across frames by `use_keyed_state`.
/// `None` when no clients were provided (a window built without `Shell::new`).
/// `name` `None`: this computer (its own engine had no Colima), so the install runs here.
pub fn host_notice(name: Option<&str>, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
    let clients = cx.try_global::<InstallClients>()?.0.clone();
    let host = name.map(str::to_string);
    let key = format!("install-host-{}", name.unwrap_or("this-computer"));
    let entity = window.use_keyed_state(
        gpui::ElementId::from(gpui::SharedString::from(key)),
        cx,
        move |window, cx| InstallView::new(clients, None, host, None, window, cx),
    );
    Some(entity.into_any_element())
}

/// The test ids the page puts on screen.
pub const DRIVER_IDS: &[&str] = &[
    "install.page",
    "install.title",
    "install.card",
    "install.copy-commands",
    "install.check-again",
    "install.primary",
];

/// `--state` names of the install page (Machines and first run accept them).
pub const STATES: &[&str] = &[
    "install-plan",
    "install-run",
    "install-fail",
    "install-done",
];
