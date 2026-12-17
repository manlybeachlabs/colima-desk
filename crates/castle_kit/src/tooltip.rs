// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! The tooltip: a fixed dark bubble with white text in both appearances. Mac twin: `Kit/Tooltip/TooltipView.swift:16-66`
//! (radius 6, padding 10 x 5, at least 26 high, a 1 pt rim of 0.2 that is light on a dark window and dark on a light one, the
//! words wrap at 240 pt) and `TooltipPlacement.swift:12` (6 pt from the control).

use crate::{text_style, ThemeExt};
use castle_tokens::{MotionLevel, TextStyle, Timing};
use gpui::{
    canvas, div, hsla, prelude::*, px, relative, rgb, AnyElement, AnyView, App, Bounds,
    DispatchPhase, ElementId, FocusHandle, IntoElement, KeyDownEvent, MouseDownEvent,
    MouseMoveEvent, Pixels, Render, ScrollEvent, SharedString, Window, WindowId,
};
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

/// The words of a tooltip: what the control does in plain words, and its shortcut when it has one ("Delete container…", "Ctrl+Backspace").
/// Every control that shows only an icon has one (the rule of docs/spec-design-forms.md, "Icon-only controls"): the kit's icon buttons
/// take it as an argument, and a button built without one is listed by [`icon_only_without_tip`], which a test of every page checks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tip {
    pub text: SharedString,
    pub chord: Option<SharedString>,
}

impl Tip {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self {
            text: text.into(),
            chord: None,
        }
    }

    /// The shortcut, shown after the words in a quieter white.
    pub fn chord(mut self, chord: impl Into<SharedString>) -> Self {
        self.chord = Some(chord.into());
        self
    }

    /// A tip with no words is no tip.
    pub fn is_empty(&self) -> bool {
        self.text.trim().is_empty()
    }

    /// The words and the shortcut as one line (what the bubble's test id says).
    pub fn said(&self) -> String {
        match &self.chord {
            Some(c) => format!("{} {c}", self.text),
            None => self.text.to_string(),
        }
    }
}

impl From<&str> for Tip {
    fn from(text: &str) -> Self {
        Tip::new(text.to_string())
    }
}
impl From<String> for Tip {
    fn from(text: String) -> Self {
        Tip::new(text)
    }
}
impl From<SharedString> for Tip {
    fn from(text: SharedString) -> Self {
        Tip::new(text)
    }
}

/// `.tip(..)` on any control GPUI can hover: the kit's tooltip with its anchor, after the usual delay.
pub trait TipExt: gpui::StatefulInteractiveElement + Sized {
    fn tip(self, tip: impl Into<Tip>) -> Self {
        let tip = tip.into();
        match tip.chord {
            Some(chord) => self.tooltip(Tooltip::with_chord(tip.text, chord)),
            None => self.tooltip(Tooltip::text(tip.text)),
        }
    }
}

impl<T: gpui::StatefulInteractiveElement> TipExt for T {}

thread_local! {
    /// Per window: the ids of the icon-only controls drawn without tooltip words, while the audit is on. One table per thread, as the ids
    /// table's (each `#[gpui::test]` runs its windows on its own thread).
    static AUDIT: std::cell::RefCell<(bool, std::collections::BTreeMap<u64, Vec<String>>)> =
        const { std::cell::RefCell::new((false, std::collections::BTreeMap::new())) };
}

/// Turns the audit of icon-only controls on or off for this thread (a test of the pages turns it on).
pub fn audit_icon_only(on: bool) {
    AUDIT.with_borrow_mut(|a| a.0 = on);
}

/// A kit control that shows only an icon says so, with the words it has for its tooltip (`None`: none). A no-op unless the audit is on.
pub(crate) fn note_icon_only(window: &Window, id: &str, tip: Option<&Tip>) {
    AUDIT.with_borrow_mut(|(on, missing)| {
        if !*on || tip.is_some_and(|t| !t.is_empty()) {
            return;
        }
        let list = missing
            .entry(window.window_handle().window_id().as_u64())
            .or_default();
        if !list.iter().any(|i| i == id) {
            list.push(id.to_string());
        }
    });
}

/// The icon-only controls of this window drawn since the last [`clear_icon_only_audit`] that have no tooltip words.
pub fn icon_only_without_tip(window: u64) -> Vec<String> {
    AUDIT.with_borrow(|(_, missing)| missing.get(&window).cloned().unwrap_or_default())
}

pub fn clear_icon_only_audit(window: u64) {
    AUDIT.with_borrow_mut(|(_, missing)| {
        missing.remove(&window);
    });
}

/// The bubble's fill, #3D4146 in both appearances.
pub const FILL: u32 = 0x3D4146;
pub const RADIUS: f32 = 6.0;
pub const PAD_X: f32 = 10.0;
pub const PAD_Y: f32 = 5.0;
pub const MIN_HEIGHT: f32 = 26.0;
pub const MAX_TEXT_WIDTH: f32 = 240.0;
/// The gap between the control and the bubble.
pub const GAP: f32 = 6.0;

