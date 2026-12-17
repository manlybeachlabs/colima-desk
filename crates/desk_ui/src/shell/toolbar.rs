// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The toolbar row (shell-S68) and the engine picker with its popovers (shell-S62, S41, S53), laid out as the Swift app's.
//!
//! Row (52 high, the page's own background, a hairline under it): the title and under it the page's own count line; the page's round
//! buttons at 356 from the content's left; the page's search field and the round Open in New Window button at the right end. While the
//! sidebar is folded the compact connection head, with the machine picker, follows the round toggle (ia-S09, ia-S41). The picker itself
//! is the head's (`head::picker`); its open list hangs under it ([`menu`]).
//! Ids: `toolbar`, `toolbar.title`, `toolbar.subtitle`, `toolbar.actions`, `toolbar.search`, `toolbar.open-window`, `toolbar.engine.menu`
//! (the open picker, titled "Machines"), `toolbar.engine.<slug>` (a machine), `toolbar.engine.<slug>.docker` (the ">_ docker CLI" mark on
//! the machine docker uses), `toolbar.engine.use.<slug>` ("Use for docker commands"), `toolbar.engine.new-machine`, `toolbar.engine.manage`.

use super::{act_on_enter, dot_tone, sidebar, slug, Shell};
use castle_kit::symbols::Weight;
use castle_kit::text_fit::text_width;
use castle_kit::toolbar::{toolbar_cluster, ToolbarSpec};
use castle_kit::{
    icon, status_dot, test_id::TestIdExt as _, text_style, toolbar_icon_button, with_focus_ring,
    Button, ButtonRole, ButtonSize, ThemeExt as _, Tone,
};
use castle_tokens::{color, metrics, TextStyle};
use desk_state::shell::{
    engine_name, engine_state_words, DockerChip, DockerPopoverAction, PickerAction, ShellAction,
    ShellPage,
};
use desk_state::PresentationAction;
use gpui::{div, prelude::*, px, AnyElement, Context, ElementId, FontWeight, SharedString, Window};

const PANEL_RADIUS: f32 = 18.0;
const ROW_RADIUS: f32 = metrics::RADIUS_CONTROL;
pub const HEIGHT: f32 = sidebar::BAND;
/// Where the page's round buttons start, from the content's left edge: 356 in the Swift picture (their centre at 376), 4 points past the
/// list column, which grows with the text scale.
pub fn actions_left() -> f32 {
    castle_kit::list_detail::list_width() + 4.0
}
/// The picker's width: room for the name, the docker CLI mark, the state and "Use for docker commands".
pub const PICKER_WIDTH: f32 = 430.0;
/// The least room the title block keeps when the page's buttons over the list column take theirs.
pub const TITLE_MIN: f32 = 110.0;
/// What the open-window button and its inset take at the right end (40 wide, 4 from the edge, 8 of space).
const TRAILING_RESERVE: f32 = 52.0;
/// The room the page's search field takes at the right end.
const SEARCH_RESERVE: f32 = 228.0;
/// Where the title starts with the sidebar open: 20 past its edge (shell-S52).
const TITLE_LEFT: f32 = 19.0;

/// What the engine picker's label says: the engine's name, its dot and, when it does not run, its state in words. `None` when this
/// connection has no picker: a host, a cluster, a computer with no Colima machine, or no engine chosen.
pub fn engine_words(shell: &Shell) -> Option<(String, Tone, Option<String>)> {
    let s = &shell.root.shell;
    if s.current_conn() != desk_state::shell::ConnId::Computer || shell.no_target() {
        return None;
    }
    let has_machine = s
        .computer_engines()
        .any(|t| matches!(t.connection.kind, desk_model::TargetKind::Colima { .. }));
    let t = s.selected().filter(|_| has_machine)?;
    let note = (!t.reachability.is_reachable()).then(|| engine_state_words(t));
    Some((engine_name(t), dot_tone(t), note))
}

