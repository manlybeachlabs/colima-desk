// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! The state of a session as one small mark. Port of `BlitzKit/Components/StatusMark.swift`.
//! Done-and-seen draws nothing; the others sit in a fixed 14 pt square so rows never shift when a mark changes. Every circle of a
//! mark is painted in one pass from one snapped centre (`pixel::concentric`), so rings and dots stay centred at every scale.

use crate::{icon, mark_paint, pixel, Theme};
use castle_tokens::{color, icon as icon_size, size, Spring, Timing};
use gpui::{canvas, div, prelude::*, px, Animation, AnimationExt, AnyElement, Bounds, ElementId, Hsla, Pixels, Window};
use std::{f32::consts::PI, sync::{atomic::{AtomicU32, Ordering}, OnceLock}, time::{Duration, Instant}};

/// Where the breaths count from. Every working mark reads the same clock, so all of them breathe in step (the Mac reads
/// the absolute time too: `StatusMark.swift:108-109`).
pub(crate) fn phase_now(period: f32) -> f32 {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    let t = EPOCH.get_or_init(Instant::now).elapsed().as_secs_f32();
    (t % period) / period
}

/// The phase a picture run holds every working mark at (`f32` bits; `u32::MAX` is a NaN: no hold).
static FROZEN_PHASE: AtomicU32 = AtomicU32::new(u32::MAX);

/// Holds every working mark still at `phase` of its breath (0 to 1), or lets them breathe again with `None`. A picture run does
/// this so two pictures of the same world are the same bytes, and so the marks stop asking for frames (P35).
pub fn freeze_breath(phase: Option<f32>) {
    FROZEN_PHASE.store(phase.map_or(u32::MAX, f32::to_bits), Ordering::Relaxed);
}

/// The held phase, if a picture run holds one.
pub(crate) fn frozen_phase() -> Option<f32> {
    Some(f32::from_bits(FROZEN_PHASE.load(Ordering::Relaxed))).filter(|p| !p.is_nan())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusKind {
    /// An approval or a question waits: an orange dot with a thin ring.
    NeedsYou,
    /// Claude is working: a firm ring with a soft core that fills and fades slowly. Nothing turns (still at mid breath under Reduce Motion).
    Working,
    /// The last turn failed: a small red square.
    Failed,
    /// Finished and not seen yet: a small grey dot.
    Unseen,
    /// The process is suspended: a moon.
    Suspended,
    /// Finished and seen: nothing.
    DoneSeen,
}

impl StatusKind {
    /// The VoiceOver words.
    pub fn label(self) -> &'static str {
        match self {
            StatusKind::NeedsYou => "Needs you",
            StatusKind::Working => "Working",
            StatusKind::Failed => "Failed",
            StatusKind::Unseen => "New result",
            StatusKind::Suspended => "Resting",
            StatusKind::DoneSeen => "Done",
        }
    }
}

/// The ring and dot of a needs-you mark: even diameters (12 and 6) so both centres land on the pixel grid.
pub const NEEDS_YOU_RING: f32 = size::MARK + 2.0;
pub const NEEDS_YOU_DOT: f32 = size::MARK - 4.0;
/// The halo starts this fraction of its size (`KitTiming.appearScale`).
const APPEAR_FROM: f32 = Timing::APPEAR_SCALE;
/// The working mark's diameter.
pub const WORKING_DIAMETER: f32 = size::MARK + 2.0;

/// The breath at a moment of the cycle: 0 (out) to 1 (full), a slow sine that eases at both ends.
pub fn breath(phase: f32) -> f32 {
    0.5 - 0.5 * (phase * 2.0 * PI).cos()
}

/// The core's opacity at a breath: 0.2 at the bottom of the breath, 0.7 at the top (`StatusMark.swift:121`).
pub fn core_opacity(breath: f32) -> f32 {
    0.2 + 0.5 * breath
}
/// The ring's opacity (`StatusMark.swift:119`).
pub const WORKING_RING_OPACITY: f32 = 0.85;
/// The most redraws a second a breathing mark asks for (`StatusMark.swift:104`).
pub const BREATH_FPS: f32 = 20.0;

/// What one paint pass draws for a mark.
#[derive(Clone, Copy)]
struct Look {
    kind: StatusKind,
    /// The working core's breath (0 to 1).
    breath: f32,
    /// The needs-you halo at this point of its pulse (0 to 1), if one plays.
    halo: Option<f32>,
    attention: Hsla,
    attention_soft: Hsla,
    accent: Hsla,
    danger: Hsla,
    tertiary: Hsla,
    /// The square the mark sits in: 14 (`.regular`) or 16 (`.large`, the sheets' working line).
    slot: f32,
}

