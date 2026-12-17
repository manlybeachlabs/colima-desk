// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The app's windows: one window per connection (docs/spec-connections-ia.md ia-S06, ia-S07), the Connection Manager (at most one), and
//! what the tray, the launcher panel and the alerts ask of them. Shared by the live app and the fake-world demo.

use crate::tray_host::Availability;
use desk_core::backend::Backend;
use desk_state::menubar::HostCommand;
use desk_state::shell::ConnId;
use desk_ui::manager::{Ask, ManagerEnv, ManagerView};
use desk_ui::settings::SettingsView;
use desk_ui::{Shell, ShellEnv};
use gpui::{prelude::*, px, size, AnyWindowHandle, App, Bounds, Pixels, WindowHandle};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// What happens when the last main window closes (linux-S37): with a tray host the app stays (the tray's Open brings a window back);
/// without one the window was the only way in, so the app quits.
pub fn stays_after_last_window(tray: Availability) -> bool {
    tray == Availability::Available
}

/// What the app does when it is asked to come forward (ia-S71: the Dock icon pressed on the Mac, a second launch or the desktop file
/// on Linux).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reopen {
    /// A connection's window is open: it comes forward.
    Main,
    /// Only the Connection Manager is open: it comes forward.
    Manager,
    /// No window is open: the start's own choice, the Connection Manager or the last connection's window (ia-S38).
    Start,
}

