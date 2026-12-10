// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! The anchored popover. Mac twin: `Components/FloatingPanel.swift` (`kitFloatingPanel`). It floats over the window, below the thing
//! it is put on, on the floating surface with no arrow; it closes on a click outside it and on Esc (the popover eats the Esc, so
//! it never reaches the window under it: P7), and it grows in from scale 0.92 on a 0.12 s spring and leaves on the exit spring
//! (opacity only). `floating_phase` is the shared clock: menus use it too.

use crate::{
    animate_to,
    floating::floating_panel,
    motion,
    transition::{Frame, Transition},
    Theme,
};
use castle_tokens::{MotionLevel, Radius, Spring};
use gpui::{
    deferred, div, prelude::*, px, relative, AnyElement, App, ElementId, KeyDownEvent,
    MouseDownEvent, Window,
};
use std::rc::Rc;

/// Which side of the anchor the popover opens on, and which edge it lines up with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Below,
    Above,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    /// The popover's left edge on the anchor's left edge.
    Start,
    /// The popover's right edge on the anchor's right edge.
    End,
}

/// The gap between the anchor and the popover.
pub const GAP: f32 = 4.0;
/// Kept for the live line's arrival (a small move, not a scale); a floating thing is now scaled about its anchor (MO-2).
pub const GROW_TRAVEL: f32 = 16.0;

/// Why a popover closes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseCause {
    Escape,
    PressOutside,
}

/// What a key does to an open popover: Esc closes it (and is eaten); every other key is left alone.
/// Esc closes it whatever modifier is held (`FloatingPanel.swift:66`).
pub fn key_closes(key: &str, _command_like: bool) -> Option<CloseCause> {
    (key == "escape").then_some(CloseCause::Escape)
}

/// The frame of a floating thing `progress` of the way in, entering or leaving: opacity, and scale 0.92 to 1 on the way in. Draw it
/// with [`grown`], which scales about the anchor on the paint (MO-2); `offset` is always 0.
pub fn floating_frame(progress: f32, entering: bool, level: MotionLevel) -> Frame {
    if entering {
        Transition::Floating.frame(progress, level)
    } else {
        Transition::Floating.frame_out(progress, level)
    }
}

/// The anchors of the Mac's `KitAnchor`, as fractions of the box (x, y).
pub mod anchor {
    pub const TOP_LEADING: (f32, f32) = (0.0, 0.0);
    pub const TOP: (f32, f32) = (0.5, 0.0);
    pub const TOP_TRAILING: (f32, f32) = (1.0, 0.0);
    pub const CENTER: (f32, f32) = (0.5, 0.5);
    pub const BOTTOM_LEADING: (f32, f32) = (0.0, 1.0);
    pub const BOTTOM: (f32, f32) = (0.5, 1.0);
    pub const BOTTOM_TRAILING: (f32, f32) = (1.0, 1.0);
}

/// `child` drawn as the floating transition has it at `frame`: faded, and scaled about `anchor` (fractions of its own box), on the
/// paint, off the pixel grid. At rest it is the plain child.
pub fn grown(frame: &Frame, anchor: (f32, f32), child: impl IntoElement) -> AnyElement {
    crate::glide::glide_scaled(
        frame.scale,
        anchor,
        0.0,
        0.0,
        div().relative().opacity(frame.opacity).child(child),
    )
    .into_any_element()
}

/// The clock of one floating thing, kept under `key`: `Some(frame)` while it shows or leaves, `None` once it is gone. In on `snappy`,
/// out on the exit spring.
pub fn floating_phase(
    key: impl Into<ElementId>,
    open: bool,
    window: &mut Window,
    cx: &mut App,
) -> Option<Frame> {
    let m = motion(cx);
    let spring = if open {
        Spring::FloatingIn
    } else {
        Spring::Exit
    };
    let p = animate_to(
        key,
        0.0,
        if open { 1.0 } else { 0.0 },
        spring,
        m.speed,
        window,
        cx,
    );
    if !open && p <= 0.001 {
        return None;
    }
    Some(floating_frame(p, open, m.effective()))
}