/// Paints one mark in the 14 pt slot: every circle is drawn from the one snapped centre of the slot.
fn paint(look: Look, bounds: Bounds<Pixels>, window: &mut Window) {
    let scale = window.scale_factor();
    pixel::note_scale(scale);
    let c = mark_paint::centre_of(bounds);
    match look.kind {
        StatusKind::DoneSeen | StatusKind::Suspended => {}
        StatusKind::NeedsYou => {
            let g = pixel::concentric(c, NEEDS_YOU_RING, NEEDS_YOU_DOT, scale);
            if let Some(on) = look.halo {
                // One soft pulse in a circle 4 pt wider than the slot on every side, swelling in from `appearScale` and fading out.
                let full = icon_size::REGULAR + 8.0;
                let d = pixel::snap(full * (APPEAR_FROM + (1.0 - APPEAR_FROM) * on), scale).max(1.0 / scale);
                mark_paint::disc(window, g.centre, d, mark_paint::with_alpha(look.attention_soft, on));
            }
            let line = pixel::snap_line(1.5, scale);
            mark_paint::ring(window, g.centre, g.outer, line, mark_paint::with_alpha(look.attention, 0.35));
            mark_paint::disc(window, g.centre, g.inner, look.attention);
        }
        StatusKind::Working => {
            // A firm ring (stroke inside the 12) round a core of half its width, both from the one snapped centre.
            let diameter = look.slot - 2.0;
            let line = pixel::snap_line((diameter / 8.0).max(1.5), scale);
            let g = pixel::concentric(c, diameter, diameter / 2.0, scale);
            mark_paint::ring(window, g.centre, g.outer, line, mark_paint::with_alpha(look.accent, WORKING_RING_OPACITY));
            mark_paint::disc(window, g.centre, g.inner, mark_paint::with_alpha(look.accent, core_opacity(look.breath)));
        }
        StatusKind::Failed => {
            let g = pixel::centred(c, size::MARK - 2.0, scale);
            mark_paint::rounded_square(window, g.centre, g.outer, 2.0, look.danger);
        }
        StatusKind::Unseen => {
            let g = pixel::centred(c, size::MARK - 4.0, scale);
            mark_paint::disc(window, g.centre, g.outer, look.tertiary);
        }
    }
}

fn mark_canvas(look: Look) -> impl IntoElement {
    canvas(|_, _, _| (), move |bounds, _, window, _| paint(look, bounds, window)).size(px(look.slot))
}

/// One status mark. `id` must be unique among the marks on screen (the animation keeps its place under it). `still` or `speed` of 0
/// stops the arc (a mark past the list's budget, Reduce Motion); `speed` scales the turn for `--speed`.
pub fn status_mark(kind: StatusKind, still: bool, speed: f32, id: impl Into<ElementId>, theme: &Theme) -> AnyElement {
    status_mark_pulsing(kind, still, speed, id, theme, None)
}

/// A mark that may give the needs-you pulse. The Mac pulses only when a row's mark *changes* to needs-you (`SidebarRowView`'s
/// `onChange(of: model.mark)`), never when a mark is first drawn, scrolled into view or kept across a view switch. So the owner of
/// the row says when: `pulse` is the count of changes so far, and the halo plays while `Some(n)` is new under `id`. Pass the same
/// `n` on every draw until the pulse is over and `None` after; a new `n` starts another pulse.
pub fn status_mark_pulsing(kind: StatusKind, still: bool, speed: f32, id: impl Into<ElementId>, theme: &Theme, pulse: Option<u64>) -> AnyElement {
    status_mark_in(kind, still, speed, id, theme, pulse, None)
}

/// A working mark in another colour: the empty states' "Loading" lines draw it in the tertiary ink (the Mac's `WorkingIndicator(tint:)`).
pub fn status_mark_tinted(kind: StatusKind, still: bool, speed: f32, id: impl Into<ElementId>, theme: &Theme, tint: gpui::Hsla) -> AnyElement {
    status_mark_in(kind, still, speed, id, theme, None, Some(tint))
}

/// The working indicator at the `.large` icon size (16 pt slot, ring 14), as the Mac sheets draw it (C10-L1).
pub fn working_indicator_large(still: bool, speed: f32, id: impl Into<ElementId>, theme: &Theme, tint: gpui::Hsla) -> AnyElement {
    status_mark_sized(StatusKind::Working, still, speed, id, theme, None, Some(tint), icon_size::LARGE)
}

static MONOCHROME: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Settings > Appearance > State colors > Monochrome (`appearance.stateColours`): every status mark is drawn in grey.
pub fn set_monochrome(on: bool) -> bool {
    MONOCHROME.swap(on, std::sync::atomic::Ordering::Relaxed) != on
}

pub fn monochrome() -> bool {
    MONOCHROME.load(std::sync::atomic::Ordering::Relaxed)
}

/// The colours of the needs-you, soft, accent and failed parts of a mark: the state colours, or the one grey under Monochrome.
fn state_colours(theme: &Theme, tint: Option<gpui::Hsla>) -> (gpui::Hsla, gpui::Hsla, gpui::Hsla, gpui::Hsla) {
    if monochrome() {
        let grey = theme.color(&color::TEXT3);
        return (grey, grey.opacity(0.2), grey, grey);
    }
    (theme.color(&color::ORANGE), theme.color(&color::ORANGE_BG), tint.unwrap_or_else(|| theme.color(&color::ACCENT)), theme.color(&color::RED))
}

