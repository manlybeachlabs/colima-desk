// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The tray icon (docs/spec-linux-platform.md, `linux-S25`..`S05`, `S12`, `S15`, `S16`): a StatusNotifierItem and its DBusMenu over the
//! session bus, with `ksni` on `zbus` (pure Rust, no C library).
//!
//! This crate knows no other `desk_*` crate: the app turns its menubar state into a [`TrayState`] and the [`TrayEvent`]s back into
//! actions (`desk_state::menubar`; the ids of [`TrayEntry::Item`] are the same ids as its `MenuEntry`).
//!
//! * [`TrayService::start`] starts one thread. It looks for a StatusNotifierWatcher with a host (KDE, XFCE, Cinnamon, GNOME with the
//!   AppIndicator extension), registers the icon when there is one, drops it when the watcher goes away and registers again when it returns.
//!   Every change of that is a [`TrayEvent::Availability`]. With no tray nothing waits and nothing fails.
//! * [`TrayService::update`] sends the new icon state, tooltip and menu.
//! * The glyph is drawn here as ARGB pixmaps in light and dark, so the icon needs no icon theme (linux-S27).

use ksni::blocking::{Handle, TrayMethods};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread::JoinHandle,
    time::Duration,
};

/// What the icon shows (menubar-S01..S04). Same four states as `desk_state::menubar::IconState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayIcon {
    Running,
    Changing,
    Stopped,
    Error,
}

/// One line of the tray menu; the same shape as `desk_state::menubar::MenuEntry`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrayEntry {
    Header(String),
    Item {
        id: String,
        label: String,
        enabled: bool,
    },
    Submenu {
        label: String,
        items: Vec<TrayEntry>,
    },
    Separator,
}

/// Everything the tray shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrayState {
    pub icon: TrayIcon,
    /// The tooltip, which is also what a screen reader says ("Colima running").
    pub tooltip: String,
    pub menu: Vec<TrayEntry>,
}

impl Default for TrayState {
    fn default() -> Self {
        Self {
            icon: TrayIcon::Stopped,
            tooltip: "Colima stopped".into(),
            menu: vec![],
        }
    }
}

/// Whether the desktop has a tray (a StatusNotifierWatcher with a host).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Availability {
    Available,
    Missing,
}

/// What happens at the tray.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrayEvent {
    /// The tray was found, or lost (also sent once at the start).
    Availability(Availability),
    /// A click on the icon: open or close the panel. `x`, `y` are the pointer in screen pixels (0, 0 when the desktop does not say).
    TogglePanel { x: i32, y: i32 },
    /// A middle click: open the window.
    OpenWindow,
    /// An item of the tray menu, by its id.
    Menu(String),
    /// The tray menu is about to show: read the machines again.
    MenuAboutToShow,
}

/// How the service behaves; the defaults are the app's.
#[derive(Clone, Debug)]
pub struct TrayOptions {
    /// How often to look for a watcher that came or went.
    pub poll: Duration,
    /// The id of the item (`linux-S25`).
    pub id: String,
    pub title: String,
}

impl Default for TrayOptions {
    fn default() -> Self {
        Self {
            poll: Duration::from_secs(2),
            id: "colima-desk".into(),
            title: "Colima Desk".into(),
        }
    }
}

const WATCHER: &str = "org.kde.StatusNotifierWatcher";

/// True when a StatusNotifierWatcher owns its name and says a host is registered.
pub fn detect(connection: &zbus::blocking::Connection) -> Availability {
    let found = (|| -> zbus::Result<bool> {
        let dbus = zbus::blocking::fdo::DBusProxy::new(connection)?;
        let name: zbus::names::BusName<'_> = WATCHER.try_into()?;
        if !dbus.name_has_owner(name)? {
            return Ok(false);
        }
        let proxy =
            zbus::blocking::Proxy::new(connection, WATCHER, "/StatusNotifierWatcher", WATCHER)?;
        proxy.get_property::<bool>("IsStatusNotifierHostRegistered")
    })();
    if found.unwrap_or(false) {
        Availability::Available
    } else {
        Availability::Missing
    }
}

/// Whether the desktop prefers a dark appearance (the XDG desktop portal's `color-scheme`: 1 is dark, 2 light); `None` when it does not say.
pub fn prefers_dark(connection: &zbus::blocking::Connection) -> Option<bool> {
    let proxy = zbus::blocking::Proxy::new(
        connection,
        "org.freedesktop.portal.Desktop",
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.Settings",
    )
    .ok()?;
    let reply = proxy
        .call_method("Read", &("org.freedesktop.appearance", "color-scheme"))
        .ok()?;
    let body = reply.body();
    let value: zbus::zvariant::OwnedValue = body.deserialize().ok()?;
    let mut inner: zbus::zvariant::Value<'_> = (*value).try_clone().ok()?;
    while let zbus::zvariant::Value::Value(v) = inner {
        inner = *v;
    }
    match inner {
        zbus::zvariant::Value::U32(1) => Some(true),
        zbus::zvariant::Value::U32(2) => Some(false),
        _ => None,
    }
}

