// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! `desk_ui`: the screens of Colima Desk.
//!
//! * [`pages`] is the **page registry**, written once and frozen: [`PageId`], the sidebar groups, and for each page the one entry
//!   point in its own folder (`src/<page>/mod.rs`): a view constructor, its driver ids and its named states.
//! * [`shell`] is the window around the pages (sidebar, toolbar, the current page). Job U1 replaces `src/shell/**`.
//! * [`runtime`] carries out the effects of `desk_state` against the client traits, for any page.
//! * [`launch`] is what the app and the picture tool share: the flags that name a size and an appearance, and `init`.
//!
//! A page job writes only `src/<page>/**` (here) and `desk_state/src/<page>.rs`; the contract is in `docs/rust-page-contract.md`.

pub mod applog;
pub mod job_row;
pub mod launch;
pub mod pages;
pub mod placeholder;
pub mod runtime;
pub mod screens;
pub mod shell;

pub mod about;
pub mod commands;
pub mod connections;
pub mod containers;
pub mod first_run;
pub mod images;
pub mod install;
pub mod kube_pages;
pub mod machines;
pub mod manager;
pub mod menubar;
pub mod migrate;
pub mod monitor;
pub mod networks;
mod notices;
pub mod overview;
pub mod permissions;
pub mod pods;
pub mod services;
pub mod settings;
pub mod updates;
pub mod volumes;

pub use launch::{
    fixed_window_options, init, main_window_options, open_link, parse_appearance, parse_size,
    window_icon, window_title, LinkOpener, WorldInfo, APP_ID, APP_NAME, MIN_SIZE,
};
pub use pages::{entry, Group, PageEntry, PageEnv, PageId};
pub use shell::{Shell, ShellEnv};
