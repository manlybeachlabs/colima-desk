// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The sidebar (shell-S01, shell-S60): the groups Docker, Kubernetes, Colima, Connections and General, About above Settings at the
//! foot. Connections lists one row per SSH host and cluster with a reachability dot. Ids: `sidebar.<page>` for a page row,
//! `shell.conn.<slug>` for a connection row, `shell.toggle` for the round fold button.

use super::{act_on_enter, dot_tone, slug, Shell};
use castle_kit::{
    icon, status_dot, test_id::TestIdExt as _, text_style, toolbar_icon_button, with_focus_ring,
    ThemeExt as _,
};
use castle_tokens::{color, metrics, TextStyle};
use desk_state::shell::{reachability_words, ShellAction, ShellPage, ShellState};
use gpui::{div, prelude::*, px, AnyElement, Context, ElementId, Window};

pub const WIDTH: f32 = 188.0;
/// The height of the top band, shared with the toolbar so the hairlines meet.
pub const BAND: f32 = 56.0;

/// The pages of each group, in the order the sidebar draws them (the Swift app's order: Volumes before Images).
pub fn groups() -> [(&'static str, Vec<ShellPage>); 5] {
    [
        (
            "Docker",
            vec![
                ShellPage::Containers,
                ShellPage::Volumes,
                ShellPage::Images,
                ShellPage::Networks,
            ],
        ),
        ("Kubernetes", vec![ShellPage::Pods, ShellPage::Services]),
        ("Colima", vec![ShellPage::Machines]),
        ("Connections", vec![ShellPage::Connections]),
        ("General", vec![ShellPage::Monitor, ShellPage::Commands]),
    ]
}

pub fn title_of(page: ShellPage) -> &'static str {
    crate::PageId::from_id(page.id())
        .map(|p| p.title())
        .unwrap_or("")
}

fn icon_of(page: ShellPage) -> &'static str {
    crate::PageId::from_id(page.id())
        .map(|p| p.icon())
        .unwrap_or("circle")
}

/// The round toggle button; the same one sits in the toolbar while the sidebar is folded.
pub fn toggle_button(shell: &Shell, window: &mut Window, cx: &mut Context<Shell>) -> AnyElement {
    let theme = cx.theme();
    toolbar_icon_button(
        "shell-toggle",
        "panel-left",
        !shell.state.sidebar_open,
        1.0,
        &theme,
        window,
        cx,
    )
    .on_click(cx.listener(|s, _, _, cx| s.act(ShellAction::ToggleSidebar, cx)))
    .test_id("shell.toggle")
    .text(if shell.state.sidebar_open {
        "Hide sidebar"
    } else {
        "Show sidebar"
    })
    .into_any_element()
}

fn page_row(
    page: ShellPage,
    state: &ShellState,
    window: &mut Window,
    cx: &mut Context<Shell>,
) -> AnyElement {
    let theme = cx.theme();
    let selected = state.page == page;
    let dimmed = state.page_dimmed(page);
    let id = format!("sidebar.{}", page.id());
    let (ink, glyph) = if selected {
        (
            theme.color(&color::ACCENT_INK),
            theme.color(&color::ACCENT_INK),
        )
    } else {
        (theme.color(&color::TEXT), theme.color(&color::ACCENT))
    };
    let row = div()
        .id(ElementId::from(id.clone()))
        .relative()
        .h(px(metrics::size::SIDEBAR_ROW))
        .px(px(metrics::S8))
        .flex()
        .items_center()
        .gap(px(metrics::S8))
        .rounded(px(metrics::RADIUS_CONTROL))
        .cursor_pointer()
        .when(selected, |d| d.bg(theme.color(&color::ACCENT)))
        .when(!selected, |d| {
            d.hover(|d| d.bg(theme.color(&color::ROW_HOVER)))
        })
        .when(dimmed, |d| d.opacity(0.45))
        .child(icon(icon_of(page), 16.0, glyph))
        .child(
            text_style(div(), TextStyle::Body)
                .flex_1()
                .min_w_0()
                .truncate()
                .text_color(ink)
                .child(title_of(page)),
        )
        .on_click(cx.listener(move |s, _, _, cx| s.act(ShellAction::ShowPage(page), cx)));
    let row = with_focus_ring(
        row,
        id.clone(),
        metrics::RADIUS_CONTROL,
        false,
        false,
        &theme,
        window,
        cx,
    );
    let row = act_on_enter(
        row,
        cx.listener(move |s, _, _, cx| s.act(ShellAction::ShowPage(page), cx)),
    );
    row.test_id(id).text(title_of(page)).into_any_element()
}