/// The pixmap sizes sent (linux-S27).
pub const PIXMAP_SIZES: [i32; 3] = [22, 32, 48];

/// The glyph as ARGB32 pixels in network byte order (the SNI format) in `size` square.
///
/// A ring with a dot in it. Whole while running, 60% while changing, 35% when stopped; an error carries a badge dot at the bottom right.
/// `dark_panel`: the panel behind the icon is dark, so the glyph is light (and the other way round).
pub fn glyph(icon: TrayIcon, dark_panel: bool, size: i32) -> Vec<u8> {
    let (r, g, b) = if dark_panel {
        (0xF2u8, 0xF2u8, 0xF2u8)
    } else {
        (0x20, 0x20, 0x20)
    };
    let strength = match icon {
        TrayIcon::Running | TrayIcon::Error => 1.0_f32,
        TrayIcon::Changing => 0.6,
        TrayIcon::Stopped => 0.35,
    };
    let s = size as f32;
    let c = s / 2.0;
    let (outer, ring, dot) = (s * 0.44, s * 0.11, s * 0.2);
    let badge = (icon == TrayIcon::Error).then_some((s * 0.74, s * 0.74, s * 0.2));
    let mut data = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let d = ((px - c).powi(2) + (py - c).powi(2)).sqrt();
            // one pixel of soft edge
            let cover = |inside: f32| (inside + 0.5).clamp(0.0, 1.0);
            let ring_a = cover(outer - d).min(cover(d - (outer - ring)));
            let dot_a = cover(dot - d);
            let mut a = ring_a.max(dot_a) * strength;
            if let Some((bx, by, br)) = badge {
                let bd = ((px - bx).powi(2) + (py - by).powi(2)).sqrt();
                // a clear ring round the badge, then the red dot
                if bd < br + 1.0 {
                    let red = cover(br - bd);
                    a *= 1.0 - red;
                    if red > 0.0 {
                        let total = (a + red).min(1.0);
                        data.extend_from_slice(&[(total * 255.0) as u8, 0xE5, 0x48, 0x4D]);
                        continue;
                    }
                }
            }
            data.extend_from_slice(&[(a * 255.0).round() as u8, r, g, b]);
        }
    }
    data
}

/// The icon in every size, as ksni wants it.
pub fn pixmaps(icon: TrayIcon, dark_panel: bool) -> Vec<ksni::Icon> {
    PIXMAP_SIZES
        .iter()
        .map(|&size| ksni::Icon {
            width: size,
            height: size,
            data: glyph(icon, dark_panel, size),
        })
        .collect()
}

struct Model {
    state: TrayState,
    dark_panel: bool,
    options: TrayOptions,
    events: async_channel::Sender<TrayEvent>,
}

impl Model {
    fn send(&self, event: TrayEvent) {
        // An unbounded channel: a full or closed one means the app is gone, and the tray has nobody to tell.
        let _ = self.events.try_send(event);
    }
}

fn to_item(entry: &TrayEntry) -> ksni::MenuItem<Model> {
    use ksni::menu::{StandardItem, SubMenu};
    match entry {
        TrayEntry::Header(text) => StandardItem {
            label: text.clone(),
            enabled: false,
            ..Default::default()
        }
        .into(),
        TrayEntry::Item { id, label, enabled } => {
            let id = id.clone();
            StandardItem {
                label: label.clone(),
                enabled: *enabled,
                activate: Box::new(move |m: &mut Model| m.send(TrayEvent::Menu(id.clone()))),
                ..Default::default()
            }
            .into()
        }
        TrayEntry::Submenu { label, items } => SubMenu {
            label: label.clone(),
            submenu: items.iter().map(to_item).collect(),
            ..Default::default()
        }
        .into(),
        TrayEntry::Separator => ksni::MenuItem::Separator,
    }
}

impl ksni::Tray for Model {
    fn id(&self) -> String {
        self.options.id.clone()
    }
    fn title(&self) -> String {
        self.options.title.clone()
    }
    fn category(&self) -> ksni::Category {
        ksni::Category::ApplicationStatus
    }
    fn status(&self) -> ksni::Status {
        if self.state.icon == TrayIcon::Error {
            ksni::Status::NeedsAttention
        } else {
            ksni::Status::Active
        }
    }
    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        pixmaps(self.state.icon, self.dark_panel)
    }
    fn attention_icon_pixmap(&self) -> Vec<ksni::Icon> {
        pixmaps(self.state.icon, self.dark_panel)
    }
    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip {
            title: self.state.tooltip.clone(),
            ..Default::default()
        }
    }
    fn activate(&mut self, x: i32, y: i32) {
        self.send(TrayEvent::TogglePanel { x, y });
    }
    fn secondary_activate(&mut self, _x: i32, _y: i32) {
        self.send(TrayEvent::OpenWindow);
    }
    fn menu_about_to_show(&mut self) {
        self.send(TrayEvent::MenuAboutToShow);
    }
    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        self.state.menu.iter().map(to_item).collect()
    }
}

