// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The services page (K8S-002). One view with Pods (`crate::pods::page`), opened on the Services section. Keep the three names, their
//! types and `mod.rs` as the entry point.

use crate::PageEnv;
use desk_state::kube::Section;
use gpui::{AnyView, App, Window};

/// The page's view. Draws the sheet or menu named by `env.state` open (one of [`STATES`]).
pub fn view(env: &PageEnv, window: &mut Window, cx: &mut App) -> AnyView {
    crate::pods::page::view(Section::Services, env, window, cx)
}

/// The test ids the page draws as the registry test opens it; the whole list is in the spec and the flow files.
pub const DRIVER_IDS: &[&str] = &["page.services", "services-title"];

/// The names `castle_render --state <name>` accepts for this page.
pub const STATES: &[&str] = &[
    "service-selected",
    "service-no-selector",
    "service-open-failed",
    "services-filtered",
    "namespace-menu",
    "empty-services",
    "toast",
    "loading",
    "error",
    "long-names",
    "many-rows",
    "expired-token",
    "no-kubectl",
    "unreachable",
    "no-cluster",
    "engine-off.stopped",
    "engine-off.stopped-other",
    "engine-off.starting",
    "engine-off.restarting-kubernetes",
    "engine-off.none",
    "engine-off.no-colima",
    "engine-off.failed",
];