/// The controls drawn recently that said where they are, per window, newest last. GPUI puts a tooltip beside the pointer and
/// tells it nothing of the control, so a control draws `anchor()` and the bubble finds the one under the pointer. Keyed by the
/// window's id so two windows never mix their coordinates (P31).
type Anchors = Vec<(Instant, Bounds<Pixels>)>;
static ANCHORS: Mutex<Vec<(WindowId, Anchors)>> = Mutex::new(Vec::new());
/// An anchor older than this was not drawn in the frame that builds the bubble.
const FRESH: Duration = Duration::from_millis(250);

fn record(window: WindowId, bounds: Bounds<Pixels>) {
    let now = Instant::now();
    if let Ok(mut all) = ANCHORS.lock() {
        let at = match all.iter().position(|(w, _)| *w == window) {
            Some(i) => i,
            None => {
                all.push((window, Vec::new()));
                all.len() - 1
            }
        };
        let list = &mut all[at].1;
        list.retain(|(t, _)| now.duration_since(*t) < FRESH);
        list.push((now, bounds));
    }
}

/// An invisible child that fills its parent and records the parent's bounds for the tooltip. Put it in a control that has a
/// tooltip (the kit's icon button, toolbar buttons, pill segments and the sidebar's controls do).
pub fn anchor() -> impl IntoElement {
    canvas(
        |bounds: Bounds<Pixels>, window, _| {
            record(window.window_handle().window_id(), bounds);
            bounds
        },
        |_, bounds, window, _| {
            // The tooltip's own rules (Mac `TooltipController`): a press, a scroll, Esc or a held button hides the bubble until the
            // pointer has left the control. GPUI hides it on a press but starts the wait again on the next small move.
            let id = window.window_handle().window_id();
            window.on_mouse_event(move |e: &MouseDownEvent, phase, window, _| {
                if phase == DispatchPhase::Capture && bounds.contains(&e.position) {
                    gate().suppress(id, bounds);
                    window.refresh();
                }
            });
            window.on_mouse_event(move |e: &ScrollEvent, phase, window, _| {
                if phase == DispatchPhase::Capture && bounds.contains(&e.position) {
                    gate().suppress(id, bounds);
                    window.refresh();
                }
            });
            window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, _| {
                if phase != DispatchPhase::Capture {
                    return;
                }
                let held = e.pressed_button.is_some();
                if held && bounds.contains(&e.position) {
                    gate().suppress(id, bounds);
                }
                if gate().left(id, e.position) {
                    window.refresh();
                }
            });
            window.on_key_event(move |e: &KeyDownEvent, phase, window, _| {
                if phase == DispatchPhase::Capture && e.keystroke.key == "escape" {
                    let pointer = window.mouse_position();
                    if bounds.contains(&pointer) {
                        gate().suppress(id, bounds);
                        window.refresh();
                    }
                }
            });
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// The wait before a bubble shows, as the Mac has it (`KitTiming.tooltipDelay`): one second, everywhere.
pub const SHOW_DELAY: f32 = Timing::TOOLTIP_DELAY;
/// GPUI builds the bubble this long after the pointer rests (`DEFAULT_TOOLTIP_SHOW_DELAY`, gpui-pre `elements/div.rs:53`); the
/// bubble stays clear for the rest of `SHOW_DELAY`, so every `.tooltip(..)` in the app waits the Mac's full second without a
/// call site changing.
pub const GPUI_DELAY: f32 = 0.5;

/// How much of the bubble shows `age` seconds after GPUI built it: clear until `SHOW_DELAY`, then the 0.12 s fade (a cut under
/// Reduced Motion's none; the fade itself is not a move, so Reduced keeps it).
pub fn bubble_opacity(age: f32, level: MotionLevel, speed: f32) -> f32 {
    let wait = (SHOW_DELAY - GPUI_DELAY).max(0.0);
    if age < wait {
        return 0.0;
    }
    let fade = level.fade_duration(Timing::TOOLTIP_FADE, speed);
    if fade <= 0.0 {
        1.0
    } else {
        ((age - wait) / fade).clamp(0.0, 1.0)
    }
}

/// Where a pressed (or scrolled, or held) control is: its bubble stays away until the pointer has left it.
#[derive(Default)]
pub struct TipGate {
    suppressed: Vec<(WindowId, Bounds<Pixels>)>,
}

impl TipGate {
    pub fn suppress(&mut self, window: WindowId, bounds: Bounds<Pixels>) {
        if !self
            .suppressed
            .iter()
            .any(|(w, b)| *w == window && *b == bounds)
        {
            self.suppressed.push((window, bounds));
        }
    }
    /// The pointer moved to `pointer`: every suppressed control of this window it is no longer in is free again. True when one was.
    pub fn left(&mut self, window: WindowId, pointer: gpui::Point<Pixels>) -> bool {
        let before = self.suppressed.len();
        self.suppressed
            .retain(|(w, b)| *w != window || b.contains(&pointer));
        self.suppressed.len() != before
    }
    /// Whether a bubble for a pointer at `pointer` must stay hidden.
    pub fn is_suppressed(&self, window: WindowId, pointer: gpui::Point<Pixels>) -> bool {
        self.suppressed
            .iter()
            .any(|(w, b)| *w == window && b.contains(&pointer))
    }
}

static GATE: Mutex<Option<TipGate>> = Mutex::new(None);

struct GateGuard(std::sync::MutexGuard<'static, Option<TipGate>>);

impl std::ops::Deref for GateGuard {
    type Target = TipGate;
    fn deref(&self) -> &TipGate {
        self.0.as_ref().expect("gate made on lock")
    }
}
impl std::ops::DerefMut for GateGuard {
    fn deref_mut(&mut self) -> &mut TipGate {
        self.0.as_mut().expect("gate made on lock")
    }
}

fn gate() -> GateGuard {
    let mut g = GATE.lock().unwrap_or_else(|e| e.into_inner());
    g.get_or_insert_with(TipGate::default);
    GateGuard(g)
}

/// The smallest recently drawn control of this window that holds the pointer.
fn control_under(window: WindowId, pointer: gpui::Point<Pixels>) -> Option<Bounds<Pixels>> {
    let now = Instant::now();
    let all = ANCHORS.lock().ok()?;
    let (_, list) = all.iter().find(|(w, _)| *w == window)?;
    list.iter()
        .filter(|(at, b)| now.duration_since(*at) < FRESH && b.contains(&pointer))
        .map(|(_, b)| *b)
        .min_by(|a, b| {
            (f32::from(a.size.width) * f32::from(a.size.height))
                .total_cmp(&(f32::from(b.size.width) * f32::from(b.size.height)))
        })
}

/// Where the bubble goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    /// How far right of the root's origin the bubble's centre goes.
    pub dx: f32,
    /// Below: how far under the root's origin the bubble's top goes. Above: how far over the root's origin its bottom goes.
    pub dy: f32,
    pub above: bool,
}

/// Where the bubble goes, as the Mac places it (`TooltipPlacement.swift:24-37`): centred on the control, `GAP` below it, or `GAP`
/// above it when it does not fit below. GPUI puts the tooltip root's origin 1 pt right of and below the pointer (that is already
/// taken off); the root is zero-sized, so GPUI's own flip never fires, and the bubble hangs off it. With no control known the
/// bubble is centred on the pointer. `half_width` keeps the bubble inside the window; `height` is the bubble's expected height.
pub fn placement(
    pointer: gpui::Point<Pixels>,
    control: Option<Bounds<Pixels>>,
    viewport: gpui::Size<Pixels>,
    half_width: f32,
    height: f32,
) -> Placement {
    let (centre, top, bottom) = match control {
        Some(b) => (
            f32::from(b.center().x),
            f32::from(b.top()),
            f32::from(b.bottom()),
        ),
        None => (
            f32::from(pointer.x),
            f32::from(pointer.y),
            f32::from(pointer.y),
        ),
    };
    let width = f32::from(viewport.width);
    let edge = EDGE + half_width;
    let centre = if width > 2.0 * edge {
        centre.clamp(edge, width - edge)
    } else {
        centre
    };
    let (ox, oy) = (f32::from(pointer.x) + 1.0, f32::from(pointer.y) + 1.0);
    let fits_below = bottom + GAP + height <= f32::from(viewport.height);
    let fits_above = top - GAP - height >= 0.0;
    if !fits_below && fits_above {
        Placement {
            dx: centre - ox,
            dy: oy - (top - GAP),
            above: true,
        }
    } else {
        Placement {
            dx: centre - ox,
            dy: bottom + GAP - oy,
            above: false,
        }
    }
}

/// Which edge of the control the bubble lines up with (Mac `TooltipPlacement.Align`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    /// Centred on the control.
    #[default]
    Centre,
    /// The bubble's left edge on the control's left edge (a control at the left of a bar).
    Start,
    /// The bubble's right edge on the control's right edge (a control at the right of a bar).
    End,
}

/// As [`placement`], with the bubble lined up with the control's start or end edge instead of its middle. With no control known
/// the bubble is centred on the pointer whatever the alignment.
pub fn placement_aligned(
    pointer: gpui::Point<Pixels>,
    control: Option<Bounds<Pixels>>,
    viewport: gpui::Size<Pixels>,
    half_width: f32,
    height: f32,
    align: Align,
) -> Placement {
    let mut p = placement(pointer, control, viewport, half_width, height);
    if let (Some(b), true) = (control, align != Align::Centre) {
        let want = match align {
            Align::Start => f32::from(b.left()) + half_width,
            _ => f32::from(b.right()) - half_width,
        };
        let centre_now = f32::from(b.center().x).clamp(
            half_width,
            (f32::from(viewport.width) - half_width).max(half_width),
        );
        // `dx` was worked out for the (clamped) centre: move it by the difference, then keep the bubble inside the window.
        let moved = want.clamp(
            half_width,
            (f32::from(viewport.width) - half_width).max(half_width),
        );
        p.dx += moved - centre_now;
    }
    p
}

/// A window edge keeps this much clear of the bubble.
const EDGE: f32 = 0.0;

pub struct Tooltip {
    text: SharedString,
    chord: Option<SharedString>,
    /// Tests set the placement; a bubble in use finds it from the pointer and the control under it.
    shift: Option<Placement>,
    /// Where the pointer was when GPUI built the bubble: the spot GPUI fixes the root at (`show_tooltip` saves `mouse_position`).
    pointer: Option<gpui::Point<Pixels>>,
    /// Worked out on the first draw and kept: the Mac places a bubble once (`TooltipPlacement.swift`), so it never slides with the
    /// pointer or when the control's anchor goes stale (R4).
    placed: Option<Placement>,
    align: Align,
    /// When GPUI built the bubble; `None` (tests) is fully shown.
    born: Option<std::time::Instant>,
}

impl Tooltip {
    /// The builder `.tooltip(..)` wants.
    pub fn text(
        text: impl Into<SharedString>,
    ) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
        let text = text.into();
        move |window, cx| {
            let pointer = Some(window.mouse_position());
            cx.new(|_| Tooltip {
                text: text.clone(),
                chord: None,
                shift: None,
                pointer,
                placed: None,
                align: Align::Centre,
                born: Some(std::time::Instant::now()),
            })
            .into()
        }
    }

    /// A name lined up with the control's start or end edge (a control at the left or right end of a bar).
    pub fn aligned(
        text: impl Into<SharedString>,
        align: Align,
    ) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
        let text = text.into();
        move |window, cx| {
            let pointer = Some(window.mouse_position());
            cx.new(|_| Tooltip {
                text: text.clone(),
                chord: None,
                shift: None,
                pointer,
                placed: None,
                align,
                born: Some(std::time::Instant::now()),
            })
            .into()
        }
    }

    /// A name and its shortcut; the shortcut follows the name in a quieter white.
    pub fn with_chord(
        text: impl Into<SharedString>,
        chord: impl Into<SharedString>,
    ) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
        let (text, chord) = (text.into(), chord.into());
        move |window, cx| {
            let pointer = Some(window.mouse_position());
            cx.new(|_| Tooltip {
                text: text.clone(),
                chord: Some(chord.clone()),
                shift: None,
                pointer,
                placed: None,
                align: Align::Centre,
                born: Some(std::time::Instant::now()),
            })
            .into()
        }
    }
}

