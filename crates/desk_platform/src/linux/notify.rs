// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! linux::notify: desktop notifications over `org.freedesktop.Notifications` (the Desktop Notifications specification; GNOME Shell,
//! KDE Plasma, dunst, mako and the rest serve it), with buttons that open a page.
//!
//! * Do not disturb is respected two ways: the app's own switch ([`Notifier::set_do_not_disturb`], fed by Settings) and the server's
//!   `Inhibited` property (Plasma sets it for its own do-not-disturb; a server without it counts as not inhibited). Either one holds the
//!   notification back: [`Delivery::Suppressed`] says which. GNOME's "Do Not Disturb" hides banners in the shell itself.
//! * Actions are offered only when the server lists the `actions` capability; the clicked key comes back in [`Reply::Action`]. The key
//!   `default` is a click on the notification's own body (the freedesktop name for it).

use async_io::Timer;
use futures_lite::{future, StreamExt as _};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use zbus::zvariant::Value;

#[derive(Debug, thiserror::Error)]
pub enum NotifyError {
    #[error("No notification service is running on this desktop: {0}")]
    NoService(String),
    #[error("The notification service refused the notification: {0}")]
    Refused(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Urgency {
    Low = 0,
    Normal = 1,
    /// Stays until dismissed on most servers.
    Critical = 2,
}

/// One button: `key` comes back when it is pressed, `label` is what the person reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Action {
    pub key: String,
    pub label: String,
}

#[derive(Clone, Debug)]
pub struct Notification {
    pub summary: String,
    pub body: String,
    pub urgency: Urgency,
    pub actions: Vec<Action>,
    /// Replace the notification with this id (a status that updates) instead of stacking a new one.
    pub replaces: Option<u32>,
}

impl Notification {
    pub fn new(summary: impl Into<String>, body: impl Into<String>) -> Self {
        Self {
            summary: summary.into(),
            body: body.into(),
            urgency: Urgency::Normal,
            actions: Vec::new(),
            replaces: None,
        }
    }
    pub fn action(mut self, key: impl Into<String>, label: impl Into<String>) -> Self {
        self.actions.push(Action {
            key: key.into(),
            label: label.into(),
        });
        self
    }
}

/// Why a notification was held back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
    /// The app's own Do not disturb switch is on.
    AppDoNotDisturb,
    /// The desktop says it is inhibited (its own Do not disturb).
    DesktopDoNotDisturb,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delivery {
    Sent(u32),
    Suppressed(Held),
}

/// What happened to a sent notification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    /// A button (or `default`, the body) was pressed.
    Action(String),
    /// It went away: 1 expired, 2 dismissed by the person, 3 closed by a call, 4 undefined (the spec's reasons).
    Closed(u32),
    /// Nothing happened within the wait.
    TimedOut,
}

#[zbus::proxy(
    interface = "org.freedesktop.Notifications",
    default_service = "org.freedesktop.Notifications",
    default_path = "/org/freedesktop/Notifications"
)]
trait Notifications {
    #[allow(clippy::too_many_arguments)]
    fn notify(
        &self,
        app_name: &str,
        replaces_id: u32,
        app_icon: &str,
        summary: &str,
        body: &str,
        actions: &[&str],
        hints: HashMap<&str, Value<'_>>,
        expire_timeout: i32,
    ) -> zbus::Result<u32>;
    fn get_capabilities(&self) -> zbus::Result<Vec<String>>;
    #[zbus(signal)]
    fn action_invoked(&self, id: u32, action_key: String) -> zbus::Result<()>;
    #[zbus(signal)]
    fn notification_closed(&self, id: u32, reason: u32) -> zbus::Result<()>;
}

/// Sends notifications. Cheap to clone: the do-not-disturb switch is shared by the clones.
#[derive(Clone, Debug)]
pub struct Notifier {
    address: Option<String>,
    dnd: Arc<AtomicBool>,
}

impl Default for Notifier {
    fn default() -> Self {
        Self::new()
    }
}

impl Notifier {
    /// On the person's own session bus.
    pub fn new() -> Self {
        Self {
            address: None,
            dnd: Arc::default(),
        }
    }

    /// On the bus at `address` (a test's private bus).
    pub fn on_bus(address: impl Into<String>) -> Self {
        Self {
            address: Some(address.into()),
            dnd: Arc::default(),
        }
    }

    pub fn set_do_not_disturb(&self, on: bool) {
        self.dnd.store(on, Ordering::SeqCst);
    }

    pub fn do_not_disturb(&self) -> bool {
        self.dnd.load(Ordering::SeqCst)
    }

