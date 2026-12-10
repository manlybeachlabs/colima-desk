// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! The kit's named transitions as plain maths (no GPUI): given how far a thing has come in (0 to 1) they say its opacity, scale and
//! height share. Mac twin: `Motion/Transitions.swift` (`KitTransition`). The element code reads a [`Frame`] and draws it; the
//! progress itself comes from an [`crate::Animated`] on the transition's spring, so the same transition runs in the gallery and the app.
//!
//! Reduced motion turns every transition into opacity alone; none makes it identity; `cut` is identity at every level.

use castle_tokens::{MotionLevel, Spring, Timing};

/// What a thing looks like at one moment of a transition.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub opacity: f32,
    /// Scale from the transition's anchor.
    pub scale: f32,
    /// The share of its own height that shows (1 = whole). Content is pinned to the top and clipped.
    pub height: f32,
    /// A move in points along the transition's edge (0 at rest).
    pub offset: f32,
}

impl Frame {
    pub const REST: Frame = Frame {
        opacity: 1.0,
        scale: 1.0,
        height: 1.0,
        offset: 0.0,
    };
}

/// The transitions (`KitTransition`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Transition {
    /// Scale 0.96 and opacity, from an anchor.
    Appear,
    /// Move by `distance` points along an edge, with opacity.
    Slide {
        distance: f32,
    },
    Fade,
    /// A floating thing (menu, popover, toast): in at scale 0.92 on a 0.12 s spring; out on opacity only on `exit`.
    Floating,
    /// Height times the fraction, opacity the fraction squared.
    Collapse,
    /// Opacity fraction^0.5, height clipped to fraction^0.3 (a request card folding away).
    Fold,
    /// The old leaves on `exit`; the new one fades in on `smooth` after 0.85 of the exit.
    Replace,
    /// A collapse that waits 0.85 of the exit.
    CollapseAfterExit,
    /// Identity at every level.
    Cut,
    /// A hard cut, then the new body fades in over 0.08 s ease-out.
    CutThenFade,
}

impl Transition {
    pub const ALL: [Transition; 10] = [
        Transition::Appear,
        Transition::Slide { distance: 12.0 },
        Transition::Fade,
        Transition::Floating,
        Transition::Collapse,
        Transition::Fold,
        Transition::Replace,
        Transition::CollapseAfterExit,
        Transition::Cut,
        Transition::CutThenFade,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Transition::Appear => "appear",
            Transition::Slide { .. } => "slide",
            Transition::Fade => "fade",
            Transition::Floating => "floating",
            Transition::Collapse => "collapse",
            Transition::Fold => "fold",
            Transition::Replace => "replace",
            Transition::CollapseAfterExit => "collapseAfterExit",
            Transition::Cut => "cut",
            Transition::CutThenFade => "cutThenFade",
        }
    }

    /// The spring that drives the way in.
    pub const fn spring(self) -> Spring {
        match self {
            Transition::Floating => Spring::FloatingIn,
            Transition::Appear | Transition::Slide { .. } => Spring::Snappy,
            Transition::Fade | Transition::Replace | Transition::CollapseAfterExit => {
                Spring::Smooth
            }
            Transition::Collapse | Transition::Fold => Spring::Settle,
            Transition::Cut | Transition::CutThenFade => Spring::Snappy,
        }
    }

    /// Seconds to wait before the way in starts (`followDelay`: 0.85 of the exit).
    pub fn delay_in(self) -> f32 {
        match self {
            Transition::Replace | Transition::CollapseAfterExit => {
                Timing::FOLLOW_SHARE * Spring::Exit.duration()
            }
            _ => 0.0,
        }
    }

    /// The thing at `progress` (0 = not there, 1 = in) at motion `level`.
    pub fn frame(self, progress: f32, level: MotionLevel) -> Frame {
        let p = progress.clamp(0.0, 1.0);
        if self == Transition::Cut || level == MotionLevel::None {
            return Frame::REST;
        }
        if level == MotionLevel::Reduced {
            // Opacity alone: a collapse still reaches its final height, but at once.
            return Frame {
                opacity: p,
                ..Frame::REST
            };
        }
        match self {
            Transition::Appear => Frame {
                opacity: p,
                scale: lerp(Timing::APPEAR_SCALE, 1.0, p),
                ..Frame::REST
            },
            Transition::Floating => Frame {
                opacity: p,
                scale: lerp(Timing::FLOATING_APPEAR_SCALE, 1.0, p),
                ..Frame::REST
            },
            Transition::Slide { distance } => Frame {
                opacity: p,
                offset: distance * (1.0 - p),
                ..Frame::REST
            },
            Transition::Fade | Transition::Replace | Transition::CutThenFade => Frame {
                opacity: p,
                ..Frame::REST
            },
            Transition::Collapse | Transition::CollapseAfterExit => Frame {
                opacity: p * p,
                height: p,
                ..Frame::REST
            },
            Transition::Fold => Frame {
                opacity: p.sqrt(),
                height: p.powf(0.5 * FOLD_HEIGHT_LEAD),
                ..Frame::REST
            },
            Transition::Cut => Frame::REST,
        }
    }

    /// The way out at `progress` (1 = there, 0 = gone): a floating thing and a replaced content leave on opacity alone on `exit`.
    pub fn frame_out(self, progress: f32, level: MotionLevel) -> Frame {
        match self {
            Transition::Floating | Transition::Replace | Transition::CutThenFade
                if level != MotionLevel::None =>
            {
                Frame {
                    opacity: progress.clamp(0.0, 1.0),
                    ..Frame::REST
                }
            }
            Transition::CutThenFade | Transition::Cut => Frame::REST,
            _ => self.frame(progress, level),
        }
    }
}

