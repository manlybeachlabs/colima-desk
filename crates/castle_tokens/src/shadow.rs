//! Shadows. The Swift app draws one shadow of its own (the chosen segment of a segmented control, `Components.swift:269`,
//! `Navigation.swift:192`); the system draws the others (menus, popovers, sheets, the window). The Rust-side layers below are chosen
//! to look like the system's, lighter in light and deeper in dark.

use crate::color::{self, ColorToken};
use crate::metrics::Radius;

/// One layer of a shadow (black at `opacity`, blurred by `radius`, moved down by `y`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShadowLayer {
    pub opacity: f32,
    pub radius: f32,
    pub y: f32,
}

/// The surfaces that carry a shadow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SurfaceLevel {
    /// The page: none.
    Page,
    /// A card: a hairline, no shadow (`CardBackground`, `Components.swift:185`).
    Card,
    /// The chosen segment of a segmented control or tab bar: `.shadow(color: .black.opacity(0.18), radius: 1.5, y: 0.5)`.
    Segment,
    /// A menu or a popover (system-drawn in Swift).
    Popover,
    /// A sheet (system-drawn in Swift).
    Sheet,
}

impl SurfaceLevel {
    pub const ALL: [SurfaceLevel; 5] = [
        SurfaceLevel::Page,
        SurfaceLevel::Card,
        SurfaceLevel::Segment,
        SurfaceLevel::Popover,
        SurfaceLevel::Sheet,
    ];

    /// The fill of the surface.
    pub fn fill(self) -> &'static ColorToken {
        match self {
            SurfaceLevel::Page => &color::PAGE,
            SurfaceLevel::Card => &color::CARD,
            SurfaceLevel::Segment => &color::SEGMENT_CHOSEN,
            SurfaceLevel::Popover => &color::POPOVER,
            SurfaceLevel::Sheet => &color::SHEET,
        }
    }

    /// The hairline at the edge; `None` for the page and the segment. A card has a hairline (`CardBackground`, `Components.swift:188`);
    /// a sheet has the edge that shows in dark (`sheetEdge`).
    pub fn stroke(self) -> Option<&'static ColorToken> {
        match self {
            SurfaceLevel::Page | SurfaceLevel::Segment => None,
            SurfaceLevel::Card | SurfaceLevel::Popover => Some(&color::SEP),
            SurfaceLevel::Sheet => Some(&color::SHEET_EDGE),
        }
    }

    pub fn radius(self) -> Radius {
        match self {
            SurfaceLevel::Page => Radius::Square,
            SurfaceLevel::Card => Radius::Card,
            SurfaceLevel::Segment => Radius::Capsule,
            SurfaceLevel::Popover => Radius::Container,
            SurfaceLevel::Sheet => Radius::System,
        }
    }

    /// The layers, nearest first. Dark takes deeper shadows (x2), except the segment, which is one value in both.
    pub fn shadow(self, dark: bool) -> Vec<ShadowLayer> {
        let k: f32 = if dark { 2.0 } else { 1.0 };
        let l = |opacity: f32, radius: f32, y: f32| ShadowLayer { opacity, radius, y };
        match self {
            SurfaceLevel::Page | SurfaceLevel::Card => vec![],
            SurfaceLevel::Segment => vec![l(0.18, 1.5, 0.5)],
            SurfaceLevel::Popover => vec![l(0.08 * k, 1.0, 0.5), l(0.14 * k, 14.0, 6.0)],
            SurfaceLevel::Sheet => vec![l(0.10 * k, 1.0, 0.5), l(0.18 * k, 28.0, 12.0)],
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            SurfaceLevel::Page => "page",
            SurfaceLevel::Card => "card",
            SurfaceLevel::Segment => "segment",
            SurfaceLevel::Popover => "popover",
            SurfaceLevel::Sheet => "sheet",
        }
    }
}