fn docker_tag(words: &str, theme: &castle_kit::Theme) -> gpui::Div {
    // `>_ docker`: a quiet capsule in the mono face.
    text_style(div(), TextStyle::Caption)
        .flex_none()
        .h(px(18.0))
        .px(px(6.0))
        .flex()
        .items_center()
        .rounded_full()
        .bg(theme.color(&color::FILL))
        .font_family("JetBrains Mono")
        .text_color(theme.color(&color::TEXT2))
        .child(words.to_string())
}

/// The page's count line cut at its `·` separators from the end until `fits` says it does; the first part always stays.
pub(crate) fn fit_count(words: &str, fits: impl Fn(&str) -> bool) -> String {
    let mut parts: Vec<&str> = words.split(" · ").collect();
    while parts.len() > 1 && !fits(&parts.join(" · ")) {
        parts.pop();
    }
    parts.join(" · ")
}

pub fn render(shell: &Shell, window: &mut Window, cx: &mut Context<Shell>) -> AnyElement {
    let theme = cx.theme();
    let page = shell.page();
    let open = shell.root.shell.sidebar_open;
    let title_left = if open {
        TITLE_LEFT
    } else {
        // The round toggle, then the compact switcher, then the title.
        sidebar::toggle_left()
            + metrics::size::TOOLBAR_ROUND
            + 8.0
            + super::head::compact_width_of(shell, window)
            + 15.0
    };

    // The page's buttons and tabs (the Swift `pageToolbar`): the ones over the list column are right-aligned to its end, the title
    // block keeps the room they leave; the ones that start the detail column stand at 356, the tabs are centred after them, and the
    // page's own actions come last, before the open-window button. Each group fits the room it has (icons only, then a "…" menu).
    let open_now = shell.root.shell.sidebar_open;
    let content_w =
        f32::from(window.viewport_size().width) - if open_now { sidebar::WIDTH } else { 0.0 };
    // A page the chosen target cannot show is replaced by its notice: its buttons, tabs, subtitle and search go with it.
    let on_notice = shell.notice().is_some();
    let (prefix, spec) = match shell.slots.toolbar().filter(|_| !on_notice) {
        Some((p, s)) => (p.to_string(), s),
        None => (String::new(), ToolbarSpec::new()),
    };
    let has_open_window = !matches!(page_kind(shell.root.shell.page), PageKind::NoRow);
    let list_edge = actions_left() - 8.0;
    let (list_el, list_w) = if spec.list().is_empty() {
        (None, 0.0)
    } else {
        let room = (list_edge - title_left - TITLE_MIN).max(0.0);
        let (el, w) = toolbar_cluster(
            &format!("{prefix}-list"),
            &prefix,
            spec.list(),
            room,
            window,
            cx,
        );
        (Some(el), w)
    };
    let search_w =
        if (!on_notice && shell.slots.search().is_some()) || spec.search_build().is_some() {
            SEARCH_RESERVE
        } else {
            0.0
        };
    let trailing_reserve = if has_open_window {
        TRAILING_RESERVE
    } else {
        4.0
    };
    let tabs_reserve = if spec.tabs_build().is_some() {
        spec.tabs_width() + 16.0
    } else {
        0.0
    };
    let tail_icons = spec.tail().len() as f32 * 48.0;
    let (lead_el, lead_w) = if spec.lead().is_empty() {
        (None, 0.0)
    } else {
        let room =
            (content_w - actions_left() - trailing_reserve - search_w - tabs_reserve - tail_icons)
                .max(0.0);
        let (el, w) = toolbar_cluster(
            &format!("{prefix}-lead"),
            &prefix,
            spec.lead(),
            room,
            window,
            cx,
        );
        (Some(el), w)
    };
    let (tail_el, tail_w) = if spec.tail().is_empty() {
        (None, 0.0)
    } else {
        let room =
            (content_w - actions_left() - lead_w - trailing_reserve - search_w - tabs_reserve)
                .max(0.0);
        let (el, w) = toolbar_cluster(
            &format!("{prefix}-tail"),
            &prefix,
            spec.tail(),
            room,
            window,
            cx,
        );
        (Some(el), w)
    };
    let title_w = if list_w > 0.0 {
        list_edge - list_w - 8.0 - title_left
    } else {
        actions_left() - title_left - 12.0
    }
    .max(60.0);

    let mut subtitle = div()
        .w_full()
        .flex()
        .items_center()
        .gap(px(6.0))
        .h(px(16.0))
        .overflow_hidden();
    // The line is `connection · engine · docker chip · count`. The count is whole or absent, never cut; when the line has no room the
    // connection part goes first, piece by piece (the chip, then the connection's name, then the engine), so "12 images" always reads.
    let count = shell.slots.subtitle().filter(|_| !on_notice).map(|words| {
        // The block is narrow when the sidebar is folded (the compact head stands before the title): the page's line gives up its
        // trailing parts ("12 images · 3.5 GB" is "12 images") before it is cut.
        let room = title_w;
        let words = words.to_string();
        gpui::SharedString::from(fit_count(&words, |w| {
            text_width(window, w, TextStyle::Caption) + 2.0 <= room
        }))
    });
    // The line is the page's own count (ia-S41: the connection and the machine are in the head).
    if let Some(words) = count {
        subtitle = subtitle.child(
            text_style(div(), TextStyle::Caption)
                .flex_none()
                .whitespace_nowrap()
                .text_color(theme.color(&color::TEXT3))
                .child(words.clone())
                .test_id("toolbar.subtitle")
                .text(words),
        );
    }

    let show_title = shell.root.shell.page != ShellPage::Settings;
    let title = div()
        .absolute()
        .left(px(title_left))
        .top(px(2.0))
        .bottom_0()
        .w(px(title_w))
        .overflow_hidden()
        .flex()
        .flex_col()
        .justify_center()
        .gap(px(1.0))
        .child(
            // 15 semibold, as the Swift `PageToolbar` title (`.castle(.callout, .semibold)`); review finding L2.
            text_style(div(), TextStyle::CalloutSemibold)
                .whitespace_nowrap()
                .text_color(theme.color(&color::TEXT))
                .child(page.title())
                .test_id("toolbar.title")
                .text(page.title()),
        )
        .child(subtitle);

    let mut row = div()
        .relative()
        .h(px(HEIGHT))
        .flex_none()
        .w_full()
        .bg(theme.color(&color::PAGE))
        // Settings draws its own title: the shell's band keeps the toggle and no line under it (Swift `ownsToolbar`).
        .when(shell.root.shell.page != ShellPage::Settings, |d| {
            d.border_b(px(metrics::size::HAIRLINE))
                .border_color(theme.color(&color::SEP))
        });
    if !open {
        row = row.child(
            div()
                .absolute()
                .left(px(sidebar::toggle_left()))
                .top_0()
                .bottom_0()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(sidebar::toggle_button(shell, window, cx))
                .child(super::head::head(shell, true, window, cx)),
        );
    }
    if show_title {
        row = row.child(title);
    }
    if let Some(list) = list_el {
        row = row.child(
            div()
                .absolute()
                .right(px(content_w - list_edge))
                .top_0()
                .bottom_0()
                .flex()
                .items_center()
                .child(list)
                .test_id("toolbar.list"),
        );
    }
    if let Some(lead) = lead_el {
        row = row.child(
            div()
                .absolute()
                .left(px(actions_left()))
                .top_0()
                .bottom_0()
                .flex()
                .items_center()
                .child(lead)
                .test_id("toolbar.actions"),
        );
    }
    if let Some(tabs) = spec.tabs_build() {
        let left = actions_left() + lead_w + if lead_w > 0.0 { 8.0 } else { 0.0 };
        let right = trailing_reserve + search_w + tail_w + if tail_w > 0.0 { 8.0 } else { 0.0 };
        row = row.child(
            div()
                .absolute()
                .left(px(left))
                .right(px(right))
                .top_0()
                .bottom_0()
                .flex()
                .items_center()
                .overflow_hidden()
                // Auto margins centre the tabs while there is room and let them run to the right when there is not.
                .child(div().mx_auto().flex().min_w_0().child(tabs(window, cx)))
                .test_id("toolbar.tabs"),
        );
    }
    if let Some(actions) = shell.slots.actions().filter(|_| !on_notice) {
        row = row.child(
            div()
                .absolute()
                .left(px(actions_left()))
                .top_0()
                .bottom_0()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(actions)
                .test_id("toolbar.actions"),
        );
    }
    let mut trailing = div()
        .absolute()
        .right(px(4.0))
        .top_0()
        .bottom_0()
        .flex()
        .items_center()
        .gap(px(8.0));
    if let Some(search) = shell.slots.search().filter(|_| !on_notice) {
        trailing = trailing.child(
            div()
                .flex()
                .items_center()
                .child(search)
                .test_id("toolbar.search"),
        );
    }
    if let Some(build) = spec.search_build() {
        trailing = trailing.child(
            div()
                .flex()
                .items_center()
                .w(px(castle_kit::toolbar::SEARCH_WIDTH))
                .child(build(window, cx))
                .test_id(format!("{prefix}-search")),
        );
    }
    if let Some(tail) = tail_el {
        trailing = trailing.child(
            div()
                .flex()
                .items_center()
                .child(tail)
                .test_id("toolbar.tail"),
        );
    }
    if has_open_window {
        trailing = trailing.child(open_window_button(shell, window, cx));
    }
    row = row.child(trailing);
    row.test_id("toolbar").into_any_element()
}

