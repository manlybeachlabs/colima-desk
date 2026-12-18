// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The sidebar (shell-S01, shell-S60, ia-S18 to S24): the head naming the window's connection on top (ia-S09; on the Mac under the
//! traffic-light row that holds the round toggle, elsewhere in the band beside the toggle), the groups Docker, Kubernetes, Colima and
//! General with only the rows that fit the connection (`ShellState::page_fits`; a group with no row left has no title), then About and
//! Settings at the foot. Ids: `sidebar.<page>` for a page row, `shell.toggle` for the round fold button, `shell.connection` for the
//! head.

use super::{act_on_enter, Shell};
use castle_kit::symbols::Weight;
use castle_kit::{
    icon, test_id::TestIdExt as _, text_style, toolbar_icon_button_over, with_focus_ring,
    ThemeExt as _,
};
use castle_tokens::{color, metrics, TextStyle};
use desk_state::shell::{ShellAction, ShellPage, ShellState};
use gpui::{div, prelude::*, px, AnyElement, Context, ElementId, Window};

/// The sidebar is 268 wide with a 1 pt separator. The design's mock is 231, and the Swift one 168; both cut "This computer" and "Docker 29.1 ·
/// no Colima" in the switcher once the round toggle sits beside it (Linux, Windows: explore test of beta.3, E5).
pub const WIDTH: f32 = 268.0;
/// The height of the top band, shared with the toolbar so the hairlines meet (the Swift toolbar's 52).
pub const BAND: f32 = 52.0;
/// Where the round toggle starts: after the window's traffic lights on the Mac (measured on the Swift window at 1280 x 800: the toggle starts at x 100, 38 wide, centred on the traffic lights), 16 elsewhere.
///
/// Before macOS 26 the lights stand nearer the edge ([`crate::launch::traffic_lights_on`]) and the toggle follows them by the same distance.
pub fn toggle_left() -> f32 {
    if castle_kit::key_chord::Platform::current().is_mac() {
        101.0 - crate::launch::traffic_lights_shift(castle_kit::system_look::macos_major())
    } else {
        16.0
    }
}

/// The gap between the open sidebar's right edge and the round toggle on the Mac (the Swift window's, measured: the toggle ends this far
/// from the separator, so it moves with the sidebar's width).
pub const TOGGLE_RIGHT_GAP: f32 = 30.0;

