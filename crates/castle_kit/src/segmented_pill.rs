// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! The sidebar's view pill: a capsule track with one icon per segment and a lens under the chosen one. Mac twin: `LensSegmentedPill`
//! (`Kit/Components/LensSegmentedPill.swift`): track height 30, segment 26, the track sits 20 pt from the column edges.
//!
//! **The lens move** is one timeline of 0.58 s at normal speed (`LensMove`, `LensMove::values`): the lens glides to the next segment
//! over 0.45 s on Craft's bezier (0.35, 0.75, 0.4, 1), stretches 31 pt wider and x1.5 taller over 0.22 s and relaxes over the next
//! 0.20 s, its fill turns to a faint milk (0.3 at first, then 0.04) and fills back at the end, and the rim shows while it moves and
//! fades over the last 0.12 s. A press during a move starts from the lens's current place and size. Reduced motion crossfades the
//! lens (0.18 s); no motion cuts. The arrow keys step and wrap while the pill has the keyboard. Also here: `bubble_pill`, the drawn
//! bubble pill (`SegmentedPill.swift`) with the bubble sliding on `lively`, and `step_wrap`.

use crate::{animate_to, icon, motion, with_focus_ring, Theme};
use castle_tokens::{color, icon as icon_size, MotionLevel, Spring, DISABLED_OPACITY};
use gpui::{canvas, div, hsla, prelude::*, px, App, Bounds, ClickEvent, ElementId, Pixels, Window};
use std::{rc::Rc, time::Instant};

pub const TRACK_HEIGHT: f32 = 30.0;
pub const SEGMENT_HEIGHT: f32 = 26.0;
/// The space between the track's ends and the end lenses (`LensSegmentedPill.inset`).
pub const INSET: f32 = 2.0;

/// The whole move, in seconds at normal speed; the glide inside it; the crossfade of reduced motion.
pub const MOVE_SECONDS: f32 = 0.58;
pub const GLIDE_SECONDS: f32 = 0.45;
pub const CROSSFADE_SECONDS: f32 = 0.18;
/// The lens grows by a fixed 31 pt along the way (Craft: 57 to 88 pt) whatever the segment width, and x1.5 in height.
pub const STRETCH_POINTS: f32 = 31.0;
pub const STRETCH_HEIGHT: f32 = 0.5;

/// Craft's position curve: a cubic bezier (0.35, 0.75, 0.4, 1), solved for the time.
pub fn ease(t: f32) -> f32 {
    let (x1, y1, x2, y2) = (0.35f32, 0.75f32, 0.4f32, 1.0f32);
    let bez = |s: f32, a: f32, b: f32| {
        3.0 * (1.0 - s) * (1.0 - s) * s * a + 3.0 * (1.0 - s) * s * s * b + s * s * s
    };
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    let t = t.clamp(0.0, 1.0);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if bez(mid, x1, x2) < t {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    bez((lo + hi) / 2.0, y1, y2)
}

/// A smooth 0 to 1 (the cubic keyframes of the stretch).
fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// One move of the lens: from a place (in segments, fractional when it was interrupted) to a segment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LensMove {
    pub from: f32,
    pub to: usize,
    /// A glide was in flight when this move began: the lens starts milky (its fill stays at 0.04) and at the size it had.
    pub interrupted: bool,
    /// The size the lens had when it was interrupted, as a share of its full stretch (0 to 1).
    pub stretch_at_start: f32,
}

/// What the lens looks like at one moment of a move.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LensValues {
    /// The lens centre in segments (0.5 is the middle of the first).
    pub position: f32,
    /// The share of the full stretch the lens has now (0 to 1): width + 31 pt x this, height x (1 + 0.5 x this).
    pub stretch: f32,
    /// The rim's strength: 1 while it moves, 0 at rest.
    pub rim: f32,
    /// The fill's opacity: 1 at rest, a faint milk while it moves.
    pub fill: f32,
}

impl LensMove {
    pub fn new(from: f32, to: usize) -> Self {
        Self {
            from,
            to,
            interrupted: false,
            stretch_at_start: 0.0,
        }
    }