/// Whether a page draws the target label and the Open in New Window button: About and Settings show only the toggle (EV2-12).
enum PageKind {
    Follows,
    NoRow,
}

fn page_kind(page: ShellPage) -> PageKind {
    match page {
        ShellPage::About | ShellPage::Settings | ShellPage::FirstRun => PageKind::NoRow,
        _ => PageKind::Follows,
    }
}

/// Open in New Window: the round button at the right end (Ctrl+I); off while no target is chosen.
fn open_window_button(shell: &Shell, window: &mut Window, cx: &mut Context<Shell>) -> AnyElement {
    let theme = cx.theme();
    let can = shell.root.shell.target_id().is_some();
    toolbar_icon_button(
        "toolbar-open-window",
        // Swift's `macwindow.badge.plus`; the part before the colon is the Lucide drawing.
        "arrow-up-right:macwindow.badge.plus",
        castle_kit::Tip::new("Open in New Window").chord(super::keys::chord_text(
            &castle_kit::key_chord::KeyChord::cmd("i"),
        )),
        false,
        1.0,
        &theme,
        window,
        cx,
    )
    .when(!can, |d| d.opacity(0.45))
    .on_click(cx.listener(move |s, _, _, cx| {
        if can {
            s.act(ShellAction::OpenInNewWindowTapped, cx)
        }
    }))
    .test_id("toolbar.open-window")
    .enabled(can)
    .text("Open in New Window")
    .into_any_element()
}

