// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The kit draws macOS 26's look until the app says another system, and the older one after. One test, so the process-wide setting is not
//! raced by another test of this file.

use castle_kit::system_look;
use castle_tokens::Radius;
use gpui::px;

#[test]
fn the_system_corner_follows_the_macos_the_app_names() {
    // Not said (Linux, a picture, a test): Tahoe's.
    assert_eq!(system_look::macos_major(), None);
    assert!(!system_look::before_tahoe());
    assert_eq!(castle_kit::surface::radius_px(Radius::System), px(26.0));

    system_look::set_macos_major(26);
    assert!(!system_look::before_tahoe());
    assert_eq!(castle_kit::surface::radius_px(Radius::System), px(26.0));

    system_look::set_macos_major(15);
    assert!(system_look::before_tahoe());
    assert_eq!(castle_kit::surface::radius_px(Radius::System), px(10.0));
    // The other radii are the design's on every system.
    assert_eq!(castle_kit::surface::radius_px(Radius::Container), px(22.0));
    assert_eq!(castle_kit::surface::radius_px(Radius::Card), px(14.0));

    system_look::set_macos_major(14);
    assert_eq!(castle_kit::surface::radius_px(Radius::System), px(10.0));
}
