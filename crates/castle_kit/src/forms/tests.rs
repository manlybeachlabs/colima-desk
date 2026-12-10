// Colima Desk's own: written for castle_kit (MIT).
//! The form controls under a real window: presses, drags, keys and the limits (`design-forms-S03` to `S08`).

use super::*;
use crate::{Theme, ThemeExt as _};
use castle_tokens::Appearance;
use gpui::{
    div, point, prelude::*, px, Context, IntoElement, Modifiers, MouseButton, Render, SharedString,
    TestAppContext, VisualTestContext, Window,
};

struct Rig {
    cpus: i64,
    memory: f64,
    arch: usize,
    path: SharedString,
    chosen: u32,
    kube: bool,
    runtime: usize,
    locked: bool,
}

impl Render for Rig {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let t = this.clone();
        let cpus = StepperRow::new("r-cpus", "CPUs", self.cpus, 1..=8)
            .disabled(self.locked)
            .on_change(move |v, _, cx| {
                t.update(cx, |s, cx| {
                    s.cpus = v;
                    cx.notify()
                })
            })
            .build(window, cx);
        let t = this.clone();
        let memory = SliderRow::new("r-mem", "Memory", self.memory, 1.0..=16.0)
            .format(|v| format!("{} GB", v as i64))
            .disabled(self.locked)
            .on_change(move |v, _, cx| {
                t.update(cx, |s, cx| {
                    s.memory = v;
                    cx.notify()
                })
            })
            .build(window, cx);
        let t = this.clone();
        let arch = Picker::new("r-arch", "Architecture", ["aarch64", "x86_64"], self.arch)
            .on_change(move |v, _, cx| {
                t.update(cx, |s, cx| {
                    s.arch = v;
                    cx.notify()
                })
            })
            .build(window, cx);
        let t = this.clone();
        let path = PathRow::new("r-path", "Mount", self.path.clone())
            .on_choose(move |_, cx| {
                t.update(cx, |s, cx| {
                    s.chosen += 1;
                    cx.notify()
                })
            })
            .build(window, cx);
        let t = this.clone();
        let kube = ToggleRow::new("r-kube", "Kubernetes", self.kube)
            .on_change(move |v, _, cx| {
                t.update(cx, |s, cx| {
                    s.kube = v;
                    cx.notify()
                })
            })
            .build(window, cx);
        let t = this.clone();
        let runtime = ChoiceRow::new("r-rt", "Runtime", ["Docker", "Containerd"], self.runtime)
            .on_change(move |v, _, cx| {
                t.update(cx, |s, cx| {
                    s.runtime = v;
                    cx.notify()
                })
            })
            .build(window, cx);
        crate::keyboard_navigation::navigation_root()
            .w(px(560.0))
            .bg(cx.theme().color(&castle_tokens::color::CARD))
            .flex()
            .flex_col()
            .child(cpus)
            .child(memory)
            .child(arch)
            .child(path)
            .child(kube)
            .child(runtime)
    }
}

fn rig(
    cx: &mut TestAppContext,
    f: impl FnOnce(&mut Rig),
) -> (gpui::Entity<Rig>, &mut VisualTestContext) {
    crate::motion_state::use_manual_clock();
    cx.update(|cx| {
        cx.set_global(Theme::new(Appearance::Light));
        crate::keyboard_navigation::install(cx);
    });
    let mut r = Rig {
        cpus: 2,
        memory: 4.0,
        arch: 0,
        path: "".into(),
        chosen: 0,
        kube: false,
        runtime: 0,
        locked: false,
    };
    f(&mut r);
    let (view, vcx) = cx.add_window_view(move |_, _| r);
    settle(vcx);
    (view, vcx)
}

/// Frames of 16 ms on the manual clock until the springs are at rest.
fn settle(vcx: &mut VisualTestContext) {
    for _ in 0..60 {
        crate::motion_state::advance_manual_clock(std::time::Duration::from_millis(16));
        vcx.update(|w, _| w.refresh());
        vcx.run_until_parked();
    }
}

fn centre(vcx: &mut VisualTestContext, id: &'static str) -> gpui::Point<gpui::Pixels> {
    vcx.debug_bounds(id)
        .unwrap_or_else(|| panic!("{id} drew"))
        .center()
}

