// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The toolbar row (shell-S68) and the engine picker with its popovers (shell-S62, S41, S53), laid out as the Swift app's.
//!
//! Row (52 high, the page's own background, a hairline under it): the title and under it one line, `connection · engine picker ·
//! docker chip · the page's subtitle`; the page's round buttons at 356 from the content's left; the page's search field and the round
//! Open in New Window button at the right end. While the sidebar is folded the compact connection switcher follows the round toggle.
//! Ids: `toolbar`, `toolbar.title`, `toolbar.connection` (the connection's name in the subtitle), `toolbar.engine` (the picker's label on
//! this computer; its text is the machine's name), `toolbar.subtitle`, `toolbar.actions`, `toolbar.search`, `toolbar.open-window`,
//! `toolbar.docker` (the docker chip: its text is what it says), `toolbar.docker.menu`, `toolbar.docker.use`, `toolbar.docker.start`,
//! `toolbar.engine.menu`, `toolbar.engine.<slug>` (a row of the picker), `toolbar.engine.use.<slug>`, `toolbar.engine.new-machine`,
//! `toolbar.engine.manage`.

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
    reachability_words, DockerChip, DockerPopoverAction, PickerAction, ShellAction, ShellPage,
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
/// The picker's width (the Swift popover, x 190 to 568).
pub const PICKER_WIDTH: f32 = 380.0;
/// The least room the title block keeps when the page's buttons over the list column take theirs.
const TITLE_MIN: f32 = 110.0;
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
    if s.current_conn() != desk_state::shell::ConnId::Computer {
        return None;
    }
    let has_machine = s
        .computer_engines()
        .any(|t| matches!(t.connection.kind, desk_model::TargetKind::Colima { .. }));
    let t = s.selected().filter(|_| has_machine)?;
    let note = (!t.reachability.is_reachable()).then(|| reachability_words(t));
    Some((t.connection.name.clone(), dot_tone(t), note))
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

fn docker_chip_view(
    shell: &Shell,
    window: &mut Window,
    cx: &mut Context<Shell>,
) -> Option<(AnyElement, f32)> {
    let theme = cx.theme();
    let chip = shell.root.shell.docker_chip();
    let (words, dot, same) = match &chip {
        DockerChip::Hidden => return None,
        DockerChip::Same(_) => ("docker".to_string(), false, true),
        DockerChip::Differs { words, other_app } => (
            if *other_app {
                "not Colima".to_string()
            } else {
                words.clone()
            },
            true,
            false,
        ),
        DockerChip::Waiting(_) => ("waiting".to_string(), true, false),
    };
    if same {
        // Same machine: the tag only says it (its own element, the tooltip whose).
        let width = text_width(window, ">_ docker", TextStyle::Caption) + 18.0;
        return Some((
            docker_tag(">_ docker", &theme)
                .test_id("toolbar.docker")
                .text(format!("docker commands use {}", chip_machine(&chip)))
                .into_any_element(),
            width,
        ));
    }
    let id = "toolbar-docker";
    let el = div()
        .id(ElementId::from(id))
        .relative()
        .flex_none()
        .h(px(18.0))
        .px(px(6.0))
        .flex()
        .items_center()
        .gap(px(4.0))
        .rounded_full()
        .cursor_pointer()
        .bg(theme.color(&color::FILL))
        .hover(|d| d.bg(theme.color(&color::HOVER)))
        .when(dot, |d| d.child(status_dot(Tone::Orange, 6.0, &theme)))
        .child(
            text_style(div(), TextStyle::CaptionSemibold)
                .font_family("JetBrains Mono")
                .text_color(theme.color(&color::TEXT2))
                .child(">_"),
        )
        .child(
            text_style(div(), TextStyle::Caption)
                .font_weight(FontWeight::MEDIUM)
                .whitespace_nowrap()
                .text_color(theme.color(&color::TEXT2))
                .child(words.clone()),
        )
        .on_click(cx.listener(|s, _, _, cx| s.act(ShellAction::DockerChipTapped, cx)));
    let el = with_focus_ring(el, id, 9.0, false, false, &theme, window, cx);
    let el = act_on_enter(
        el,
        cx.listener(|s, _, _, cx| s.act(ShellAction::DockerChipTapped, cx)),
    );
    let width = text_width(window, &format!(">_ {words}"), TextStyle::Caption)
        + 18.0
        + if dot { 10.0 } else { 0.0 };
    Some((
        el.test_id("toolbar.docker")
            .text(format!(">_ {words}"))
            .into_any_element(),
        width,
    ))
}

fn chip_machine(chip: &DockerChip) -> String {
    match chip {
        DockerChip::Same(n) | DockerChip::Waiting(n) => n.clone(),
        DockerChip::Differs { words, .. } => words.clone(),
        DockerChip::Hidden => String::new(),
    }
}

