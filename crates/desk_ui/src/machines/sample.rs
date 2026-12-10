// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The named states of the page (`--state`): each one is the page in a state a person can reach, made up from the world's list once it
//! has loaded. A picture shows the same surface as the Swift `machines.<name>` or `machines-sheet.<name>`.

use super::page::MachinesView;
use gpui::Context;

pub const STATES: &[&str] = &["list"];

pub fn apply(_view: &mut MachinesView, _name: &str, _cx: &mut Context<MachinesView>) {}