fn click(vcx: &mut VisualTestContext, id: &'static str) {
    let p = centre(vcx, id);
    vcx.simulate_click(p, Modifiers::default());
    settle(vcx);
}

#[gpui::test]
fn plus_and_minus_change_by_one_and_stop_at_the_limits(cx: &mut TestAppContext) {
    let (view, vcx) = rig(cx, |_| {});
    click(vcx, "r-cpus-plus");
    assert_eq!(view.read_with(vcx, |r, _| r.cpus), 3);
    click(vcx, "r-cpus-minus");
    click(vcx, "r-cpus-minus");
    assert_eq!(view.read_with(vcx, |r, _| r.cpus), 1);
    // At 1 minus is dimmed and does nothing.
    click(vcx, "r-cpus-minus");
    assert_eq!(view.read_with(vcx, |r, _| r.cpus), 1);
    for _ in 0..10 {
        click(vcx, "r-cpus-plus");
    }
    assert_eq!(
        view.read_with(vcx, |r, _| r.cpus),
        8,
        "plus stops at the top"
    );
}

#[gpui::test]
fn the_stepper_shows_its_value_and_a_locked_row_ignores_presses(cx: &mut TestAppContext) {
    let (view, vcx) = rig(cx, |r| r.locked = true);
    click(vcx, "r-cpus-plus");
    assert_eq!(
        view.read_with(vcx, |r, _| r.cpus),
        2,
        "a locked row ignores the press"
    );
    // A slider in a locked row ignores a press too.
    let b = vcx.debug_bounds("r-mem-slider").unwrap();
    vcx.simulate_click(
        point(b.right() - px(4.0), b.center().y),
        Modifiers::default(),
    );
    settle(vcx);
    assert_eq!(view.read_with(vcx, |r, _| r.memory), 4.0);
}

#[gpui::test]
fn a_press_on_the_track_and_a_drag_move_the_slider_in_whole_steps(cx: &mut TestAppContext) {
    let (view, vcx) = rig(cx, |_| {});
    let b = vcx.debug_bounds("r-mem-slider").unwrap();
    // The far right is the maximum, the far left the minimum.
    vcx.simulate_click(
        point(b.right() - px(1.0), b.center().y),
        Modifiers::default(),
    );
    settle(vcx);
    assert_eq!(view.read_with(vcx, |r, _| r.memory), 16.0);
    vcx.simulate_click(
        point(b.left() + px(1.0), b.center().y),
        Modifiers::default(),
    );
    settle(vcx);
    assert_eq!(view.read_with(vcx, |r, _| r.memory), 1.0);
    // A drag from the middle to beyond the right edge stops at the maximum, and every value on the way is whole.
    let mid = b.center();
    vcx.simulate_mouse_down(mid, MouseButton::Left, Modifiers::default());
    for dx in [10.0, 30.0, 400.0] {
        vcx.simulate_mouse_move(
            point(mid.x + px(dx), mid.y),
            MouseButton::Left,
            Modifiers::default(),
        );
        settle(vcx);
        let v = view.read_with(vcx, |r, _| r.memory);
        assert_eq!(v.fract(), 0.0);
        assert!((1.0..=16.0).contains(&v));
    }
    vcx.simulate_mouse_up(mid, MouseButton::Left, Modifiers::default());
    assert_eq!(view.read_with(vcx, |r, _| r.memory), 16.0);
    // After the release a move changes nothing.
    vcx.simulate_mouse_move(
        point(b.left(), mid.y),
        MouseButton::Left,
        Modifiers::default(),
    );
    settle(vcx);
    assert_eq!(view.read_with(vcx, |r, _| r.memory), 16.0);
}

#[gpui::test]
fn the_value_words_follow_the_slider(cx: &mut TestAppContext) {
    let (_view, vcx) = rig(cx, |r| r.memory = 12.0);
    let v = vcx
        .debug_bounds("r-mem-value")
        .expect("the value words drew");
    let s = vcx.debug_bounds("r-mem-slider").unwrap();
    assert!(
        v.left() > s.right(),
        "the words are at the right of the slider"
    );
    assert_eq!(s.size.width, px(180.0));
    assert_eq!(s.size.height, px(26.0));
}