/// The pages of each group, in the order the sidebar draws them (the Swift app's order: Volumes before Images).
pub fn groups() -> [(&'static str, Vec<ShellPage>); 5] {
    [
        // Overview first, with no group title (ia-S45).
        ("", vec![ShellPage::Overview]),
        (
            "Docker",
            vec![
                ShellPage::Containers,
                ShellPage::Volumes,
                ShellPage::Images,
                ShellPage::Networks,
            ],
        ),
        (
            "Kubernetes",
            [ShellPage::Pods, ShellPage::Services]
                .into_iter()
                .chain(ShellPage::KUBE_MORE)
                .collect(),
        ),
        ("Colima", vec![ShellPage::Machines]),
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
        // After the colon, the SF Symbol Swift's `SidebarItem.symbol` names where the id's own differs.
        ShellPage::Networks => "globe:network",
        ShellPage::Services => "network:point.3.connected.trianglepath.dotted",
        ShellPage::Volumes => "hard-drive:externaldrive",
        ShellPage::Pods => "package:circle.hexagongrid",
        ShellPage::Monitor => "chart-line:gauge.with.dots.needle.33percent",
        // R07: the other kinds of a cluster.
        ShellPage::Workloads => "layers:square.stack.3d.up",
        ShellPage::Ingresses => "globe:arrow.triangle.branch",
        ShellPage::ConfigMaps => "file-text:doc.text",
        ShellPage::Secrets => "key:key",
        ShellPage::Nodes => "server:server.rack",
        ShellPage::Events => "bell:bell",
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
        toolbar_icon_button_over(
            "shell-toggle",
            "panel-left",
            castle_kit::Tip::new(if shell.root.shell.sidebar_open {
                "Hide sidebar"
            } else {
                "Show sidebar"
            })
            .chord(super::keys::chord_text(&super::keys::sidebar_chord(
                castle_kit::key_chord::Platform::current(),
            ))),
            // Folded, the toggle reads as "on" with a grey fill; the Mac's (like the Swift app's) stays plain glass.
            !shell.root.shell.sidebar_open && !castle_kit::key_chord::Platform::current().is_mac(),
            1.0,
            // Open, the toggle sits on the sidebar's fill; folded, on the page's.
            if shell.root.shell.sidebar_open {
                &color::SIDEBAR
            } else {
                &color::PAGE
            },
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

/// How many background jobs run for the page of this sidebar row.
fn running_of(shell: &Shell, page: ShellPage) -> usize {
    use desk_state::JobPage;
    let job_page = match page.id() {
        "containers" => JobPage::Containers,
        "images" => JobPage::Images,
        "volumes" => JobPage::Volumes,
        "networks" => JobPage::Networks,
        "machines" => JobPage::Machines,
        _ => return 0,
    };
    shell.jobs.running(job_page)
}

fn page_row(
    page: ShellPage,
    state: &ShellState,
    no_target: bool,
    running: usize,
    window: &mut Window,
    cx: &mut Context<Shell>,
) -> AnyElement {
    let theme = cx.theme();
    let selected = state.page == page;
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
        .child(
            icon(icon_of(page), 16.0, glyph)
                .point(15.0)
                .weight(Weight::Regular),
        )
        .child(
            text_style(div(), TextStyle::Body)
                .flex_1()
                .min_w_0()
                .truncate()
                .text_color(ink)
                .child(title_of(page)),
        )
        // Work running in the background for this page (a pull, a new container): the person sees it from any page.
        .when(running > 0, |d| {
            d.child(
                running_capsule(running, &theme)
                    .test_id(format!("shell.running.{}", page.id()))
                    .text(running.to_string()),
            )
        })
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

/// The count of jobs running for a page: an accent capsule, so it is not read as the red count of what needs attention.
fn running_capsule(count: usize, theme: &castle_kit::Theme) -> AnyElement {
    text_style(div(), TextStyle::CaptionSemibold)
        .flex_none()
        .min_w(px(metrics::size::COUNT))
        .h(px(metrics::size::COUNT))
        .px(px(6.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(theme.color(&color::ACCENT))
        .text_color(theme.color(&color::ACCENT_INK))
        .child(castle_kit::badge_text(count as u32))
        .into_any_element()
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

/// The top of the sidebar. On the Mac: the traffic-light row with the round toggle, then the head; elsewhere one band with the head and
/// the toggle to its right.
fn top(shell: &Shell, window: &mut Window, cx: &mut Context<Shell>) -> AnyElement {
    if castle_kit::key_chord::Platform::current().is_mac() {
        div()
            .flex_none()
            .flex()
            .flex_col()
            .child(
                // The Swift sidebar's title band: the toggle at its right end, against the content column, on the traffic lights' line.
                div()
                    .h(px(BAND))
                    .pr(px(TOGGLE_RIGHT_GAP))
                    .flex()
                    .items_center()
                    .justify_end()
                    .child(toggle_button(shell, window, cx)),
            )
            .child(
                div()
                    .px(px(12.0))
                    .pb(px(8.0))
                    .child(super::head::head(shell, false, window, cx)),
            )
            .into_any_element()
    } else {
        div()
            .h(px(BAND))
            .flex_none()
            .px(px(10.0))
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(super::head::head(shell, false, window, cx)),
            )
            .child(toggle_button(shell, window, cx))
            .into_any_element()
    }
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
        let pages: Vec<ShellPage> = pages.into_iter().filter(|p| state.page_fits(*p)).collect();
        if pages.is_empty() {
            continue;
        }
        if !title.is_empty() {
            scroll = scroll.child(group_title(title, cx));
        }
        for page in pages {
            scroll = scroll.child(page_row(
                page,
                &state,
                no_target,
                running_of(shell, page),
                window,
                cx,
            ));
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
        .child(page_row(ShellPage::About, &state, no_target, 0, window, cx))
        .child(page_row(
            ShellPage::Settings,
            &state,
            no_target,
            0,
            window,
            cx,
        ));
    div()
        .w(px(WIDTH))
        .h_full()
        .flex_none()
        .flex()
        .flex_col()
        .bg(theme.color(&color::SIDEBAR))
        .border_r(px(metrics::size::HAIRLINE))
        .border_color(theme.color(&color::SEP))
        .child(top(shell, window, cx))
        .child(scroll)
        .child(foot)
        .into_any_element()
}
