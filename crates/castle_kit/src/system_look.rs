// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! Which system's chrome the window draws: the look is tuned for macOS 26 (Tahoe), and the app also runs on macOS 14 and 15, where the
//! system corners are smaller, the traffic lights stand nearer the edge and there is no Liquid Glass.
//!
//! The kit does not name a system (as for [`crate::glass`] and [`crate::symbols`]): the app says the Mac's major version once at start
//! ([`set_macos_major`]). Until it does, and on every system that is not a Mac, the look is Tahoe's, which is what every picture and
//! test of the kit draws.

use std::sync::atomic::{AtomicU32, Ordering};

/// The first macOS with the Tahoe look.
pub const TAHOE: u32 = 26;

/// 0: not said (not a Mac, a picture, a test).
static MAJOR: AtomicU32 = AtomicU32::new(0);

/// Says which macOS the window is drawn for (call once at start, before the first window).
pub fn set_macos_major(major: u32) {
    MAJOR.store(major, Ordering::Relaxed);
}

/// The Mac's major version the app said, or `None`.
pub fn macos_major() -> Option<u32> {
    match MAJOR.load(Ordering::Relaxed) {
        0 => None,
        m => Some(m),
    }
}

/// The app runs on a Mac older than 26 (Sonoma, Sequoia): no glass, the older system's corners and window chrome.
pub fn before_tahoe() -> bool {
    macos_major().is_some_and(|m| m < TAHOE)
}

/// A system radius token in points for the system the window is drawn for (see [`castle_tokens::Radius::points_on_macos`]).
pub fn radius_points(r: castle_tokens::Radius) -> Option<f32> {
    match macos_major() {
        Some(m) => r.points_on_macos(m),
        None => r.points(),
    }
}