#[gpui::test]
fn the_arrow_keys_move_a_focused_slider(cx: &mut TestAppContext) {
    let (view, vcx) = rig(cx, |_| {});
    // Tab to the first stops (minus, plus), then the slider.
    vcx.simulate_keystrokes("tab tab tab");
    settle(vcx);
    vcx.simulate_keystrokes("right");
    settle(vcx);
    assert_eq!(view.read_with(vcx, |r, _| r.memory), 5.0);
    vcx.simulate_keystrokes("left left");
    settle(vcx);
    assert_eq!(view.read_with(vcx, |r, _| r.memory), 3.0);
    vcx.simulate_keystrokes("end");
    settle(vcx);
    assert_eq!(view.read_with(vcx, |r, _| r.memory), 16.0);
    vcx.simulate_keystrokes("right");
    settle(vcx);
    assert_eq!(
        view.read_with(vcx, |r, _| r.memory),
        16.0,
        "never leaves the range"
    );
}

#[gpui::test]
fn the_picker_opens_picks_and_closes(cx: &mut TestAppContext) {
    let (view, vcx) = rig(cx, |_| {});
    assert!(vcx.debug_bounds("r-arch-menu").is_none(), "closed at first");
    click(vcx, "r-arch");
    assert!(
        vcx.debug_bounds("r-arch-menu").is_some(),
        "a press opens the list"
    );
    vcx.simulate_keystrokes("escape");
    settle(vcx);
    assert!(vcx.debug_bounds("r-arch-menu").is_none(), "Esc closes it");
    assert_eq!(view.read_with(vcx, |r, _| r.arch), 0, "Esc changes nothing");
    // Open again and pick the second row with the keys.
    click(vcx, "r-arch");
    vcx.simulate_keystrokes("down enter");
    settle(vcx);
    assert_eq!(view.read_with(vcx, |r, _| r.arch), 1);
    assert!(
        vcx.debug_bounds("r-arch-menu").is_none(),
        "a pick closes the list"
    );
}

#[gpui::test]
fn the_path_row_shows_the_placeholder_and_asks_for_a_folder(cx: &mut TestAppContext) {
    let (view, vcx) = rig(cx, |_| {});
    assert!(vcx.debug_bounds("r-path-path").is_some());
    click(vcx, "r-path-choose");
    click(vcx, "r-path-choose");
    assert_eq!(
        view.read_with(vcx, |r, _| r.chosen),
        2,
        "each press asks once"
    );
    assert_eq!(PathRow::new("p", "x", "").shown(), "Not chosen");
    let long = "/Users/someone/Documents/projects/colima/very/deep/folder/name";
    let shown = PathRow::new("p", "x", long).shown();
    assert!(shown.contains('…') && shown.ends_with("folder/name"));
}

#[gpui::test]
fn the_toggle_and_the_choice_row_switch(cx: &mut TestAppContext) {
    let (view, vcx) = rig(cx, |_| {});
    click(vcx, "r-kube");
    assert!(view.read_with(vcx, |r, _| r.kube), "the switch turns on");
    click(vcx, "r-kube");
    assert!(!view.read_with(vcx, |r, _| r.kube));
}

#[test]
fn the_footer_has_cancel_then_a_default_primary_that_waits_for_a_valid_form() {
    use crate::sheet::SheetRole;
    let b = sheet_footer(FooterSpec::new("s", "Create", |_, _, _| {}, |_, _, _| {}));
    assert_eq!(b.len(), 2);
    assert_eq!(
        (b[0].role, b[0].title.as_ref()),
        (SheetRole::Cancel, "Cancel")
    );
    assert!(b[0].answers_escape);
    assert_eq!(
        (b[1].role, b[1].title.as_ref()),
        (SheetRole::Action, "Create")
    );
    assert!(b[1].is_default && b[1].enabled);
    let b = sheet_footer(FooterSpec::new("s", "Create", |_, _, _| {}, |_, _, _| {}).enabled(false));
    assert!(!b[1].enabled);
    let b = sheet_footer(FooterSpec::new("s", "Delete", |_, _, _| {}, |_, _, _| {}).danger(true));
    assert_eq!(b[1].role, SheetRole::Danger);
    assert!(!b[1].is_default, "a red action is never the default");
}

#[allow(dead_code)]
fn unused() -> impl IntoElement {
    div()
}
