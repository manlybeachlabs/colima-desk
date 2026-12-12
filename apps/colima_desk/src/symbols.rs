// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Mac's SF Symbols for the kit's icons: the kit asks a provider for each symbol's bitmap, and this one asks macOS
//! (`desk_platform::symbols`). Nothing of the symbols is bundled (their licence forbids it); elsewhere nothing is installed and the
//! kit keeps its Lucide icons, so Linux draws what it always drew. `COLIMA_DESK_SYMBOLS=0` keeps Lucide on the Mac too (the picture
//! pairs of the symbol write-up).

use castle_kit::symbols::{Mode, SymbolBitmap, SymbolProvider, SymbolRequest};
use desk_platform::symbols::{Draw, Paint};
use std::sync::Arc;

struct Macos;

impl SymbolProvider for Macos {
    fn draw(&self, r: &SymbolRequest) -> Option<SymbolBitmap> {
        let paint = match r.mode {
            Mode::Monochrome(c) => Paint::Monochrome(c),
            Mode::Hierarchical(c) => Paint::Hierarchical(c),
            Mode::Palette(a, b) => Paint::Palette(a, b),
        };
        let bitmap = desk_platform::symbols::draw(&Draw {
            name: r.name,
            point: r.point,
            weight: r.weight.ns_value(),
            scale: match r.scale {
                castle_kit::symbols::Scale::Small => 1,
                castle_kit::symbols::Scale::Medium => 2,
                castle_kit::symbols::Scale::Large => 3,
            },
            paint,
            box_size: r.box_size,
            pixel_scale: r.pixel_scale,
            rotation: r.rotation,
        })?;
        Some(SymbolBitmap {
            width: bitmap.width,
            height: bitmap.height,
            bgra: bitmap.bgra,
        })
    }
}

/// Turns the system's symbols on where there are some (the Mac); call once at start, before the first window.
pub fn install() {
    if std::env::var("COLIMA_DESK_SYMBOLS").is_ok_and(|v| v == "0" || v == "off" || v == "lucide") {
        return;
    }
    if desk_platform::symbols::available() {
        castle_kit::symbols::install(Arc::new(Macos));
    }
}
