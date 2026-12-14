// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The system's own symbols, for the platforms that have them (the Mac's SF Symbols).
//!
//! **Licence.** SF Symbols may be used only in apps for Apple platforms and may not be copied into a bundle. So nothing of them is
//! stored here: on the Mac the app installs a [`SymbolProvider`] that asks macOS for each symbol at run time (`NSImage(systemSymbolName:)`)
//! and draws it into a bitmap; this crate keeps only the *names* (an icon id that names both its Lucide drawing and its SF Symbol, see
//! [`crate::symbol_map`]) and the drawn bitmaps in memory. Linux (and a headless picture, and a Mac with the provider switched off) has no
//! provider and keeps the Lucide SVGs: the Linux build never reaches a symbol.
//!
//! The kit does not name a system, as for glass ([`crate::glass`]): the app calls [`install`] at start.

use gpui::{Hsla, Rgba};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, RwLock};

/// A symbol's weight (`Font.Weight`), thinnest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Weight {
    Ultralight,
    Thin,
    Light,
    Regular,
    Medium,
    Semibold,
    Bold,
    Heavy,
    Black,
}

impl Weight {
    /// The value of `NSFontWeight…` (AppKit's), which `NSImageSymbolConfiguration` takes.
    pub const fn ns_value(self) -> f64 {
        match self {
            Weight::Ultralight => -0.8,
            Weight::Thin => -0.6,
            Weight::Light => -0.4,
            Weight::Regular => 0.0,
            Weight::Medium => 0.23,
            Weight::Semibold => 0.3,
            Weight::Bold => 0.4,
            Weight::Heavy => 0.56,
            Weight::Black => 0.62,
        }
    }
}

/// `Image.Scale` (`.imageScale`): SwiftUI's default is medium.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Scale {
    Small,
    Medium,
    Large,
}

/// A colour as the provider draws it: sRGB, straight alpha, 0..=1.
pub type Srgba = [f32; 4];

/// `symbolRenderingMode`: how the layers of a symbol take their colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    /// One colour for every layer (`.monochrome`, the default).
    Monochrome(Srgba),
    /// The colour at full strength for the primary layer and fainter for the others (`.hierarchical`).
    Hierarchical(Srgba),
    /// A colour per layer (`.palette`).
    Palette(Srgba, Srgba),
}

/// What to draw: one symbol of a given point size, weight and scale, in a square box, at a pixel scale.
#[derive(Clone, Debug, PartialEq)]
pub struct SymbolRequest {
    /// The SF Symbol's name, e.g. `"arrow.clockwise"`.
    pub name: &'static str,
    /// The font size the Swift view gives the symbol (`.font(.system(size: …))`).
    pub point: f32,
    pub weight: Weight,
    pub scale: Scale,
    pub mode: Mode,
    /// The layout box in points: the bitmap is this square, the symbol centred on its alignment rectangle in it.
    pub box_size: f32,
    /// Device pixels per point of the window.
    pub pixel_scale: f32,
    /// Degrees clockwise about the box's centre (a disclosure chevron that turns); 0 for every other icon.
    pub rotation: f32,
}