/// The visible height leads the opacity curve (`KitFoldOwnClip.heightLead`).
pub const FOLD_HEIGHT_LEAD: f32 = 0.6;

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// `cutThenFade`: the new body at `seconds` after the cut (ease-out over 0.08 s, stretched by `speed`; the cut itself is at once).
pub fn cut_then_fade_opacity(seconds: f32, level: MotionLevel, speed: f32) -> f32 {
    let duration = level.fade_duration(Timing::BODY_FADE, speed);
    if duration <= 0.0 {
        return 1.0;
    }
    let x = (seconds / duration).clamp(0.0, 1.0);
    1.0 - (1.0 - x) * (1.0 - x)
}

/// `replace` on a clock in seconds since the swap: (old opacity, new opacity). The old leaves linearly over the `exit` spring
/// (0.09 s); the new starts after 0.85 of it and rises over `smooth`.
pub fn replace_opacity(seconds: f32, level: MotionLevel) -> (f32, f32) {
    let exit = level.fade_duration(Spring::Exit.duration(), 1.0).max(1e-4);
    let old = (1.0 - seconds / exit).clamp(0.0, 1.0);
    if level == MotionLevel::None {
        return (0.0, 1.0);
    }
    let start = Timing::FOLLOW_SHARE * exit;
    let rise = level.fade_duration(Spring::Smooth.duration(), 1.0);
    let new = ((seconds - start) / rise).clamp(0.0, 1.0);
    (old, new)
}

/// One digit position of a count that changed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DigitRoll {
    /// The digit that leaves (None for a position that is new).
    pub old: Option<char>,
    pub new: char,
    /// False for a digit that did not change: it just stays.
    pub rolls: bool,
}

/// The digits of a count that goes from `from` to `to`, aligned at the right, with which of them roll (`numericText`).
pub fn digit_rolls(from: u64, to: u64) -> Vec<DigitRoll> {
    let (a, b) = (from.to_string().into_bytes(), to.to_string().into_bytes());
    let width = b.len();
    (0..width)
        .map(|i| {
            let new = b[i] as char;
            let old = (i + a.len()).checked_sub(width).map(|j| a[j] as char);
            DigitRoll {
                old,
                new,
                rolls: old != Some(new),
            }
        })
        .collect()
}