#[allow(clippy::too_many_arguments)] // the row, its press, and the window and context a focus ring needs
fn menu_row(
    id: String,
    left: AnyElement,
    title: String,
    tag: Option<AnyElement>,
    words: Option<String>,
    checked: bool,
    use_slot: Option<AnyElement>,
    on_press: impl Fn(&mut Shell, &mut Context<Shell>) + Clone + 'static,
    window: &mut Window,
    cx: &mut Context<Shell>,
) -> AnyElement {
    let theme = cx.theme();
    let has_use = use_slot.is_some();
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
                .w(px(10.0))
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
        .when_some(tag, |d, t| d.child(t))
        .when_some(words.clone(), |d, w| {
            d.child(
                text_style(div(), TextStyle::Caption)
                    .flex_none()
                    .w(px(58.0))
                    .flex()
                    .justify_end()
                    .text_color(theme.color(&color::TEXT3))
                    .child(w),
            )
        })
        .child(div().w(px(14.0)).flex_none().when(checked, |d| {
            // MachineRow's `checkmark`: caption semibold in the accent.
            d.child(
                icon("check", 14.0, theme.color(&color::ACCENT))
                    .point(11.0)
                    .weight(Weight::Semibold),
            )
        }))
        .when(has_use, |d| {
            d.child(div().w(px(92.0)).flex_none().children(use_slot))
        })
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

/// A plain footer row of the picker: an icon and a label (`New Machine…`).
fn footer_row(
    id: &str,
    glyph: &'static str,
    title: &str,
    on_press: impl Fn(&mut Shell, &mut Context<Shell>) + Clone + 'static,
    window: &mut Window,
    cx: &mut Context<Shell>,
) -> AnyElement {
    let theme = cx.theme();
    menu_row(
        id.to_string(),
        // `IconLabel` (PickerRow): the body size, medium.
        icon(glyph, 14.0, theme.color(&color::TEXT2))
            .point(13.0)
            .weight(Weight::Medium)
            .into_any_element(),
        title.to_string(),
        None,
        None,
        false,
        None,
        on_press,
        window,
        cx,
    )
}

/// The open picker under the label, with a transparent layer behind it that closes it on a press anywhere else.
pub fn menu(shell: &Shell, window: &mut Window, cx: &mut Context<Shell>) -> Option<AnyElement> {
    let picker_open = shell.root.shell.chip_open();
    let docker_open = shell.root.shell.docker_popover.is_presented();
    if !picker_open && !docker_open {
        // The keyboard goes back to the chip it left when the panel opened.
        castle_kit::sheet_host::modal_closed("shell-chip-panel", window, cx);
        return None;
    }
    // The picker's list hangs under the picker in the head (ia-S41), in the window's own coordinates: under the head's second line
    // with the sidebar open, under the compact head in the toolbar while it is folded.
    let mac = castle_kit::key_chord::Platform::current().is_mac();
    let open = shell.root.shell.sidebar_open;
    let (left, top) = if picker_open {
        if open {
            if mac {
                (12.0 + 4.0 + 26.0 + 6.0 - 6.0, sidebar::BAND + 8.0 + 40.0)
            } else {
                (10.0 + 4.0 + 26.0 + 6.0 - 6.0, HEIGHT - 6.0)
            }
        } else {
            let head_left = sidebar::toggle_left() + metrics::size::TOOLBAR_ROUND + 8.0;
            // The picker is the end of the compact head.
            let picker = super::head::picker_width(shell, window).unwrap_or(0.0);
            (
                head_left + super::head::compact_width_of(shell, window) - picker - 8.0,
                HEIGHT - 6.0,
            )
        }
    } else {
        let content = if open { sidebar::WIDTH } else { 0.0 };
        (content + TITLE_LEFT + 70.0, HEIGHT - 4.0)
    };
    let panel = if picker_open {
        picker_panel(shell, window, cx)
    } else {
        docker_panel(shell, window, cx)
    };
    let panel = div().absolute().top(px(top)).left(px(left)).child(panel);
    let dismiss = if picker_open {
        ShellAction::Picker(PresentationAction::Dismiss)
    } else {
        ShellAction::DockerPopover(PresentationAction::Dismiss)
    };
    let scrim = div().absolute().inset_0().id("shell-chip-scrim");
    // The panel is keyboard-modal: the keyboard goes into it, Up and Down walk its rows, Tab stays in it, Escape closes it.
    let scrim = castle_kit::sheet_host::modal_keys(scrim, "shell-chip-panel", true, window, cx);
    Some(
        scrim
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(move |s, _, _, cx| s.act(dismiss.clone(), cx)),
            )
            .child(panel)
            .into_any_element(),
    )
}

