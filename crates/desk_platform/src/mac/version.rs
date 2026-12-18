// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The system's major version, read once: the look is tuned for macOS 26 (Tahoe) and the app also runs on 14 and 15, where the chrome
//! (traffic lights, corner radii, glass) is the older system's.

use objc2_foundation::NSProcessInfo;
use std::sync::OnceLock;

/// `COLIMA_DESK_MACOS_MAJOR=<n>`: draw as macOS `n` (a picture of the Sonoma look, the checks of the older chrome on a newer Mac). It changes
/// what the app *looks like* and which system features it asks for (no Liquid Glass below 26); the system itself is what it is.
pub const OVERRIDE_ENV: &str = "COLIMA_DESK_MACOS_MAJOR";

/// The major version of macOS the app draws for: the system's own (`NSProcessInfo.operatingSystemVersion`), or the override.
/// Read once; the same answer for the whole run.
pub fn macos_major() -> u32 {
    static MAJOR: OnceLock<u32> = OnceLock::new();
    *MAJOR.get_or_init(|| {
        let real = NSProcessInfo::processInfo()
            .operatingSystemVersion()
            .majorVersion;
        choose(
            u32::try_from(real).unwrap_or(0),
            std::env::var(OVERRIDE_ENV).ok().as_deref(),
        )
    })
}

/// The override when it is a number from 11 to 99, else the system's version.
fn choose(real: u32, over: Option<&str>) -> u32 {
    over.and_then(|v| v.trim().parse::<u32>().ok())
        .filter(|v| (11..=99).contains(v))
        .unwrap_or(real)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_override_wins_only_when_it_is_a_sensible_version() {
        assert_eq!(choose(26, None), 26);
        assert_eq!(choose(26, Some("14")), 14);
        assert_eq!(choose(26, Some(" 15 ")), 15);
        assert_eq!(choose(26, Some("abc")), 26);
        assert_eq!(choose(26, Some("3")), 26);
        assert_eq!(choose(26, Some("")), 26);
    }

    #[test]
    fn this_mac_reports_a_version_the_app_supports_or_newer() {
        // The app's minimum is 14; the build machine is at least that (unless the override says otherwise).
        assert!(macos_major() >= 11);
    }
}
