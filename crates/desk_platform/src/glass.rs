// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The system's Liquid Glass for the Mac (macOS 26 and later): a native `NSGlassEffectView` that GPUI shows under a round button or a
//! capsule (GPUI's native views, composited beneath its own content). The same calls on every system, so the kit can ask without
//! naming one: elsewhere [`available`] is false and [`GlassView::new`] gives nothing, and the kit keeps its flat discs.
//!
//! The view only draws the glass: the button's own element sits over it and takes the mouse, the keyboard and the label.

use std::ffi::c_void;
use std::ptr::NonNull;

/// What the glass looks like. The size is GPUI's: it sets the view's frame to the element's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassSpec {
    /// The room around the glass inside its holder, for the glass's shadow.
    pub margin: f32,
    /// The corner radius in points (half the height for a circle or a capsule).
    pub radius: f32,
    /// The flat fill behind the pane (sRGB with alpha): the holder paints it, so the margin around the glass matches the sidebar's or the
    /// page's own fill (the window itself shows one colour behind every pane).
    pub backdrop: [f32; 4],
    /// The window is dark: the glass is drawn in the dark appearance whatever the system's.
    pub dark: bool,
    /// A colour the glass takes (sRGB, with alpha), for a selected or prominent button.
    pub tint: Option<[f32; 4]>,
    /// The press response of `.interactive()`: the pane grows a little and brightens while the pointer is down.
    pub pressed: bool,
}

/// A pane of system glass. Main thread only.
pub struct GlassView {
    #[cfg(target_os = "macos")]
    inner: crate::mac::glass::Pane,
    #[cfg(not(target_os = "macos"))]
    _never: std::convert::Infallible,
}

/// Whether this system can draw glass (the Mac on 26 or later).
pub fn available() -> bool {
    #[cfg(target_os = "macos")]
    {
        crate::mac::glass::available()
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

impl GlassView {
    /// A new pane, or `None` where the system draws no glass (or off the main thread).
    pub fn new(spec: &GlassSpec) -> Option<Self> {
        #[cfg(target_os = "macos")]
        {
            crate::mac::glass::Pane::new(spec).map(|inner| Self { inner })
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = spec;
            None
        }
    }

    /// The `NSView` for GPUI's `NativeView::new` (which retains it); valid while this value lives.
    pub fn view_ptr(&self) -> NonNull<c_void> {
        #[cfg(target_os = "macos")]
        {
            self.inner.view_ptr()
        }
        #[cfg(not(target_os = "macos"))]
        {
            match self._never {}
        }
    }

    /// Applies a new look (a changed appearance, tint or press) to the live view.
    pub fn update(&self, spec: &GlassSpec) {
        #[cfg(target_os = "macos")]
        {
            self.inner.update(spec)
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = spec;
        }
    }
}
