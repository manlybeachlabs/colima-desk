// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! A two-way (or few-way) choice drawn as Craft's text switch: a quiet capsule track with ONE raised thumb behind the chosen label.
//! Use it where a row needs "A | B"; icons only go to the segmented pill. The thumb glides on `smooth`. Mac twin:
//! `Components/TextSegmented.swift`. (The sidebar's scope row is one of these.)

use crate::{animate_to, icon, motion, text_style, SurfaceExt, Theme, Tooltip};
use castle_tokens::{
    color, icon as icon_size, metrics::S4, shadow::SurfaceLevel, size, Spring, TextStyle,
    DISABLED_OPACITY,
};
use gpui::{div, prelude::*, px, App, ClickEvent, Div, ElementId, Window};
use std::rc::Rc;

/// A segment of the regular size is 30 pt high (the track adds 4 pt above and below).
pub const REGULAR_SEGMENT: f32 = 30.0;

/// How big the labels and segments are: `Compact` (the default: the chosen label body medium, the others caption), `Choice` (every label
/// body medium, as Swift's `SegmentedChoice` in a Settings row) and `Regular` (the toolbar's, 30 pt segments).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Look {
    Compact,
    Choice,
    Regular,
}

/// One segment: words, or an icon (then the words are its tooltip).
#[derive(Clone)]
pub struct TextSegment {
    pub title: String,
    pub icon: Option<&'static str>,
    pub disabled: bool,
    /// The id a scenario presses the segment by (`TestIdExt::test_id`); none by default. The table says the title as its words and
    /// `enabled: false` for a disabled segment (or while the whole control is).
    pub test_id: Option<gpui::SharedString>,
}

impl TextSegment {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            icon: None,
            disabled: false,
            test_id: None,
        }
    }

    /// Names the segment for a scenario (`worktrees.new.tab.existing`).
    pub fn test_id(mut self, id: impl Into<gpui::SharedString>) -> Self {
        self.test_id = Some(id.into());
        self
    }

    pub fn icon(mut self, name: &'static str) -> Self {
        self.icon = Some(name);
        self
    }

    pub fn disabled(mut self, on: bool) -> Self {
        self.disabled = on;
        self
    }
}

pub type SegmentChosen = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// The track: `chosen` is the index shown on the thumb. `id` must be unique on screen. `disabled` fades the whole control.
#[allow(clippy::too_many_arguments)]
pub fn text_segmented(
    id: impl Into<ElementId>,
    items: &[TextSegment],
    chosen: usize,
    disabled: bool,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
    on_pick: SegmentChosen,
) -> gpui::Stateful<Div> {
    text_segmented_sized(
        id, items, chosen, disabled, None, theme, window, cx, on_pick,
    )
}

/// Where the thumb is and how wide, as fractions of the lane, when it is at segment position `at` (fractional while it glides) and the
/// segments have the relative widths `weights` (`None`: all equal, as the Mac's `TextSegmented` inside a fixed-width row).
pub fn thumb_span(at: f32, weights: Option<&[f32]>, n: usize) -> (f32, f32) {
    let n = n.max(1);
    let w: Vec<f32> = match weights {
        Some(w) if w.len() == n && w.iter().all(|x| *x > 0.0) => w.to_vec(),
        _ => vec![1.0; n],
    };
    let total: f32 = w.iter().sum();
    let at = at.clamp(0.0, (n - 1) as f32);
    let i = at.floor() as usize;
    let t = at - i as f32;
    let left_of = |k: usize| w[..k].iter().sum::<f32>() / total;
    let next = (i + 1).min(n - 1);
    let left = left_of(i) + (left_of(next) - left_of(i)) * t;
    let width = (w[i] + (w[next] - w[i]) * t) / total;
    (left, width)
}

/// The same control where each segment has its own width (`weights`, any unit: the words' widths), so a long word does not stretch
/// the others.
#[allow(clippy::too_many_arguments)]
pub fn text_segmented_sized(
    id: impl Into<ElementId>,
    items: &[TextSegment],
    chosen: usize,
    disabled: bool,
    weights: Option<&[f32]>,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
    on_pick: SegmentChosen,
) -> gpui::Stateful<Div> {
    segmented(
        id,
        items,
        chosen,
        disabled,
        weights,
        Look::Compact,
        theme,
        window,
        cx,
        on_pick,
    )
}