/// The engine picker's label in the subtitle: `name ⌄`.
fn picker_label(shell: &Shell, window: &mut Window, cx: &mut Context<Shell>) -> Option<AnyElement> {
    let theme = cx.theme();
    let (name, tone, note) = engine_words(shell)?;
    let id = "toolbar-engine";
    let open = shell.root.shell.chip_open();
    let el = div()
        .id(ElementId::from(id))
        .relative()
        // The label keeps up to 120 points and is cut with an ellipsis after that; the docker chip is never cut (it goes whole when the
        // line has no room for it, `chip_fits`) and the page's count gives way last, with an ellipsis (EV2-03).
        .flex_shrink(1.0)
        .max_w(px(120.0))
        .min_w_0()
        .h(px(16.0))
        .flex()
        .items_center()
        .gap(px(3.0))
        .rounded(px(4.0))
        .cursor_pointer()
        .when(open, |d| d.bg(theme.color(&color::FILL)))
        .hover(|d| d.bg(theme.color(&color::FILL)))
        .when(note.is_some() && tone != Tone::Gray, |d| {
            d.child(status_dot(tone, 6.0, &theme))
        })
        .child(
            text_style(div(), TextStyle::Caption)
                .font_weight(FontWeight::MEDIUM)
                .whitespace_nowrap()
                .min_w_0()
                .truncate()
                .text_color(theme.color(&color::TEXT2))
                .child(name.clone()),
        )
        .child(
            // `compactLabel`'s chevron: 8 bold in text3.
            icon(
                "chevron-down",
                metrics::icon::CHEVRON,
                theme.color(&color::TEXT3),
            )
            .point(8.0)
            .weight(Weight::Bold),
        )
        .on_click(cx.listener(|s, _, _, cx| s.act(ShellAction::PickerTapped, cx)));
    let el = with_focus_ring(el, id, 4.0, false, false, &theme, window, cx);
    let el = act_on_enter(
        el,
        cx.listener(|s, _, _, cx| s.act(ShellAction::PickerTapped, cx)),
    );
    let text = match &note {
        Some(n) => format!("{name} · {n}"),
        None => name,
    };
    Some(el.test_id("toolbar.engine").text(text).into_any_element())
}

/// The page's count line cut at its `·` separators from the end until `fits` says it does; the first part always stays.
pub(crate) fn fit_count(words: &str, fits: impl Fn(&str) -> bool) -> String {
    let mut parts: Vec<&str> = words.split(" · ").collect();
    while parts.len() > 1 && !fits(&parts.join(" · ")) {
        parts.pop();
    }
    parts.join(" · ")
}

/// Which pieces of the subtitle line fit in `room`: the connection's name, the engine label and the docker chip (each `None` when the
/// line has none), with the page's count (`count_w`, never cut) and the separator between two pieces. The connection part goes first:
/// the chip, then the connection's name, then the engine label (the Swift line is the label, the chip and the count); the count stays.
pub(crate) fn subtitle_parts(
    room: f32,
    count_w: f32,
    sep_w: f32,
    name: Option<f32>,
    label: Option<f32>,
    chip: Option<f32>,
) -> (bool, bool, bool) {
    let width = |n: bool, l: bool, c: bool| {
        let mut parts = 0;
        let mut w = 0.0;
        for (on, v) in [(n, name), (l, label), (c, chip)] {
            if let (true, Some(v)) = (on, v) {
                parts += 1;
                w += v;
            }
        }
        if count_w > 0.0 {
            parts += 1;
            w += count_w;
        }
        w + sep_w * (parts.max(1) - 1) as f32 + if c && chip.is_some() { 6.0 } else { 0.0 }
    };
    let have = (name.is_some(), label.is_some(), chip.is_some());
    for (n, l, c) in [
        (have.0, have.1, have.2),
        (have.0, have.1, false),
        (false, have.1, false),
        (false, false, false),
    ] {
        if width(n, l, c) <= room {
            return (n, l, c);
        }
    }
    // Not even the count fits whole with nothing else: the connection part is gone anyway.
    (false, false, false)
}

