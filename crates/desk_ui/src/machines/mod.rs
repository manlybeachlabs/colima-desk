// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Machines page (MCH-T1): the list of Colima machines with a detail pane (Info, Terminal, Stats, Logs), Start, Stop, Restart and
//! Delete with progress, Use for docker, and the New and Edit Machine sheet. Specs: `docs/spec-machines.md`,
//! `docs/spec-machines-sheet.md`. The state is `desk_state::machines`.

mod detail;
mod page;
mod sample;
mod sheet;
mod words;

pub use page::view;

/// Every test id the page puts on screen (the registry test checks each one is drawn in the default picture).
pub const DRIVER_IDS: &[&str] = &[
    "page.machines",
    "machines-title",
    "machines-subtitle",
    "machines-refresh",
    "machines-new",
    "machines-tabs",
    "machines-tab-info",
    "machines-tab-terminal",
    "machines-tab-stats",
    "machines-tab-logs",
    "machines-restart",
    "machines-stop",
    "machines-detail",
    "machines-info",
    "machines-detail-name",
    "machines-detail-state",
    "machines-edit",
    "machines-show-containers",
    "machines-delete",
    "machines-info-state",
    "machines-info-engine",
    "machines-kubernetes-switch",
];

/// The names `castle_render --state <name>` accepts for this page: the Swift surfaces `machines.<name>` and `machines-sheet.<name>`.
pub const STATES: &[&str] = sample::STATES;
