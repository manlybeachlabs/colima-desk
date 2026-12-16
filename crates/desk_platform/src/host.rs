// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The desktop as the app sees it, the same on every system: start at login, notifications, opening links and files, the secret store
//! and the tray. [`Desktop::current`] gives the real ones of this system (Linux; the Mac's start at login and notifications);
//! [`Desktop::unsupported`] gives ones that do nothing and say so (another system, and tests that must not reach any desktop).
//!
//! This is the one place the choice of system is made (`cfg(target_os)` is allowed in this crate only), so the app and its pages
//! never name a system.

use crate::secrets::{MemorySecrets, SecretStore};
use crate::tray::{TrayEvent, TrayOptions, TrayState};
use std::path::Path;
use std::sync::Arc;

/// Start at login.
pub trait StartAtLogin: Send + Sync {
    /// `Some(on)` when the system can say; `None` when it cannot (a sandbox portal, or no support).
    fn is_enabled(&self) -> Option<bool>;
    /// Turns it on or off. The error is one plain sentence.
    fn set_enabled(&self, on: bool) -> Result<(), String>;
}

/// One notification: a summary, a body, and at most one button that comes back as a key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Alert {
    pub summary: String,
    pub body: String,
    /// `(key, label)` of a button that opens something in the app.
    pub action: Option<(String, String)>,
}

impl Alert {
    pub fn new(summary: impl Into<String>, body: impl Into<String>) -> Self {
        Self {
            summary: summary.into(),
            body: body.into(),
            action: None,
        }
    }

    pub fn with_action(mut self, key: impl Into<String>, label: impl Into<String>) -> Self {
        self.action = Some((key.into(), label.into()));
        self
    }
}

/// What became of an [`Alert`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sent {
    /// The desktop took it.
    Shown,
    /// Do not disturb held it back.
    Held,
    /// There is no notification service (or the system has none): one plain sentence.
    Unavailable(String),
}

pub trait Notify: Send + Sync {
    /// Sends without waiting for the person.
    fn send(&self, alert: &Alert) -> Sent;
    /// Sends, then waits up to `wait` for the button of the alert to be pressed (or the body: `"default"`). Blocks: call it from a
    /// background thread. The second value is the key of the button, when one was pressed.
    fn send_and_wait(&self, alert: &Alert, wait: std::time::Duration) -> (Sent, Option<String>);
    /// The app's own Do not disturb switch (the desktop's own is read as well).
    fn set_do_not_disturb(&self, on: bool);
}

pub trait OpenExternal: Send + Sync {
    /// An `http` or `https` link.
    fn open_url(&self, url: &str) -> Result<(), String>;
    /// A file or folder that exists, by an absolute path.
    fn open_path(&self, path: &Path) -> Result<(), String>;
}

/// A tray that runs; dropping it removes the icon.
pub trait TrayHandle: Send {
    fn update(&self, state: TrayState);
}

/// Every desktop service, behind a trait each.
#[derive(Clone)]
pub struct Desktop {
    pub autostart: Arc<dyn StartAtLogin>,
    pub notify: Arc<dyn Notify>,
    pub open: Arc<dyn OpenExternal>,
    pub secrets: Arc<dyn SecretStore>,
    /// Whether this system has a tray service at all (the Linux one looks for a host and tells through [`TrayEvent::Availability`]).
    pub has_tray_service: bool,
}

/// Where the bus is, for the notification service: `None` is the person's own session bus; tests give a private one.
#[derive(Clone, Debug, Default)]
pub struct Options {
    pub bus_address: Option<String>,
    /// The command that starts the app at login (program first).
    pub command: Vec<String>,
    /// Where the autostart entry lives (the config home); `None`: `$XDG_CONFIG_HOME`, else `$HOME/.config`.
    pub config_home: Option<std::path::PathBuf>,
}

impl Desktop {
    /// The services of this system.
    pub fn current(options: Options) -> Self {
        imp::current(options)
    }

    /// Services that do nothing and say so; the secret store is in memory. For a system without services and for tests.
    pub fn unsupported() -> Self {
        Self {
            autostart: Arc::new(Unsupported),
            notify: Arc::new(Unsupported),
            open: Arc::new(Unsupported),
            secrets: Arc::new(MemorySecrets::new()),
            has_tray_service: false,
        }
    }
}

/// Starts the tray service of this system. `None` when the system has none (the app then runs without a tray). Events go to `events`.
pub fn start_tray(
    events: async_channel::Sender<TrayEvent>,
    initial: TrayState,
    options: TrayOptions,
) -> Option<Box<dyn TrayHandle>> {
    imp::start_tray(events, initial, options)
}

/// Shows or hides the app's Dock icon (the Mac: visible while a window is open, hidden when only the menu bar item is left). Does
/// nothing on a system without a Dock.
pub fn set_dock_visible(visible: bool) {
    imp::set_dock_visible(visible);
}

struct Unsupported;

const NO_SERVICE: &str = "This system has no desktop service for it yet";

impl StartAtLogin for Unsupported {
    fn is_enabled(&self) -> Option<bool> {
        None
    }
    fn set_enabled(&self, _on: bool) -> Result<(), String> {
        Err(NO_SERVICE.into())
    }
}

impl Notify for Unsupported {
    fn send(&self, _alert: &Alert) -> Sent {
        Sent::Unavailable(NO_SERVICE.into())
    }
    fn send_and_wait(&self, _alert: &Alert, _wait: std::time::Duration) -> (Sent, Option<String>) {
        (Sent::Unavailable(NO_SERVICE.into()), None)
    }
    fn set_do_not_disturb(&self, _on: bool) {}
}

