// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! The shape that stands before a state word, and the plain status dot. Swift twin: `StatusShape`, `StatusShapeView`, `StatusView`,
//! `StatusMetrics` and `StatusDot` in `Sources/CastleDesign/Components.swift:5-12, 352-473`. One shape per kind of state; colour tints
//! it and never carries the state alone. The shapes are drawn in a 10 by 10 box scaled to the requested size; the turning arc turns
//! (1.1 s a turn), except under Reduce Motion and in a picture.
//!
//! The breath helpers at the foot (`phase_now`, `frozen_phase`, `breath`) are the one slow clock the loading mark of a button reads.

use crate::{mark_paint, pixel, text_style, Theme};
use castle_tokens::{color::Tone, size, TextStyle, Timing};
use gpui::{
    canvas, div, point, prelude::*, px, Animation, AnimationExt, AnyElement, Bounds, ElementId,
    FontWeight, Hsla, LineJoin, PathBuilder, PathStyle, Pixels, StrokeOptions, Window,
};
use std::{
    f32::consts::PI,
    sync::{
        atomic::{AtomicU32, Ordering},
        OnceLock,
    },
    time::{Duration, Instant},
};

/// Where the breaths count from. Every working mark reads the same clock, so all of them breathe in step.
pub(crate) fn phase_now(period: f32) -> f32 {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    let t = EPOCH.get_or_init(Instant::now).elapsed().as_secs_f32();
    (t % period) / period
}

/// The phase a picture run holds every breathing mark at (`f32` bits; `u32::MAX` is a NaN: no hold).
static FROZEN_PHASE: AtomicU32 = AtomicU32::new(u32::MAX);

/// Holds every breathing mark and every turning arc still at `phase` (0 to 1), or lets them move again with `None`. A picture run does
/// this so two pictures of the same screen are the same bytes, and so the marks stop asking for frames.
pub fn freeze_breath(phase: Option<f32>) {
    FROZEN_PHASE.store(phase.map_or(u32::MAX, f32::to_bits), Ordering::Relaxed);
}

/// The held phase, if a picture run holds one.
pub(crate) fn frozen_phase() -> Option<f32> {
    Some(f32::from_bits(FROZEN_PHASE.load(Ordering::Relaxed))).filter(|p| !p.is_nan())
}

/// The breath at a moment of the cycle: 0 (out) to 1 (full), a slow sine that eases at both ends.
pub fn breath(phase: f32) -> f32 {
    0.5 - 0.5 * (phase * 2.0 * PI).cos()
}

/// The shape that stands before a state word (`StatusShape`, `Components.swift:355-378`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusShape {
    /// Running.
    Dot,
    /// Paused.
    Bars,
    /// Stopped.
    Ring,
    /// Something is going on (Starting, Stopping). It turns.
    Arc,
    /// What waits for the person (orange).
    Diamond,
    /// What went wrong (red).
    Triangle,
}

impl StatusShape {
    pub const ALL: [StatusShape; 6] = [
        StatusShape::Dot,
        StatusShape::Bars,
        StatusShape::Ring,
        StatusShape::Arc,
        StatusShape::Diamond,
        StatusShape::Triangle,
    ];

    /// `StatusShape.tone` (`Components.swift:369`).
    pub const fn tone(self) -> Tone {
        match self {
            StatusShape::Dot => Tone::Green,
            StatusShape::Arc => Tone::Accent,
            StatusShape::Bars | StatusShape::Ring => Tone::Gray,
            StatusShape::Diamond => Tone::Orange,
            StatusShape::Triangle => Tone::Red,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            StatusShape::Dot => "dot",
            StatusShape::Bars => "bars",
            StatusShape::Ring => "ring",
            StatusShape::Arc => "arc",
            StatusShape::Diamond => "diamond",
            StatusShape::Triangle => "triangle",
        }
    }
}

/// How big a status is drawn (`StatusSize`, `Components.swift:443-451`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusSize {
    /// A page head: a 16-point shape, then the word in 19 points, medium, in the normal text colour.
    Head,
    /// A row or a card: a 14-point shape, then the word in 13 points, medium, in the secondary colour.
    Row,
}

impl StatusSize {
    pub const fn shape(self) -> f32 {
        match self {
            StatusSize::Head => size::STATUS_HEAD,
            StatusSize::Row => size::STATUS_ROW,
        }
    }
    pub const fn text(self) -> TextStyle {
        match self {
            StatusSize::Head => TextStyle::StateWord,
            StatusSize::Row => TextStyle::BodyMedium,
        }
    }
}