    async fn connect(&self) -> Result<zbus::Connection, NotifyError> {
        let no = |e: zbus::Error| NotifyError::NoService(e.to_string());
        match &self.address {
            Some(a) => zbus::connection::Builder::address(a.as_str())
                .map_err(no)?
                .build()
                .await
                .map_err(no),
            None => zbus::Connection::session().await.map_err(no),
        }
    }

    /// Sends `n` unless Do not disturb holds it back.
    pub fn send(&self, n: &Notification) -> Result<Delivery, NotifyError> {
        future::block_on(self.send_inner(n, None)).map(|(d, _)| d)
    }

    /// Sends `n`, then waits up to `wait` for a button, the body or a dismissal. A held notification returns at once with
    /// [`Reply::TimedOut`].
    pub fn send_and_wait(
        &self,
        n: &Notification,
        wait: Duration,
    ) -> Result<(Delivery, Reply), NotifyError> {
        future::block_on(self.send_inner(n, Some(wait)))
    }

    async fn send_inner(
        &self,
        n: &Notification,
        wait: Option<Duration>,
    ) -> Result<(Delivery, Reply), NotifyError> {
        if self.do_not_disturb() {
            return Ok((Delivery::Suppressed(Held::AppDoNotDisturb), Reply::TimedOut));
        }
        let connection = self.connect().await?;
        let refused = classify;
        let proxy = NotificationsProxy::new(&connection)
            .await
            .map_err(|e| NotifyError::NoService(e.to_string()))?;
        if inhibited(&connection).await {
            return Ok((
                Delivery::Suppressed(Held::DesktopDoNotDisturb),
                Reply::TimedOut,
            ));
        }
        // Listen before sending, so a quick click is not missed.
        let mut actions = proxy.receive_action_invoked().await.map_err(refused)?;
        let mut closed = proxy.receive_notification_closed().await.map_err(refused)?;

        let caps = proxy.get_capabilities().await.unwrap_or_default();
        let can_act = caps.iter().any(|c| c == "actions");
        let pairs: Vec<&str> = if can_act {
            n.actions
                .iter()
                .flat_map(|a| [a.key.as_str(), a.label.as_str()])
                .collect()
        } else {
            Vec::new()
        };
        let mut hints: HashMap<&str, Value<'_>> = HashMap::new();
        hints.insert("urgency", Value::from(n.urgency as u8));
        hints.insert("desktop-entry", Value::from("colima-desk"));
        let id = proxy
            .notify(
                "Colima Desk",
                n.replaces.unwrap_or(0),
                "colima-desk",
                &n.summary,
                &n.body,
                &pairs,
                hints,
                -1,
            )
            .await
            .map_err(refused)?;
        let Some(wait) = wait else {
            return Ok((Delivery::Sent(id), Reply::TimedOut));
        };

        enum Ev {
            Action(String),
            Closed(u32),
            Timeout,
        }
        let timeout = async {
            Timer::after(wait).await;
            Ev::Timeout
        };
        let events = async {
            loop {
                let next = future::or(
                    async {
                        let m = actions.next().await?;
                        let a = m.args().ok()?;
                        (a.id == id).then_some(Ev::Action(a.action_key))
                    },
                    async {
                        let m = closed.next().await?;
                        let a = m.args().ok()?;
                        (a.id == id).then_some(Ev::Closed(a.reason))
                    },
                )
                .await;
                if let Some(ev) = next {
                    return ev;
                }
            }
        };
        let reply = match future::or(events, timeout).await {
            Ev::Action(k) => Reply::Action(k),
            Ev::Closed(r) => Reply::Closed(r),
            Ev::Timeout => Reply::TimedOut,
        };
        Ok((Delivery::Sent(id), reply))
    }
}

/// A missing service (nobody owns the name) is "no service"; anything else is the server saying no.
fn classify(e: zbus::Error) -> NotifyError {
    let text = e.to_string();
    if text.contains("ServiceUnknown") || text.contains("NameHasNoOwner") {
        NotifyError::NoService(
            "nothing serves org.freedesktop.Notifications; start a notification daemon".into(),
        )
    } else {
        NotifyError::Refused(text)
    }
}

/// The server's `Inhibited` property (a draft addition to the specification that Plasma implements); false when absent.
async fn inhibited(connection: &zbus::Connection) -> bool {
    let Ok(props) = zbus::fdo::PropertiesProxy::builder(connection)
        .destination("org.freedesktop.Notifications")
        .and_then(|b| b.path("/org/freedesktop/Notifications"))
    else {
        return false;
    };
    let Ok(props) = props.build().await else {
        return false;
    };
    let Ok(name) = zbus::names::InterfaceName::try_from("org.freedesktop.Notifications") else {
        return false;
    };
    match props.get(name, "Inhibited").await {
        Ok(v) => bool::try_from(v).unwrap_or(false),
        Err(_) => false,
    }
}
