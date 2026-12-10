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

/// The Swift sidebar is 168 wide with a 1 pt separator (`ShellWindow.sidebarWidth`).
pub const WIDTH: f32 = 169.0;
/// The height of the top band, shared with the toolbar so the hairlines meet (the Swift toolbar's 52).
pub const BAND: f32 = 52.0;
/// Where the round toggle starts: after the window's traffic lights on the Mac (as the Swift picture, x 97), 16 elsewhere.
pub fn toggle_left() -> f32 {
    if castle_kit::key_chord::Platform::current().is_mac() {
        97.0
    } else {
        16.0
    }
}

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

/// The sidebar's own icons: the registry's, except where the kit has a closer match to the Swift SF Symbol (Networks is the globe
/// and Services the connected dots, as in Swift).
fn icon_of(page: ShellPage) -> &'static str {
    match page {
        ShellPage::Networks => "globe",
        ShellPage::Services => "network",
        _ => crate::PageId::from_id(page.id())
            .map(|p| p.icon())
            .unwrap_or("circle"),
    }
}

/// The round toggle button; the same one sits in the toolbar while the sidebar is folded.
pub fn toggle_button(shell: &Shell, window: &mut Window, cx: &mut Context<Shell>) -> AnyElement {
    let theme = cx.theme();
    // Enter and Space press it, as a click does (a focused toggle that did nothing was a dead stop).
    act_on_enter(
        toolbar_icon_button(
            "shell-toggle",
            "panel-left",
            !shell.root.shell.sidebar_open,
            1.0,
            &theme,
            window,
            cx,
        ),
        cx.listener(|s, _, _, cx| s.act(ShellAction::ToggleSidebar, cx)),
    )
    .on_click(cx.listener(|s, _, _, cx| s.act(ShellAction::ToggleSidebar, cx)))
    .test_id("shell.toggle")
    .text(if shell.root.shell.sidebar_open {
        "Hide sidebar"
    } else {
        "Show sidebar"
    })
    .into_any_element()
}

