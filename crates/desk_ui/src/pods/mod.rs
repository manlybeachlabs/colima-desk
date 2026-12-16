// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The pods page (K8S-001, K8S-003, K8S-004). The Pods and Services pages are one view over one state (`desk_state::kube`); this folder
//! holds it and `crate::services` opens it on the Services section. Keep the three names, their types and `mod.rs` as the entry point.

use crate::PageEnv;
use desk_state::kube::Section;
use gpui::{AnyView, App, Window};

pub(crate) mod detail;
pub(crate) mod form;
pub(crate) mod kinds;
pub(crate) mod page;
pub(crate) mod pod_more;
pub(crate) mod rows;
pub(crate) mod states;

/// The page's view. Draws the sheet or menu named by `env.state` open (one of [`STATES`]).
pub fn view(env: &PageEnv, window: &mut Window, cx: &mut App) -> AnyView {
    page::view(Section::Pods, env, window, cx)
}

/// The test ids the page draws as the registry test opens it (the default world, Kubernetes off for its machine). The whole list is
/// `docs/spec-kubernetes.md` and the flow files `Scripts/ui/rs-flows/kube-*.json`: `toolbar.title`, `pods.row.<ns>/<name>`,
/// `pods.namespace`, `pods-sort-filter`, `pods-refresh`, `pods-turn-off`, `pods-tab-<tab>`, `pods-delete`, `pods.detail`, `pods.info`,
/// `pods.logs`, `pods.terminal`, `pods.stats-*`, `pods.off`, `pods.turn-on`, `pods.enable`, `pods.error`, `pods.retry`,
/// `pods.delete-dialog.confirm`, `pods.toast`, and the engine-off ids.
pub const DRIVER_IDS: &[&str] = &["page.pods"];

/// The names `castle_render --state <name>` accepts for this page.
pub const STATES: &[&str] = &[
    "pod-selected",
    "pod-crashing",
    "pod-logs",
    "pod-terminal",
    "pod-terminal-not-running",
    "pod-stats",
    "pod-stats-no-metrics",
    "pod-stats-not-yet",
    "pod-info",
    "pod-exec",
    "pod-events",
    "pod-yaml",
    "failing-only",
    "delete-confirm",
    "namespace-filtered",
    "namespace-menu",
    "sort-menu",
    "sort-age",
    "sort-status-running",
    "filter-running-empty",
    "pods-finished-open",
    "toast",
    "empty-pods",
    "loading",
    "error",
    "long-names",
    "many-rows",
    "turn-on-confirm",
    "turn-on-progress",
    "turn-on-downloading",
    "turn-on-failed",
    "turn-off-confirm",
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
