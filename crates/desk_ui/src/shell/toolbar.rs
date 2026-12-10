// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The toolbar row (shell-S68) and the target chip with its menu (shell-S62, shell-S63).
//!
//! Row: [round toggle while the sidebar is folded] page title · actions slot · search slot · target chip. Ids: `toolbar`,
//! `toolbar.title`, `toolbar.actions`, `toolbar.search`, `toolbar.target` (the chip; its text is the target's name),
//! `toolbar.target.menu`, `toolbar.target.<slug>` (a row of the menu), `toolbar.target.retry`, `toolbar.target.new-machine`,
//! `toolbar.target.manage`.

use super::{act_on_enter, dot_tone, sidebar, slug, Shell};
use castle_kit::{
    icon, status_dot, test_id::TestIdExt as _, text_style, with_focus_ring, ThemeExt as _, Tone,
};
use castle_tokens::{color, metrics, TextStyle};
use desk_state::shell::{reachability_words, ShellAction, ShellPage, TargetGroup, TargetsLoad};
use gpui::{
    div, linear_color_stop, linear_gradient, prelude::*, px, AnyElement, Context, ElementId,
    FontWeight, Window,
};

const PANEL_RADIUS: f32 = metrics::RADIUS_CONTAINER;
const ROW_RADIUS: f32 = metrics::RADIUS_CONTROL;
pub const HEIGHT: f32 = sidebar::BAND;
pub const CHIP_HEIGHT: f32 = 34.0;

/// What the chip says: the target's name, or a word for the states without one.
pub fn chip_words(shell: &Shell) -> (String, Tone, Option<String>) {
    let s = &shell.state;
    match (&s.load, s.selected()) {
        (_, Some(t)) => {
            let note = (!t.reachability.is_reachable()).then(|| reachability_words(t));
            (t.connection.name.clone(), dot_tone(t), note)
        }
        (TargetsLoad::Loading, None) => ("Connecting…".into(), Tone::Accent, None),
        (TargetsLoad::Failed(_), None) => ("Targets unavailable".into(), Tone::Orange, None),
        (TargetsLoad::Loaded, None) => ("No target".into(), Tone::Gray, None),
    }
}

pub fn render(shell: &Shell, window: &mut Window, cx: &mut Context<Shell>) -> AnyElement {
    let theme = cx.theme();
    let (name, tone, note) = chip_words(shell);
    let page = shell.page();
    let slots = &shell.slots;
    let chip_id = "toolbar-target";
    let chip = div()
        .id(ElementId::from(chip_id))
        .relative()
        .h(px(CHIP_HEIGHT))
        .max_w(px(280.0))
        .px(px(metrics::S12))
        .flex()
        .items_center()
        .gap(px(metrics::S8))
        .rounded_full()
        .cursor_pointer()
        .bg(linear_gradient(
            180.0,
            linear_color_stop(theme.color(&color::GLASS_OPAQUE), 0.0),
            linear_color_stop(theme.color(&color::GLASS_OPAQUE), 1.0),
        ))
        .border(px(metrics::size::HAIRLINE))
        .border_color(theme.color(&color::GLASS_RIM))
        .when(shell.state.chip_open, |d| {
            d.bg(theme.color(&color::LIST_SELECTED))
        })
        .hover(|d| d.bg(theme.color(&color::ROW_HOVER)))
        .child(status_dot(tone, 8.0, &theme))
        .child(
            text_style(div(), TextStyle::BodyMedium)
                .min_w_0()
                .truncate()
                .text_color(theme.color(&color::TEXT))
                .child(name.clone()),
        )
        .when_some(note.clone(), |d, n| {
            d.child(
                text_style(div(), TextStyle::Caption)
                    .flex_none()
                    .whitespace_nowrap()
                    .text_color(theme.color(if tone == Tone::Gray {
                        &color::TEXT3
                    } else {
                        &color::ORANGE_INK
                    }))
                    .child(n),
            )
        })
        .child(icon("chevrons-up-down", 12.0, theme.color(&color::TEXT3)))
        .on_click(cx.listener(|s, _, _, cx| s.act(ShellAction::ToggleChip, cx)));
    let chip = with_focus_ring(chip, chip_id, 17.0, false, false, &theme, window, cx);
    let chip = act_on_enter(
        chip,
        cx.listener(|s, _, _, cx| s.act(ShellAction::ToggleChip, cx)),
    );
    let chip_text = match &note {
        Some(n) => format!("{name} · {n}"),
        None => name.clone(),
    };
    let chip = chip.test_id("toolbar.target").text(chip_text);

    let mut row = div()
        .h(px(HEIGHT))
        .flex_none()
        .px(px(metrics::size::PAGE_MARGIN))
        .flex()
        .items_center()
        .gap(px(metrics::S12))
        .bg(theme.color(&color::WIN))
        .border_b(px(metrics::size::HAIRLINE))
        .border_color(theme.color(&color::SEP));
    if !shell.state.sidebar_open {
        row = row.child(sidebar::toggle_button(shell, window, cx));
    }
    row = row
        .child(
            text_style(div(), TextStyle::Title)
                .flex_none()
                .whitespace_nowrap()
                .text_color(theme.color(&color::TEXT))
                .child(page.title())
                .test_id("toolbar.title")
                .text(page.title()),
        )
        // KIT-SWAP: the page's actions and search go in the toolbar of the list-detail page (job u2-kit-table); until a page hands its
        // own in with `Shell::set_actions` and `Shell::set_search`, these slots are empty.
        .child(div().flex_1().min_w_0())
        .when_some(slots.actions.clone(), |d, v| {
            d.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(metrics::S8))
                    .child(v)
                    .test_id("toolbar.actions"),
            )
        })
        .when_some(slots.search.clone(), |d, v| {
            d.child(
                div()
                    .flex()
                    .items_center()
                    .child(v)
                    .test_id("toolbar.search"),
            )
        })
        .child(chip);
    row.test_id("toolbar").into_any_element()
}

