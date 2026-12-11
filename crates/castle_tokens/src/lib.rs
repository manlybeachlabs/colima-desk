//! Colima Desk's look as plain Rust data: colours (light, dark and the Increase Contrast pair of each), the type scale, spacing,
//! radii, shadows and motion. No GPUI here.
//!
//! Every value comes from `docs/design-system.md` and `Sources/CastleDesign/{Theme,CastleScale,Components}.swift`; each item names
//! its Swift twin. `tests/tokens.md` is the same table written by hand from the Swift source, and `tests/golden.rs` compares the two.
//! A value the Swift app leaves to the system (menu and popover surfaces, text selection, most motion) is marked "Rust-side".

pub mod color;
pub mod display;
pub mod metrics;
pub mod motion;
pub mod shadow;
pub mod table;
pub mod typography;

pub use color::{accent, Appearance, ColorToken, Rgba};
pub use display::{DIMMED_ROW_OPACITY, DISABLED_OPACITY};
pub use metrics::{icon, size, Radius, Space};
pub use motion::{MotionLevel, Spring, Timing};
pub use shadow::ShadowLayer;
pub use typography::{
    resolve_text_family, scale_for_desktop_body, scaled, set_text_family, set_text_scale,
    text_family, text_scale, FontFamily, TextStyle, DESIGN_BODY_SIZE, FALLBACK_TEXT_FAMILY,
    SYSTEM_UI_FAMILY, TEXT_SCALE_ENV,
};
