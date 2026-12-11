// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! Settings in a window of its own (the Mac, as the Swift app: `SettingsWindowView`, 650 x 640, the pane list on the left under the
//! traffic lights, the pane's name over the pane). The view is the page's own ([`super::SettingsView`]); only its host differs.
//!
//! The shell does not show Settings as a page when the app has set a [`SettingsWindowOpener`]: a click on the sidebar row, ⌘, and the
//! menu bar item's Settings… all call it, and the main window keeps the page it had (Swift: `pageBeforeSettings`).

use super::view::SettingsView;
use crate::shell::ToolbarSlots;
use crate::{PageEnv, WorldInfo};
use desk_model::DeskClients;
use desk_state::Shared;
use gpui::{px, size, App, AppContext as _, Bounds, Global, WindowHandle};
use std::rc::Rc;

/// The window's size in points: fixed, as the Swift window.
pub const WINDOW_SIZE: (f32, f32) = (650.0, 640.0);

/// What opens (or brings forward) the Settings window; set by the app where Settings is a window of its own.
#[derive(Clone)]
pub struct SettingsWindowOpener(pub Rc<dyn Fn(&mut App)>);

impl Global for SettingsWindowOpener {}

/// The window's name: "Settings — Colima Desk".
pub fn window_title() -> String {
    crate::window_title(Some("Settings"))
}

/// Opens the Settings window, centred on the screen of the app's front window (a picture can pass its own `at`).
pub fn open_window(
    clients: DeskClients,
    world: WorldInfo,
    at: Option<gpui::Point<gpui::Pixels>>,
    cx: &mut App,
) -> Result<WindowHandle<SettingsView>, String> {
    let (w, h) = WINDOW_SIZE;
    let bounds = match at {
        Some(origin) => Bounds::new(origin, size(px(w), px(h))),
        None => Bounds::centered(None, size(px(w), px(h)), cx),
    };
    // The Settings pages start no background job; the env still carries the window's own (empty) set.
    let jobs = desk_state::Jobs::new(
        desk_state::Deps::live(clients.clone()),
        std::sync::Arc::new(crate::runtime::GpuiSpawn::new(cx)),
    );
    let env = PageEnv {
        clients,
        world,
        target: None,
        target_handle: Shared::new(None),
        no_target: None,
        state: None,
        toolbar: ToolbarSlots::new(),
        jobs,
    };
    let options = crate::fixed_window_options(bounds, &window_title());
    cx.open_window(options, move |window, cx| {
        cx.new(|cx| SettingsView::new(&env, window, cx))
    })
    .map_err(|e| format!("{e:#}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn case_mac_03_the_settings_window_is_650_by_640_and_named_after_the_app() {
        assert_eq!(WINDOW_SIZE, (650.0, 640.0));
        assert_eq!(window_title(), "Settings — Colima Desk");
        let options = crate::fixed_window_options(
            Bounds::new(gpui::point(px(0.0), px(0.0)), size(px(650.0), px(640.0))),
            &window_title(),
        );
        assert!(!options.is_resizable);
    }
}