struct Shared {
    state: Mutex<TrayState>,
    dark_panel: AtomicBool,
    handle: Mutex<Option<Handle<Model>>>,
    stop: AtomicBool,
}

/// The running tray service. Dropping it removes the icon and stops its thread.
pub struct TrayService {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl TrayService {
    /// Starts looking for a tray. Events go to `events` (use an unbounded channel); the first one is the [`Availability`] found.
    pub fn start(
        events: async_channel::Sender<TrayEvent>,
        initial: TrayState,
        options: TrayOptions,
    ) -> Self {
        let shared = Arc::new(Shared {
            state: Mutex::new(initial),
            dark_panel: AtomicBool::new(true),
            handle: Mutex::new(None),
            stop: AtomicBool::new(false),
        });
        let thread = {
            let shared = shared.clone();
            std::thread::Builder::new()
                .name("tray".into())
                .spawn(move || run(shared, events, options))
                .ok()
        };
        Self { shared, thread }
    }

    /// Shows a new state: icon, tooltip and menu.
    pub fn update(&self, state: TrayState) {
        *self.shared.state.lock().unwrap() = state.clone();
        if let Some(handle) = self.shared.handle.lock().unwrap().as_ref() {
            handle.update(|m| m.state = state);
        }
    }

    /// Removes the icon and stops the thread.
    pub fn stop(mut self) {
        self.finish();
    }

    fn finish(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for TrayService {
    fn drop(&mut self) {
        self.finish();
    }
}

fn run(shared: Arc<Shared>, events: async_channel::Sender<TrayEvent>, options: TrayOptions) {
    let mut last: Option<Availability> = None;
    let mut connection: Option<zbus::blocking::Connection> = None;
    while !shared.stop.load(Ordering::SeqCst) {
        if connection.is_none() {
            connection = zbus::blocking::Connection::session().ok();
        }
        let now = connection
            .as_ref()
            .map(detect)
            .unwrap_or(Availability::Missing);
        if let Some(c) = &connection {
            // The glyph follows the desktop's colour scheme; a panel is dark unless the desktop says it prefers light.
            let dark = prefers_dark(c).unwrap_or(true);
            if shared.dark_panel.swap(dark, Ordering::SeqCst) != dark {
                let state = shared.state.lock().unwrap().clone();
                if let Some(h) = shared.handle.lock().unwrap().as_ref() {
                    h.update(|m| {
                        m.dark_panel = dark;
                        m.state = state;
                    });
                }
            }
        }
        let has_icon = shared.handle.lock().unwrap().is_some();
        match (now, has_icon) {
            (Availability::Available, false) => {
                let model = Model {
                    state: shared.state.lock().unwrap().clone(),
                    dark_panel: shared.dark_panel.load(Ordering::SeqCst),
                    options: options.clone(),
                    events: events.clone(),
                };
                match model.assume_sni_available(false).spawn() {
                    Ok(handle) => {
                        // An update that came while the icon was registering is applied now (the slot is held, so none slips by).
                        let mut slot = shared.handle.lock().unwrap();
                        let latest = shared.state.lock().unwrap().clone();
                        handle.update(|m| m.state = latest);
                        *slot = Some(handle);
                    }
                    // Registering failed (the watcher left again): it is no tray yet, and the next look tries again.
                    Err(_) => {
                        if last != Some(Availability::Missing) {
                            last = Some(Availability::Missing);
                            let _ = events.try_send(TrayEvent::Availability(Availability::Missing));
                        }
                        sleep(&shared, options.poll);
                        continue;
                    }
                }
            }
            (Availability::Missing, true) => {
                if let Some(handle) = shared.handle.lock().unwrap().take() {
                    handle.shutdown().wait();
                }
            }
            _ => {}
        }
        if last != Some(now) {
            last = Some(now);
            let _ = events.try_send(TrayEvent::Availability(now));
        }
        sleep(&shared, options.poll);
    }
    if let Some(handle) = shared.handle.lock().unwrap().take() {
        handle.shutdown().wait();
    }
}

fn sleep(shared: &Shared, total: Duration) {
    let step = Duration::from_millis(50);
    let mut left = total;
    while left > Duration::ZERO && !shared.stop.load(Ordering::SeqCst) {
        let d = left.min(step);
        std::thread::sleep(d);
        left -= d;
    }
}