/// How a rolling digit looks at `progress` (0 = old shown, 1 = new shown), going up when the count grows. Returns
/// (old opacity, old y offset, new opacity, new y offset), offsets as shares of the digit's height (negative = up).
/// Reduced motion crossfades; none jumps.
pub fn digit_frame(progress: f32, going_up: bool, level: MotionLevel) -> (f32, f32, f32, f32) {
    let p = progress.clamp(0.0, 1.0);
    match level {
        MotionLevel::None => (0.0, 0.0, 1.0, 0.0),
        MotionLevel::Reduced => (1.0 - p, 0.0, p, 0.0),
        MotionLevel::Normal => {
            let dir = if going_up { -1.0 } else { 1.0 };
            (1.0 - p, dir * p, p, -dir * (1.0 - p))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const N: MotionLevel = MotionLevel::Normal;

    #[test]
    fn appear_scales_from_96_percent_and_floating_from_92() {
        let f = Transition::Appear.frame(0.0, N);
        assert_eq!((f.opacity, f.scale), (0.0, 0.96));
        assert_eq!(Transition::Appear.frame(1.0, N), Frame::REST);
        assert_eq!(Transition::Floating.frame(0.0, N).scale, 0.96);
    }

    #[test]
    fn collapse_fades_with_the_square_and_fold_holds_content_longer() {
        let c = Transition::Collapse.frame(0.5, N);
        assert_eq!((c.height, c.opacity), (0.5, 0.25));
        let f = Transition::Fold.frame(0.25, N);
        assert!((f.opacity - 0.5).abs() < 1e-6);
        assert!((f.height - 0.25f32.powf(0.3)).abs() < 1e-6);
        assert!(
            f.height > 0.25 && f.opacity > 0.25,
            "fold keeps content drawn while it folds"
        );
    }

    #[test]
    fn reduced_is_opacity_only_none_and_cut_are_identity() {
        for t in Transition::ALL {
            let r = t.frame(0.5, MotionLevel::Reduced);
            if t != Transition::Cut {
                assert_eq!(
                    (r.scale, r.height, r.offset),
                    (1.0, 1.0, 0.0),
                    "{}",
                    t.name()
                );
                assert_eq!(r.opacity, 0.5, "{}", t.name());
            }
            assert_eq!(t.frame(0.5, MotionLevel::None), Frame::REST, "{}", t.name());
            assert_eq!(Transition::Cut.frame(0.2, N), Frame::REST);
        }
    }

    #[test]
    fn a_floating_thing_leaves_on_opacity_alone() {
        let f = Transition::Floating.frame_out(0.4, N);
        assert_eq!((f.opacity, f.scale), (0.4, 1.0));
    }

    #[test]
    fn replace_waits_85_percent_of_the_exit_and_cut_then_fade_is_80_ms() {
        let (old, new) = replace_opacity(0.0, N);
        assert_eq!((old, new), (1.0, 0.0));
        let (old, new) = replace_opacity(0.09, N);
        assert_eq!(old, 0.0);
        assert!(new > 0.0 && new < 0.2);
        assert_eq!(replace_opacity(0.3, N).1, 1.0);
        assert_eq!(cut_then_fade_opacity(0.0, N, 1.0), 0.0);
        assert_eq!(cut_then_fade_opacity(0.08, N, 1.0), 1.0);
        assert!(
            cut_then_fade_opacity(0.04, N, 1.0) > 0.5,
            "ease-out: more than half done at half time"
        );
        assert_eq!(cut_then_fade_opacity(0.0, MotionLevel::None, 1.0), 1.0);
        assert_eq!(Transition::Replace.delay_in(), 0.85 * 0.09);
    }

    #[test]
    fn digits_roll_only_where_they_change() {
        let r = digit_rolls(19, 20);
        assert_eq!(r.iter().map(|d| d.rolls).collect::<Vec<_>>(), [true, true]);
        let r = digit_rolls(129, 130);
        assert_eq!(
            r.iter().map(|d| d.rolls).collect::<Vec<_>>(),
            [false, true, true]
        );
        let r = digit_rolls(9, 10);
        assert_eq!((r[0].old, r[0].new), (None, '1'));
        let up = digit_frame(0.5, true, N);
        assert!(
            up.1 < 0.0 && up.3 > 0.0,
            "up: the old goes up, the new comes from below"
        );
        assert_eq!(
            digit_frame(0.5, true, MotionLevel::Reduced),
            (0.5, 0.0, 0.5, 0.0)
        );
    }
}