/// The size of a segmented choice in a Settings row (Swift `SegmentedChoice`): every label is body medium, the chosen one told by its
/// thumb, not by a bigger word; the segments are 22 pt high inside the 4 pt track.
#[allow(clippy::too_many_arguments)]
pub fn text_segmented_choice(
    id: impl Into<ElementId>,
    items: &[TextSegment],
    chosen: usize,
    disabled: bool,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
    on_pick: SegmentChosen,
) -> gpui::Stateful<Div> {
    segmented(
        id,
        items,
        chosen,
        disabled,
        None,
        Look::Choice,
        theme,
        window,
        cx,
        on_pick,
    )
}

/// The regular size, as the Swift segmented control in the toolbar (`containers.selected`): a 38 pt track, segments 30 pt high, every
/// label 13 pt (the chosen one medium).
#[allow(clippy::too_many_arguments)]
pub fn text_segmented_regular(
    id: impl Into<ElementId>,
    items: &[TextSegment],
    chosen: usize,
    disabled: bool,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
    on_pick: SegmentChosen,
) -> gpui::Stateful<Div> {
    segmented(
        id,
        items,
        chosen,
        disabled,
        None,
        Look::Regular,
        theme,
        window,
        cx,
        on_pick,
    )
}

#[allow(clippy::too_many_arguments)]
fn segmented(
    id: impl Into<ElementId>,
    items: &[TextSegment],
    chosen: usize,
    disabled: bool,
    weights: Option<&[f32]>,
    look: Look,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
    on_pick: SegmentChosen,
) -> gpui::Stateful<Div> {
    let id: ElementId = id.into();
    let regular = look == Look::Regular;
    let segment_height = match look {
        Look::Regular => REGULAR_SEGMENT,
        Look::Choice => size::CONTROL_SMALL - 2.0,
        Look::Compact => size::CONTROL_SMALL - 4.0,
    };
    let total: f32 = weights.map(|w| w.iter().sum()).unwrap_or(1.0);
    let glass = regular
        .then(|| {
            crate::glass::pane(
                &id,
                crate::glass::GlassLook {
                    margin: crate::glass::MARGIN,
                    radius: (REGULAR_SEGMENT + 2.0 * S4) / 2.0,
                    backdrop: crate::glass::rgba_of(theme.color(&color::PAGE)),
                    dark: theme.is_dark(),
                    tint: None,
                    pressed: false,
                },
                window,
                cx,
            )
        })
        .flatten();
    let glassy = glass.is_some();
    // The thumb glides to the chosen segment on `smooth` (`motion.perform(.smooth)` and a matched thumb).
    let at = animate_to(
        ElementId::from((id.clone(), "thumb")),
        chosen as f32,
        chosen as f32,
        Spring::Smooth,
        motion(cx).speed,
        window,
        cx,
    );
    let (left, width) = thumb_span(at, weights, items.len());
    let thumb = div()
        .absolute()
        .top_0()
        .h_full()
        .left(gpui::relative(left))
        .w(gpui::relative(width))
        .rounded_full();
    let thumb = if glassy {
        // On glass the chosen segment is the quiet grey fill of a selected row, as the Swift capsule's.
        thumb.bg(theme.color(&color::LIST_SELECTED))
    } else if theme.is_dark() {
        thumb.bg(theme.color(&color::FILL2))
    } else {
        thumb.surface(SurfaceLevel::Card, theme).rounded_full()
    };
    let lane = div()
        .absolute()
        .top(px(S4))
        .bottom(px(S4))
        .left(px(S4))
        .right(px(S4))
        .child(thumb);
    let mut track = div()
        .id(id.clone())
        .relative()
        .w_full()
        .p(px(S4))
        .flex()
        .flex_row()
        .rounded_full()
        // The toolbar's tabs are a glass capsule on the Mac (`row.glassEffect(.regular, in: Capsule())`); elsewhere, and in the
        // other sizes, the quiet track.
        .when_some(glass, |d, glass| d.child(glass))
        .when(!glassy, |d| d.bg(theme.color(&color::LIST_SELECTED)))
        // Before macOS 26 the toolbar's tabs are the older system's bordered segmented control: the same track with a hairline of ink
        // around it (a drawn layer over the track, so the layout does not move by half a point).
        .when(
            !glassy && regular && crate::system_look::before_tahoe(),
            |d| {
                d.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .rounded_full()
                        .border(px(size::HAIRLINE))
                        .border_color(theme.color(&color::GLASS_RIM_OPAQUE)),
                )
            },
        )
        .child(lane);
    if disabled {
        track = track.opacity(DISABLED_OPACITY);
    }
    for (i, item) in items.iter().enumerate() {
        let selected = i == chosen;
        let pick = on_pick.clone();
        // Swift's `SegmentedChoice` leaves every label in the main ink; the other sizes grey the sides that are not chosen.
        let ink = theme.color(if selected || look == Look::Choice {
            &color::TEXT
        } else {
            &color::TEXT2
        });
        let mut seg = div()
            .id(ElementId::from((id.clone(), format!("seg{i}"))))
            .when_some(weights.filter(|w| w.len() == items.len()), |d, w| {
                d.w(gpui::relative(w[i] / total)).flex_none()
            })
            .when(weights.is_none(), |d| d.flex_1())
            .h(px(segment_height))
            // The Swift tabs have no side padding (a long word gets 8): every tab keeps its 73 pt.
            .px(px(if regular { S4 } else { S4 * 3.0 }))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .whitespace_nowrap();
        let live = !disabled && !item.disabled;
        seg = if live {
            seg.cursor_pointer()
                .on_click(move |_: &ClickEvent, window, cx| pick(i, window, cx))
        } else {
            seg.opacity(DISABLED_OPACITY)
        };
        seg = text_style(
            seg,
            if selected {
                TextStyle::BodyMedium
            } else if look != Look::Compact {
                // The Swift toolbar tabs and the Settings choices are all body medium; the chosen one is told by its thumb and its
                // darker ink.
                TextStyle::BodyMedium
            } else {
                TextStyle::Caption
            },
        )
        .text_color(ink);
        let seg = match item.icon {
            Some(name) => seg
                .child(crate::tooltip::anchor())
                .tooltip(Tooltip::text(item.title.clone()))
                .child(
                    icon(name, icon_size::REGULAR, ink)
                        .point(11.0)
                        .weight(crate::symbols::Weight::Medium),
                )
                .into_any_element(),
            None => seg.child(item.title.clone()).into_any_element(),
        };
        track = track.child(match &item.test_id {
            Some(tid) => crate::test_id::TestIdExt::test_id(seg, tid.clone())
                .text(item.title.clone())
                .enabled(live)
                .into_any_element(),
            None => seg,
        });
    }
    let arrows = on_pick.clone();
    let count = items.len();
    let track = track.on_key_down(move |e, window, cx| {
        let delta = match e.keystroke.key.as_str() {
            "left" => -1,
            "right" => 1,
            _ => return,
        };
        if e.keystroke.modifiers.modified() {
            return;
        }
        cx.stop_propagation();
        arrows(
            crate::segmented_pill::step_wrap(chosen, delta, count),
            window,
            cx,
        );
    });
    crate::with_focus_ring(
        track,
        id,
        segment_height / 2.0 + S4,
        disabled,
        false,
        theme,
        window,
        cx,
    )
}