impl Tooltip {
    /// A guess at half the bubble's width, to keep it inside the window before it is laid out.
    fn half_width(&self) -> f32 {
        let chars =
            self.text.chars().count() + self.chord.as_ref().map_or(0, |c| c.chars().count() + 2);
        (chars as f32 * 6.8).min(MAX_TEXT_WIDTH) / 2.0 + PAD_X + 1.0
    }

    /// A guess at the bubble's height: the words wrap at 240 pt, a line is about 16 pt.
    fn height(&self) -> f32 {
        let chars =
            self.text.chars().count() + self.chord.as_ref().map_or(0, |c| c.chars().count() + 2);
        let lines = (chars as f32 * 6.8 / MAX_TEXT_WIDTH).ceil().max(1.0);
        (lines * 16.0 + 2.0 * PAD_Y + 2.0).max(MIN_HEIGHT)
    }
}

/// The bubble itself: name and chord on the fixed dark fill, rim, radius 6; with the extra white edge under Increase Contrast.
pub fn bubble(
    text: &SharedString,
    chord: Option<&SharedString>,
    theme: &crate::Theme,
    scale: f32,
) -> gpui::Div {
    let rim = if theme.is_dark() {
        hsla(0.0, 0.0, 1.0, 0.2)
    } else {
        hsla(0.0, 0.0, 0.0, 0.2)
    };
    // One line: the name, then the shortcut in a quieter white after a gap (`TooltipView.label`).
    let mut words = text_style(div(), TextStyle::Caption)
        .max_w(px(MAX_TEXT_WIDTH))
        .flex()
        .flex_row()
        .flex_wrap()
        .text_color(gpui::white())
        .child(div().min_w(px(0.0)).child(text.clone()));
    if let Some(chord) = chord {
        words = words.child(
            div()
                .ml(px(8.0))
                .text_color(hsla(
                    0.0,
                    0.0,
                    1.0,
                    if theme.increased_contrast { 1.0 } else { 0.6 },
                ))
                .child(chord.clone()),
        );
    }
    let mut bubble = div()
        .debug_selector(|| "tooltip-bubble".to_string())
        .relative()
        .flex_none()
        .min_h(px(MIN_HEIGHT))
        .px(px(PAD_X))
        .py(px(PAD_Y))
        .flex()
        .items_center()
        .rounded(px(RADIUS))
        .bg(rgb(FILL))
        .border(px(crate::pixel::hairline(scale)))
        .border_color(rim)
        // A run reads the bubble through the ids table: its words, and the chord after them.
        .child(
            crate::test_id::TestIdExt::test_id(words, "linux.tooltip").text(match chord {
                Some(c) => format!("{text} {c}"),
                None => text.to_string(),
            }),
        );
    if theme.increased_contrast {
        // Increase Contrast: a 1.5 pt white edge over the rim (`TooltipView.swift:32-34`).
        bubble = bubble.child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .rounded(px(RADIUS))
                .border(px(1.5))
                .border_color(gpui::white()),
        );
    }
    bubble
}

