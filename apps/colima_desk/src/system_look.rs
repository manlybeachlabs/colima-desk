// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! Tells the kit which macOS the window is drawn for (`desk_platform::macos_major`), so the corners, the traffic lights and the controls
//! that have no glass before macOS 26 are the older system's. Nothing on Linux: the kit's own look stands. Call once at start, before the
//! first window (the traffic lights are placed when the window opens).

/// Says the Mac's major version to the kit (no-op off the Mac).
pub fn install() {
    if let Some(major) = desk_platform::macos_major() {
        castle_kit::system_look::set_macos_major(major);
    }
}
