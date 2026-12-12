// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Mac's SF Symbols, asked for at run time. SF Symbols' licence lets them be used only in apps for Apple platforms and forbids
//! copying them into a bundle or exporting them as SVG, so the app stores none: [`draw`] asks macOS for the symbol by name
//! (`NSImage(systemSymbolName:)`), applies an `NSImageSymbolConfiguration` (point size, weight, scale, hierarchical or palette colours)
//! and draws it into a bitmap at the window's pixel scale. Elsewhere [`available`] is false and [`draw`] gives nothing: Linux keeps its
//! own (Lucide) icons, which the kit draws.

/// How the layers of the symbol take their colour (sRGB with straight alpha, 0..=1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Paint {
    Monochrome([f32; 4]),
    Hierarchical([f32; 4]),
    Palette([f32; 4], [f32; 4]),
}

/// One symbol to draw, as the Swift view configures it.
#[derive(Clone, Debug, PartialEq)]
pub struct Draw<'a> {
    /// The SF Symbol's name.
    pub name: &'a str,
    /// The font size in points.
    pub point: f32,
    /// `NSFontWeight…` (-0.8 ultralight to 0.62 black; regular 0, medium 0.23, semibold 0.3).
    pub weight: f64,
    /// `NSImageSymbolScale`: 1 small, 2 medium, 3 large.
    pub scale: u8,
    pub paint: Paint,
    /// The square box in points the symbol is centred in.
    pub box_size: f32,
    /// Device pixels per point.
    pub pixel_scale: f32,
    /// Degrees clockwise about the box's centre.
    pub rotation: f32,
}

/// A drawn symbol: premultiplied BGRA, rows from the top.
pub struct Bitmap {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

/// Whether this system has SF Symbols (the Mac).
pub fn available() -> bool {
    cfg!(target_os = "macos")
}

/// Whether the system has a symbol of this name (a typo or a symbol newer than the OS gives `false`).
pub fn exists(name: &str) -> bool {
    #[cfg(target_os = "macos")]
    {
        crate::mac::symbols::exists(name)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = name;
        false
    }
}

/// Draws the symbol, or `None` where the system has none of that name (or has no symbols at all).
pub fn draw(request: &Draw) -> Option<Bitmap> {
    #[cfg(target_os = "macos")]
    {
        crate::mac::symbols::draw(request)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = request;
        None
    }
}