/// A drawn symbol: premultiplied BGRA, `width` by `height` device pixels, rows from the top.
pub struct SymbolBitmap {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

/// The platform's symbol drawing. It may be asked from any thread GPUI draws on.
pub trait SymbolProvider: Send + Sync {
    /// The bitmap of the symbol, or `None` when the system has no symbol of that name (the kit then draws the Lucide icon).
    fn draw(&self, request: &SymbolRequest) -> Option<SymbolBitmap>;
}

static PROVIDER: RwLock<Option<Arc<dyn SymbolProvider>>> = RwLock::new(None);

/// Turns system symbols on (call once at start). A provider installed twice replaces the first and empties the cache.
pub fn install(provider: Arc<dyn SymbolProvider>) {
    if let Ok(mut slot) = PROVIDER.write() {
        *slot = Some(provider);
    }
    clear_cache();
}

/// Turns system symbols off (Linux's state; the tests of the Lucide drawing).
pub fn uninstall() {
    if let Ok(mut slot) = PROVIDER.write() {
        *slot = None;
    }
    clear_cache();
}

/// Whether a provider is installed.
pub fn installed() -> bool {
    PROVIDER.read().map(|p| p.is_some()).unwrap_or(false)
}

fn provider() -> Option<Arc<dyn SymbolProvider>> {
    PROVIDER.read().ok().and_then(|p| p.clone())
}

/// A colour in the form of a cache key (8 bits a channel: the same colour is the same key).
fn quantize(c: Srgba) -> [u8; 4] {
    c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct Key {
    name: &'static str,
    point: u32,
    weight: Weight,
    scale: Scale,
    mode: u8,
    colors: [[u8; 4]; 2],
    box_size: u32,
    pixel_scale: u32,
    rotation: i32,
}

impl Key {
    fn of(r: &SymbolRequest) -> Key {
        let (mode, a, b) = match r.mode {
            Mode::Monochrome(c) => (0, quantize(c), [0; 4]),
            Mode::Hierarchical(c) => (1, quantize(c), [0; 4]),
            Mode::Palette(c1, c2) => (2, quantize(c1), quantize(c2)),
        };
        Key {
            name: r.name,
            point: (r.point * 100.0).round() as u32,
            weight: r.weight,
            scale: r.scale,
            mode,
            colors: [a, b],
            box_size: (r.box_size * 100.0).round() as u32,
            pixel_scale: (r.pixel_scale * 100.0).round() as u32,
            rotation: (r.rotation * 10.0).round() as i32,
        }
    }
}

/// The most bitmaps kept; past it the cache starts over (a page has a few dozen; 200 rows share their symbols).
const CACHE_LIMIT: usize = 1024;

type Cache = Mutex<HashMap<Key, Option<Arc<gpui::RenderImage>>>>;

fn cache() -> &'static Cache {
    static CACHE: OnceLock<Cache> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Forgets every drawn bitmap (a new provider, a test).
pub fn clear_cache() {
    if let Ok(mut c) = cache().lock() {
        c.clear();
    }
    if let Ok(mut m) = masks().lock() {
        m.clear();
    }
}

/// How many bitmaps are held (tests, the speed check).
pub fn cached() -> usize {
    cache().lock().map(|c| c.len()).unwrap_or(0)
}

/// How many requests reached the provider (a miss of both caches), for the speed check.
pub fn draws() -> usize {
    DRAWS.load(std::sync::atomic::Ordering::Relaxed)
}
static DRAWS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// What a monochrome symbol's coverage costs to draw: the platform rasterises it once per (symbol, size, weight, scale, box) and the kit
/// tints that mask for each colour (a hover, a dark appearance), which is a pass over a few thousand pixels, not another trip to the system.
type Masks = Mutex<HashMap<Key, Option<Arc<SymbolBitmap>>>>;

fn masks() -> &'static Masks {
    static MASKS: OnceLock<Masks> = OnceLock::new();
    MASKS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// The coverage (premultiplied black, so only its alpha counts) of a monochrome request, from the platform or from the mask cache.
fn mask(provider: &Arc<dyn SymbolProvider>, request: &SymbolRequest) -> Option<Arc<SymbolBitmap>> {
    let mut black = request.clone();
    black.mode = Mode::Monochrome([0.0, 0.0, 0.0, 1.0]);
    let key = Key::of(&black);
    if let Some(hit) = masks().lock().ok()?.get(&key) {
        return hit.clone();
    }
    DRAWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let made = provider.draw(&black).map(Arc::new);
    let mut m = masks().lock().ok()?;
    if m.len() >= CACHE_LIMIT {
        m.clear();
    }
    m.insert(key, made.clone());
    made
}

/// `mask` in `colour`: premultiplied BGRA, every pixel the colour scaled by the mask's alpha.
fn tint(mask: &SymbolBitmap, colour: Srgba) -> SymbolBitmap {
    let a = colour[3].clamp(0.0, 1.0);
    let channel = |v: f32| (v.clamp(0.0, 1.0) * a * 255.0).round();
    let (b, g, r) = (channel(colour[2]), channel(colour[1]), channel(colour[0]));
    let mut bgra = Vec::with_capacity(mask.bgra.len());
    for px in mask.bgra.as_chunks::<4>().0 {
        let coverage = f32::from(px[3]) / 255.0;
        bgra.extend_from_slice(&[
            (b * coverage).round() as u8,
            (g * coverage).round() as u8,
            (r * coverage).round() as u8,
            (f32::from(px[3]) * a).round() as u8,
        ]);
    }
    SymbolBitmap {
        width: mask.width,
        height: mask.height,
        bgra,
    }
}

/// The picture of `request`, drawn at most once per (symbol, size, weight, colour, scale). `None` when there is no provider or the
/// system has no such symbol.
pub fn image(request: &SymbolRequest) -> Option<Arc<gpui::RenderImage>> {
    let provider = provider()?;
    let key = Key::of(request);
    if let Some(hit) = cache().lock().ok()?.get(&key) {
        return hit.clone();
    }
    let bitmap = match request.mode {
        Mode::Monochrome(colour) => mask(&provider, request).map(|m| tint(&m, colour)),
        _ => {
            DRAWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            provider.draw(request)
        }
    };
    let made = bitmap.and_then(|bmp| {
        // GPUI blends a sprite as straight alpha (the Metal pipeline's source factor is the source alpha), so the premultiplied pixels
        // of the provider are divided back: drawn premultiplied, every edge pixel was darkened twice and the symbols looked thin and
        // broken against the Swift app's (owner, 2026-12-14).
        let buffer = image::RgbaImage::from_raw(bmp.width, bmp.height, unpremultiply(bmp.bgra))?;
        Some(Arc::new(gpui::RenderImage::new(vec![image::Frame::new(
            buffer,
        )])))
    });
    let mut c = cache().lock().ok()?;
    if c.len() >= CACHE_LIMIT {
        c.clear();
    }
    c.insert(key, made.clone());
    made
}

/// Premultiplied BGRA to straight BGRA: each colour channel divided by the pixel's alpha (a clear pixel stays clear).
pub fn unpremultiply(mut bgra: Vec<u8>) -> Vec<u8> {
    for px in bgra.as_chunks_mut::<4>().0 {
        let a = u32::from(px[3]);
        if a == 0 || a == 255 {
            continue;
        }
        for c in &mut px[..3] {
            *c = ((u32::from(*c) * 255 + a / 2) / a).min(255) as u8;
        }
    }
    bgra
}

/// A GPUI colour as sRGB with straight alpha.
pub fn srgba(c: Hsla) -> Srgba {
    let c = Rgba::from(c);
    [c.r, c.g, c.b, c.a]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picture_gpui_gets_has_straight_alpha() {
        // White at half coverage is premultiplied 128,128,128,128: GPUI must get white at half alpha, not grey (the dark rim).
        assert_eq!(
            unpremultiply(vec![128, 128, 128, 128]),
            vec![255, 255, 255, 128]
        );
        assert_eq!(unpremultiply(vec![0, 64, 128, 128]), vec![0, 128, 255, 128]);
        assert_eq!(unpremultiply(vec![0, 0, 0, 0]), vec![0, 0, 0, 0]);
        assert_eq!(unpremultiply(vec![10, 20, 30, 255]), vec![10, 20, 30, 255]);
    }

    #[test]
    fn tinting_a_mask_scales_the_colour_by_its_coverage() {
        let mask = SymbolBitmap {
            width: 2,
            height: 1,
            // Premultiplied black: full coverage, then half.
            bgra: vec![0, 0, 0, 255, 0, 0, 0, 128],
        };
        let out = tint(&mask, [1.0, 0.5, 0.0, 1.0]);
        // BGRA: red 255, green 128, blue 0 at full coverage; half of each at half.
        assert_eq!(&out.bgra[0..4], &[0, 128, 255, 255]);
        assert_eq!(&out.bgra[4..8], &[0, 64, 128, 128]);
        // A translucent colour scales the alpha too.
        let faint = tint(&mask, [1.0, 1.0, 1.0, 0.5]);
        assert_eq!(&faint.bgra[0..4], &[128, 128, 128, 128]);
    }
}
