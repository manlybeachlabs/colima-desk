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
use std::sync::{Arc, Mutex};

/// One thing the app asks of the desktop.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HostRequest {
    /// Put this text on the clipboard.
    Copy(String),
    /// Open this link in the person's browser.
    OpenUrl(String),
}

/// The desktop's side of the app. Both calls return at once: the request is carried out where the window lives.
pub trait HostClient: Send + Sync {
    fn copy(&self, text: String) {
        self.send(HostRequest::Copy(text));
    }
    fn open_url(&self, url: String) {
        self.send(HostRequest::OpenUrl(url));
    }
    fn send(&self, request: HostRequest);
}

/// The host of `Deps::live` before a window takes it over: nothing carries a request out, and it says so.
pub struct DetachedHost;

impl HostClient for DetachedHost {
    fn send(&self, request: HostRequest) {
        eprintln!("host: no window to carry out {request:?}");
    }
}

/// A host that keeps every request, for tests (`Deps::test().with_host(host.clone())`, then `host.requests()`).
#[derive(Clone, Default)]
pub struct RecordingHost(Arc<Mutex<Vec<HostRequest>>>);

impl RecordingHost {
    pub fn new() -> Self {
        Self::default()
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
