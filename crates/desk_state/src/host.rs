// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The host client: what an effect asks of the desktop around the app, the twin of `Sources/DeskKit/Clients/HostClient.swift`.
//! Today that is two things, copy a text to the clipboard and open a link in the browser. A reducer never touches either: it returns
//! an effect that calls `deps.host.copy(..)` or `deps.host.open_url(..)`, so a test says what was copied or opened and a page has one
//! way to do it (not an outbox in its state, a delegate the view peeks at, or a click handler that calls GPUI itself).
//!
//! ```ignore
//! Effect::run_with("copy id", move |deps, _send| async move { deps.host.copy(id) })
//! ```
//!
//! `Deps::live` starts with [`DetachedHost`]; `desk_ui::runtime::EffectRunner` swaps in a host that carries the request to the
//! window's own thread (a clipboard and a browser belong to it). A test uses [`RecordingHost`] and reads what came in.

use crate::deps::lock;
use crate::Effect;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// Where the desktop's answer to a question goes (the save prompt's path). Two replies are always equal, so a request can be compared.
#[derive(Clone)]
pub struct Reply<T>(pub async_channel::Sender<T>);

impl<T> Reply<T> {
    pub fn send(&self, value: T) {
        let _ = self.0.try_send(value);
    }
}
impl<T> PartialEq for Reply<T> {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}
impl<T> Eq for Reply<T> {}
impl<T> std::fmt::Debug for Reply<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Reply")
    }
}

/// One thing the app asks of the desktop.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HostRequest {
    /// Put this text on the clipboard.
    Copy(String),
    /// Open this link in the person's browser.
    OpenUrl(String),
    /// Ask where to save a file: the desktop's save prompt, started in the Downloads folder with this name. The reply is the chosen
    /// path, or `None` when the person cancelled.
    PickSavePath {
        suggested_name: String,
        reply: Reply<Option<PathBuf>>,
    },
    /// Show the app's log folder in the file manager (Help > Show Logs).
    ShowLogs,
    /// What an install step asks of the desktop (a terminal for a password); carried out by `desk_ui::install::run_effect`.
    Install(crate::install::InstallHostRequest),
}

/// The desktop's side of the app. Both calls return at once: the request is carried out where the window lives.
pub trait HostClient: Send + Sync {
    fn copy(&self, text: String) {
        self.send(HostRequest::Copy(text));
    }
    fn open_url(&self, url: String) {
        self.send(HostRequest::OpenUrl(url));
    }
    /// The desktop's save prompt: the path the person chose, `None` when they cancelled (or there is no window to ask). It waits for
    /// the person, so call it inside an effect.
    fn pick_save_path(&self, suggested_name: String) -> async_channel::Receiver<Option<PathBuf>> {
        let (tx, rx) = async_channel::bounded(1);
        self.send(HostRequest::PickSavePath {
            suggested_name,
            reply: Reply(tx),
        });
        rx
    }
    /// Shows the app's log folder (Help > Show Logs).
    fn show_logs(&self) {
        self.send(HostRequest::ShowLogs);
    }
    fn send(&self, request: HostRequest);
}

impl<A: Send + 'static> Effect<A> {
    /// Puts `text` on the clipboard (`deps.host.copy`).
    pub fn copy(text: impl Into<String>) -> Self {
        let text = text.into();
        Effect::run_with(
            "copy",
            move |deps, _send| async move { deps.host.copy(text) },
        )
    }

    /// Opens `url` in the browser (`deps.host.open_url`).
    pub fn open_url(url: impl Into<String>) -> Self {
        let url = url.into();
        Effect::run_with("open a link", move |deps, _send| async move {
            deps.host.open_url(url)
        })
    }
}

/// The host of `Deps::live` before a window takes it over: nothing carries a request out, and it says so.
pub struct DetachedHost;

impl HostClient for DetachedHost {
    fn send(&self, request: HostRequest) {
        // A question goes unanswered: the reply is dropped, so whoever waits for it hears "no".
        eprintln!("host: no window to carry out {request:?}");
    }
}

/// A host that keeps every request, for tests (`Deps::test().with_host(host.clone())`, then `host.requests()`).
#[derive(Clone, Default)]
pub struct RecordingHost(Arc<Mutex<Vec<HostRequest>>>, Arc<Mutex<Option<PathBuf>>>);

impl RecordingHost {
    pub fn new() -> Self {
        Self::default()
    }
    /// What the save prompt answers from now on (`None`: the person cancels).
    pub fn will_save_to(&self, path: Option<PathBuf>) {
        *lock(&self.1) = path;
    }
    /// Every request so far, in order.
    pub fn requests(&self) -> Vec<HostRequest> {
        lock(&self.0).clone()
    }
    /// The texts copied so far.
    pub fn copied(&self) -> Vec<String> {
        self.requests()
            .into_iter()
            .filter_map(|r| match r {
                HostRequest::Copy(t) => Some(t),
                _ => None,
            })
            .collect()
    }
    /// The links opened so far.
    pub fn opened(&self) -> Vec<String> {
        self.requests()
            .into_iter()
            .filter_map(|r| match r {
                HostRequest::OpenUrl(u) => Some(u),
                _ => None,
            })
            .collect()
    }
}

impl HostClient for RecordingHost {
    fn send(&self, request: HostRequest) {
        if let HostRequest::PickSavePath { reply, .. } = &request {
            reply.send(lock(&self.1).clone());
        }
        lock(&self.0).push(request);
    }
}

/// A host that hands each request to a function (the window's runner sends them down a channel).
pub struct FnHost(Box<dyn Fn(HostRequest) + Send + Sync>);

impl FnHost {
    pub fn new(f: impl Fn(HostRequest) + Send + Sync + 'static) -> Self {
        FnHost(Box::new(f))
    }
}

impl HostClient for FnHost {
    fn send(&self, request: HostRequest) {
        (self.0)(request)
    }
}