fn polygon(window: &mut Window, pts: &[(f32, f32)]) -> Option<gpui::Path> {
    let _ = window;
    let mut b = PathBuilder::fill();
    let pts: Vec<_> = pts.iter().map(|p| point(px(p.0), px(p.1))).collect();
    b.add_polygon(&pts, true);
    b.build().ok()
}

fn outline(pts: &[(f32, f32)], width: f32) -> Option<gpui::Path> {
    let mut b = PathBuilder::stroke(px(width)).with_style(PathStyle::Stroke(StrokeOptions {
        line_width: width,
        line_join: LineJoin::Round,
        ..Default::default()
    }));
    let pts: Vec<_> = pts.iter().map(|p| point(px(p.0), px(p.1))).collect();
    b.add_polygon(&pts, true);
    b.build().ok()
}

/// Paints one shape in `bounds` (a square). `turn` is the arc's turn, 0 to 1.
fn paint_shape(
    shape: StatusShape,
    ink: Hsla,
    turn: f32,
    bounds: Bounds<Pixels>,
    window: &mut Window,
) {
    let scale = window.scale_factor();
    pixel::note_scale(scale);
    let side = f32::from(bounds.size.width);
    let u = side / 10.0;
    let c = mark_paint::centre_of(bounds);
    match shape {
        StatusShape::Dot => {
            let g = pixel::centred(c, 8.0 * u, scale);
            mark_paint::disc(window, g.centre, g.outer, ink);
        }
        StatusShape::Ring => {
            let line = pixel::snap_line(1.5 * u, scale);
            let g = pixel::centred(c, 6.8 * u, scale);
            mark_paint::ring(window, g.centre, g.outer, line, ink);
        }
        StatusShape::Arc => {
            // `Circle().trim(from: 0, to: 0.64)` of a 7u circle, stroke 1.6u round caps; starts at 3 o'clock and turns clockwise.
            let width = pixel::snap_line(1.6 * u, scale);
            mark_paint::arc(
                window,
                c,
                3.5 * u - width / 2.0,
                0.25 + turn,
                0.64,
                width,
                ink,
            );
        }
        StatusShape::Bars => {
            let (w, h, gap) = (2.2 * u, 7.0 * u, 1.8 * u);
            let left = c.0 - gap / 2.0 - w;
            for x in [left, c.0 + gap / 2.0] {
                let bounds = Bounds {
                    origin: point(px(x), px(c.1 - h / 2.0)),
                    size: gpui::size(px(w), px(h)),
                };
                window.paint_quad(gpui::quad(
                    bounds,
                    px(0.8 * u),
                    ink,
                    0.0,
                    Hsla::transparent_black(),
                    gpui::BorderStyle::Solid,
                ));
            }
        }
        StatusShape::Diamond => {
            // A square of 6u turned 45 degrees: half-diagonal 6u * 0.7071 / ... the corners are drawn round by a round-joined outline.
            let half = 6.0 * u / 2.0 * std::f32::consts::SQRT_2 - 1.2 * u * 0.4;
            let pts = [
                (c.0, c.1 - half),
                (c.0 + half, c.1),
                (c.0, c.1 + half),
                (c.0 - half, c.1),
            ];
            if let Some(p) = polygon(window, &pts) {
                window.paint_path(p, ink);
            }
            if let Some(p) = outline(&pts, 1.2 * u) {
                window.paint_path(p, ink);
            }
        }
        StatusShape::Triangle => {
            // (0.5, 0.12), (0.92, 0.86), (0.08, 0.86) of the box, filled and stroked 1u with round joins (`TriangleShape`).
            let o = (c.0 - side / 2.0, c.1 - side / 2.0);
            let pts = [
                (o.0 + side * 0.5, o.1 + side * 0.12),
                (o.0 + side * 0.92, o.1 + side * 0.86),
                (o.0 + side * 0.08, o.1 + side * 0.86),
            ];
            if let Some(p) = polygon(window, &pts) {
                window.paint_path(p, ink);
            }
            if let Some(p) = outline(&pts, u) {
                window.paint_path(p, ink);
            }
        }
    }
}

