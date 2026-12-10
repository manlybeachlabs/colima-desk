// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! Painting helpers for the small round marks (status, context ring, usage pie, account letter). Every circle is a rounded quad on
//! whole device pixels and every arc is a stroked path round one snapped centre, so the parts of a mark never drift apart at
//! 125 %, 150 % or 175 % (quality bar §1). All of a mark is painted in one pass from the numbers in [`crate::pixel`].

#[allow(unused_imports)]
use crate::pixel;
use gpui::{point, px, quad, size, BorderStyle, Bounds, Hsla, PathBuilder, Pixels, Point, Window};
use std::f32::consts::TAU;

/// A colour with its alpha scaled.
#[allow(dead_code)]
pub(crate) fn with_alpha(c: Hsla, a: f32) -> Hsla {
    Hsla { a: c.a * a, ..c }
}

/// The unsnapped centre of a box, in points.
pub(crate) fn centre_of(bounds: Bounds<Pixels>) -> (f32, f32) {
    (
        f32::from(bounds.origin.x + bounds.size.width / 2.0),
        f32::from(bounds.origin.y + bounds.size.height / 2.0),
    )
}

fn square(centre: (f32, f32), d: f32) -> Bounds<Pixels> {
    Bounds {
        origin: point(px(centre.0 - d / 2.0), px(centre.1 - d / 2.0)),
        size: size(px(d), px(d)),
    }
}

/// A filled disc of diameter `d` (whole device pixels) round `centre`.
pub(crate) fn disc(window: &mut Window, centre: (f32, f32), d: f32, colour: Hsla) {
    window.paint_quad(quad(
        square(centre, d),
        px(d / 2.0),
        colour,
        0.0,
        Hsla::transparent_black(),
        BorderStyle::Solid,
    ));
}

/// A filled rounded square.
#[allow(dead_code)]
pub(crate) fn rounded_square(
    window: &mut Window,
    centre: (f32, f32),
    d: f32,
    radius: f32,
    colour: Hsla,
) {
    window.paint_quad(quad(
        square(centre, d),
        px(radius),
        colour,
        0.0,
        Hsla::transparent_black(),
        BorderStyle::Solid,
    ));
}

/// A ring whose outer diameter is `d` and whose stroke (`line`, whole device pixels) lies inside it.
pub(crate) fn ring(window: &mut Window, centre: (f32, f32), d: f32, line: f32, colour: Hsla) {
    window.paint_quad(quad(
        square(centre, d),
        px(d / 2.0),
        Hsla::transparent_black(),
        line,
        colour,
        BorderStyle::Solid,
    ));
}

/// Points of an arc of the circle of `radius` round `centre`: `start` and `sweep` are fractions of a turn, from 12 o'clock clockwise.
pub(crate) fn arc_path_points(
    centre: (f32, f32),
    radius: f32,
    start: f32,
    sweep: f32,
) -> Vec<Point<Pixels>> {
    let steps = ((sweep.abs() * 72.0).ceil() as usize).max(2);
    (0..=steps)
        .map(|i| {
            let a = TAU * (start + sweep * i as f32 / steps as f32);
            point(
                px(centre.0 + radius * a.sin()),
                px(centre.1 - radius * a.cos()),
            )
        })
        .collect()
}

/// A stroked arc with round caps (a dot of the stroke's width at each end). `width` is whole device pixels.
pub(crate) fn arc(
    window: &mut Window,
    centre: (f32, f32),
    radius: f32,
    start: f32,
    sweep: f32,
    width: f32,
    colour: Hsla,
) {
    let pts = arc_path_points(centre, radius, start, sweep);
    let mut b = PathBuilder::stroke(px(width));
    for (i, p) in pts.iter().enumerate() {
        if i == 0 {
            b.move_to(*p);
        } else {
            b.line_to(*p);
        }
    }
    if let Ok(path) = b.build() {
        window.paint_path(path, colour);
    }
    // Round caps. The end dots are a whole device pixel wide only when the width is, which `snap_line` guarantees.
    let scale = window.scale_factor();
    let cap = pixel::snap(width, scale).max(1.0 / scale);
    for p in [pts[0], pts[pts.len() - 1]] {
        disc(window, (f32::from(p.x), f32::from(p.y)), cap, colour);
    }
}

/// A filled wedge of a full turn from 12 o'clock clockwise (`sweep` 0 to 1) in the circle of `radius`.
#[allow(dead_code)]
pub(crate) fn wedge(
    window: &mut Window,
    centre: (f32, f32),
    radius: f32,
    sweep: f32,
    colour: Hsla,
) {
    if sweep <= 0.0 {
        return;
    }
    if sweep >= 0.999 {
        disc(window, centre, radius * 2.0, colour);
        return;
    }
    let mut b = PathBuilder::fill();
    b.move_to(point(px(centre.0), px(centre.1)));
    for p in arc_path_points(centre, radius, 0.0, sweep) {
        b.line_to(p);
    }
    b.close();
    if let Ok(path) = b.build() {
        window.paint_path(path, colour);
    }
}