fn page_row(
    page: ShellPage,
    state: &ShellState,
    no_target: bool,
    window: &mut Window,
    cx: &mut Context<Shell>,
) -> AnyElement {
    let theme = cx.theme();
    let selected = state.page == page;
    let dimmed = state.page_dimmed(page);
    let badge = if no_target { 0 } else { state.badge(page) };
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
        .px(px(10.0))
        .flex()
        .items_center()
        .gap(px(10.0))
        .rounded(px(metrics::RADIUS_CONTROL))
        .cursor_pointer()
        .when(selected, |d| d.bg(theme.color(&color::ACCENT_FILL)))
        .when(!selected, |d| {
            d.hover(|d| d.bg(theme.color(&color::ROW_HOVER)))
        })
        .when(dimmed, |d| d.opacity(0.45))
        // A dimmed row does nothing but say why (shell-S71).
        .when_some(state.dimmed_because(page), |d, why| {
            d.child(castle_kit::tooltip::anchor())
                .tooltip(castle_kit::Tooltip::text(why))
        })
        .child(icon(icon_of(page), 16.0, glyph))
        .child(
            text_style(div(), TextStyle::Body)
                .flex_1()
                .min_w_0()
                .truncate()
                .text_color(ink)
                .child(title_of(page)),
        )
        .when(badge > 0, |d| {
            d.child(
                count_capsule(badge, &theme)
                    .test_id(format!("shell.badge.{}", page.id()))
                    .text(badge.to_string()),
            )
        })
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

/// The count on a row: a red capsule with white digits (`SidebarBadge`).
fn count_capsule(count: u32, theme: &castle_kit::Theme) -> AnyElement {
    text_style(div(), TextStyle::CaptionSemibold)
        .flex_none()
        .min_w(px(metrics::size::COUNT))
        .h(px(metrics::size::COUNT))
        .px(px(6.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(theme.color(&color::SIDEBAR_BADGE))
        .text_color(theme.color(&color::ACCENT_INK))
        .child(castle_kit::badge_text(count))
        .into_any_element()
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
    let name_for_mark = name.clone();
    // The words of the row: whole when they fit the room the row leaves, else shorter ("colima (k8s)"), else cut in the middle (L10).
    let room = label_room(state.target_id().as_ref() == Some(&target));
    let label = row_label(window, &name, room);
    // The connection in use is marked with a check, never with the selection fill: the page row (Containers, Pods) is the one selected
    // row of the sidebar (GNOME HIG, one selected row; review finding M11).
    // It shows on every page, as the page's own chip does (L-new 7).
    let chosen = state.target_id().as_ref() == Some(&target);
    let id = format!("shell.conn.{}", slug(&name));
    let words = reachability_words(t);
    let ink = theme.color(&color::TEXT);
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
        .px(px(8.0))
        .flex()
        .items_center()
        .gap(px(8.0))
        .rounded(px(metrics::RADIUS_CONTROL))
        .cursor_pointer()
        .hover(|d| d.bg(theme.color(&color::ROW_HOVER)))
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
                .child(label.clone())
                .test_id(format!("shell.conn.{}.label", slug(&name_for_mark)))
                .text(label),
        )
        .when(chosen, |d| {
            d.child(
                div()
                    .flex_none()
                    .child(icon("check", 14.0, theme.color(&color::ACCENT)))
                    .test_id(format!("shell.conn.{}.chosen", slug(&name_for_mark))),
            )
        })
        // The name may be cut at the sidebar's width ("colima (Kubern…"): the bubble says it whole, with how the connection stands.
        .child(castle_kit::tooltip::anchor())
        .tooltip(castle_kit::Tooltip::text(format!(
            "{name_for_mark} · {words}"
        )))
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

/// The width a connection's name has in its row: the sidebar less the scroll area's and the row's padding, the dot and its gap, and the
/// check of the connection in use.
fn label_room(chosen: bool) -> f32 {
    let check = if chosen { 14.0 + 8.0 } else { 0.0 };
    (WIDTH - 1.0) - 2.0 * 8.0 - 2.0 * 8.0 - 16.0 - 8.0 - check
}

/// The name a connection's row shows in `room` points: the name itself when it fits; else the Kubernetes target's "(Kubernetes)" as
/// "(k8s)" (the bubble still says the name whole); else the name cut in the middle, so the end of a long name stays (L10).
pub(crate) fn row_label(window: &Window, name: &str, room: f32) -> String {
    use castle_kit::text_fit::{fit_middle, text_width};
    if text_width(window, name, TextStyle::Body) <= room {
        return name.to_string();
    }
    let short = match name.strip_suffix(" (Kubernetes)") {
        Some(base) => format!("{base} (k8s)"),
        None => name.to_string(),
    };
    fit_middle(window, &short, TextStyle::Body, room)
}

fn group_title(text: &str, cx: &Context<Shell>) -> AnyElement {
    let theme = cx.theme();
    text_style(div(), TextStyle::CaptionSemibold)
        .px(px(metrics::S8))
        .pt(px(metrics::S12))
        .pb(px(metrics::S4))
        .text_color(theme.color(&color::TEXT3))
        .child(text.to_string())
        .into_any_element()
}

pub fn render(shell: &Shell, window: &mut Window, cx: &mut Context<Shell>) -> AnyElement {
    let theme = cx.theme();
    let state = shell.root.shell.clone();
    let no_target = shell.no_target();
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
            scroll = scroll.child(page_row(page, &state, no_target, window, cx));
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
        .pb(px(metrics::S8))
        .pt(px(metrics::S8))
        .child(page_row(ShellPage::About, &state, no_target, window, cx))
        .child(page_row(ShellPage::Settings, &state, no_target, window, cx));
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
                .pl(px(toggle_left()))
                .flex()
                .items_center()
                .child(toggle_button(shell, window, cx)),
        )
        .child(scroll)
        .child(foot)
        .into_any_element()
}