    /// The stretch share at time `t` seconds (nominal, at normal speed).
    fn stretch_at(&self, t: f32) -> f32 {
        if t < 0.22 {
            lerp(self.stretch_at_start, 1.0, smooth(t / 0.22))
        } else if t < 0.42 {
            1.0 - smooth((t - 0.22) / 0.20)
        } else {
            0.0
        }
    }

    fn fill_at(&self, t: f32) -> f32 {
        let milk = 0.04;
        let start = if self.interrupted { milk } else { 1.0 };
        let first = if self.interrupted { milk } else { 0.3 };
        if t < 0.05 {
            lerp(start, first, t / 0.05)
        } else if t < 0.20 {
            lerp(first, milk, (t - 0.05) / 0.15)
        } else if t < 0.42 {
            milk
        } else if t < 0.56 {
            lerp(milk, 1.0, (t - 0.42) / 0.14)
        } else {
            1.0
        }
    }

    /// The lens at `t` seconds (nominal) into the move.
    pub fn values(&self, t: f32) -> LensValues {
        let t = t.max(0.0);
        let p = (t / GLIDE_SECONDS).min(1.0);
        let rim = if t < 0.46 {
            1.0
        } else {
            (1.0 - (t - 0.46) / 0.12).clamp(0.0, 1.0)
        };
        LensValues {
            position: lerp(self.from, self.to as f32, ease(p)) + 0.5,
            stretch: self.stretch_at(t),
            rim,
            fill: self.fill_at(t),
        }
    }

    /// Whether the move is over at `t`.
    pub fn done(t: f32) -> bool {
        t >= MOVE_SECONDS
    }

    /// The move for a new target `t` seconds (nominal) into this one: inside the move it starts from the lens's current place and
    /// size; at rest it starts at the segment the lens is on.
    pub fn retargeted(&self, to: usize, t: f32) -> LensMove {
        if Self::done(t) {
            return LensMove::new(self.to as f32, to);
        }
        let v = self.values(t);
        LensMove {
            from: v.position - 0.5,
            to,
            interrupted: true,
            stretch_at_start: v.stretch,
        }
    }
}

/// The segment after `index` in `delta` direction, wrapping round (the arrow keys of a segmented control).
pub fn step_wrap(index: usize, delta: isize, len: usize) -> usize {
    if len == 0 {
        return 0;
    }
    (index as isize + delta).rem_euclid(len as isize) as usize
}

fn rim_colour(dark: bool, strength: f32) -> gpui::Hsla {
    if dark {
        hsla(0.0, 0.0, 1.0, 0.32 * strength)
    } else {
        hsla(0.0, 0.0, 0.0, 0.2 * strength)
    }
}

/// The soft shadow of the lens: black 8 %, radius 1, 0.5 down (`LensSegmentedPill.swift:425-430`).
fn rest_shadow() -> gpui::BoxShadow {
    gpui::BoxShadow {
        color: hsla(0.0, 0.0, 0.0, 0.08),
        offset: gpui::point(px(0.0), px(0.5)),
        blur_radius: px(1.0),
        spread_radius: px(0.0),
        inset: false,
    }
}

/// One segment: its icon file and its tooltip text.
pub struct Segment {
    pub icon: &'static str,
    pub tooltip: String,
}

/// Called with the index of the segment pressed.
pub type SegmentPick = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// What the pill remembers between frames: the segment it shows, the move in flight, when it began and the track's width.
struct LensClock {
    chosen: usize,
    moving: Option<(LensMove, Instant)>,
    width: f32,
}

/// The lens as drawn: centre, size, fill opacity, rim strength, in points inside the lane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LensShape {
    pub centre: f32,
    pub width: f32,
    pub height: f32,
    pub fill: f32,
    pub rim: f32,
}

/// The shape of a lens at one moment, for a lane of `lane` points with `n` segments.
pub fn lens_shape(v: LensValues, lane: f32, n: usize) -> LensShape {
    let slot = lane / n.max(1) as f32;
    LensShape {
        centre: v.position * slot,
        width: slot + STRETCH_POINTS * v.stretch,
        height: SEGMENT_HEIGHT * (1.0 + STRETCH_HEIGHT * v.stretch),
        fill: v.fill,
        rim: v.rim,
    }
}

