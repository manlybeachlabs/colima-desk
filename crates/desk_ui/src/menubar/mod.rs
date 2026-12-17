// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The launcher panel (docs/spec-linux-platform.md, `linux-S30`..`S11`): the small window the tray icon opens, with the machines and their
//! Start and Stop, Open Colima Desk, Settings… and Quit. It is not a page of the sidebar, so it has no `PageId`; it keeps the same three
//! names a page has (`view`, `DRIVER_IDS`, `STATES`) and adds [`open_panel`] and [`panel_origin`].

mod panel;
mod position;

pub use panel::{content_height, PanelHost, PanelView, ESTIMATED_HEIGHT, MAX_HEIGHT};
pub use position::{panel_origin, PANEL_MARGIN, PANEL_WIDTH};

use crate::PageEnv;
use desk_state::menubar::MenuBarState;
use gpui::{
    px, size, AnyView, App, AppContext as _, Bounds, Point, WindowBackgroundAppearance,
    WindowBounds, WindowDecorations, WindowHandle, WindowKind, WindowOptions,
};
use std::rc::Rc;

/// The panel as a picture or a page-like view: the machines of `env`'s world (the fake world answers the clients).
pub fn view(env: &PageEnv, window: &mut gpui::Window, cx: &mut App) -> AnyView {
    let clients = env.clients.clone();
    let state = env.state.clone();
    cx.new(|cx| PanelView::new(clients, state.as_deref(), None, window, cx))
        .into()
}

/// Every test id the panel puts on screen (the panel test checks each one is drawn in some state).
pub const DRIVER_IDS: &[&str] = &[
    "menubar.panel",
    "menubar.header",
    "menubar.open",
    "menubar.machines",
    "menubar.machine.default",
    "menubar.machine.default.stop",
    "menubar.machine.work",
    "menubar.machine.work.start",
    "menubar.updates",
    "menubar.settings",
    "menubar.quit",
];

/// Ids drawn only in some state: loading, the error and its retry, "N more".
pub const STATE_IDS: &[&str] = &[
    "menubar.loading",
    "menubar.error",
    "menubar.retry",
    "menubar.more",
    "menubar.update-ready",
    "menubar.containers.none",
    "menubar.containers.more",
];

/// The named states (`--state` of the picture example): the panel is drawn from the world; these only name what to show first.
pub const STATES: &[&str] = &["loading", "stop-asks"];

/// Opens the launcher panel as a small borderless window near `pointer` (screen points; `None` puts it at the top right).
/// It closes by itself when it loses focus or on Escape (linux-S32). `host` gets the commands only the app can carry out
/// (open the window, Settings, Quit, "Stop default?").
pub fn open_panel(
    cx: &mut App,
    clients: desk_model::DeskClients,
    pointer: Option<(f32, f32)>,
    host: PanelHost,
) -> Result<WindowHandle<PanelView>, String> {
    let screen = cx
        .displays()
        .into_iter()
        .find(|d| pointer.is_some_and(|(x, y)| d.bounds().contains(&gpui::point(px(x), px(y)))))
        .or_else(|| cx.primary_display())
        .map(|d| d.bounds())
        .unwrap_or_else(|| Bounds::new(Point::default(), size(px(1280.0), px(800.0))));
    let panel = size(px(PANEL_WIDTH), px(panel::ESTIMATED_HEIGHT));
    let origin = panel_origin(pointer, screen, panel);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(origin, panel))),
        titlebar: None,
        kind: WindowKind::PopUp,
        focus: true,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        window_decorations: Some(WindowDecorations::Client),
        window_background: WindowBackgroundAppearance::Opaque,
        app_id: Some(crate::APP_ID.into()),
        ..Default::default()
    };
    let host = Rc::new(host);
    cx.open_window(options, move |window, cx| {
        cx.new(|cx| PanelView::new(clients, None, Some(host), window, cx))
    })
    .map_err(|e| format!("{e:#}"))
}

/// The state the app keeps for the tray and the panel is one [`MenuBarState`]; this is what to tell it at the start.
pub fn initial_state(notice_dismissed: bool) -> MenuBarState {
    MenuBarState::new(notice_dismissed)
}

/// Re-exports the app needs to wire the panel without importing `desk_state` paths itself.
pub use desk_state::menubar::{Phase as PanelPhase, TrayAvailability as PanelTray};
