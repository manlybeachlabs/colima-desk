// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The desktop notification boundary: a page's effect says what the person should hear, the app decides how (the Linux desktop
//! service, the Mac notification centre) and tests record it. No real notification is sent from a test.

use std::sync::{Arc, Mutex};

/// One notification: a short title and a sentence under it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub title: String,
    pub body: String,
}

impl Notice {
    pub fn new(title: impl Into<String>, body: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            body: body.into(),
        }
    }
}

/// Shows a notification on the desktop. A call never fails the page: a desktop without a notification service drops it.
pub trait Notifier: Send + Sync {
    fn notify(&self, notice: Notice);
}

/// Shows nothing (the default until the app hands over the real one).
#[derive(Debug, Clone, Copy, Default)]
pub struct NullNotifier;

impl Notifier for NullNotifier {
    fn notify(&self, _notice: Notice) {}
}

/// Remembers every notice instead of showing it (for tests and the headless pictures).
#[derive(Debug, Clone, Default)]
pub struct RecordingNotifier(Arc<Mutex<Vec<Notice>>>);

impl RecordingNotifier {
    pub fn new() -> Self {
        Self::default()
    }

    /// Every notice sent so far, oldest first.
    pub fn sent(&self) -> Vec<Notice> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

impl Notifier for RecordingNotifier {
    fn notify(&self, notice: Notice) {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(notice);
    }
}
