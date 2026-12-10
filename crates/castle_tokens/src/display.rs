//! Opacities every control reads.

/// A disabled control: `.opacity(enabled ? 1 : 0.45)` (`Components.swift:106`, `Navigation.swift:49`, `Navigation.swift:200`).
/// Swift uses one value, 0.45, for buttons, sidebar rows and tab bars.
pub const DISABLED_OPACITY: f32 = 0.45;
/// A disabled list or menu row: the same value (the Swift app has no second one).
pub const DIMMED_ROW_OPACITY: f32 = 0.45;
/// The pressed look of a button: scale 0.97 and brightness -0.05 (`Components.swift:107-108`).
pub const PRESSED_SCALE: f32 = 0.97;
/// Brightness shift of a pressed button (`Components.swift:108`): the colour moves this far toward black.
pub const PRESSED_DARKEN: f32 = 0.05;