/// The pill. `chosen` is the index of the selected segment; `on_pick` gets the index pressed.
#[allow(clippy::too_many_arguments)] // the look, and the window and app a keyed lens clock needs
pub fn segmented_pill(
    id: impl Into<ElementId>,
    segments: &[Segment],
    chosen: usize,
    speed: f32,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
    on_pick: SegmentPick,
) -> gpui::Stateful<gpui::Div> {
    let id: ElementId = id.into();
    let n = segments.len().max(1);
    let level = motion(cx).effective();
    let clock = window.use_keyed_state(ElementId::from((id.clone(), "lens")), cx, |_, _| {
        LensClock {
            chosen,
            moving: None,
            width: 250.0,
        }
    });
    // The lens shape now, and the one it left (for the reduced-motion crossfade).
    let (shape, from_shape, fade, width_writer, values_none) = {
        let speed = speed.max(0.01);
        let now = Instant::now();
        let (values, from_values, fade, lane) = clock.update(cx, |c, _| {
            if c.chosen != chosen {
                let mv = match c.moving {
                    Some((m, at)) => m.retargeted(chosen, at.elapsed().as_secs_f32() * speed),
                    None => LensMove::new(c.chosen as f32, chosen),
                };
                c.moving = Some((mv, now));
                c.chosen = chosen;
            }
            let lane = (c.width - 2.0 * INSET).max(1.0);
            match c.moving {
                Some((m, at)) => {
                    let t = at.elapsed().as_secs_f32() * speed;
                    match level {
                        MotionLevel::Normal if !LensMove::done(t) => {
                            (Some(m.values(t)), None, 1.0, lane)
                        }
                        MotionLevel::Reduced if t < CROSSFADE_SECONDS => {
                            (None, Some(m.from), smooth(t / CROSSFADE_SECONDS), lane)
                        }
                        _ => {
                            c.moving = None;
                            (None, None, 1.0, lane)
                        }
                    }
                }
                None => (None, None, 1.0, lane),
            }
        });
        if values.is_some() || from_values.is_some() {
            window.request_animation_frame();
        }
        let rest = LensValues {
            position: chosen as f32 + 0.5,
            stretch: 0.0,
            rim: 0.0,
            fill: 1.0,
        };
        let values_none = values.is_none();
        let shape = lens_shape(values.unwrap_or(rest), lane, n);
        let from_shape = from_values.map(|f| {
            lens_shape(
                LensValues {
                    position: f + 0.5,
                    ..rest
                },
                lane,
                n,
            )
        });
        (shape, from_shape, fade, clock.clone(), values_none)
    };
    let window_scale = window.scale_factor();
    let dark = theme.is_dark();
    let lens_fill = if dark {
        hsla(0.0, 0.0, 0.1, 1.0)
    } else {
        gpui::white()
    };
    let inset = (TRACK_HEIGHT - SEGMENT_HEIGHT) / 2.0;
    // At rest the lens is placed by share of the lane (right on the first frame, before the track has measured itself); while it moves,
    // by the measured points.
    let resting = values_none;
    let lens_at = |s: LensShape, alpha: f32, selector: bool| {
        let placed = if resting && selector {
            div()
                .absolute()
                .left(gpui::relative(chosen as f32 / n as f32))
                .w(gpui::relative(1.0 / n as f32))
                .top(px(inset))
                .h(px(SEGMENT_HEIGHT))
        } else {
            div()
                .absolute()
                .left(px(s.centre - s.width / 2.0))
                .top(px(inset + (SEGMENT_HEIGHT - s.height) / 2.0))
                .w(px(s.width))
                .h(px(s.height))
        };
        let mut lens = placed
            .rounded_full()
            .bg(gpui::Hsla {
                a: lens_fill.a * s.fill * alpha,
                ..lens_fill
            })
            .border(px(crate::pixel::hairline(window_scale)))
            .border_color(rim_colour(dark, s.rim))
            .shadow(vec![rest_shadow()]);
        if selector {
            lens = lens.debug_selector(|| "pill-lens".to_string());
        }
        lens
    };
    // The lens runs inside a lane inset on both sides, so the end lenses do not touch the track's ends.
    let mut lane = div()
        .absolute()
        .top_0()
        .bottom_0()
        .left(px(INSET))
        .right(px(INSET))
        .child(lens_at(shape, fade, true));
    if let Some(old) = from_shape {
        lane = lane.child(lens_at(LensShape { ..old }, 1.0 - fade, false));
    }
    let mut slots = div()
        .absolute()
        .top_0()
        .bottom_0()
        .left(px(INSET))
        .right(px(INSET))
        .flex()
        .flex_row();
    for (i, seg) in segments.iter().enumerate() {
        let ink = if i == chosen {
            theme.color(&color::TEXT)
        } else {
            theme.color(&color::TEXT3)
        };
        let pick = on_pick.clone();
        let tip = seg.tooltip.clone();
        slots = slots.child(
            div()
                .id(ElementId::from((id.clone(), format!("seg{i}"))))
                .flex_1()
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .relative()
                .child(crate::tooltip::anchor())
                .tooltip(crate::Tooltip::text(tip))
                .on_click(move |_: &ClickEvent, window, cx| pick(i, window, cx))
                .child(icon(seg.icon, icon_size::LARGE, ink)),
        );
    }
    // The track measures itself, so the lens knows how many points a segment is.
    let measure = canvas(
        move |b: Bounds<Pixels>, _, cx| {
            let w = f32::from(b.size.width);
            width_writer.update(cx, |c, _| c.width = w);
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_full();
    let arrows = on_pick.clone();
    let track = div()
        .id(id.clone())
        .debug_selector(|| "pill-track".to_string())
        .relative()
        .w_full()
        .h(px(TRACK_HEIGHT))
        .rounded_full()
        .bg(theme.color(&color::SEP))
        .child(measure)
        .child(lane)
        .child(slots)
        .on_key_down(move |e, window, cx| {
            let delta = match e.keystroke.key.as_str() {
                "left" => -1,
                "right" => 1,
                _ => return,
            };
            if e.keystroke.modifiers.modified() {
                return;
            }
            cx.stop_propagation();
            arrows(step_wrap(chosen, delta, n), window, cx);
        });
    with_focus_ring(
        track,
        id,
        TRACK_HEIGHT / 2.0,
        false,
        false,
        theme,
        window,
        cx,
    )
}

/// The drawn bubble pill (`SegmentedPill`): items 32 x 24 (26 high when it fills the width), 2 pt of room and gap, a hairline track and
/// one bubble (light: paper; dark: the pressed ground; quiet: the sidebar's selected fill) that slides on `lively`. A disabled pill
/// fades. Reduced motion fades the bubble in the new place instead.
#[allow(clippy::too_many_arguments)]
pub fn bubble_pill(
    id: impl Into<ElementId>,
    segments: &[Segment],
    chosen: usize,
    fills_width: bool,
    quiet: bool,
    disabled: bool,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
    on_pick: SegmentPick,
) -> gpui::Stateful<gpui::Div> {
    let id: ElementId = id.into();
    let n = segments.len().max(1) as f32;
    let speed = motion(cx).speed;
    let at = animate_to(
        ElementId::from((id.clone(), "bubble")),
        chosen as f32,
        chosen as f32,
        Spring::Lively,
        speed,
        window,
        cx,
    );
    let item_h = if fills_width { SEGMENT_HEIGHT } else { 24.0 };
    let item_w = 32.0;
    let bubble_fill = if quiet {
        theme.color(&color::ROW_SELECTED)
    } else if theme.is_dark() {
        theme.color(&color::FILL2)
    } else {
        theme.color(&color::PAGE)
    };
    let mut bubble = div()
        .absolute()
        .top_0()
        .h_full()
        .rounded_full()
        .bg(bubble_fill);
    if !quiet {
        bubble = bubble.shadow(vec![rest_shadow()]);
    }
    // Items are 2 pt apart; the bubble moves one item plus one gap per step. A pill that fills the width has flexible items, so the
    // bubble is placed by share instead.
    bubble = if fills_width {
        bubble
            .left(gpui::relative(at / n))
            .w(gpui::relative(1.0 / n))
    } else {
        bubble.left(px(at * (item_w + 2.0))).w(px(item_w))
    };
    let lane = div()
        .absolute()
        .top(px(2.0))
        .bottom(px(2.0))
        .left(px(2.0))
        .right(px(2.0))
        .child(bubble);
    let mut row = div().relative().flex().flex_row().gap(px(2.0)).p(px(2.0));
    for (i, seg) in segments.iter().enumerate() {
        let selected = i == chosen;
        let ink = if selected {
            theme.color(&color::TEXT)
        } else {
            theme.color(&color::TEXT2)
        };
        let pick = on_pick.clone();
        let tip = seg.tooltip.clone();
        let item = div()
            .id(ElementId::from((id.clone(), format!("item{i}"))))
            .relative()
            .h(px(item_h))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .cursor_pointer()
            .when(fills_width, |d| d.flex_1())
            .when(!fills_width, |d| d.w(px(item_w)))
            .child(crate::tooltip::anchor())
            .tooltip(crate::Tooltip::text(tip))
            .on_click(move |_: &ClickEvent, window, cx| pick(i, window, cx))
            .child(icon(
                seg.icon,
                if fills_width {
                    icon_size::LARGE
                } else {
                    icon_size::REGULAR
                },
                ink,
            ));
        row = row.child(item);
    }
    let arrows = on_pick.clone();
    let count = segments.len();
    let track = div()
        .id(id.clone())
        .relative()
        .rounded_full()
        .when(!fills_width, |d| d.flex_none())
        .when(fills_width, |d| d.w_full())
        .bg(if quiet {
            gpui::transparent_black()
        } else {
            theme.color(&color::SEP)
        })
        .opacity(if disabled { DISABLED_OPACITY } else { 1.0 })
        .child(lane)
        .child(row)
        .on_key_down(move |e, window, cx| {
            let delta = match e.keystroke.key.as_str() {
                "left" => -1,
                "right" => 1,
                _ => return,
            };
            if e.keystroke.modifiers.modified() || disabled {
                return;
            }
            cx.stop_propagation();
            arrows(step_wrap(chosen, delta, count), window, cx);
        });
    with_focus_ring(track, id, 15.0, disabled, false, theme, window, cx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Theme;
    use castle_tokens::Appearance;
    use gpui::{Render, TestAppContext};

    struct Host(usize);
    impl Render for Host {
        fn render(
            &mut self,
            window: &mut Window,
            cx: &mut gpui::Context<Self>,
        ) -> impl IntoElement {
            let theme = *cx.global::<Theme>();
            let segments: Vec<Segment> = ["list", "star", "clock"]
                .iter()
                .map(|i| Segment {
                    icon: i,
                    tooltip: String::new(),
                })
                .collect();
            div().w(px(240.0)).child(segmented_pill(
                "pill",
                &segments,
                self.0,
                1.0,
                &theme,
                window,
                cx,
                Rc::new(|_, _, _| {}),
            ))
        }
    }

    #[test]
    fn the_curve_starts_at_zero_ends_at_one_and_never_goes_back() {
        assert!(ease(0.0).abs() < 1e-3 && (ease(1.0) - 1.0).abs() < 1e-3);
        let mut last = 0.0;
        for i in 0..=100 {
            let e = ease(i as f32 / 100.0);
            assert!(e >= last - 1e-4, "monotone at {i}");
            last = e;
        }
        assert!(
            ease(0.25) > 0.5,
            "fast at the start: the bezier (0.35, 0.75, 0.4, 1)"
        );
    }

    #[test]
    fn a_move_stretches_to_thirty_one_points_at_0_22_and_is_back_at_0_42() {
        let m = LensMove::new(0.0, 2);
        let slot = 80.0;
        assert_eq!(m.values(0.0).stretch, 0.0);
        let peak = lens_shape(m.values(0.22), slot * 3.0, 3);
        assert!(
            (peak.width - (slot + 31.0)).abs() < 0.01,
            "31 pt wider: {}",
            peak.width
        );
        assert!(
            (peak.height - SEGMENT_HEIGHT * 1.5).abs() < 0.01,
            "x1.5 taller"
        );
        assert_eq!(m.values(0.42).stretch, 0.0);
        let rest = lens_shape(m.values(0.58), slot * 3.0, 3);
        assert!((rest.width - slot).abs() < 0.01 && (rest.height - SEGMENT_HEIGHT).abs() < 0.01);
    }

    #[test]
    fn the_glide_lands_on_the_segment_at_0_45_and_the_whole_move_lasts_0_58() {
        let m = LensMove::new(0.0, 2);
        assert!((m.values(0.0).position - 0.5).abs() < 1e-4);
        assert!((m.values(0.45).position - 2.5).abs() < 1e-3);
        assert!((m.values(0.58).position - 2.5).abs() < 1e-3);
        assert!(!LensMove::done(0.57) && LensMove::done(0.58));
    }

    #[test]
    fn the_rim_shows_while_it_moves_and_fades_over_the_last_0_12_seconds() {
        let m = LensMove::new(0.0, 1);
        assert_eq!(m.values(0.0).rim, 1.0);
        assert_eq!(m.values(0.46).rim, 1.0);
        assert!((m.values(0.52).rim - 0.5).abs() < 1e-3);
        assert!(m.values(0.58).rim.abs() < 1e-4);
        assert_eq!(rim_colour(false, 0.0).a, 0.0);
        assert!(rim_colour(true, 1.0).a > 0.3);
    }

    #[test]
    fn the_fill_turns_milky_then_fills_back() {
        let m = LensMove::new(0.0, 1);
        assert_eq!(m.values(0.0).fill, 1.0);
        assert!((m.values(0.05).fill - 0.3).abs() < 1e-3);
        assert!((m.values(0.20).fill - 0.04).abs() < 1e-3);
        assert!((m.values(0.30).fill - 0.04).abs() < 1e-3);
        assert!(m.values(0.50).fill > 0.5);
        assert_eq!(m.values(0.57).fill, 1.0);
    }

    #[test]
    fn a_press_during_a_move_starts_from_where_the_lens_is_and_stays_milky() {
        let m = LensMove::new(0.0, 2);
        let now = m.values(0.15);
        let next = m.retargeted(0, 0.15);
        assert!(next.interrupted && (next.from + 0.5 - now.position).abs() < 1e-4);
        assert!((next.stretch_at_start - now.stretch).abs() < 1e-4);
        let v = next.values(0.0);
        assert_eq!(v.fill, 0.04, "no flash back up to white");
        assert!(
            (v.stretch - now.stretch).abs() < 1e-4,
            "starts at the size it had"
        );
        let at_rest = m.retargeted(0, 0.9);
        assert!(
            !at_rest.interrupted && at_rest.from == 2.0,
            "after the move it starts at the segment the lens is on"
        );
    }

    #[test]
    fn arrows_step_and_wrap() {
        assert_eq!(step_wrap(0, -1, 3), 2);
        assert_eq!(step_wrap(2, 1, 3), 0);
        assert_eq!(step_wrap(1, 1, 3), 2);
        assert_eq!(step_wrap(0, 1, 0), 0);
    }

    #[gpui::test]
    fn the_end_lenses_keep_clear_of_the_track_ends(cx: &mut TestAppContext) {
        cx.update(|cx| cx.set_global(Theme::new(Appearance::Light)));
        for chosen in [0usize, 2] {
            let (_view, vcx) = cx.add_window_view(move |_, _| Host(chosen));
            let track = vcx.debug_bounds("pill-track").unwrap();
            let lens = vcx.debug_bounds("pill-lens").unwrap();
            assert!(
                lens.left() - track.left() >= px(INSET),
                "left gap {:?}",
                lens.left() - track.left()
            );
            assert!(
                track.right() - lens.right() >= px(INSET),
                "right gap {:?}",
                track.right() - lens.right()
            );
            let slot = (f32::from(track.size.width) - 2.0 * INSET) / 3.0;
            assert!(
                (f32::from(lens.size.width) - slot).abs() < 0.5,
                "the lens is one slot wide"
            );
        }
    }
}
