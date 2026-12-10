// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The data the tray speaks in, the same on every system: what the icon shows, the menu, the events back, and the options.
//! The Linux service ([`crate::linux::tray`]) draws it; the app builds a [`TrayState`] from its menubar state on any system.

use std::time::Duration;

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