impl OpenExternal for Unsupported {
    fn open_url(&self, _url: &str) -> Result<(), String> {
        Err(NO_SERVICE.into())
    }
    fn open_path(&self, _path: &Path) -> Result<(), String> {
        Err(NO_SERVICE.into())
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use super::*;
    use crate::linux::autostart::{Autostart, Way};
    use crate::linux::notify::{Delivery, Notification, Notifier, Reply};
    use crate::linux::open::Opener;
    use crate::linux::secrets::SecretServiceStore;
    use crate::linux::tray::TrayService;

    struct LinuxAutostart(Result<Autostart, String>);

    impl StartAtLogin for LinuxAutostart {
        fn is_enabled(&self) -> Option<bool> {
            self.0.as_ref().ok()?.is_enabled()
        }
        fn set_enabled(&self, on: bool) -> Result<(), String> {
            match &self.0 {
                Ok(a) => a.set_enabled(on).map_err(|e| e.to_string()),
                Err(e) => Err(e.clone()),
            }
        }
    }

    struct LinuxNotify(Notifier);

    impl Notify for LinuxNotify {
        fn send(&self, alert: &Alert) -> Sent {
            let mut n = Notification::new(&alert.summary, &alert.body);
            if let Some((key, label)) = &alert.action {
                n = n.action(key, label);
            }
            match self.0.send(&n) {
                Ok(Delivery::Sent(_)) => Sent::Shown,
                Ok(Delivery::Suppressed(_)) => Sent::Held,
                Err(e) => Sent::Unavailable(e.to_string()),
            }
        }
        fn send_and_wait(
            &self,
            alert: &Alert,
            wait: std::time::Duration,
        ) -> (Sent, Option<String>) {
            let mut n = Notification::new(&alert.summary, &alert.body);
            if let Some((key, label)) = &alert.action {
                n = n.action(key, label);
            }
            match self.0.send_and_wait(&n, wait) {
                Ok((Delivery::Sent(_), Reply::Action(key))) => (Sent::Shown, Some(key)),
                Ok((Delivery::Sent(_), _)) => (Sent::Shown, None),
                Ok((Delivery::Suppressed(_), _)) => (Sent::Held, None),
                Err(e) => (Sent::Unavailable(e.to_string()), None),
            }
        }
        fn set_do_not_disturb(&self, on: bool) {
            self.0.set_do_not_disturb(on);
        }
    }

    struct LinuxOpen(Opener);

    impl OpenExternal for LinuxOpen {
        fn open_url(&self, url: &str) -> Result<(), String> {
            self.0.open_url(url).map_err(|e| e.to_string())
        }
        fn open_path(&self, path: &Path) -> Result<(), String> {
            self.0.open_path(path).map_err(|e| e.to_string())
        }
    }

    struct Running(TrayService);

    impl TrayHandle for Running {
        fn update(&self, state: TrayState) {
            self.0.update(state);
        }
    }

    pub fn current(options: Options) -> Desktop {
        let autostart = match options.config_home {
            Some(config_home) => Ok(Autostart::with_way(
                Way::File { config_home },
                options.command.clone(),
            )),
            None => Autostart::detect(options.command.clone()).map_err(|e| e.to_string()),
        };
        let notifier = match options.bus_address {
            Some(address) => Notifier::on_bus(address),
            None => Notifier::new(),
        };
        Desktop {
            autostart: Arc::new(LinuxAutostart(autostart)),
            notify: Arc::new(LinuxNotify(notifier)),
            open: Arc::new(LinuxOpen(Opener::detect())),
            secrets: Arc::new(SecretServiceStore::new()),
            has_tray_service: true,
        }
    }

    pub fn start_tray(
        events: async_channel::Sender<TrayEvent>,
        initial: TrayState,
        options: TrayOptions,
    ) -> Option<Box<dyn TrayHandle>> {
        Some(Box::new(Running(TrayService::start(
            events, initial, options,
        ))))
    }

    pub fn set_dock_visible(_visible: bool) {}
}

#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use crate::mac::tray::MacTray;

    impl TrayHandle for MacTray {
        fn update(&self, state: TrayState) {
            MacTray::update(self, &state);
        }
    }

    /// Start at login is the app's `SMAppService` login item and notifications go through `UNUserNotificationCenter` (`osascript`
    /// outside a bundle); links still open through GPUI, and secrets stay in memory (none is stored yet).
    pub fn current(_options: Options) -> Desktop {
        Desktop {
            autostart: Arc::new(crate::mac::login::MacLoginItem),
            notify: Arc::new(crate::mac::notify::MacNotify::new()),
            has_tray_service: true,
            ..Desktop::unsupported()
        }
    }

    /// The menu bar item; it must start on the main thread (the app's tray host does).
    pub fn start_tray(
        events: async_channel::Sender<TrayEvent>,
        initial: TrayState,
        _options: TrayOptions,
    ) -> Option<Box<dyn TrayHandle>> {
        MacTray::start(events, &initial).map(|t| Box::new(t) as Box<dyn TrayHandle>)
    }

    pub fn set_dock_visible(visible: bool) {
        crate::mac::dock::set_visible(visible);
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
mod imp {
    use super::*;

    pub fn current(_options: Options) -> Desktop {
        Desktop::unsupported()
    }

    pub fn start_tray(
        _events: async_channel::Sender<TrayEvent>,
        _initial: TrayState,
        _options: TrayOptions,
    ) -> Option<Box<dyn TrayHandle>> {
        None
    }

    pub fn set_dock_visible(_visible: bool) {}
}