fn shape_canvas(shape: StatusShape, ink: Hsla, turn: f32, side: f32) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| paint_shape(shape, ink, turn, bounds, window),
    )
    .size(px(side))
}

/// One status shape of `side` points, tinted with the tone's ink. `id` must be unique among the shapes on screen (the turn keeps its
/// place under it). `still` stops the arc (Reduce Motion, a picture); `speed` scales the turn.
pub fn status_shape(
    shape: StatusShape,
    side: f32,
    still: bool,
    speed: f32,
    id: impl Into<ElementId>,
    theme: &Theme,
) -> AnyElement {
    let id: ElementId = id.into();
    let ink = theme.color(shape.tone().ink());
    let slot = || div().size(px(side)).flex_none();
    if shape != StatusShape::Arc {
        return slot()
            .child(shape_canvas(shape, ink, 0.0, side))
            .into_any_element();
    }
    if let Some(phase) = frozen_phase() {
        return slot()
            .child(shape_canvas(shape, ink, phase, side))
            .into_any_element();
    }
    if still || speed <= 0.0 || !crate::reduce_motion::continuous_motion_allowed() {
        return slot()
            .child(shape_canvas(shape, ink, 0.0, side))
            .into_any_element();
    }
    let period = Timing::LOOP / speed;
    slot()
        .with_animation(
            id,
            Animation::new(Duration::from_secs_f32(period))
                .repeat()
                .with_max_fps(30.0),
            move |d, _| d.child(shape_canvas(shape, ink, phase_now(period), side)),
        )
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
/// The status component: the shape, then the word, on one line (`StatusView`, `Components.swift:455-472`). `show_word: false` draws the
/// shape alone, centred in the 18 pt column of a row's right end (`StatusMetrics.column`).
pub fn status_view(
    shape: StatusShape,
    word: &str,
    size_: StatusSize,
    show_word: bool,
    still: bool,
    speed: f32,
    id: impl Into<ElementId>,
    theme: &Theme,
) -> gpui::Div {
    let mark = status_shape(shape, size_.shape(), still, speed, id, theme);
    let row = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(castle_tokens::metrics::S8))
        .flex_none()
        .child(mark);
    if !show_word {
        return row;
    }
    let ink = theme.color(if size_ == StatusSize::Head {
        &castle_tokens::color::TEXT
    } else {
        &castle_tokens::color::TEXT2
    });
    row.child(
        text_style(div(), size_.text())
            .font_weight(FontWeight::MEDIUM)
            .text_color(ink)
            .whitespace_nowrap()
            .child(word.to_string()),
    )
}

/// A small dot for a state (`StatusDot`, `Components.swift:6-12`): green running, accent working, gray stopped, orange needs a look.
pub fn status_dot(tone: Tone, side: f32, theme: &Theme) -> gpui::Div {
    div()
        .size(px(side))
        .flex_none()
        .rounded_full()
        .bg(theme.color(tone.color()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_breath_eases_at_both_ends() {
        assert!(breath(0.0).abs() < 1e-6);
        assert!((breath(0.5) - 1.0).abs() < 1e-6);
        assert!(breath(1.0).abs() < 1e-5);
        assert!(breath(0.01) < 0.01, "slow start");
    }

    #[test]
    fn a_frozen_phase_is_held_and_can_be_let_go() {
        freeze_breath(Some(0.5));
        assert_eq!(frozen_phase(), Some(0.5));
        freeze_breath(None);
        assert_eq!(frozen_phase(), None);
    }

    #[test]
    fn each_shape_has_the_tone_swift_gives_it() {
        assert_eq!(StatusShape::Dot.tone(), Tone::Green);
        assert_eq!(StatusShape::Arc.tone(), Tone::Accent);
        assert_eq!(StatusShape::Bars.tone(), Tone::Gray);
        assert_eq!(StatusShape::Ring.tone(), Tone::Gray);
        assert_eq!(StatusShape::Diamond.tone(), Tone::Orange);
        assert_eq!(StatusShape::Triangle.tone(), Tone::Red);
    }

    #[test]
    fn sizes_follow_status_metrics() {
        assert_eq!(StatusSize::Head.shape(), 16.0);
        assert_eq!(StatusSize::Row.shape(), 14.0);
        assert_eq!(StatusSize::Head.text(), TextStyle::StateWord);
        assert_eq!(StatusSize::Row.text(), TextStyle::BodyMedium);
    }
}
