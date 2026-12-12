// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! Liquid Glass for the kit's round buttons and capsules: the kit asks a factory for a pane, and this one makes the system's
//! (`desk_platform::glass`, a native `NSGlassEffectView` on the Mac 26 or later). Everywhere else the factory is not installed and the
//! kit keeps its flat discs. `COLIMA_DESK_GLASS=0` keeps the discs on the Mac too and `=drawn` shows the GPUI-drawn prototype (the picture pairs of the glass write-up).

use castle_kit::glass::{GlassFactory, GlassLook, GlassPane};
use desk_platform::glass::{GlassSpec, GlassView};
use gpui::App;
use std::ffi::c_void;
use std::ptr::NonNull;
use std::rc::Rc;

fn spec_of(look: &GlassLook) -> GlassSpec {
    GlassSpec {
        radius: look.radius,
        margin: look.margin,
        backdrop: look.backdrop,
        dark: look.dark,
        tint: look.tint,
        pressed: look.pressed,
    }
}

struct Pane(GlassView);

impl GlassPane for Pane {
    fn view_ptr(&self) -> NonNull<c_void> {
        self.0.view_ptr()
    }
    fn update(&self, look: &GlassLook) {
        self.0.update(&spec_of(look));
    }
}

struct Factory;

impl GlassFactory for Factory {
    fn make(&self, look: &GlassLook) -> Option<Box<dyn GlassPane>> {
        GlassView::new(&spec_of(look)).map(|v| Box::new(Pane(v)) as Box<dyn GlassPane>)
    }
}

/// Turns glass on where the system has it.
pub fn install(cx: &mut App) {
    if std::env::var("COLIMA_DESK_GLASS").is_ok_and(|v| v == "0" || v == "off") {
        return;
    }
    if std::env::var("COLIMA_DESK_GLASS").is_ok_and(|v| v == "drawn") {
        // Prototype (b) of the write-up; Mac only too (the drawn glass is for the picture pairs, not shipped).
        castle_kit::glass::install_drawn(cx);
        return;
    }
    if desk_platform::glass::available() {
        castle_kit::glass::install(Rc::new(Factory), cx);
    }
}