fn status_mark_in(kind: StatusKind, still: bool, speed: f32, id: impl Into<ElementId>, theme: &Theme, pulse: Option<u64>, tint: Option<gpui::Hsla>) -> AnyElement {
    status_mark_sized(kind, still, speed, id, theme, pulse, tint, icon_size::REGULAR)
}

#[allow(clippy::too_many_arguments)]
fn status_mark_sized(kind: StatusKind, still: bool, speed: f32, id: impl Into<ElementId>, theme: &Theme, pulse: Option<u64>, tint: Option<gpui::Hsla>, slot_pt: f32) -> AnyElement {
    let id: ElementId = id.into();
    let slot = || div().size(px(slot_pt)).flex_none();
    let (attention, attention_soft, accent, danger) = state_colours(theme, tint);
    let look = Look {
        kind,
        breath: 0.5,
        halo: None,
        attention,
        attention_soft,
        accent,
        danger,
        tertiary: theme.color(&color::TEXT3),
        slot: slot_pt,
    };
    match kind {
        StatusKind::DoneSeen => slot().into_any_element(),
        StatusKind::Suspended => {
            let ink = theme.color(&color::TEXT3);
            slot().child(canvas(
                move |b, window, cx| {
                    // SB-M2: the moon on whole device pixels of the slot's parity, as the other parts of the mark.
                    let scale = window.scale_factor();
                    let side = crate::pixel::fit_parity(size::MARK, icon_size::REGULAR, scale);
                    let off = crate::pixel::centre_offset(icon_size::REGULAR, side, scale);
                    let origin = gpui::point(b.origin.x + px(off), b.origin.y + px(off));
                    let mut el = icon("moon-fill", side, ink).into_any_element();
                    el.layout_as_root(gpui::size(px(side), px(side)).into(), window, cx);
                    el.prepaint_at(origin, window, cx);
                    el
                },
                |_, mut el, window, cx| el.paint(window, cx),
            ).size_full()).into_any_element()
        }
        // K-M14: the halo pulse is motion: under Reduce Motion or None the mark just shows its attention colour.
        StatusKind::NeedsYou => match pulse.filter(|_| speed > 0.0 && crate::reduce_motion::continuous_motion_allowed()) {
            Some(n) => {
                let id = ElementId::from((id, format!("halo{n}")));
                slot()
                    .with_animation(id, Animation::new(Duration::from_secs_f32(2.0 * Spring::Gentle.duration() / speed)), move |d, t| {
                        d.child(mark_canvas(Look { halo: Some((t * PI).sin()), ..look }))
                    })
                    .into_any_element()
            }
            None => slot().child(mark_canvas(look)).into_any_element(),
        },
        StatusKind::Working => {
            if let Some(phase) = frozen_phase() {
                slot().child(mark_canvas(Look { breath: breath(phase), ..look })).into_any_element()
            } else if still || speed <= 0.0 || !crate::reduce_motion::continuous_motion_allowed() {
                // Still at mid breath under Reduce Motion, past the list's budget and in folded headers: the ring-and-core shape
                // and the accent colour still say "working".
                slot().child(mark_canvas(look)).into_any_element()
            } else {
                // One breath in `WORKING_PULSE`, read off the one clock so every working mark on screen is at the same point.
                let period = Timing::WORKING_PULSE / speed;
                slot()
                    .with_animation(id, Animation::new(Duration::from_secs_f32(period)).repeat().with_max_fps(BREATH_FPS), move |d, _| {
                        d.child(mark_canvas(Look { breath: breath(phase_now(period)), ..look }))
                    })
                    .into_any_element()
            }
        }
        StatusKind::Failed | StatusKind::Unseen => slot().child(mark_canvas(look)).into_any_element(),
    }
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
    fn a_frozen_breath_is_held_and_can_be_let_go() {
        freeze_breath(Some(0.5));
        assert_eq!(frozen_phase(), Some(0.5));
        freeze_breath(None);
        assert_eq!(frozen_phase(), None);
    }

    #[test]
    fn the_core_fades_between_a_fifth_and_seven_tenths() {
        assert!((core_opacity(0.0) - 0.2).abs() < 1e-6);
        assert!((core_opacity(0.5) - 0.45).abs() < 1e-6);
        assert!((core_opacity(1.0) - 0.7).abs() < 1e-6);
    }

    #[test]
    fn even_diameters() {
        assert_eq!(NEEDS_YOU_RING % 2.0, 0.0);
        assert_eq!(NEEDS_YOU_DOT % 2.0, 0.0);
        assert_eq!(StatusKind::Unseen.label(), "New result");
    }
}

#[cfg(test)]
mod monochrome_tests {
    use super::*;
    use castle_tokens::Appearance;

    #[test]
    fn monochrome_draws_every_state_in_the_one_grey() {
        let theme = Theme::new(Appearance::Light);
        let (a, _, c, d) = state_colours(&theme, None);
        assert!(a != d && c != d, "the state colours differ");
        assert!(set_monochrome(true));
        let (a2, _, c2, d2) = state_colours(&theme, None);
        assert!(a2 == c2 && c2 == d2, "grey");
        assert!(set_monochrome(false));
        assert_eq!(state_colours(&theme, None).0, a);
    }
}