fn picker_panel(shell: &Shell, window: &mut Window, cx: &mut Context<Shell>) -> AnyElement {
    let theme = cx.theme();
    let state = shell.root.shell.clone();
    let mut body = div().w(px(PICKER_WIDTH)).floating_panel(&theme).child(
        text_style(div(), TextStyle::CaptionSemibold)
            .px(px(8.0))
            .pt(px(8.0))
            .pb(px(4.0))
            .text_color(theme.color(&color::TEXT2))
            .child("Machines"),
    );
    // The rows choose what the window shows (ia-S42). Which machine the docker command uses is apart and quieter (ia-S43): a mark on
    // that machine, and a small "Use for docker commands" at the end of a running machine docker does not use, in one slot for every row.
    let docker_known = !matches!(state.docker, desk_state::shell::DockerTarget::Unknown);
    let offers_use = docker_known
        && state.computer_engines().any(|t| {
            matches!(t.connection.kind, desk_model::TargetKind::Colima { .. })
                && t.reachability.is_reachable()
                && !machine_uses_docker(&state, &t.connection.kind)
        });
    // Only this connection's Colima machines (ia-S42): Docker Desktop and OrbStack have windows of their own.
    let rows: Vec<_> = state
        .computer_engines()
        .filter(|t| matches!(t.connection.kind, desk_model::TargetKind::Colima { .. }))
        .map(|t| {
            let machine = matches!(t.connection.kind, desk_model::TargetKind::Colima { .. });
            (
                t.connection.id(),
                engine_name(t),
                dot_tone(t),
                engine_state_words(t),
                machine_uses_docker(&state, &t.connection.kind)
                    || (!machine && state.docker.engine() == Some(engine_name(t).as_str())),
                t.reachability.is_reachable() && machine,
            )
        })
        .collect();
    for (target, name, tone, words, docker, running) in rows {
        let checked = state.target_id().as_ref() == Some(&target);
        let slug_ = slug(&name);
        let id = format!("toolbar.engine.{slug_}");
        let tag = docker.then(|| {
            docker_tag(">_ docker CLI", &theme)
                .test_id(format!("{id}.docker"))
                .text("docker CLI")
                .into_any_element()
        });
        let use_slot = (offers_use && running && !docker && state.creating.is_none()).then(|| {
            let machine = name.clone();
            use_for_docker_link(
                format!("toolbar.engine.use.{slug_}"),
                move |s, cx| {
                    s.act(
                        ShellAction::Picker(PresentationAction::Presented(
                            PickerAction::UseForDockerTapped(machine.clone()),
                        )),
                        cx,
                    )
                },
                cx,
            )
        });
        let use_slot = if offers_use && use_slot.is_none() {
            Some(div().into_any_element())
        } else {
            use_slot
        };
        body = body.child(menu_row(
            id,
            status_dot(tone, 8.0, &theme).into_any_element(),
            name,
            tag,
            Some(words),
            checked,
            use_slot,
            move |s, cx| {
                s.act(
                    ShellAction::Picker(PresentationAction::Presented(PickerAction::Picked(
                        target.clone(),
                    ))),
                    cx,
                )
            },
            window,
            cx,
        ));
    }
    let manage_chord = super::keys::page_chord(ShellPage::Machines).map(|c| c.text());
    let _ = manage_chord;
    body = body
        .child(
            div()
                .h(px(1.0))
                .mx(px(4.0))
                .my(px(6.0))
                .bg(theme.color(&color::SEP)),
        )
        .child(footer_row(
            "toolbar.engine.new-machine",
            "plus",
            "New Machine…",
            |s, cx| {
                s.act(
                    ShellAction::Picker(PresentationAction::Presented(
                        PickerAction::NewMachineTapped,
                    )),
                    cx,
                )
            },
            window,
            cx,
        ))
        .child(footer_row(
            "toolbar.engine.manage",
            "server",
            "Manage Machines…",
            |s, cx| {
                s.act(
                    ShellAction::Picker(PresentationAction::Presented(PickerAction::ManageTapped)),
                    cx,
                )
            },
            window,
            cx,
        ));
    body.test_id("toolbar.engine.menu")
        .text("Machines")
        .into_any_element()
}

