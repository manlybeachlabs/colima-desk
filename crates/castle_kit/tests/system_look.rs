// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The kit draws macOS 26's look until the app says another system, and the older one after. One test, so the process-wide setting is not
//! raced by another test of this file.

use castle_kit::{switch, system_look, toolbar_button, Theme};
use castle_tokens::Radius;
use castle_tokens::{color, Appearance};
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

    the_flat_path_draws_a_white_knob_and_a_quiet_dark_disc();
}

/// The flat path (macOS 14 and 15): a white switch knob with a shadow in both appearances, and a quiet toolbar disc in dark. 26+ and
/// not-said keep their look. Run by the test above (the setting is process-wide).
fn the_flat_path_draws_a_white_knob_and_a_quiet_dark_disc() {
    let (light, dark) = (Theme::new(Appearance::Light), Theme::new(Appearance::Dark));
    let opaque_glass = |t: &Theme| t.color(&color::GLASS_OPAQUE);

    // Tahoe's look: the design's knob (grey in dark, no shadow) and the opaque glass disc.
    system_look::set_macos_major(26);
    assert_eq!(switch::knob_fill(&dark), dark.color(&color::SEGMENT_CHOSEN));
    assert!(switch::knob_shadow().is_empty());
    assert_eq!(toolbar_button::flat_fill(&dark), opaque_glass(&dark));
    assert_eq!(
        &dark.color(toolbar_button::flat_rim(&dark)),
        &dark.color(&color::GLASS_RIM)
    );

    for major in [14, 15] {
        system_look::set_macos_major(major);
        for t in [&light, &dark] {
            assert_eq!(switch::knob_fill(t), gpui::white());
            assert_eq!(switch::knob_shadow().len(), 1);
        }
        // Dark: the translucent fill and the quiet hairline; light keeps the grey disc and its ink rim.
        assert_eq!(toolbar_button::flat_fill(&dark), dark.color(&color::FILL));
        assert_eq!(
            &dark.color(toolbar_button::flat_rim(&dark)),
            &dark.color(&color::SEP)
        );
        assert_eq!(toolbar_button::flat_fill(&light), opaque_glass(&light));
        assert_eq!(
            &light.color(toolbar_button::flat_rim(&light)),
            &light.color(&color::GLASS_RIM_OPAQUE)
        );
    }
}