pub fn render(shell: &Shell, window: &mut Window, cx: &mut Context<Shell>) -> AnyElement {
    let theme = cx.theme();
    let page = shell.page();
    let open = shell.root.shell.sidebar_open;
    let follows_target = shows_picker(shell.root.shell.page) && !shell.no_target();
    let title_left = if open {
        TITLE_LEFT
    } else {
        // The round toggle, then the compact switcher, then the title.
        sidebar::toggle_left()
            + metrics::size::TOOLBAR_ROUND
            + 8.0
            + super::switcher::compact_width()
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
    let raw_count = shell.slots.subtitle().filter(|_| !on_notice);
    let name = shell.root.shell.current_row().name;
    let picker = if follows_target {
        picker_label(shell, window, cx)
    } else {
        None
    };
    let chip = if follows_target && picker.is_some() {
        docker_chip_view(shell, window, cx)
    } else {
        None
    };
    let sep_w = text_width(window, "·", TextStyle::Caption) + 12.0;
    let name_w = if follows_target {
        text_width(window, &name, TextStyle::Caption) + 2.0
    } else {
        0.0
    };
    let label_w = engine_words(shell)
        .filter(|_| picker.is_some())
        .map(|(n, _, note)| {
            let shown = match note {
                Some(note) => format!("{n} · {note}"),
                None => n,
            };
            (text_width(window, &shown, TextStyle::Caption) + 30.0).min(120.0)
        })
        .unwrap_or(0.0);
    // The page's count gives up its trailing parts ("0 running · 8 stopped" is "0 running") before the connection part does, so a page
    // with a longer count does not lose "This Mac ·" that its neighbours keep (fr2): the count is fitted to the room that is left after
    // the connection's name and the engine label; only when its first part does not fit even then, to the whole room.
    let count = raw_count.map(|words| {
        let words = words.to_string();
        let kept = if picker.is_some() && follows_target {
            title_w - name_w - label_w - 2.0 * sep_w
        } else {
            0.0
        };
        let first = words.split(" · ").next().unwrap_or(&words).to_string();
        let first_fits = text_width(window, &first, TextStyle::Caption) + 2.0 <= kept;
        let room = if kept > 0.0 && first_fits {
            kept
        } else {
            title_w
        };
        gpui::SharedString::from(fit_count(&words, |w| {
            text_width(window, w, TextStyle::Caption) + 2.0 <= room
        }))
    });
    let count_w = count
        .as_ref()
        .map(|w| text_width(window, w, TextStyle::Caption) + 2.0)
        .unwrap_or(0.0);
    let chip_w = chip.as_ref().map(|(_, w)| *w).unwrap_or(0.0);
    let (show_name, show_picker, show_chip) = subtitle_parts(
        title_w,
        count_w,
        sep_w,
        follows_target.then_some(name_w),
        picker.is_some().then_some(label_w),
        chip.is_some().then_some(chip_w),
    );
    let mut first = true;
    let dot = |subtitle: gpui::Div, first: &mut bool| {
        let subtitle = if *first {
            subtitle
        } else {
            subtitle.child(
                text_style(div(), TextStyle::Caption)
                    .flex_none()
                    .text_color(theme.color(&color::TEXT3))
                    .child("·"),
            )
        };
        *first = false;
        subtitle
    };
    if show_name {
        subtitle = dot(subtitle, &mut first).child(
            text_style(div(), TextStyle::Caption)
                .flex_shrink(1.0)
                .min_w_0()
                .truncate()
                .text_color(theme.color(&color::TEXT3))
                .child(name.clone())
                .test_id("toolbar.connection")
                .text(name.clone()),
        );
    }
    if let (true, Some(label)) = (show_picker, picker) {
        subtitle = dot(subtitle, &mut first).child(label);
        if let (true, Some((chip, _))) = (show_chip, chip) {
            subtitle = subtitle.child(chip);
        }
    }
    if let Some(words) = count {
        subtitle = dot(subtitle, &mut first).child(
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
                .child(super::switcher::button(shell, true, window, cx)),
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

fn shows_picker(page: ShellPage) -> bool {
    matches!(page_kind(page), PageKind::Follows)
}

/// Open in New Window: the round button at the right end (Ctrl+I); off while no target is chosen.
fn open_window_button(shell: &Shell, window: &mut Window, cx: &mut Context<Shell>) -> AnyElement {
    let theme = cx.theme();
    let can = shell.root.shell.target_id().is_some();
    toolbar_icon_button(
        "toolbar-open-window",
        // Swift's `macwindow.badge.plus`; the part before the colon is the Lucide drawing.
        "arrow-up-right:macwindow.badge.plus",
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
    // The panel hangs under the engine label, which follows the connection's name in the subtitle.
    let name = shell.root.shell.current_row().name;
    let name_w = text_width(window, &name, TextStyle::Caption).min(120.0) + 12.0;
    let title_left = if shell.root.shell.sidebar_open {
        TITLE_LEFT
    } else {
        sidebar::toggle_left()
            + metrics::size::TOOLBAR_ROUND
            + 8.0
            + super::switcher::compact_width()
            + 15.0
    };
    let left = title_left + name_w - 4.0;
    let panel = if picker_open {
        picker_panel(shell, window, cx)
    } else {
        docker_panel(shell, window, cx)
    };
    let left = if picker_open { left } else { left + 70.0 };
    let panel = div().absolute().top(px(-4.0)).left(px(left)).child(panel);
    let dismiss = if picker_open {
        ShellAction::Picker(PresentationAction::Dismiss)
    } else {
        ShellAction::DockerPopover(PresentationAction::Dismiss)
    };
    let scrim = div()
        .absolute()
        .top(px(HEIGHT))
        .left_0()
        .right_0()
        .bottom_0()
        .id("shell-chip-scrim");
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
            .child("Docker commands go to"),
    );
    // A running machine docker does not use offers "Use for docker", in one slot for every row when any row does.
    let docker_known = !matches!(state.docker, desk_state::shell::DockerTarget::Unknown);
    let offers_use = docker_known
        && state.computer_engines().any(|t| {
            matches!(t.connection.kind, desk_model::TargetKind::Colima { .. })
                && t.reachability.is_reachable()
                && !machine_uses_docker(&state, &t.connection.kind)
        });
    let rows: Vec<_> = state
        .computer_engines()
        .map(|t| {
            let machine = matches!(t.connection.kind, desk_model::TargetKind::Colima { .. });
            (
                t.connection.id(),
                t.connection.name.clone(),
                dot_tone(t),
                if machine {
                    reachability_words(t)
                } else {
                    "Not Colima".to_string()
                },
                machine_uses_docker(&state, &t.connection.kind),
                t.reachability.is_reachable() && machine,
            )
        })
        .collect();
    for (target, name, tone, words, docker, running) in rows {
        let checked = state.target_id().as_ref() == Some(&target);
        let slug_ = slug(&name);
        let id = format!("toolbar.engine.{slug_}");
        let tag = docker.then(|| docker_tag(">_ docker", &theme).into_any_element());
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
    // Docker goes to another app: its own row with [Use <machine>].
    if state.docker == desk_state::shell::DockerTarget::Other {
        if let Some(picked) = state.picked_machine().map(str::to_string) {
            let can = state.picked_can_serve_docker();
            body = body.child(
                div()
                    .h(px(32.0))
                    .px(px(8.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(docker_tag(">_", &theme))
                    .child(
                        text_style(div(), TextStyle::Body)
                            .flex_1()
                            .text_color(theme.color(&color::TEXT))
                            .child("Not Colima"),
                    )
                    .child(
                        Button::new("toolbar-engine-use-other", ButtonRole::Secondary)
                            .size(ButtonSize::Small)
                            .label("Use")
                            .disabled(!can)
                            .on_click(cx.listener(move |s, _, _, cx| {
                                s.act(
                                    ShellAction::Picker(PresentationAction::Presented(
                                        PickerAction::UseForDockerTapped(picked.clone()),
                                    )),
                                    cx,
                                )
                            }))
                            .build(window, cx)
                            .test_id("toolbar.engine.use")
                            .text("Use"),
                    ),
            );
        }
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
    body.test_id("toolbar.engine.menu").into_any_element()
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

/// `Use for docker`: the accent text at the end of a row.
fn use_for_docker_link(
    id: String,
    on_press: impl Fn(&mut Shell, &mut Context<Shell>) + 'static,
    cx: &mut Context<Shell>,
) -> AnyElement {
    let theme = cx.theme();
    let on_press = std::rc::Rc::new(on_press);
    text_style(div(), TextStyle::BodyMedium)
        .id(ElementId::from(SharedString::from(id.clone())))
        .whitespace_nowrap()
        .text_color(theme.color(&color::LINK))
        .cursor_pointer()
        .child("Use for docker")
        .on_click(cx.listener(move |s, _, _, cx| {
            on_press(s, cx);
            cx.stop_propagation();
        }))
        .test_id(id)
        .text("Use for docker")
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
    use super::{fit_count, subtitle_parts};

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

    /// The Images subtitle on the Mac with the 268 sidebar ("This Mac · default ⌄ · >_ docker · 12 images"): the line gives up the
    /// connection part, piece by piece, and keeps the count whole.
    #[test]
    fn case_mac_06_the_subtitle_drops_the_connection_part_first_and_keeps_the_count() {
        let all = |room| subtitle_parts(room, 60.0, 12.0, Some(52.0), Some(70.0), Some(60.0));
        assert_eq!(all(400.0), (true, true, true));
        // Without room for the chip: the chip goes, the name and engine stay.
        assert_eq!(all(210.0), (true, true, false));
        // Then the name: the engine label and the count stay (the Swift line).
        assert_eq!(all(150.0), (false, true, false));
        // Then the engine label: only the count is left, whole.
        assert_eq!(all(100.0), (false, false, false));
        // A host (no engine label, no chip): the name goes before the count is cut.
        assert_eq!(
            subtitle_parts(100.0, 60.0, 12.0, Some(52.0), None, None),
            (false, false, false)
        );
        assert_eq!(
            subtitle_parts(130.0, 60.0, 12.0, Some(52.0), None, None),
            (true, false, false)
        );
    }
}
