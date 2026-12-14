// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The app's windows: the one main window (opened again from the tray after it was closed, or brought forward by a second launch) and
//! what the tray, the launcher panel and the alerts ask of it. Shared by the live app and the fake-world demo.

use crate::tray_host::Availability;
use desk_core::backend::Backend;
use desk_state::menubar::HostCommand;
use desk_ui::settings::SettingsView;
use desk_ui::{Shell, ShellEnv};
use gpui::{prelude::*, px, size, App, Bounds, Pixels, WindowHandle};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// What happens when the last main window closes (linux-S37): with a tray host the app stays (the tray's Open brings a window back);
/// without one the window was the only way in, so the app quits.
pub fn stays_after_last_window(tray: Availability) -> bool {
    tray == Availability::Available
}

pub struct Ctl {
    /// What a new main window starts with; the page and target of a later window are the ones asked for. The demo app replaces it
    /// when another scenario is chosen ([`Ctl::replace_world`]).
    pub env: RefCell<ShellEnv>,
    pub page: Cell<desk_ui::PageId>,
    pub size: (u32, u32),
    pub tray: Rc<Cell<Availability>>,
    /// What must live as long as the app (the tray host).
    pub keep: RefCell<Vec<Box<dyn std::any::Any>>>,
    pub main: RefCell<Option<WindowHandle<Shell>>>,
    /// The Settings window, where Settings is a window of its own (the Mac); at most one.
    pub settings: RefCell<Option<WindowHandle<SettingsView>>>,
    /// The live backend, told when no window is open (it polls slower then). `None` on the fake world.
    pub backend: Option<Backend>,
    /// Called with every new main window (the test driver and the saved target are attached here).
    pub on_window: RefCell<Option<WindowHook>>,
    /// Where the next main window opens, when it takes the place of one (the demo's scenario switch keeps the window where it was).
    next_bounds: Cell<Option<Bounds<Pixels>>>,
}

/// What runs on every new main window.
pub type WindowHook = Box<dyn Fn(WindowHandle<Shell>, &mut App)>;

impl Ctl {
    pub fn new(
        env: ShellEnv,
        page: desk_ui::PageId,
        size: (u32, u32),
        backend: Option<Backend>,
    ) -> Rc<Self> {
        Rc::new(Self {
            env: RefCell::new(env),
            page: Cell::new(page),
            size,
            tray: Rc::new(Cell::new(Availability::Unknown)),
            keep: RefCell::new(vec![]),
            main: RefCell::new(None),
            settings: RefCell::new(None),
            backend,
            on_window: RefCell::new(None),
            next_bounds: Cell::new(None),
        })
    }

    /// The main window, when it is open.
    pub fn main_window(&self, cx: &mut App) -> Option<WindowHandle<Shell>> {
        let handle = (*self.main.borrow())?;
        cx.windows()
            .iter()
            .any(|w| w.window_id() == handle.window_id())
            .then_some(handle)
    }

    /// Whether the person is looking at the main window now.
    pub fn window_active(&self, cx: &mut App) -> bool {
        self.main
            .borrow()
            .and_then(|h| h.is_active(cx))
            .unwrap_or(false)
    }

    /// The Settings window, when it is open.
    pub fn settings_window(&self, cx: &mut App) -> Option<WindowHandle<SettingsView>> {
        let handle = (*self.settings.borrow())?;
        // Asked from the window itself (⌘, while Settings is in front) the window is borrowed and cannot be read: the list of open windows
        // is the answer that does not need it.
        cx.windows()
            .iter()
            .any(|w| w.window_id() == handle.window_id())
            .then_some(handle)
    }

    /// Where Settings is a window of its own (the Mac sets the opener at start), whether this is it.
    fn settings_is_a_window(cx: &App) -> bool {
        cx.has_global::<desk_ui::settings::SettingsWindowOpener>()
    }

    /// Opens the Settings window, or brings it forward when it is open (⌘, again does not make a second one).
    pub fn open_settings(self: &Rc<Self>, cx: &mut App) -> Option<WindowHandle<SettingsView>> {
        if let Some(handle) = self.settings_window(cx) {
            // From the window itself the update fails because it is borrowed: it is in front already.
            let _ = handle.update(cx, |_, window, _| window.activate_window());
            cx.activate(true);
            return Some(handle);
        }
        match desk_ui::settings::open_window(
            self.env.borrow().clients.clone(),
            self.env.borrow().world.clone(),
            None,
            cx,
        ) {
            Ok(handle) => {
                *self.settings.borrow_mut() = Some(handle);
                desk_platform::host::set_dock_visible(true);
                cx.activate(true);
                Some(handle)
            }
            Err(e) => {
                eprintln!("colima_desk: the Settings window did not open: {e}");
                None
            }
        }
    }

    /// Check for Updates…: Settings > General > Updates, with the check started (the Rust updater is the page's own: it shows the
    /// answer in the same card the button does).
    pub fn check_for_updates(self: &Rc<Self>, cx: &mut App) {
        if Self::settings_is_a_window(cx) {
            if let Some(handle) = self.open_settings(cx) {
                let _ = handle.update(cx, |view, _, cx| view.check_for_updates(cx));
            }
        } else {
            self.open_main(Some(desk_ui::PageId::Settings), cx);
        }
    }

