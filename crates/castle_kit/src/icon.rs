// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! Icons by id. An id names two drawings: a Lucide SVG (ISC; `assets/icons/MAP.md`), drawn everywhere, and an SF Symbol
//! ([`crate::symbol_map`]), which the Mac draws instead when the app has installed a [`crate::symbols`] provider.
//!
//! **Why the symbols are not in the bundle.** SF Symbols' licence lets them be used only in apps for Apple platforms and forbids copying
//! them into a bundle or exporting them as SVG. So the Mac asks macOS for each symbol at run time (`NSImage(systemSymbolName:)`), draws it
//! at the window's scale and keeps the bitmap in memory; nothing of them is stored. Linux may not ship SF Symbols and keeps Lucide.
//!
//! The *layout* box is the same on every system (`size`, a square), so a page lays out the same; what differs on the Mac is the drawing
//! and its font: the call site may say the point size, weight and rendering mode the Swift view draws the symbol with
//! ([`IconEl::point`], [`IconEl::weight`], [`IconEl::hierarchical`] ...), read from the Swift source.

use crate::symbol_map::symbol_of;
use crate::symbols::{self, Mode, Scale, SymbolRequest, Weight};
use gpui::{
    div, img, px, svg, App, Hsla, IntoElement, ObjectFit, Pixels, RenderOnce, StyledImage, Window,
};
use gpui::{prelude::*, AnyElement};

/// A name of an embedded icon, such as `"panel-left"`.
pub type Icon = &'static str;

/// Where an SF Symbol sits in a box that is wider than the symbol: all the places that drew one draw it centred.
const DEFAULT_POINT_RATIO: f32 = 0.8125;

/// An icon of `size` points drawn in `color`: a Lucide drawing, or the system's symbol where the app installed a provider.
///
/// `name` is a Lucide id. Where the Swift view draws a symbol the id does not map to, the id may carry it after a colon
/// (`"rotate-cw:arrow.clockwise.circle"`): the part before is the Lucide fallback, the part after the SF Symbol.
pub fn icon(name: Icon, size: f32, color: Hsla) -> IconEl {
    let (name, symbol) = match name.split_once(':') {
        Some((lucide, sf)) => (lucide, Some(sf)),
        None => (name, None),
    };
    IconEl {
        name,
        size,
        color,
        point: None,
        weight: None,
        symbol,
        scale: Scale::Medium,
        mode: None,
        lucide: false,
        rotation: 0.0,
    }
}

/// Helper for call sites that already hold pixels.
pub fn icon_px(name: Icon, size: Pixels, color: Hsla) -> IconEl {
    icon(name, size.into(), color)
}

/// One icon, as an element.
#[derive(Clone, IntoElement)]
pub struct IconEl {
    name: Icon,
    size: f32,
    color: Hsla,
    point: Option<f32>,
    weight: Option<Weight>,
    symbol: Option<&'static str>,
    scale: Scale,
    mode: Option<IconMode>,
    lucide: bool,
    rotation: f32,
}

/// `symbolRenderingMode`, with the colours the call site gives (the first colour is the icon's own).
#[derive(Clone, Copy)]
enum IconMode {
    Hierarchical,
    Palette(Hsla),
}

impl IconEl {
    /// The font size the Swift view gives the symbol (`.font(.system(size: 13))`); the layout box stays `size`.
    pub fn point(mut self, point: f32) -> Self {
        self.point = Some(point);
        self
    }

    /// The weight the Swift view gives the symbol (`.font(.system(size:, weight: .medium))`).
    pub fn weight(mut self, weight: Weight) -> Self {
        self.weight = Some(weight);
        self
    }

    /// A different symbol from the id's own, for a place where Swift draws another one (`"apple.terminal"` for the machine's Docker mark).
    pub fn symbol(mut self, symbol: &'static str) -> Self {
        self.symbol = Some(symbol);
        self
    }

    /// `.imageScale(…)` (the default, medium, is what a bare `Image(systemName:)` has).
    pub fn image_scale(mut self, scale: Scale) -> Self {
        self.scale = scale;
        self
    }

    /// `.symbolRenderingMode(.hierarchical)` with the icon's colour.
    pub fn hierarchical(mut self) -> Self {
        self.mode = Some(IconMode::Hierarchical);
        self
    }

    /// `.symbolRenderingMode(.palette)`: the icon's colour for the first layer and `secondary` for the others.
    pub fn palette(mut self, secondary: Hsla) -> Self {
        self.mode = Some(IconMode::Palette(secondary));
        self
    }

    /// Turns the symbol clockwise by `degrees` about its centre (`.rotationEffect`); drawn in steps of 3 degrees. The Lucide drawing
    /// is not turned: a call site that turns its own SVG does so itself.
    pub fn rotate(mut self, degrees: f32) -> Self {
        self.rotation = (degrees / 3.0).round() * 3.0;
        self
    }

    /// Draws the Lucide icon even where a symbol is available (a place the Swift app draws with its own picture, not a symbol).
    pub fn lucide(mut self) -> Self {
        self.lucide = true;
        self
    }

    /// The side of the bitmap in points. The layout box is `size`, but a symbol of the Swift view's point size can be bigger than the
    /// Lucide box the Rust layout reserved (a 13 pt magnifier in an 11 pt box): the bitmap is as large as the symbol needs, drawn
    /// centred on the layout box, over its edges (nothing clips it), and the layout does not change.
    fn bitmap_side(&self, point: f32) -> f32 {
        let needed = (point * 1.6).max(self.size);
        let extra = ((needed - self.size) / 2.0).ceil().max(0.0);
        self.size + 2.0 * extra
    }

    /// The request for the provider, or `None` when this icon is Lucide's here.
    fn request(&self, pixel_scale: f32) -> Option<SymbolRequest> {
        if self.lucide || !symbols::installed() {
            return None;
        }
        let (name, default_weight) = match self.symbol {
            Some(s) => (s, Weight::Regular),
            None => symbol_of(self.name)?,
        };
        let point = self.point.unwrap_or(self.size * DEFAULT_POINT_RATIO);
        let c = symbols::srgba(self.color);
        let mode = match self.mode {
            None => Mode::Monochrome(c),
            Some(IconMode::Hierarchical) => Mode::Hierarchical(c),
            Some(IconMode::Palette(second)) => Mode::Palette(c, symbols::srgba(second)),
        };
        Some(SymbolRequest {
            name,
            point,
            weight: self.weight.unwrap_or(default_weight),
            scale: self.scale,
            mode,
            box_size: self.bitmap_side(point),
            pixel_scale,
            rotation: self.rotation,
        })
    }

    fn lucide_element(&self) -> AnyElement {
        svg()
            .path(format!("icons/{}.svg", self.name))
            .size(px(self.size))
            .flex_none()
            .text_color(self.color)
            .into_any_element()
    }
}

impl RenderOnce for IconEl {
    fn render(self, window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let pixel_scale = window.scale_factor();
        match self
            .request(pixel_scale)
            .and_then(|request| symbols::image(&request))
        {
            Some(image) => {
                let side = self.bitmap_side(self.point.unwrap_or(self.size * DEFAULT_POINT_RATIO));
                let inset = (self.size - side) / 2.0;
                div()
                    .size(px(self.size))
                    .flex_none()
                    .relative()
                    .child(
                        img(image)
                            .object_fit(ObjectFit::Fill)
                            .absolute()
                            .left(px(inset))
                            .top(px(inset))
                            .size(px(side)),
                    )
                    .into_any_element()
            }
            None => self.lucide_element(),
        }
    }
}