thread_local! {
    /// When each popover (by id) last closed on a press outside it.
    static PRESS_CLOSED: std::cell::RefCell<std::collections::HashMap<String, std::time::Instant>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

/// Whether the popover `id` has just closed on a press outside it (within 0.4 s). A press on the button that opens it is a press outside
/// the popover too: the popover closes on the press and the button's click comes after it, so the button asks this and does not open
/// the popover again (a second press on the button closes the menu).
pub fn closed_by_press_just_now(id: &str) -> bool {
    PRESS_CLOSED.with(|m| {
        m.borrow()
            .get(id)
            .is_some_and(|at| at.elapsed() < std::time::Duration::from_millis(400))
    })
}

type CloseHandler = Rc<dyn Fn(CloseCause, &mut Window, &mut App)>;

/// A popover to put as a child of a `relative()` anchor (the control that opens it).
pub struct Popover {
    id: ElementId,
    open: bool,
    side: Side,
    align: Align,
    on_close: Option<CloseHandler>,
    content: Option<AnyElement>,
    radius: Radius,
    padding: f32,
    arrows: bool,
}

impl Popover {
    pub fn new(id: impl Into<ElementId>, open: bool) -> Self {
        Self {
            id: id.into(),
            open,
            side: Side::Below,
            align: Align::Start,
            on_close: None,
            content: None,
            radius: Radius::Card,
            padding: 4.0,
            arrows: true,
        }
    }
    pub fn side(mut self, side: Side) -> Self {
        self.side = side;
        self
    }
    pub fn align(mut self, align: Align) -> Self {
        self.align = align;
        self
    }
    /// Whether Up and Down move between the stops inside (a menu; the default). A popover with fields or sliders keeps them.
    pub fn arrows(mut self, on: bool) -> Self {
        self.arrows = on;
        self
    }
    pub fn padding(mut self, padding: f32) -> Self {
        self.padding = padding;
        self
    }
    pub fn on_close(mut self, f: impl Fn(CloseCause, &mut Window, &mut App) + 'static) -> Self {
        self.on_close = Some(Rc::new(f));
        self
    }
    pub fn content(mut self, content: impl IntoElement) -> Self {
        self.content = Some(content.into_any_element());
        self
    }

    /// The element, or `None` once it has left. It takes the keyboard while open (so Esc reaches it) and gives it back on close.
    pub fn build(self, theme: &Theme, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
        let frame = floating_phase(
            ElementId::from((self.id.clone(), "phase")),
            self.open,
            window,
            cx,
        );
        // The keyboard goes into the popover when it opens and back to where it was when it starts to close (the same panel mechanics
        // as the target chip's: Tab stays inside, Up and Down move between its stops).
        let key = ElementId::from((self.id.clone(), "keys"));
        if !self.open {
            crate::sheet_host::modal_closed(key.clone(), window, cx);
        }
        let frame = frame?;
        let gap = px(GAP);
        let mut slot = div().absolute();
        slot = match self.side {
            Side::Below => slot.top(relative(1.0)).mt(gap),
            Side::Above => slot.bottom(relative(1.0)).mb(gap),
        };
        slot = match self.align {
            Align::Start => slot.left_0(),
            Align::End => slot.right_0(),
        };
        let close = self.on_close.clone();
        let close_out = self.on_close;
        let press_id = self.id.to_string();
        let panel = floating_panel(theme, self.radius, window.scale_factor())
            .id(ElementId::from((self.id.clone(), "panel")))
            .p(px(self.padding))
            .opacity(frame.opacity)
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                let k = &event.keystroke;
                if let Some(cause) =
                    key_closes(&k.key, crate::key_chord::command_like(&k.modifiers))
                {
                    cx.stop_propagation();
                    if let Some(f) = &close {
                        f(cause, window, cx);
                    }
                }
            })
            .on_mouse_down_out(move |_: &MouseDownEvent, window, cx| {
                PRESS_CLOSED.with(|m| {
                    m.borrow_mut()
                        .insert(press_id.clone(), std::time::Instant::now())
                });
                if let Some(f) = &close_out {
                    f(CloseCause::PressOutside, window, cx);
                }
            })
            .children(self.content);
        let panel = if self.open {
            crate::sheet_host::modal_keys(panel, key, self.arrows, window, cx)
        } else {
            panel
        };
        // The grow: scale 0.92 about the corner next to the opener (the Mac: topLeading or bottomLeading; trailing when right-aligned).
        let x = if self.align == Align::Start { 0.0 } else { 1.0 };
        let y = if self.side == Side::Below { 0.0 } else { 1.0 };
        Some(deferred(slot.child(grown(&frame, (x, y), panel))).into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_bare_escape_closes() {
        assert_eq!(key_closes("escape", false), Some(CloseCause::Escape));
        assert_eq!(
            key_closes("escape", true),
            Some(CloseCause::Escape),
            "Esc closes with a modifier too"
        );
        assert_eq!(key_closes("enter", false), None);
    }

    #[test]
    fn it_grows_in_from_scale_096_and_leaves_on_opacity_alone() {
        let start = floating_frame(0.0, true, MotionLevel::Normal);
        assert_eq!((start.opacity, start.scale), (0.0, 0.96));
        assert_eq!(
            start.offset, 0.0,
            "the grow is a scale about the anchor, not a slide"
        );
        let end = floating_frame(1.0, true, MotionLevel::Normal);
        assert_eq!((end.opacity, end.scale, end.offset), (1.0, 1.0, 0.0));
        let leaving = floating_frame(0.5, false, MotionLevel::Normal);
        assert_eq!(
            (leaving.opacity, leaving.scale, leaving.offset),
            (0.5, 1.0, 0.0)
        );
        let reduced = floating_frame(0.0, true, MotionLevel::Reduced);
        assert_eq!(
            (reduced.scale, reduced.offset),
            (1.0, 0.0),
            "reduced motion: opacity only"
        );
    }

    use castle_tokens::Appearance;
    use gpui::{Context, Render, TestAppContext};
    use std::cell::Cell;

    struct Rig {
        open: Rc<Cell<bool>>,
        leaked: Rc<Cell<u32>>,
    }

    impl Render for Rig {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let theme = *cx.global::<Theme>();
            let open = self.open.clone();
            let popover = Popover::new("rig-pop", self.open.get())
                .on_close(move |_, _, _| open.set(false))
                .content(div().w(px(120.0)).h(px(40.0)).child("rows"))
                .build(&theme, window, cx);
            let leaked = self.leaked.clone();
            div()
                .size_full()
                .on_key_down(move |_, _, _| leaked.set(leaked.get() + 1))
                .child(
                    div()
                        .id("anchor")
                        .relative()
                        .w(px(60.0))
                        .h(px(24.0))
                        .children(popover),
                )
        }
    }

    #[gpui::test]
    fn esc_closes_the_popover_and_never_reaches_the_window_under_it(cx: &mut TestAppContext) {
        cx.update(|cx| cx.set_global(Theme::new(Appearance::Light)));
        let (open, leaked) = (Rc::new(Cell::new(true)), Rc::new(Cell::new(0)));
        let (o, l) = (open.clone(), leaked.clone());
        let (_, vcx) = cx.add_window_view(move |_, _| Rig { open: o, leaked: l });
        vcx.run_until_parked();
        vcx.simulate_keystrokes("x");
        assert_eq!(leaked.get(), 1, "an ordinary key bubbles up");
        vcx.simulate_keystrokes("escape");
        assert!(!open.get(), "Esc closed it");
        assert_eq!(leaked.get(), 1, "the Esc was eaten (P7)");
    }

    struct GrowRig(f32, (f32, f32));
    impl Render for GrowRig {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let frame = Frame {
                opacity: 1.0,
                scale: self.0,
                height: 1.0,
                offset: 0.0,
            };
            div().size_full().child(
                div().ml(px(20.0)).mt(px(20.0)).w(px(100.0)).child(grown(
                    &frame,
                    self.1,
                    div()
                        .w(px(100.0))
                        .h(px(40.0))
                        .bg(gpui::hsla(0.5, 0.5, 0.5, 1.0)),
                )),
            )
        }
    }

    /// MO-2: the painted quad of a floating thing at scale 0.92 about each anchor (device pixels, the test window is at 2x).
    fn grown_quad(cx: &mut TestAppContext, scale: f32, anchor: (f32, f32)) -> [f32; 4] {
        let (_, vcx) = cx.add_window_view(move |_, _| GrowRig(scale, anchor));
        vcx.run_until_parked();
        vcx.update(|window, _| {
            let q = window
                .painted_quads()
                .into_iter()
                .find(|q| q.bounds.size.width.0 > 50.0)
                .expect("the thing");
            [
                q.bounds.origin.x.0,
                q.bounds.origin.y.0,
                q.bounds.size.width.0,
                q.bounds.size.height.0,
            ]
        })
    }

    #[gpui::test]
    fn a_floating_thing_is_scaled_about_its_anchor_and_is_the_plain_box_at_rest(
        cx: &mut TestAppContext,
    ) {
        let rest = grown_quad(cx, 1.0, anchor::TOP_LEADING);
        for (a, name) in [
            (anchor::TOP_LEADING, "top left"),
            (anchor::TOP_TRAILING, "top right"),
            (anchor::BOTTOM_LEADING, "bottom left"),
            (anchor::CENTER, "centre"),
        ] {
            let q = grown_quad(cx, 0.92, a);
            assert!(
                (q[2] - rest[2] * 0.92).abs() < 1e-3 && (q[3] - rest[3] * 0.92).abs() < 1e-3,
                "{name}: size {q:?}"
            );
            let (fx, fy) = a;
            // The anchor point stays where it was.
            let (px_rest, py_rest) = (rest[0] + rest[2] * fx, rest[1] + rest[3] * fy);
            let (px_now, py_now) = (q[0] + q[2] * fx, q[1] + q[3] * fy);
            assert!(
                (px_rest - px_now).abs() < 1e-2 && (py_rest - py_now).abs() < 1e-2,
                "{name}: the anchor stays: ({px_now}, {py_now}) against ({px_rest}, {py_rest})"
            );
        }
        assert_eq!(
            grown_quad(cx, 1.0, anchor::TOP_TRAILING),
            rest,
            "at rest the anchor does not matter"
        );
    }
}