fn connection_row(
    index: usize,
    state: &ShellState,
    window: &mut Window,
    cx: &mut Context<Shell>,
) -> Option<AnyElement> {
    let theme = cx.theme();
    let t = state.connection_rows().nth(index)?;
    let (target, name) = (t.connection.id(), t.connection.name.clone());
    let selected = state.target.as_ref() == Some(&target)
        && matches!(state.page, ShellPage::Containers | ShellPage::Pods);
    let id = format!("shell.conn.{}", slug(&name));
    let words = reachability_words(t);
    let ink = if selected {
        theme.color(&color::ACCENT_INK)
    } else {
        theme.color(&color::TEXT)
    };
    let go = {
        let target = target.clone();
        move |s: &mut Shell, cx: &mut Context<Shell>| {
            s.act(ShellAction::OpenTarget(target.clone()), cx)
        }
    };
    let row = div()
        .id(ElementId::from(id.clone()))
        .relative()
        .h(px(metrics::size::SIDEBAR_ROW))
        .px(px(metrics::S8))
        .flex()
        .items_center()
        .gap(px(metrics::S8))
        .rounded(px(metrics::RADIUS_CONTROL))
        .cursor_pointer()
        .when(selected, |d| d.bg(theme.color(&color::ACCENT)))
        .when(!selected, |d| {
            d.hover(|d| d.bg(theme.color(&color::ROW_HOVER)))
        })
        // The dot sits where the icons of the other rows are, 16 wide, so the names line up.
        .child(
            div()
                .w(px(16.0))
                .flex_none()
                .flex()
                .justify_center()
                .child(status_dot(dot_tone(t), 8.0, &theme)),
        )
        .child(
            text_style(div(), TextStyle::Body)
                .flex_1()
                .min_w_0()
                .truncate()
                .text_color(ink)
                .child(name),
        )
        .on_click(cx.listener({
            let go = go.clone();
            move |s, _, _, cx| go(s, cx)
        }));
    let row = with_focus_ring(
        row,
        id.clone(),
        metrics::RADIUS_CONTROL,
        false,
        false,
        &theme,
        window,
        cx,
    );
    let row = act_on_enter(row, cx.listener(move |s, _, _, cx| go(s, cx)));
    Some(row.test_id(id).text(words).into_any_element())
}

fn group_title(text: &str, cx: &Context<Shell>) -> AnyElement {
    let theme = cx.theme();
    text_style(div(), TextStyle::CaptionSemibold)
        .px(px(metrics::S8))
        .pt(px(metrics::S16))
        .pb(px(metrics::S4))
        .text_color(theme.color(&color::TEXT3))
        .child(text.to_string())
        .into_any_element()
}

pub fn render(shell: &Shell, window: &mut Window, cx: &mut Context<Shell>) -> AnyElement {
    let theme = cx.theme();
    let state = shell.state.clone();
    let mut scroll = div()
        .id("shell-sidebar-scroll")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .px(px(metrics::S8));
    for (title, pages) in groups() {
        scroll = scroll.child(group_title(title, cx));
        for page in pages {
            scroll = scroll.child(page_row(page, &state, window, cx));
        }
        if title == "Connections" {
            for i in 0..state.connection_rows().count() {
                if let Some(row) = connection_row(i, &state, window, cx) {
                    scroll = scroll.child(row);
                }
            }
        }
    }
    let foot = div()
        .flex_none()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .px(px(metrics::S8))
        .pb(px(metrics::S12))
        .pt(px(metrics::S8))
        .child(page_row(ShellPage::About, &state, window, cx))
        .child(page_row(ShellPage::Settings, &state, window, cx));
    div()
        .w(px(WIDTH))
        .h_full()
        .flex_none()
        .flex()
        .flex_col()
        .bg(theme.color(&color::SIDEBAR))
        .border_r(px(metrics::size::HAIRLINE))
        .border_color(theme.color(&color::SEP))
        .child(
            div()
                .h(px(BAND))
                .flex_none()
                .px(px(metrics::S12))
                .flex()
                .items_center()
                .child(toggle_button(shell, window, cx)),
        )
        .child(scroll)
        .child(foot)
        .into_any_element()
}
