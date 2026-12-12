// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The small controls of the Connections page: a button that opens a menu (Group, Sort, the detail's ⋯) and a chip that is a keyboard
//! stop. Built on the kit's popover and compact menu the way the sort control of the resource lists is (`images::shared::sort_control`):
//! the keyboard goes into the menu when it opens, Down and Up move, Return picks, Escape closes and gives the keyboard back.

use castle_kit::compact_menu::{compact_menu, CompactItem};
use castle_kit::symbols::Weight;
use castle_kit::{icon, status_dot, test_id::TestIdExt as _, text_style, ThemeExt as _, Tone};
use castle_tokens::{color, metrics, TextStyle};
use gpui::{div, prelude::*, px, AnyElement, App, SharedString, Window};
use std::rc::Rc;

pub type Press = Rc<dyn Fn(&mut Window, &mut App)>;
pub type Pick = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// What a menu button shows and does.
pub struct MenuButton<'a> {
    /// Test id of the button (`connections.group`); the menu is `<id>-menu`.
    pub id: &'a str,
    /// The words on the button ("Group: Tag").
    pub label: String,
    /// A glyph instead of words with a chevron (the ⋯ button).
    pub glyph: Option<&'static str>,
    pub items: Vec<CompactItem>,
    pub open: bool,
    pub on_toggle: Press,
    pub on_pick: Pick,
    pub on_close: Press,
    /// The menu hangs from the button's right edge (the buttons at the right of the page).
    pub align_end: bool,
    pub menu_width: f32,
}

/// The button with its menu in the kit's popover.
pub fn menu_button(spec: MenuButton, window: &mut Window, cx: &mut App) -> AnyElement {
    let theme = cx.theme();
    let button_id = spec.id.to_string();
    let pop_id = format!("{}-pop", spec.id);
    let toggle = spec.on_toggle.clone();
    let press = spec.on_toggle.clone();
    let mut button = div()
        .id(SharedString::from(button_id.clone()))
        .relative()
        .flex_none()
        .h(px(28.0))
        .px(px(10.0))
        .rounded(px(metrics::RADIUS_CONTROL))
        .bg(theme.color(&color::CARD))
        .border_1()
        .border_color(theme.color(&color::SEP))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .cursor_pointer()
        .on_click({
            let pop_id = pop_id.clone();
            move |_, w, c| {
                if !castle_kit::popover::closed_by_press_just_now(&pop_id) {
                    toggle(w, c)
                }
            }
        });
    button = match spec.glyph {
        // The ⋯ button: Swift's toolbar `ellipsis` (`FilesView.swift:165`, in `ToolbarIconButtonStyle`: system 15 regular); the 14 pt box holds it at 14.
        Some(g) => button.child(
            icon(g, 14.0, theme.color(&color::TEXT))
                .point(14.0)
                .weight(Weight::Regular),
        ),
        None => button
            .child(
                text_style(div(), TextStyle::BodyMedium)
                    .text_color(theme.color(&color::TEXT))
                    .child(spec.label.clone()),
            )
            // The chevron of the target switcher chip (`ShellView.swift:339`: `.castle(.caption, .semibold)`, 11 pt semibold).
            .child(
                icon("chevron-down", 12.0, theme.color(&color::TEXT2))
                    .point(11.0)
                    .weight(Weight::Semibold),
            ),
    };
    let button = castle_kit::with_focus_ring(
        button,
        SharedString::from(button_id.clone()),
        8.0,
        false,
        false,
        &theme,
        window,
        cx,
    )
    // Return or Space presses it once, on the key press and before GPUI's own click.
    .capture_key_down(move |e, window, cx| {
        if matches!(e.keystroke.key.as_str(), "enter" | "space")
            && !e.keystroke.modifiers.modified()
        {
            press(window, cx);
            window.prevent_default();
            cx.stop_propagation();
        }
    })
    .test_id(button_id.clone())
    .text(spec.label.clone());

    let menu_id = format!("{}-menu", spec.id);
    let menu = compact_menu(
        SharedString::from(menu_id.clone()),
        &spec.items,
        None,
        &theme,
        spec.on_pick,
        Rc::new(|_, _, _| {}),
        window,
        cx,
    )
    .w(px(spec.menu_width))
    .test_id(menu_id);
    let close = spec.on_close;
    let popover = castle_kit::popover::Popover::new(SharedString::from(pop_id), spec.open)
        .align(if spec.align_end {
            castle_kit::popover::Align::End
        } else {
            castle_kit::popover::Align::Start
        })
        .padding(0.0)
        .on_close(move |_, w, c| close(w, c))
        .content(menu)
        .build(&theme, window, cx);
    div()
        .relative()
        .flex_none()
        .child(button)
        .children(popover)
        .into_any_element()
}

/// A chip with a tone dot ("● Unreachable 3"): a keyboard stop like the buttons beside it.
pub fn dot_chip(
    id: &str,
    label: String,
    dot: Tone,
    on: bool,
    press: Press,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let theme = cx.theme();
    let press_key = press.clone();
    let chip = div()
        .id(SharedString::from(id.to_string()))
        .h(px(24.0))
        .px(px(10.0))
        .rounded_full()
        .bg(theme.color(if on { &color::ORANGE_BG } else { &color::FILL }))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .cursor_pointer()
        .on_click(move |_, w, c| press(w, c))
        .child(status_dot(dot, metrics::size::DOT, &theme))
        .child(
            text_style(div(), TextStyle::Caption)
                .text_color(theme.color(if on { &color::ORANGE_INK } else { &color::TEXT }))
                .child(label.clone()),
        );
    castle_kit::with_focus_ring(
        chip,
        SharedString::from(id.to_string()),
        12.0,
        false,
        false,
        &theme,
        window,
        cx,
    )
    .capture_key_down(move |e, window, cx| {
        if matches!(e.keystroke.key.as_str(), "enter" | "space")
            && !e.keystroke.modifiers.modified()
        {
            press_key(window, cx);
            window.prevent_default();
            cx.stop_propagation();
        }
    })
    .test_id(id.to_string())
    .text(label)
    .into_any_element()
}