impl Render for Tooltip {
    fn render(&mut self, window: &mut Window, cx: &mut gpui::Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let id = window.window_handle().window_id();
        // Mac rules: nothing after a press, a scroll, Esc or a held button until the pointer leaves; nothing while the window is not
        // the one in front. A bubble built for a test (`born: None`) always shows.
        let live = self.born.is_some();
        if live && (gate().is_suppressed(id, window.mouse_position()) || !window.is_window_active())
        {
            return div().w(px(0.0)).h(px(0.0));
        }
        let opacity = match self.born {
            None => 1.0,
            Some(t) => {
                let m = crate::motion(cx);
                bubble_opacity(t.elapsed().as_secs_f32(), m.effective(), m.speed)
            }
        };
        if live && opacity < 1.0 {
            window.request_animation_frame();
        }
        let place = match self.shift.or(self.placed) {
            Some(place) => place,
            None => {
                let pointer = self.pointer.unwrap_or_else(|| window.mouse_position());
                let control = control_under(id, pointer);
                let place = placement_aligned(
                    pointer,
                    control,
                    window.viewport_size(),
                    self.half_width(),
                    self.height(),
                    self.align,
                );
                self.placed = Some(place);
                place
            }
        };
        let bubble = bubble(
            &self.text,
            self.chord.as_ref(),
            &theme,
            window.scale_factor(),
        )
        .opacity(opacity);
        // GPUI puts the tooltip root's top-left at the pointer and flips the root above the pointer when it is taller than the room
        // below. So the root is zero-sized (GPUI never flips it) and the bubble hangs off it: a zero-width column, placed by
        // `left` and by `top` (below the control) or `bottom` (above it), holds the bubble centred on itself.
        let mut column = div()
            .absolute()
            .left(px(place.dx))
            .w(px(0.0))
            .flex()
            .flex_col()
            .items_center()
            .child(bubble);
        column = if place.above {
            column.bottom(px(place.dy))
        } else {
            column.top(px(place.dy))
        };
        let said = match &self.chord {
            Some(c) => format!("{} {}", self.text, c),
            None => self.text.to_string(),
        };
        div()
            .relative()
            .w(px(0.0))
            .h(px(0.0))
            .child(crate::test_id::TestIdExt::test_id(column, "linux.tooltip").text(said))
    }
}

