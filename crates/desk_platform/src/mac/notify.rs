// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! Notifications on the Mac (settings-S73). From the `.app` bundle they go through `UNUserNotificationCenter`, which asks the person
//! once (Alert and Sound) on the first notification and posts as Colima Desk. A program outside a bundle (a development build) has no
//! bundle identifier, and `UNUserNotificationCenter` raises for it, so it falls back to `osascript`'s `display notification` (the words
//! as arguments, never in the script). Neither way brings a click on a button back to the app yet: `send_and_wait` sends and answers
//! no key (the notification still shows; the Linux one has the button).

use crate::apple;
use crate::host::{Alert, Notify, Sent};
use block2::RcBlock;
use objc2::runtime::Bool;
use objc2_foundation::{NSBundle, NSError, NSString};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNMutableNotificationContent, UNNotificationRequest,
    UNNotificationSound, UNUserNotificationCenter,
};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;

/// How long the first notification waits for the person to answer the system's question.
const ASK_WAIT: Duration = Duration::from_secs(120);
/// How long a send waits for the system to take it.
const SEND_WAIT: Duration = Duration::from_secs(10);

pub struct MacNotify {
    do_not_disturb: AtomicBool,
    /// `Some(allowed)` once the system answered the question (asked once per run).
    allowed: Mutex<Option<bool>>,
    next_id: AtomicU64,
    bundled: bool,
}

impl MacNotify {
    pub fn new() -> Self {
        let exe_bundled = std::env::current_exe()
            .map(|p| apple::in_app_bundle(&p))
            .unwrap_or(false);
        let has_identifier = NSBundle::mainBundle().bundleIdentifier().is_some();
        Self {
            do_not_disturb: AtomicBool::new(false),
            allowed: Mutex::new(None),
            next_id: AtomicU64::new(1),
            bundled: exe_bundled && has_identifier,
        }
    }

    /// Asks once; later calls give the first answer.
    fn ask(&self, center: &UNUserNotificationCenter) -> bool {
        let mut allowed = self.allowed.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(a) = *allowed {
            return a;
        }
        let (tx, rx) = std::sync::mpsc::channel::<bool>();
        let block = RcBlock::new(move |granted: Bool, _error: *mut NSError| {
            let _ = tx.send(granted.as_bool());
        });
        center.requestAuthorizationWithOptions_completionHandler(
            UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound,
            &block,
        );
        let answer = rx.recv_timeout(ASK_WAIT).unwrap_or(false);
        *allowed = Some(answer);
        answer
    }

    fn post(&self, alert: &Alert) -> Sent {
        let center = UNUserNotificationCenter::currentNotificationCenter();
        if !self.ask(&center) {
            return Sent::Unavailable(apple::NOTIFY_DENIED.into());
        }
        let content = UNMutableNotificationContent::new();
        content.setTitle(&NSString::from_str(&alert.summary));
        content.setBody(&NSString::from_str(&alert.body));
        content.setSound(Some(&UNNotificationSound::defaultSound()));
        let id = format!(
            "colima-desk-{}",
            self.next_id.fetch_add(1, Ordering::Relaxed)
        );
        let request = UNNotificationRequest::requestWithIdentifier_content_trigger(
            &NSString::from_str(&id),
            &content,
            None,
        );
        let (tx, rx) = std::sync::mpsc::channel::<Option<String>>();
        let block = RcBlock::new(move |error: *mut NSError| {
            // SAFETY: the framework passes a valid NSError or null.
            let reason = unsafe { error.as_ref() }.map(|e| e.localizedDescription().to_string());
            let _ = tx.send(reason);
        });
        center.addNotificationRequest_withCompletionHandler(&request, Some(&block));
        match rx.recv_timeout(SEND_WAIT) {
            Ok(None) | Err(_) => Sent::Shown,
            Ok(Some(reason)) => Sent::Unavailable(reason),
        }
    }

    fn script(&self, alert: &Alert) -> Sent {
        match std::process::Command::new("/usr/bin/osascript")
            .args(apple::osascript_args(alert))
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped())
            .output()
        {
            Ok(out) if out.status.success() => Sent::Shown,
            Ok(out) => Sent::Unavailable(String::from_utf8_lossy(&out.stderr).trim().to_string()),
            Err(e) => Sent::Unavailable(e.to_string()),
        }
    }
}

impl Default for MacNotify {
    fn default() -> Self {
        Self::new()
    }
}

impl Notify for MacNotify {
    fn send(&self, alert: &Alert) -> Sent {
        if self.do_not_disturb.load(Ordering::Relaxed) {
            return Sent::Held;
        }
        if self.bundled {
            self.post(alert)
        } else {
            self.script(alert)
        }
    }

    fn send_and_wait(&self, alert: &Alert, _wait: Duration) -> (Sent, Option<String>) {
        (self.send(alert), None)
    }

    fn set_do_not_disturb(&self, on: bool) {
        self.do_not_disturb.store(on, Ordering::Relaxed);
    }
}
