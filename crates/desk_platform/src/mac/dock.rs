// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Dock presence: the app has a Dock icon (and the menu bar of its windows) while a window is open, and is only a menu bar item
//! after the last window closed, as the Swift app (`ActivationPolicyClient`).

use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
use objc2_foundation::MainThreadMarker;

/// Shows or hides the Dock icon. Does nothing when called off the main thread.
pub fn set_visible(visible: bool) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let app = NSApplication::sharedApplication(mtm);
    let policy = if visible {
        NSApplicationActivationPolicy::Regular
    } else {
        NSApplicationActivationPolicy::Accessory
    };
    app.setActivationPolicy(policy);
}