/// The tooltip of a control that has keyboard focus (Mac: only a focus that came from the keyboard starts the pause). Put the result
/// as a child of the control (a `relative()` parent); it is `None` until the control has been focused for `SHOW_DELAY` seconds, then
/// fades in under the control, and goes when the focus does. Esc hides it until the focus comes again.
pub fn focus_tooltip(
    key: impl Into<ElementId>,
    handle: &FocusHandle,
    text: impl Into<SharedString>,
    chord: Option<SharedString>,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    use crate::keyboard_navigation::is_navigating;
    let key: ElementId = key.into();
    let since = window.use_keyed_state(key, cx, |_, _| None::<std::time::Instant>);
    let focused = handle.is_focused(window) && is_navigating(cx) && window.is_window_active();
    let now = std::time::Instant::now();
    let age = match (focused, *since.read(cx)) {
        (true, None) => {
            since.update(cx, |s, _| *s = Some(now));
            0.0
        }
        (true, Some(t)) => now.duration_since(t).as_secs_f32(),
        (false, Some(_)) => {
            since.update(cx, |s, _| *s = None);
            return None;
        }
        (false, None) => return None,
    };
    let m = crate::motion(cx);
    let opacity = focus_opacity(age, m.effective(), m.speed);
    window.request_animation_frame();
    if opacity <= 0.0 {
        return None;
    }
    let theme = cx.theme();
    let column = div()
        .absolute()
        .top(relative(1.0))
        .mt(px(GAP))
        .left(relative(0.5))
        .w(px(0.0))
        .flex()
        .flex_col()
        .items_center()
        .child(
            bubble(&text.into(), chord.as_ref(), &theme, window.scale_factor()).opacity(opacity),
        );
    Some(column.into_any_element())
}

