// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Activity Monitor: usage per target (Colima machines and Docker hosts) and the containers on them, live charts of the totals, update
//! frequency, pause, and Stop (which asks first). Twin of `Sources/FeatureMonitor`.
//! Platform notes (Linux): no change in behaviour; the memory words are the same on both.

mod fixtures;
mod view;

use crate::PageEnv;
use gpui::{AnyView, App, AppContext as _, Window};

pub fn view(env: &PageEnv, window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| view::MonitorView::new(env, window, cx)).into()
}

pub const DRIVER_IDS: &[&str] = &["page.monitor"];

pub const STATES: &[&str] = fixtures::STATES;
