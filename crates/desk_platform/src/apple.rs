// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Mac's start at login and notifications, the parts that are plain logic (no AppKit): what `SMAppService`'s status means, the
//! sentences the person reads, whether the app runs from an `.app` bundle, and the `osascript` fallback's words. Compiled on every
//! system so a plain `cargo test` on Linux checks them; `mac::login` and `mac::notify` call them (spec settings-S70 to S73).

use crate::host::Alert;
use std::path::Path;

/// `SMAppService.status` (`SMAppServiceStatus`): what the system says of the app's login item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoginStatus {
    /// `notRegistered` (0): off.
    Off,
    /// `enabled` (1): on.
    On,
    /// `requiresApproval` (2): registered, but the person must allow it in System Settings > General > Login Items.
    NeedsApproval,
    /// `notFound` (3) or a value this build does not know: the system cannot say.
    Unknown,
}

impl LoginStatus {
    pub fn of(raw: isize) -> LoginStatus {
        match raw {
            0 => LoginStatus::Off,
            1 => LoginStatus::On,
            2 => LoginStatus::NeedsApproval,
            _ => LoginStatus::Unknown,
        }
    }

    /// What the Settings switch shows: on while registered (also while waiting for the person's approval), `None` when unknown.
    pub fn switch(self) -> Option<bool> {
        match self {
            LoginStatus::Off => Some(false),
            LoginStatus::On | LoginStatus::NeedsApproval => Some(true),
            LoginStatus::Unknown => None,
        }
    }
}

/// The sentence when the system holds the login item for the person's approval (settings-S71).
pub const LOGIN_NEEDS_APPROVAL: &str =
    "Allow Colima Desk in System Settings > General > Login Items, then it opens at login";

/// The sentence when the app does not run from an `.app` bundle (a development build): the system has no app to open at login.
pub const LOGIN_NEEDS_BUNDLE: &str =
    "Start at login works for Colima Desk in the Applications folder, not for a development build";

/// The sentence when the system refused to change the login item (settings-S72): its own reason after ours.
pub fn login_refused(on: bool, reason: &str) -> String {
    let what = if on { "turn on" } else { "turn off" };
    let reason = reason.trim().trim_end_matches('.');
    if reason.is_empty() {
        format!("macOS did not {what} Start at login")
    } else {
        format!("macOS did not {what} Start at login: {reason}")
    }
}

/// The sentence when notifications are off for the app in System Settings (settings-S73).
pub const NOTIFY_DENIED: &str =
    "Notifications are off for Colima Desk in System Settings > Notifications";

/// Does the program at `exe` run from an app bundle (`…/Name.app/Contents/MacOS/name`)? Only then does the Mac have an app to open at
/// login and a bundle identifier to post notifications as; a bare binary uses the `osascript` fallback (settings-S73).
pub fn in_app_bundle(exe: &Path) -> bool {
    let parts: Vec<String> = exe
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    let n = parts.len();
    n >= 4
        && parts[n - 2] == "MacOS"
        && parts[n - 3] == "Contents"
        && parts[n - 4].ends_with(".app")
}

/// The arguments of `osascript` that show `alert` as a notification. The words travel as arguments (`item 1 of argv`), never inside the
/// script, so no quote in a machine's name can change the script. The button of an alert is left out: this way has none.
pub fn osascript_args(alert: &Alert) -> Vec<String> {
    vec![
        "-e".into(),
        "on run argv".into(),
        "-e".into(),
        "display notification (item 2 of argv) with title (item 1 of argv)".into(),
        "-e".into(),
        "end run".into(),
        alert.summary.clone(),
        alert.body.clone(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn case_mac_20_the_login_items_status_is_read_as_the_switch() {
        assert_eq!(LoginStatus::of(0).switch(), Some(false));
        assert_eq!(LoginStatus::of(1).switch(), Some(true));
        assert_eq!(LoginStatus::of(2), LoginStatus::NeedsApproval);
        assert_eq!(LoginStatus::of(2).switch(), Some(true));
        assert_eq!(LoginStatus::of(3).switch(), None);
        assert_eq!(LoginStatus::of(-1).switch(), None);
    }

    #[test]
    fn case_mac_21_a_refusal_is_one_plain_sentence_with_the_systems_reason() {
        assert_eq!(
            login_refused(true, "Operation not permitted."),
            "macOS did not turn on Start at login: Operation not permitted"
        );
        assert_eq!(
            login_refused(false, " "),
            "macOS did not turn off Start at login"
        );
        assert!(!LOGIN_NEEDS_APPROVAL.ends_with('.'));
    }

    #[test]
    fn case_mac_22_only_a_program_in_an_app_bundle_counts_as_the_app() {
        assert!(in_app_bundle(Path::new(
            "/Applications/Colima Desk.app/Contents/MacOS/colima_desk"
        )));
        assert!(!in_app_bundle(Path::new(
            "/Users/me/code/target/debug/colima_desk"
        )));
        assert!(!in_app_bundle(Path::new("/x/Contents/MacOS/colima_desk")));
        assert!(!in_app_bundle(Path::new("colima_desk")));
    }

    #[test]
    fn case_mac_23_the_osascript_fallback_passes_the_words_as_arguments() {
        let a = Alert::new("Machine \"default\" stopped", "It stopped; \\ end run")
            .with_action("machines", "Open Machines");
        let args = osascript_args(&a);
        assert_eq!(args.len(), 8);
        // The script is fixed: no word of the alert is in it.
        let script: String = args[..6].concat();
        assert!(!script.contains("default") && !script.contains("stopped"));
        assert_eq!(args[6], "Machine \"default\" stopped");
        assert_eq!(args[7], "It stopped; \\ end run");
    }
}