/// The opacity of a keyboard-focus bubble `age` seconds after the focus came: clear for the full `SHOW_DELAY`, then the fade.
pub fn focus_opacity(age: f32, level: MotionLevel, speed: f32) -> f32 {
    if age < SHOW_DELAY {
        return 0.0;
    }
    let fade = level.fade_duration(Timing::TOOLTIP_FADE, speed);
    if fade <= 0.0 {
        1.0
    } else {
        ((age - SHOW_DELAY) / fade).clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use castle_tokens::Appearance;
    use gpui::{point, size, TestAppContext};

    struct Host(gpui::Entity<Tooltip>);
    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            // GPUI lays a tooltip out as a root at the pointer; here that spot is 300 pt in.
            div()
                .pl(px(300.0))
                .flex()
                .flex_row()
                .items_start()
                .child(self.0.clone())
        }
    }

    fn bubble_with(
        cx: &mut TestAppContext,
        text: &'static str,
        chord: Option<&'static str>,
        shift: (f32, f32),
    ) -> Bounds<Pixels> {
        let shift = Placement {
            dx: shift.0,
            dy: shift.1,
            above: false,
        };
        cx.update(|cx| cx.set_global(crate::Theme::new(Appearance::Light)));
        let (_view, vcx) = cx.add_window_view(|_, cx| {
            Host(cx.new(|_| Tooltip {
                text: text.into(),
                chord: chord.map(Into::into),
                shift: Some(shift),
                pointer: None,
                placed: None,
                align: Align::Centre,
                born: None,
            }))
        });
        vcx.debug_bounds("tooltip-bubble").expect("the bubble drew")
    }

    #[gpui::test]
    fn a_chord_stays_on_the_names_line(cx: &mut TestAppContext) {
        let plain = bubble_with(cx, "Customize", None, (0.0, 0.0));
        let with = bubble_with(cx, "Customize", Some("\u{21E7}\u{2318}C"), (0.0, 0.0));
        assert_eq!(
            with.size.height, plain.size.height,
            "name and chord share one line"
        );
        assert!(
            with.size.width > plain.size.width,
            "the chord widens the bubble"
        );
        assert!(f32::from(with.size.height) < MIN_HEIGHT + 8.0);
    }

    #[gpui::test]
    fn the_bubble_is_centred_on_the_spot_whatever_its_width(cx: &mut TestAppContext) {
        // Fails without the zero-width column: the bubble would start at the spot instead of straddling it.
        for text in ["Pin", "A much longer tooltip text for the control"] {
            let b = bubble_with(cx, text, None, (0.0, 0.0));
            assert!(
                (f32::from(b.center().x) - 300.0).abs() < 0.5,
                "{text}: centre {:?}",
                b.center()
            );
        }
        // The shift moves the centre by that much and the top down by the margin.
        let shifted = bubble_with(cx, "Pin", None, (25.0, 9.0));
        assert!((f32::from(shifted.center().x) - 325.0).abs() < 0.5);
        assert!((f32::from(shifted.top()) - 9.0).abs() < 0.5);
    }

    #[test]
    fn placement_centres_on_the_control_and_sits_the_gap_below() {
        // A control 100 x 24 at (500, 300); the pointer 7 pt into it, left of its middle.
        let control = Bounds::new(point(px(500.0), px(300.0)), size(px(100.0), px(24.0)));
        let pointer = point(px(520.0), px(307.0));
        let view = size(px(1200.0), px(800.0));
        let p = placement(pointer, Some(control), view, 30.0, 26.0);
        assert!(!p.above);
        // GPUI puts the root's origin 1 pt right of and below the pointer.
        assert_eq!(
            f32::from(pointer.x) + 1.0 + p.dx,
            550.0,
            "the bubble's centre is the control's centre"
        );
        assert_eq!(
            f32::from(pointer.y) + 1.0 + p.dy,
            324.0 + GAP,
            "6 pt under the control"
        );
        // No control known: centred on the pointer, the gap under it.
        let p = placement(pointer, None, view, 30.0, 26.0);
        assert_eq!(f32::from(pointer.x) + 1.0 + p.dx, 520.0);
        assert_eq!(p.dy + 1.0, GAP);
        // Near the right edge the bubble stays inside the window.
        let edge = Bounds::new(point(px(1150.0), px(300.0)), size(px(50.0), px(24.0)));
        let p = placement(point(px(1190.0), px(310.0)), Some(edge), view, 60.0, 26.0);
        assert!(1190.0 + 1.0 + p.dx + 60.0 <= 1200.0 + 0.01);
    }

    #[test]
    fn placement_flips_above_when_it_does_not_fit_below() {
        // A control 10 pt from the bottom of an 800 pt window (Mac `TooltipPlacement.swift:24-37`).
        let control = Bounds::new(point(px(100.0), px(766.0)), size(px(24.0), px(24.0)));
        let pointer = point(px(110.0), px(775.0));
        let p = placement(
            pointer,
            Some(control),
            size(px(1200.0), px(800.0)),
            30.0,
            26.0,
        );
        assert!(p.above);
        // The bubble's bottom is GAP over the control's top.
        assert_eq!(f32::from(pointer.y) + 1.0 - p.dy, 766.0 - GAP);
    }

    /// A window where the tooltip root sits where GPUI puts it: 1 pt right of and below the pointer, as a zero-sized root.
    struct AtPointer(gpui::Entity<Tooltip>, gpui::Point<Pixels>);
    impl Render for AtPointer {
        fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            div().size_full().child(
                div()
                    .absolute()
                    .left(self.1.x + px(1.0))
                    .top(self.1.y + px(1.0))
                    .child(self.0.clone()),
            )
        }
    }

    #[gpui::test]
    fn a_control_near_the_window_bottom_gets_its_bubble_above_it(cx: &mut TestAppContext) {
        cx.update(|cx| cx.set_global(crate::Theme::new(Appearance::Light)));
        // Fails without the flip: the bubble would hang 6 pt below the control, off the window bottom.
        let (_, probe) = cx.add_window_view(|_, _| Host2);
        let view = probe.update(|window, _| window.viewport_size());
        let control = Bounds::new(
            point(px(200.0), view.height - px(34.0)),
            size(px(24.0), px(24.0)),
        );
        let pointer = point(px(212.0), control.center().y);
        let place = placement(pointer, Some(control), view, 30.0, 26.0);
        let (_v, vcx) = cx.add_window_view(|_, cx| {
            AtPointer(
                cx.new(|_| Tooltip {
                    text: "Settings".into(),
                    chord: None,
                    shift: Some(place),
                    pointer: None,
                    placed: None,
                    align: Align::Centre,
                    born: None,
                }),
                pointer,
            )
        });
        let bubble = vcx.debug_bounds("tooltip-bubble").expect("the bubble drew");
        assert!(place.above);
        assert!(
            (f32::from(bubble.bottom()) - (f32::from(control.top()) - GAP)).abs() < 0.5,
            "bubble {bubble:?} control {control:?}"
        );
        assert!((f32::from(bubble.center().x) - f32::from(control.center().x)).abs() < 0.5);
        assert!(bubble.bottom() <= view.height && bubble.top() >= px(0.0));
    }

    /// The pointer moves after the bubble is built; GPUI keeps the root where the pointer was (R4).
    #[gpui::test]
    fn a_bubble_stays_put_when_the_pointer_moves(cx: &mut TestAppContext) {
        cx.update(|cx| cx.set_global(crate::Theme::new(Appearance::Light)));
        struct Fixed(AnyView, gpui::Point<Pixels>);
        impl Render for Fixed {
            fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
                div().size_full().child(
                    div()
                        .absolute()
                        .left(self.1.x + px(1.0))
                        .top(self.1.y + px(1.0))
                        .child(self.0.clone()),
                )
            }
        }
        let (_, vcx) = cx.add_window_view(|_, _| Host2);
        let start = point(px(212.0), px(100.0));
        vcx.simulate_mouse_move(start, None, gpui::Modifiers::default());
        let view = vcx.update(|window, cx| Tooltip::text("Settings")(window, cx));
        let (_, vcx) = cx.add_window_view(|_, _| Fixed(view.clone(), start));
        vcx.update(|window, _| window.activate_window());
        vcx.simulate_mouse_move(start, None, gpui::Modifiers::default());
        vcx.run_until_parked();
        let first = vcx.debug_bounds("tooltip-bubble").expect("the bubble drew");
        vcx.simulate_mouse_move(
            point(px(260.0), px(110.0)),
            None,
            gpui::Modifiers::default(),
        );
        view.clone()
            .downcast::<Tooltip>()
            .expect("a tooltip")
            .update(vcx, |_, cx| cx.notify());
        vcx.run_until_parked();
        let moved = vcx
            .debug_bounds("tooltip-bubble")
            .expect("the bubble drew again");
        assert_eq!(
            first, moved,
            "placed once: the pointer moving does not slide the bubble"
        );
    }

    struct Host2;
    impl Render for Host2 {
        fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            div().size_full()
        }
    }

    #[gpui::test]
    fn anchors_are_kept_per_window(cx: &mut TestAppContext) {
        let a = WindowId::from(1u64);
        let b = WindowId::from(2u64);
        let bounds = Bounds::new(point(px(7000.0), px(300.0)), size(px(100.0), px(24.0)));
        record(a, bounds);
        let inside = point(px(7040.0), px(307.0));
        assert_eq!(control_under(a, inside), Some(bounds));
        assert_eq!(
            control_under(b, inside),
            None,
            "another window does not see it"
        );
        let _ = cx;
    }

    #[test]
    fn a_bubble_waits_the_macs_full_second_and_fades_in_over_012_s() {
        // GPUI builds it at 0.5 s; it shows from 1.0 s in total.
        assert_eq!(bubble_opacity(0.0, MotionLevel::Normal, 1.0), 0.0);
        assert_eq!(
            bubble_opacity(GPUI_DELAY - 0.01, MotionLevel::Normal, 1.0),
            0.0
        );
        let wait = SHOW_DELAY - GPUI_DELAY;
        assert_eq!(bubble_opacity(wait - 0.01, MotionLevel::Normal, 1.0), 0.0);
        let half = bubble_opacity(wait + 0.06, MotionLevel::Normal, 1.0);
        assert!((half - 0.5).abs() < 0.01, "{half}");
        assert_eq!(bubble_opacity(wait + 0.2, MotionLevel::Normal, 1.0), 1.0);
        assert_eq!(
            bubble_opacity(wait + 0.001, MotionLevel::None, 1.0),
            1.0,
            "no motion: a cut"
        );
        assert_eq!(SHOW_DELAY, 1.0);
        assert_eq!(Timing::TOOLTIP_FADE, 0.12);
    }

    #[test]
    fn a_keyboard_focus_bubble_waits_the_whole_second() {
        assert_eq!(focus_opacity(0.99, MotionLevel::Normal, 1.0), 0.0);
        assert!(focus_opacity(1.06, MotionLevel::Normal, 1.0) > 0.4);
        assert_eq!(focus_opacity(1.5, MotionLevel::Normal, 1.0), 1.0);
    }

    #[test]
    fn a_pressed_control_shows_no_bubble_until_the_pointer_leaves_it() {
        let w = WindowId::from(11u64);
        let other = WindowId::from(12u64);
        let control = Bounds::new(point(px(100.0), px(100.0)), size(px(24.0), px(24.0)));
        let mut g = TipGate::default();
        let inside = point(px(110.0), px(110.0));
        assert!(!g.is_suppressed(w, inside));
        g.suppress(w, control);
        assert!(g.is_suppressed(w, inside), "pressed: the bubble stays away");
        assert!(
            g.is_suppressed(w, point(px(101.0), px(123.0))),
            "a small move over the control changes nothing"
        );
        assert!(
            !g.is_suppressed(other, inside),
            "another window is not held"
        );
        assert!(!g.left(w, inside), "still in: not freed");
        assert!(g.left(w, point(px(300.0), px(300.0))), "left: freed");
        assert!(
            !g.is_suppressed(w, inside),
            "coming back starts a fresh wait"
        );
    }

    #[test]
    fn start_and_end_line_the_bubble_up_with_the_controls_edges() {
        let control = Bounds::new(point(px(500.0), px(300.0)), size(px(100.0), px(24.0)));
        let pointer = point(px(520.0), px(307.0));
        let view = size(px(1200.0), px(800.0));
        let centre_x = |p: Placement| f32::from(pointer.x) + 1.0 + p.dx;
        let half = 30.0;
        assert_eq!(
            centre_x(placement_aligned(
                pointer,
                Some(control),
                view,
                half,
                26.0,
                Align::Centre
            )),
            550.0
        );
        assert_eq!(
            centre_x(placement_aligned(
                pointer,
                Some(control),
                view,
                half,
                26.0,
                Align::Start
            )) - half,
            500.0,
            "left edges together"
        );
        assert_eq!(
            centre_x(placement_aligned(
                pointer,
                Some(control),
                view,
                half,
                26.0,
                Align::End
            )) + half,
            600.0,
            "right edges together"
        );
        // No control: always centred on the pointer.
        assert_eq!(
            centre_x(placement_aligned(
                pointer,
                None,
                view,
                half,
                26.0,
                Align::End
            )),
            520.0
        );
    }

    struct BubbleProbe;
    impl gpui::Render for BubbleProbe {
        fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            bubble(
                &"Settings".into(),
                Some(&"Ctrl+,".into()),
                &crate::Theme::new(castle_tokens::Appearance::Light),
                1.0,
            )
        }
    }

    /// The bubble is in the ids table as `linux.tooltip`, its words then its chord (a run reads what resting on a button says).
    #[gpui::test]
    fn the_bubble_is_in_the_ids_table(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| cx.set_global(crate::Theme::new(castle_tokens::Appearance::Light)));
        crate::test_id::enable();
        let (_, cx) = cx.add_window_view(|_, _| BubbleProbe);
        cx.simulate_resize(gpui::size(px(400.0), px(300.0)));
        cx.run_until_parked();
        let all = crate::test_id::snapshot();
        let tip = all
            .iter()
            .find(|e| e.id == "linux.tooltip")
            .expect("the bubble is named");
        assert_eq!(tip.text, "Settings Ctrl+,");
    }

    struct IconOnly {
        tip: Option<&'static str>,
    }
    impl Render for IconOnly {
        fn render(
            &mut self,
            window: &mut Window,
            cx: &mut gpui::Context<Self>,
        ) -> impl IntoElement {
            let b = crate::Button::new("probe-copy", crate::ButtonRole::Icon).glyph("copy");
            let b = match self.tip {
                Some(t) => b.tip(t),
                None => b,
            };
            b.build(window, cx)
        }
    }

    /// An icon-only kit button with no tooltip words is found by the audit; one with words, or with a label, is not.
    #[gpui::test]
    fn case_tip_03_the_audit_finds_an_icon_only_button_with_no_tip(cx: &mut TestAppContext) {
        cx.update(|cx| cx.set_global(crate::Theme::new(Appearance::Light)));
        audit_icon_only(true);
        for (tip, found) in [(None, true), (Some("Copy"), false)] {
            let (_, vcx) = cx.add_window_view(move |_, _| IconOnly { tip });
            vcx.simulate_resize(size(px(200.0), px(100.0)));
            vcx.run_until_parked();
            let window = vcx.update(|w, _| w.window_handle().window_id().as_u64());
            assert_eq!(
                icon_only_without_tip(window),
                if found {
                    vec!["probe-copy".to_string()]
                } else {
                    vec![]
                },
                "tip {tip:?}"
            );
        }
        audit_icon_only(false);
    }
}