#[allow(clippy::too_many_arguments)] // the row, its press, and the window and context a focus ring needs
fn menu_row(
    id: String,
    left: AnyElement,
    title: String,
    words: Option<String>,
    checked: bool,
    on_press: impl Fn(&mut Shell, &mut Context<Shell>) + Clone + 'static,
    window: &mut Window,
    cx: &mut Context<Shell>,
) -> AnyElement {
    let theme = cx.theme();
    let row = div()
        .id(ElementId::from(id.clone()))
        .relative()
        .h(px(32.0))
        .px(px(8.0))
        .flex()
        .items_center()
        .gap(px(8.0))
        .rounded(px(ROW_RADIUS))
        .cursor_pointer()
        .hover(|d| d.bg(theme.color(&color::ROW_HOVER)))
        .child(
            div()
                .w(px(16.0))
                .flex_none()
                .flex()
                .justify_center()
                .child(left),
        )
        .child(
            text_style(div(), TextStyle::Body)
                .flex_1()
                .min_w_0()
                .truncate()
                .font_weight(if checked {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::NORMAL
                })
                .text_color(theme.color(&color::TEXT))
                .child(title.clone()),
        )
        .when_some(words.clone(), |d, w| {
            d.child(
                text_style(div(), TextStyle::Caption)
                    .flex_none()
                    .text_color(theme.color(&color::TEXT3))
                    .child(w),
            )
        })
        .child(div().w(px(14.0)).flex_none().when(checked, |d| {
            d.child(icon("check", 14.0, theme.color(&color::ACCENT)))
        }))
        .on_click(cx.listener({
            let f = on_press.clone();
            move |s, _, _, cx| f(s, cx)
        }));
    let row = with_focus_ring(
        row,
        id.clone(),
        ROW_RADIUS,
        false,
        false,
        &theme,
        window,
        cx,
    );
    let row = act_on_enter(row, cx.listener(move |s, _, _, cx| on_press(s, cx)));
    row.test_id(id)
        .text(words.map_or(title.clone(), |w| format!("{title} · {w}")))
        .into_any_element()
}