    /// Brings the main window forward, on `page` when one is named; opens it when only the tray is left. Settings is its own window
    /// where the app says so.
    pub fn open_main(self: &Rc<Self>, page: Option<desk_ui::PageId>, cx: &mut App) {
        if page == Some(desk_ui::PageId::Settings) && Self::settings_is_a_window(cx) {
            self.open_settings(cx);
            return;
        }
        if let Some(handle) = self.main_window(cx) {
            let shown = handle.update(cx, |shell, window, cx| {
                if let Some(page) = page {
                    shell.show(page, window, cx);
                }
                window.activate_window();
            });
            if shown.is_ok() {
                cx.activate(true);
                return;
            }
        }
        let mut env = self.env.borrow().clone();
        env.state = None;
        let mut first = page.unwrap_or(self.page.get());
        // Where Settings is a window of its own the main window never opens on it (`--page settings` opens the window beside Containers).
        let settings_too = first == desk_ui::PageId::Settings && Self::settings_is_a_window(cx);
        if settings_too {
            first = desk_ui::PageId::Containers;
        }
        let (w, h) = self.size;
        let bounds = self
            .next_bounds
            .take()
            .unwrap_or_else(|| Bounds::centered(None, size(px(w as f32), px(h as f32)), cx));
        let options = desk_ui::main_window_options(bounds, &first_title(first));
        match cx.open_window(options, move |window, cx| {
            crate::frame_log::start_from_env(window);
            cx.new(|cx| Shell::new(env, first, window, cx))
        }) {
            Ok(handle) => {
                *self.main.borrow_mut() = Some(handle);
                if let Some(backend) = &self.backend {
                    backend.set_window_open(true);
                }
                desk_platform::host::set_dock_visible(true);
                if let Some(on_window) = &*self.on_window.borrow() {
                    on_window(handle, cx);
                }
                cx.activate(true);
                if settings_too {
                    self.open_settings(cx);
                }
            }
            Err(e) => eprintln!("colima_desk: the window did not open: {e:#}"),
        }
    }

    /// The demo app's scenario switch: the windows show `env` from now on. The main window is opened again on `page`, where the old one
    /// stood and at its size, and the old one goes (the new one opens first, so the app never sees its last window close); the Settings
    /// window, which shows the old world, closes.
    pub fn replace_world(self: &Rc<Self>, env: ShellEnv, page: desk_ui::PageId, cx: &mut App) {
        *self.env.borrow_mut() = env;
        self.page.set(page);
        let old = self.main_window(cx);
        if let Some(old) = old {
            if let Ok(bounds) = old.update(cx, |_, window, _| window.bounds()) {
                self.next_bounds.set(Some(bounds));
            }
        }
        if let Some(settings) = self.settings_window(cx) {
            let _ = settings.update(cx, |_, window, _| window.remove_window());
            *self.settings.borrow_mut() = None;
        }
        *self.main.borrow_mut() = None;
        self.open_main(Some(page), cx);
        if let Some(old) = old {
            let _ = old.update(cx, |_, window, _| window.remove_window());
        }
    }

    /// What the tray and the panel ask of the app.
    pub fn command(self: &Rc<Self>, command: HostCommand, cx: &mut App) {
        use desk_ui::PageId;
        match command {
            HostCommand::OpenWindow => self.open_main(None, cx),
            HostCommand::OpenSettings => self.open_main(Some(PageId::Settings), cx),
            HostCommand::OpenMachines(_) | HostCommand::AskStop { .. } => {
                self.open_main(Some(PageId::Machines), cx)
            }
            HostCommand::Quit => cx.quit(),
            HostCommand::HideWindow => {
                if let Some(handle) = self.main_window(cx) {
                    let _ = handle.update(cx, |_, window, _| window.remove_window());
                }
            }
            HostCommand::ClosePanel => {}
        }
    }

    /// The last main window went away: the app stays in the tray when there is one, and quits when there is none.
    pub fn window_closed(self: &Rc<Self>, cx: &mut App) {
        if self.settings_window(cx).is_none() {
            *self.settings.borrow_mut() = None;
        }
        let main_open = self.main_window(cx).is_some();
        if !main_open {
            *self.main.borrow_mut() = None;
            if let Some(backend) = &self.backend {
                backend.set_window_open(false);
            }
        }
        // The Settings window alone keeps the app in front of the person; only when the last window of either kind is gone does the app
        // decide between the tray and quitting.
        if main_open || self.settings.borrow().is_some() {
            return;
        }
        if stays_after_last_window(self.tray.get()) {
            // Only the menu bar item is left: no Dock icon, as the Swift app.
            desk_platform::host::set_dock_visible(false);
        } else {
            cx.quit();
        }
    }
}

/// The title of the window that opens on `page` (the shell keeps it up to date as the page changes).
fn first_title(page: desk_ui::PageId) -> String {
    desk_ui::window_title((page != desk_ui::PageId::FirstRun).then(|| page.title()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn case_wire_73_closing_the_last_window_keeps_the_app_with_a_tray_and_quits_without_one() {
        assert!(stays_after_last_window(Availability::Available));
        assert!(!stays_after_last_window(Availability::Missing));
        // Not asked yet counts as no tray: a window that closes before the tray answered must not leave a process nobody can reach.
        assert!(!stays_after_last_window(Availability::Unknown));
    }
}