#[cfg(test)]
mod span_tests {
    use super::thumb_span;

    #[test]
    fn equal_segments_split_the_lane_evenly() {
        assert_eq!(thumb_span(0.0, None, 4), (0.0, 0.25));
        assert_eq!(thumb_span(2.0, None, 4), (0.5, 0.25));
    }

    #[test]
    fn weighted_segments_follow_their_words_and_glide_between() {
        let w = [1.0, 3.0];
        assert_eq!(thumb_span(0.0, Some(&w), 2), (0.0, 0.25));
        assert_eq!(thumb_span(1.0, Some(&w), 2), (0.25, 0.75));
        let (l, wd) = thumb_span(0.5, Some(&w), 2);
        assert!((l - 0.125).abs() < 1e-6 && (wd - 0.5).abs() < 1e-6);
    }
}

#[cfg(test)]
mod id_tests {
    use super::*;
    use crate::test_id::{enable, snapshot};
    use gpui::{div, px, size, Context, Render, TestAppContext, VisualTestContext};

    struct Probe;
    impl Render for Probe {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let theme = Theme::new(castle_tokens::Appearance::Light);
            let items = [
                TextSegment::new("Existing").test_id("probe.seg.existing"),
                TextSegment::new("New")
                    .test_id("probe.seg.new")
                    .disabled(true),
                TextSegment::new("Plain"),
            ];
            div().w(px(300.0)).child(text_segmented(
                "probe.seg",
                &items,
                0,
                false,
                &theme,
                window,
                cx,
                Rc::new(|_, _, _| {}),
            ))
        }
    }

    /// GLUE-3: a segment named with `test_id` is in the ids table with its words and its enabled state; a segment without one is not.
    #[gpui::test]
    fn a_named_segment_is_in_the_ids_table(cx: &mut TestAppContext) {
        cx.update(|cx| cx.set_global(Theme::new(castle_tokens::Appearance::Light)));
        enable();
        let (_, cx) = cx.add_window_view(|_, _| Probe);
        let cx: &mut VisualTestContext = cx;
        cx.simulate_resize(size(px(400.0), px(200.0)));
        cx.run_until_parked();
        let all = snapshot();
        let a = all
            .iter()
            .find(|e| e.id == "probe.seg.existing")
            .expect("the first segment is named");
        let b = all
            .iter()
            .find(|e| e.id == "probe.seg.new")
            .expect("the second segment is named");
        assert_eq!(
            (a.text.as_str(), a.enabled, b.text.as_str(), b.enabled),
            ("Existing", true, "New", false)
        );
        assert!(a.w > 0.0 && b.x > a.x, "the segments sit side by side");
        assert_eq!(
            all.iter().filter(|e| e.id.starts_with("probe.seg")).count(),
            2,
            "the unnamed segment adds nothing"
        );
    }

    struct Sizes;
    impl Render for Sizes {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let theme = Theme::new(castle_tokens::Appearance::Light);
            let items = |id: &'static str| {
                [
                    TextSegment::new("A").test_id(format!("{id}.first")),
                    TextSegment::new("Words that are not chosen").test_id(format!("{id}.wide")),
                ]
            };
            let pick: SegmentChosen = Rc::new(|_, _, _| {});
            div()
                .flex()
                .flex_col()
                .items_start()
                .gap(px(8.0))
                .child(div().flex().child(text_segmented(
                    "compact",
                    &items("compact"),
                    0,
                    false,
                    &theme,
                    window,
                    cx,
                    pick.clone(),
                )))
                .child(div().flex().child(text_segmented_choice(
                    "choice",
                    &items("choice"),
                    0,
                    false,
                    &theme,
                    window,
                    cx,
                    pick,
                )))
        }
    }

    /// L2: a Settings choice (`text_segmented_choice`) reads at Swift's `SegmentedChoice` size, body medium on every side and segments
    /// 2 pt taller than the compact control's; the compact one keeps the caption size on the sides that are not chosen.
    #[gpui::test]
    fn a_settings_choice_is_body_size_on_every_side(cx: &mut TestAppContext) {
        cx.update(|cx| cx.set_global(Theme::new(castle_tokens::Appearance::Light)));
        enable();
        let (_, cx) = cx.add_window_view(|_, _| Sizes);
        let cx: &mut VisualTestContext = cx;
        cx.simulate_resize(size(px(600.0), px(300.0)));
        cx.run_until_parked();
        let all = snapshot();
        let get = |id: &str| all.iter().find(|e| e.id == id).unwrap().clone();
        let (compact, choice) = (get("compact.wide"), get("choice.wide"));
        assert!(
            choice.w > compact.w + 2.0,
            "the side that is not chosen is wider in body size: {} against {}",
            choice.w,
            compact.w
        );
        assert_eq!(choice.h, compact.h + 2.0, "and 2 pt taller");
    }
}