/// The open menu under the chip, with a transparent layer behind it that closes it on a press anywhere else.
pub fn menu(shell: &Shell, window: &mut Window, cx: &mut Context<Shell>) -> Option<AnyElement> {
    if !shell.state.chip_open {
        return None;
    }
    let theme = cx.theme();
    let state = shell.state.clone();
    let mut body = div()
        .w(px(320.0))
        .floating_panel(&theme)
        .child(
            text_style(div(), TextStyle::CaptionSemibold)
                .px(px(8.0))
                .pt(px(6.0))
                .text_color(theme.color(&color::TEXT2))
                .child("Show pages of"),
        )
        .child(
            text_style(div(), TextStyle::Caption)
                .px(px(8.0))
                .pb(px(6.0))
                .text_color(theme.color(&color::TEXT3))
                .child("Each target has its own containers, images, volumes and networks."),
        );
    if let TargetsLoad::Failed(e) = &state.load {
        body = body
            .child(
                text_style(div(), TextStyle::Body)
                    .px(px(8.0))
                    .py(px(6.0))
                    .text_color(theme.color(&color::ORANGE_INK))
                    .child(e.plain_text()),
            )
            .child(menu_row(
                "toolbar.target.retry".into(),
                icon("refresh-cw", 14.0, theme.color(&color::TEXT2)).into_any_element(),
                "Try Again".into(),
                None,
                false,
                |s, cx| s.act(ShellAction::Load, cx),
                window,
                cx,
            ));
    }
    for group in TargetGroup::ALL {
        let rows: Vec<_> = state
            .in_group(group)
            .map(|t| {
                (
                    t.connection.id(),
                    t.connection.name.clone(),
                    dot_tone(t),
                    reachability_words(t),
                )
            })
            .collect();
        if rows.is_empty() {
            continue;
        }
        body = body.child(
            text_style(div(), TextStyle::CaptionSemibold)
                .px(px(8.0))
                .pt(px(8.0))
                .pb(px(2.0))
                .text_color(theme.color(&color::TEXT3))
                .child(group.title()),
        );
        for (target, name, tone, words) in rows {
            let checked = state.target.as_ref() == Some(&target);
            let id = format!("toolbar.target.{}", slug(&name));
            body = body.child(menu_row(
                id,
                status_dot(tone, 8.0, &theme).into_any_element(),
                name,
                Some(words),
                checked,
                move |s, cx| s.act(ShellAction::SelectTarget(target.clone()), cx),
                window,
                cx,
            ));
        }
    }
    body = body
        .child(
            div()
                .h(px(metrics::size::HAIRLINE))
                .mx(px(4.0))
                .my(px(6.0))
                .bg(theme.color(&color::SEP)),
        )
        .child(menu_row(
            "toolbar.target.new-machine".into(),
            icon("plus", 14.0, theme.color(&color::TEXT2)).into_any_element(),
            "New Machine…".into(),
            None,
            false,
            |s, cx| s.act(ShellAction::ShowPage(ShellPage::Machines), cx),
            window,
            cx,
        ))
        .child(menu_row(
            "toolbar.target.manage".into(),
            icon("plug", 14.0, theme.color(&color::TEXT2)).into_any_element(),
            "Manage Connections…".into(),
            None,
            false,
            |s, cx| s.act(ShellAction::ShowPage(ShellPage::Connections), cx),
            window,
            cx,
        ));
    let panel = div()
        .absolute()
        .top(px(2.0))
        .right(px(metrics::size::PAGE_MARGIN))
        .child(body.test_id("toolbar.target.menu"));
    Some(
        div()
            .absolute()
            .top(px(HEIGHT))
            .left_0()
            .right_0()
            .bottom_0()
            .id("shell-chip-scrim")
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|s, _, _, cx| s.act(ShellAction::CloseChip, cx)),
            )
            .child(panel)
            .into_any_element(),
    )
}

/// The floating panel look: the kit's popover surface with 4 pt of padding.
trait PanelExt: Sized {
    fn floating_panel(self, theme: &castle_kit::Theme) -> gpui::Div;
}
impl PanelExt for gpui::Div {
    fn floating_panel(self, theme: &castle_kit::Theme) -> gpui::Div {
        use castle_kit::floating::FloatingSurfaceExt as _;
        self.floating_surface(theme, PANEL_RADIUS)
            .p(px(4.0))
            .flex()
            .flex_col()
            .occlude()
    }
}