pub fn reopen_choice(main_open: bool, manager_open: bool) -> Reopen {
    match (main_open, manager_open) {
        (true, _) => Reopen::Main,
        (false, true) => Reopen::Manager,
        (false, false) => Reopen::Start,
    }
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
    /// The connection window opened or brought forward last (the tray's Open and the menus act on it).
    pub main: RefCell<Option<WindowHandle<Shell>>>,
    /// Every connection's window, by its connection: opening one again brings it forward (ia-S07).
    pub mains: RefCell<Vec<(ConnId, WindowHandle<Shell>)>>,
    /// The Connection Manager, at most one (ia-S26).
    pub manager: RefCell<Option<WindowHandle<ManagerView>>>,
    /// The window the test driver's socket acts on: the one opened or brought forward last.
    pub driven: Rc<RefCell<Option<AnyWindowHandle>>>,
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
            mains: RefCell::new(vec![]),
            manager: RefCell::new(None),
            driven: Rc::new(RefCell::new(None)),
            settings: RefCell::new(None),
            backend,
            on_window: RefCell::new(None),
            next_bounds: Cell::new(None),
        })
    }

    /// The connection window in use, when one is open: the last one opened or brought forward, else any that is open.
    pub fn main_window(&self, cx: &mut App) -> Option<WindowHandle<Shell>> {
        let open = |h: &WindowHandle<Shell>, cx: &App| {
            cx.windows().iter().any(|w| w.window_id() == h.window_id())
        };
        if let Some(handle) = *self.main.borrow() {
            if open(&handle, cx) {
                return Some(handle);
            }
        }
        self.mains
            .borrow()
            .iter()
            .rev()
            .map(|(_, h)| *h)
            .find(|h| open(h, cx))
    }

    /// The window of `conn`, when it is open.
    pub fn window_of(&self, conn: &ConnId, cx: &App) -> Option<WindowHandle<Shell>> {
        let handle = self
            .mains
            .borrow()
            .iter()
            .find(|(c, _)| c == conn)
            .map(|(_, h)| *h)?;
        cx.windows()
            .iter()
            .any(|w| w.window_id() == handle.window_id())
            .then_some(handle)
    }

    /// The Connection Manager, when it is open.
    pub fn manager_window(&self, cx: &App) -> Option<WindowHandle<ManagerView>> {
        let handle = (*self.manager.borrow())?;
        cx.windows()
            .iter()
            .any(|w| w.window_id() == handle.window_id())
            .then_some(handle)
    }

    /// What a window asks of the app (desk_ui's `ConnectionOpener`).
    pub fn ask(self: &Rc<Self>, ask: Ask, cx: &mut App) {
        match ask {
            Ask::Manager => self.open_manager(cx),
            Ask::Open { conn, page } => {
                let page = page.and_then(|p| desk_ui::PageId::from_id(p.id()));
                self.open_connection(conn, page, cx)
            }
        }
    }

    /// Opens the Connection Manager, or brings it forward (ia-S26: at most one).
    pub fn open_manager(self: &Rc<Self>, cx: &mut App) {
        if let Some(handle) = self.manager_window(cx) {
            if handle
                .update(cx, |view, window, cx| {
                    view.brought_forward(window, cx);
                    window.activate_window()
                })
                .is_ok()
            {
                *self.driven.borrow_mut() = Some(handle.into());
                cx.activate(true);
                return;
            }
        }
        let env = self.env.borrow().clone();
        let menv = ManagerEnv {
            clients: env.clients.clone(),
            world: env.world.clone(),
        };
        let (w, h) = desk_ui::manager::WINDOW_SIZE;
        let bounds = self
            .next_bounds
            .take()
            .map(|b| {
                let c = b.center();
                Bounds::new(
                    gpui::point(c.x - px(w / 2.0), c.y - px(h / 2.0)),
                    size(px(w), px(h)),
                )
            })
            .unwrap_or_else(|| Bounds::centered(None, size(px(w), px(h)), cx));
        let options = desk_ui::main_window_options(bounds, &desk_ui::manager::window_title());
        match cx.open_window(options, move |window, cx| {
            cx.new(|cx| ManagerView::new(menv, window, cx))
        }) {
            Ok(handle) => {
                *self.manager.borrow_mut() = Some(handle);
                *self.driven.borrow_mut() = Some(handle.into());
                desk_platform::host::set_dock_visible(true);
                cx.activate(true);
            }
            Err(e) => eprintln!("colima_desk: the Connection Manager did not open: {e:#}"),
        }
    }

    /// The start (ia-S38): a start that names a page, a target or a state opens that connection's window; else the manager, or the last
    /// connection when the person unticked "Show this window at startup".
    pub fn start(self: &Rc<Self>, direct: bool, cx: &mut App) {
        if direct {
            let conn = self.start_conn();
            self.open_connection(conn, Some(self.page.get()), cx);
            return;
        }
        let clients = self.env.borrow().clients.clone();
        let ctl = self.clone();
        cx.spawn(async move |cx| {
            let settings = clients.settings.load().await.unwrap_or_default();
            cx.update(
                move |cx| match desk_state::manager::start_window(&settings) {
                    desk_state::manager::StartWindow::Manager => ctl.open_manager(cx),
                    desk_state::manager::StartWindow::Connection(conn) => {
                        ctl.open_connection(conn, None, cx)
                    }
                },
            );
        })
        .detach();
    }

    /// The connection of the start's `--target` (Colima on this computer without one).
    fn start_conn(&self) -> ConnId {
        self.env
            .borrow()
            .target
            .as_deref()
            .map(|t| ConnId::of_target(&desk_model::TargetId::new(t)))
            .unwrap_or(ConnId::Computer)
    }

    /// Opens the window of `conn`, or brings it forward when it is open (ia-S07), on `page` when one is named. The choice is kept as
    /// the last connection (ia-S38).
    pub fn open_connection(
        self: &Rc<Self>,
        conn: ConnId,
        page: Option<desk_ui::PageId>,
        cx: &mut App,
    ) {
        if page == Some(desk_ui::PageId::Settings) && Self::settings_is_a_window(cx) {
            self.open_settings(cx);
            return;
        }
        self.remember(&conn, cx);
        if let Some(handle) = self.window_of(&conn, cx) {
            let shown = handle.update(cx, |shell, window, cx| {
                if let Some(page) = page {
                    shell.show(page, window, cx);
                }
                window.activate_window();
            });
            if shown.is_ok() {
                *self.main.borrow_mut() = Some(handle);
                *self.driven.borrow_mut() = Some(handle.into());
                cx.activate(true);
                return;
            }
        }
        let mut env = self.env.borrow().clone();
        // The start's `--target` and `--state` belong to the window the start opened; another connection's window starts plain.
        let start_target = env
            .target
            .as_deref()
            .map(desk_model::TargetId::new)
            .filter(|t| ConnId::of_target(t) == conn);
        env.target = match &conn {
            ConnId::Target(id) => Some(id.as_str().to_string()),
            ConnId::Computer => start_target.map(|t| t.as_str().to_string()),
        };
        if !self.mains.borrow().is_empty() || self.manager.borrow().is_some() {
            env.state = None;
        }
        self.open_window(conn, env, page, cx);
    }

    fn remember(&self, conn: &ConnId, cx: &mut App) {
        let clients = self.env.borrow().clients.clone();
        let key = conn.key();
        cx.background_spawn(async move {
            let mut settings = clients.settings.load().await.unwrap_or_default();
            if settings.last_connection.as_deref() != Some(key.as_str()) {
                settings.last_connection = Some(key);
                let _ = clients.settings.save(settings).await;
            }
        })
        .detach();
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

    /// The app was asked to come forward with no page named (ia-S71): the Dock icon, a second launch, the desktop file. An open window
    /// comes forward; with none, the start's choice opens (the Connection Manager, or the last connection's window).
    pub fn reopen(self: &Rc<Self>, cx: &mut App) {
        let (main, manager) = (
            self.main_window(cx).is_some(),
            self.manager_window(cx).is_some(),
        );
        match reopen_choice(main, manager) {
            Reopen::Main => self.open_main(None, cx),
            Reopen::Manager => self.open_manager(cx),
            Reopen::Start => self.start(false, cx),
        }
    }

    /// Check for Updates…: Settings > General > Updates, with the check started (the Rust updater is the page's own: it shows the
    /// answer in the same card the button does).
    pub fn check_for_updates(self: &Rc<Self>, cx: &mut App) {
        // With an updater the Software Update window opens and checks (updates-S01, S17); a world with none keeps Settings' own.
        if desk_ui::updates::is_installed(cx) {
            self.show_update(desk_ui::updates::Show::Check, cx);
        } else if Self::settings_is_a_window(cx) {
            if let Some(handle) = self.open_settings(cx) {
                let _ = handle.update(cx, |view, _, cx| view.check_for_updates(cx));
            }
        } else {
            self.open_main(Some(desk_ui::PageId::Settings), cx);
        }
    }

    /// The Software Update window (one, reused). The test driver follows it (the hub tells `driven` when it opens).
    pub fn show_update(self: &Rc<Self>, how: desk_ui::updates::Show, cx: &mut App) {
        desk_ui::updates::show(how, cx);
    }

    /// Brings the connection window in use forward, on `page` when one is named (the tray, the menus); with none open, `page` opens in
    /// Colima's window, and no page opens the Connection Manager. Settings is its own window where the app says so.
    pub fn open_main(self: &Rc<Self>, page: Option<desk_ui::PageId>, cx: &mut App) {
        if page == Some(desk_ui::PageId::Settings) && Self::settings_is_a_window(cx) {
            self.open_settings(cx);
            return;
        }
        if let Some(handle) = self.main_window(cx) {
            let conn = self
                .mains
                .borrow()
                .iter()
                .find(|(_, h)| h.window_id() == handle.window_id())
                .map(|(c, _)| c.clone());
            if let Some(conn) = conn {
                self.open_connection(conn, page, cx);
                return;
            }
        }
        match page {
            Some(page) => self.open_connection(ConnId::Computer, Some(page), cx),
            None => self.open_manager(cx),
        }
    }

    /// Opens a connection window.
    fn open_window(
        self: &Rc<Self>,
        conn: ConnId,
        env: ShellEnv,
        page: Option<desk_ui::PageId>,
        cx: &mut App,
    ) {
        // First run, when the start asked for it (not finished yet), is the page of Colima's first window; later windows open on Overview (ia-S45).
        let first_run = page.is_none()
            && conn == ConnId::Computer
            && self.page.get() == desk_ui::PageId::FirstRun;
        if first_run {
            self.page.set(desk_ui::PageId::Containers);
        }
        // Every connection's window opens on Overview (ia-S45), Colima's first window on the first run while it is not done.
        let mut first = page.unwrap_or(if first_run {
            desk_ui::PageId::FirstRun
        } else {
            desk_ui::PageId::Overview
        });
        // Where Settings is a window of its own the main window never opens on it (`--page settings` opens the window beside Containers).
        let settings_too = first == desk_ui::PageId::Settings && Self::settings_is_a_window(cx);
        if settings_too {
            first = desk_ui::PageId::Overview;
        }
        let (w, h) = self.size;
        let bounds = self.next_bounds.take().unwrap_or_else(|| {
            // Each further window steps down and right from the centred one, as new windows cascade on the Mac.
            let step = px(28.0 * self.mains.borrow().len() as f32);
            let mut b = Bounds::centered(None, size(px(w as f32), px(h as f32)), cx);
            b.origin.x += step;
            b.origin.y += step;
            b
        });
        let options = desk_ui::main_window_options(bounds, &first_title(first));
        match cx.open_window(options, move |window, cx| {
            crate::frame_log::start_from_env(window);
            cx.new(|cx| Shell::new(env, first, window, cx))
        }) {
            Ok(handle) => {
                *self.main.borrow_mut() = Some(handle);
                self.mains.borrow_mut().retain(|(c, _)| *c != conn);
                self.mains.borrow_mut().push((conn, handle));
                *self.driven.borrow_mut() = Some(handle.into());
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

    /// The demo app's scenario switch (ia-S40): the windows show `env` from now on. Every window closes and the Connection Manager opens
    /// on the new world, where the old window stood (it opens first, so the app never sees its last window close). `page` is the page a
    /// connection window opens on next.
    pub fn replace_world(self: &Rc<Self>, env: ShellEnv, page: desk_ui::PageId, cx: &mut App) {
        *self.env.borrow_mut() = env;
        self.page.set(page);
        let mut old: Vec<AnyWindowHandle> = self
            .mains
            .borrow()
            .iter()
            .map(|(_, h)| (*h).into())
            .collect();
        if let Some(m) = self.manager.borrow().as_ref() {
            old.push((*m).into());
        }
        if let Some(settings) = self.settings_window(cx) {
            let _ = settings.update(cx, |_, window, _| window.remove_window());
            *self.settings.borrow_mut() = None;
        }
        self.mains.borrow_mut().clear();
        *self.main.borrow_mut() = None;
        *self.manager.borrow_mut() = None;
        self.open_manager(cx);
        for w in old {
            let _ = w.update(cx, |_, window, _| window.remove_window());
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
                let all: Vec<AnyWindowHandle> = self
                    .mains
                    .borrow()
                    .iter()
                    .map(|(_, h)| (*h).into())
                    .collect();
                for w in all {
                    let _ = w.update(cx, |_, window, _| window.remove_window());
                }
                if let Some(m) = self.manager_window(cx) {
                    let _ = m.update(cx, |_, window, _| window.remove_window());
                }
            }
            HostCommand::ClosePanel => {}
            HostCommand::OpenConnection(id) => {
                self.open_connection(ConnId::of_target(&id), None, cx)
            }
            HostCommand::OpenManager => self.open_manager(cx),
            HostCommand::CheckForUpdates => self.check_for_updates(cx),
            HostCommand::OpenUpdate => self.show_update(desk_ui::updates::Show::Current, cx),
        }
    }

    /// A window of the demo closed: the lists and the driven window forget it (the demo decides itself whether to quit).
    pub fn window_closed_demo(&self, cx: &mut App) {
        let open: Vec<_> = cx.windows().iter().map(|w| w.window_id()).collect();
        self.mains
            .borrow_mut()
            .retain(|(_, h)| open.contains(&h.window_id()));
        if self
            .manager
            .borrow()
            .is_some_and(|m| !open.contains(&m.window_id()))
        {
            *self.manager.borrow_mut() = None;
        }
        let driven_open = self
            .driven
            .borrow()
            .is_some_and(|d| open.contains(&d.window_id()));
        if !driven_open {
            let next: Option<AnyWindowHandle> = self
                .main_window(cx)
                .map(Into::into)
                .or_else(|| self.manager.borrow().map(Into::into));
            *self.driven.borrow_mut() = next;
        }
    }

    /// The last main window went away: the app stays in the tray when there is one, and quits when there is none.
    pub fn window_closed(self: &Rc<Self>, cx: &mut App) {
        if self.settings_window(cx).is_none() {
            *self.settings.borrow_mut() = None;
        }
        {
            let open: Vec<_> = cx.windows().iter().map(|w| w.window_id()).collect();
            self.mains
                .borrow_mut()
                .retain(|(_, h)| open.contains(&h.window_id()));
            if self
                .manager
                .borrow()
                .is_some_and(|m| !open.contains(&m.window_id()))
            {
                *self.manager.borrow_mut() = None;
            }
        }
        let main_open = self.main_window(cx).is_some();
        if !main_open {
            *self.main.borrow_mut() = None;
            if let Some(backend) = &self.backend {
                backend.set_window_open(false);
            }
        }
        // The driver goes on with a window that is still open.
        let next: Option<AnyWindowHandle> = self
            .main_window(cx)
            .map(Into::into)
            .or_else(|| self.manager.borrow().map(Into::into));
        let driven_open = self
            .driven
            .borrow()
            .is_some_and(|d| cx.windows().iter().any(|w| w.window_id() == d.window_id()));
        if !driven_open {
            *self.driven.borrow_mut() = next;
        }
        // The Settings window alone keeps the app in front of the person; only when the last window of any kind is gone does the app
        // decide between the tray and quitting.
        let update_open = cx
            .try_global::<desk_ui::updates::UpdateHub>()
            .cloned()
            .is_some_and(|hub| hub.window(cx).is_some());
        if main_open
            || self.manager.borrow().is_some()
            || self.settings.borrow().is_some()
            || update_open
        {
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
    use desk_ui::shell::{command_for, manager_chords, Command};

    /// A Ctl on a fake world, in the test app.
    fn ctl(cx: &mut gpui::TestAppContext) -> Rc<Ctl> {
        castle_kit::test_id::enable();
        cx.executor().allow_parking();
        cx.update(|cx| {
            cx.set_global(castle_kit::Theme::new(castle_tokens::Appearance::Light));
            desk_ui::init(cx, castle_tokens::Appearance::Light).expect("the kit starts");
        });
        let world = desk_fakes::World::load("remote").unwrap();
        let env = ShellEnv {
            clients: world.clients(),
            world: desk_ui::WorldInfo {
                name: world.name().to_string(),
                summary: world.summary(),
            },
            target: None,
            state: None,
        };
        Ctl::new(env, desk_ui::PageId::Containers, (1280, 800), None)
    }

    /// CASE-IA-24 (ia-S07, ia-S26, ia-S39): a connection has one window: opening it again brings that one forward; another connection
    /// opens its own; the manager is at most one. The chords of the manager: ⇧⌘1 and ⇧⌘K (Ctrl+Shift+1 and Ctrl+Shift+K), each bound once,
    /// and Ctrl+Shift+2 no longer chooses a connection.
    #[gpui::test]
    fn case_ia_24_one_window_per_connection_and_the_manager_chords(cx: &mut gpui::TestAppContext) {
        let ctl = ctl(cx);
        let ssh = ConnId::Target(desk_model::TargetId::new("docker/ssh://deploy@prod-1"));
        cx.update(|cx| ctl.open_connection(ConnId::Computer, None, cx));
        cx.run_until_parked();
        let first = ctl
            .window_of(&ConnId::Computer, &cx.app.borrow())
            .expect("Colima's window");
        cx.update(|cx| ctl.open_connection(ConnId::Computer, Some(desk_ui::PageId::Images), cx));
        cx.run_until_parked();
        assert_eq!(ctl.mains.borrow().len(), 1, "the same window");
        assert_eq!(
            ctl.window_of(&ConnId::Computer, &cx.app.borrow()),
            Some(first)
        );
        let page = first
            .read_with(cx, |s, _| s.page())
            .expect("the window is open");
        assert_eq!(
            page,
            desk_ui::PageId::Images,
            "brought forward on the page asked"
        );
        cx.update(|cx| ctl.open_connection(ssh.clone(), None, cx));
        cx.run_until_parked();
        assert_eq!(ctl.mains.borrow().len(), 2, "a window of its own");
        let host = ctl.window_of(&ssh, &cx.app.borrow()).unwrap();
        let target = host.read_with(cx, |s, _| s.target()).unwrap();
        assert_eq!(
            target,
            Some(desk_model::TargetId::new("docker/ssh://deploy@prod-1"))
        );
        // A window's ask reaches the app the same way.
        cx.update(|cx| {
            ctl.ask(
                Ask::Open {
                    conn: ssh.clone(),
                    page: None,
                },
                cx,
            )
        });
        cx.run_until_parked();
        assert_eq!(ctl.mains.borrow().len(), 2);
        cx.update(|cx| ctl.open_manager(cx));
        cx.update(|cx| ctl.ask(Ask::Manager, cx));
        cx.run_until_parked();
        let windows = cx.update(|cx| cx.windows().len());
        assert_eq!(windows, 3, "two connections and one manager");
        // The last connection is kept.
        let saved =
            futures_lite::future::block_on(ctl.env.borrow().clients.settings.load()).unwrap();
        assert_eq!(saved.last_connection.as_deref(), Some(ssh.key().as_str()));

        // The chords.
        use castle_kit::key_chord::Platform;
        for platform in [Platform::Linux, Platform::Mac] {
            let all = desk_ui::shell::all_chords(platform);
            for chord in manager_chords() {
                assert_eq!(all.iter().filter(|(c, _)| *c == chord).count(), 1);
            }
        }
        let linux =
            |s: &'static str| command_for(&gpui::Keystroke::parse(s).unwrap(), Platform::Linux);
        assert_eq!(linux("ctrl-shift-1"), Some(Command::OpenManager));
        assert_eq!(linux("ctrl-shift-k"), Some(Command::OpenManager));
        assert_eq!(linux("ctrl-shift-o"), Some(Command::OpenManager));
        assert_eq!(linux("ctrl-shift-2"), None);
        let mac = |s: &'static str| command_for(&gpui::Keystroke::parse(s).unwrap(), Platform::Mac);
        assert_eq!(mac("cmd-shift-1"), Some(Command::OpenManager));
        assert_eq!(mac("cmd-shift-k"), Some(Command::OpenManager));
    }

    /// ia-S71: the Dock icon (the Mac) or a second launch (Linux) with every window closed opens the start's window, never nothing.
    #[test]
    fn case_ia_55_coming_forward_with_no_window_opens_the_start_window() {
        assert_eq!(reopen_choice(false, false), Reopen::Start);
        assert_eq!(reopen_choice(false, true), Reopen::Manager);
        assert_eq!(reopen_choice(true, true), Reopen::Main);
        assert_eq!(reopen_choice(true, false), Reopen::Main);
    }

    #[test]
    fn case_wire_73_closing_the_last_window_keeps_the_app_with_a_tray_and_quits_without_one() {
        assert!(stays_after_last_window(Availability::Available));
        assert!(!stays_after_last_window(Availability::Missing));
        // Not asked yet counts as no tray: a window that closes before the tray answered must not leave a process nobody can reach.
        assert!(!stays_after_last_window(Availability::Unknown));
    }
}