fn machine_uses_docker(
    state: &desk_state::shell::ShellState,
    kind: &desk_model::TargetKind,
) -> bool {
    match (kind, &state.docker) {
        (
            desk_model::TargetKind::Colima { profile },
            desk_state::shell::DockerTarget::Colima(n),
        ) => profile == n,
        _ => false,
    }
}

/// `Use for docker commands`: the accent text at the end of a row.
fn use_for_docker_link(
    id: String,
    on_press: impl Fn(&mut Shell, &mut Context<Shell>) + 'static,
    cx: &mut Context<Shell>,
) -> AnyElement {
    let theme = cx.theme();
    let on_press = std::rc::Rc::new(on_press);
    text_style(div(), TextStyle::Caption)
        .id(ElementId::from(SharedString::from(id.clone())))
        .whitespace_nowrap()
        .text_color(theme.color(&color::TEXT3))
        .hover(|d| d.text_color(theme.color(&color::LINK)))
        .cursor_pointer()
        .child("Use for docker commands")
        .on_click(cx.listener(move |s, _, _, cx| {
            on_press(s, cx);
            cx.stop_propagation();
        }))
        .test_id(id)
        .text("Use for docker commands")
        .into_any_element()
}

fn docker_panel(shell: &Shell, window: &mut Window, cx: &mut Context<Shell>) -> AnyElement {
    let theme = cx.theme();
    let state = &shell.root.shell;
    let sentence = state.docker_sentence().unwrap_or_default();
    let picked = state.picked_machine().unwrap_or_default().to_string();
    let waiting = matches!(state.docker_chip(), DockerChip::Waiting(_));
    let (label, action, id, can) = if waiting {
        (
            format!("Start {picked}"),
            DockerPopoverAction::StartTapped(picked.clone()),
            "toolbar.docker.start",
            true,
        )
    } else {
        (
            format!("Use {picked} for docker commands"),
            DockerPopoverAction::UseTapped(picked.clone()),
            "toolbar.docker.use",
            state.picked_can_serve_docker(),
        )
    };
    let button = Button::new(ElementId::from(id), ButtonRole::Primary)
        .size(ButtonSize::Small)
        .label(label.clone())
        .disabled(!can)
        .on_click(cx.listener(move |s, _, _, cx| {
            s.act(
                ShellAction::DockerPopover(PresentationAction::Presented(action.clone())),
                cx,
            )
        }))
        .build(window, cx)
        .test_id(id)
        .text(label);
    div()
        .w(px(300.0))
        .floating_panel(&theme)
        .p(px(16.0))
        .gap(px(12.0))
        .child(
            text_style(div(), TextStyle::Body)
                .text_color(theme.color(&color::TEXT))
                .child(sentence.clone())
                .test_id("toolbar.docker.sentence")
                .text(sentence),
        )
        .child(div().flex().child(button))
        .test_id("toolbar.docker.menu")
        .into_any_element()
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

#[cfg(test)]
mod tests {
    use super::fit_count;

    /// The folded sidebar leaves little room: "12 images · 3.5 GB" gives up its size before it is cut, and a short line stays whole.
    #[test]
    fn case_mac_07_the_pages_count_gives_up_trailing_parts_before_it_is_cut() {
        let width = |w: &str| w.chars().count() as f32;
        assert_eq!(
            fit_count("12 images · 3.5 GB", |w| width(w) <= 20.0),
            "12 images · 3.5 GB"
        );
        assert_eq!(
            fit_count("12 images · 3.5 GB", |w| width(w) <= 12.0),
            "12 images"
        );
        assert_eq!(fit_count("12 images", |w| width(w) <= 3.0), "12 images");
    }
}
