// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The toolbar row (shell-S68) and the target picker with its popovers (shell-S62, S63, S41, S53), laid out as the Swift app's.
//!
//! Row (52 high, the page's own background, a hairline under it): the title and under it one line, `target ▾ · docker chip · the page's
//! subtitle`; the page's round buttons at 356 from the content's left; the page's search field and the round Open in New Window button
//! at the right end. Ids: `toolbar`, `toolbar.title`, `toolbar.target` (the picker's label; its text is the target's name),
//! `toolbar.subtitle`, `toolbar.actions`, `toolbar.search`, `toolbar.open-window`, `toolbar.docker` (the docker chip: its text is what it
//! says), `toolbar.docker.menu`, `toolbar.docker.use`, `toolbar.docker.start`, `toolbar.target.menu`, `toolbar.target.<slug>` (a row of
//! the picker), `toolbar.target.use.<slug>`, `toolbar.target.retry`, `toolbar.target.new-machine`, `toolbar.target.manage`.

use super::{act_on_enter, dot_tone, sidebar, slug, Shell};
use castle_kit::text_fit::text_width;
use castle_kit::toolbar::{toolbar_cluster, ToolbarSpec};
use castle_kit::{
    icon, status_dot, test_id::TestIdExt as _, text_style, toolbar_icon_button, with_focus_ring,
    Button, ButtonRole, ButtonSize, ThemeExt as _, Tone,
};
use castle_tokens::{color, metrics, TextStyle};
use desk_state::shell::{
    reachability_words, DockerChip, DockerPopoverAction, PickerAction, ShellAction, ShellPage,
    TargetGroup, TargetsLoad,
};
use desk_state::PresentationAction;
use gpui::{div, prelude::*, px, AnyElement, Context, ElementId, FontWeight, SharedString, Window};

const PANEL_RADIUS: f32 = 18.0;
const ROW_RADIUS: f32 = metrics::RADIUS_CONTROL;
pub const HEIGHT: f32 = sidebar::BAND;
/// Where the page's round buttons start, from the content's left edge (the Swift picture: their centre at 376).
pub const ACTIONS_LEFT: f32 = 356.0;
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

/// What the picker's label says: the target's name, or a word for the states without one.
pub fn chip_words(shell: &Shell) -> (String, Tone, Option<String>) {
    let s = &shell.root.shell;
    match (&s.load, s.selected()) {
        (_, Some(t)) => {
            let note = (!t.reachability.is_reachable()).then(|| reachability_words(t));
            (t.connection.name.clone(), dot_tone(t), note)
        }
        (TargetsLoad::Loading, None) => ("Loading…".into(), Tone::Accent, None),
        (TargetsLoad::Failed(e), None) => (
            if e.code == desk_model::ErrorCode::ColimaNotInstalled {
                "Colima not installed"
            } else {
                "Machines unavailable"
            }
            .into(),
            Tone::Orange,
            None,
        ),
        (TargetsLoad::Loaded, None) => ("No machine".into(), Tone::Gray, None),
    }
}

/// The words of the picker's header: "Show containers of", "Show pods of".
fn header_words(page: ShellPage) -> String {
    use ShellPage::*;
    match page {
        Containers | Volumes | Images | Networks | Pods | Services => {
            format!("Show {} of", page.id())
        }
        _ => "Show pages of".to_string(),
    }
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

/// The picker's label under the title: `name ▾`.
fn picker_label(shell: &Shell, window: &mut Window, cx: &mut Context<Shell>) -> AnyElement {
    let theme = cx.theme();
    let (name, tone, note) = chip_words(shell);
    let id = "toolbar-target";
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
        .child(icon(
            "chevron-down",
            metrics::icon::CHEVRON,
            theme.color(&color::TEXT3),
        ))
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
    el.test_id("toolbar.target").text(text).into_any_element()
}

pub fn render(shell: &Shell, window: &mut Window, cx: &mut Context<Shell>) -> AnyElement {
    let theme = cx.theme();
    let page = shell.page();
    let open = shell.root.shell.sidebar_open;
    let follows_target = shows_picker(shell.root.shell.page) && !shell.no_target();
    let title_left = if open {
        TITLE_LEFT
    } else {
        sidebar::toggle_left() + metrics::size::TOOLBAR_ROUND + 15.0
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
    let list_edge = ACTIONS_LEFT - 8.0;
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
            (content_w - ACTIONS_LEFT - trailing_reserve - search_w - tabs_reserve - tail_icons)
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
        let room = (content_w - ACTIONS_LEFT - lead_w - trailing_reserve - search_w - tabs_reserve)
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
        ACTIONS_LEFT - title_left - 12.0
    }
    .max(60.0);

    let mut subtitle = div()
        .w_full()
        .flex()
        .items_center()
        .gap(px(6.0))
        .h(px(16.0))
        .overflow_hidden();
    if follows_target {
        subtitle = subtitle.child(picker_label(shell, window, cx));
        if let Some((chip, chip_w)) = docker_chip_view(shell, window, cx) {
            // The chip is never cut: it stays whole when the label (up to 90), the chip and the whole count fit in the block, else it goes.
            let (name, _, _) = chip_words(shell);
            let label_w = (text_width(window, &name, TextStyle::Caption) + 30.0).min(90.0);
            let count_w = shell
                .slots
                .subtitle()
                .map(|w| text_width(window, &w, TextStyle::Caption) + 14.0)
                .unwrap_or(0.0);
            if label_w + 6.0 + chip_w + count_w <= title_w {
                subtitle = subtitle.child(chip);
            }
        }
    }
    if let Some(words) = shell.slots.subtitle().filter(|_| !on_notice) {
        let text = text_style(div(), TextStyle::Caption)
            .flex_shrink(1.0)
            .min_w_0()
            .truncate()
            .text_color(theme.color(&color::TEXT3));
        subtitle = subtitle
            .when(follows_target, |d| {
                d.child(
                    text_style(div(), TextStyle::Caption)
                        .text_color(theme.color(&color::TEXT3))
                        .child("·"),
                )
            })
            .child(
                text.child(words.clone())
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
                .child(sidebar::toggle_button(shell, window, cx)),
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
                .left(px(ACTIONS_LEFT))
                .top_0()
                .bottom_0()
                .flex()
                .items_center()
                .child(lead)
                .test_id("toolbar.actions"),
        );
    }
    if let Some(tabs) = spec.tabs_build() {
        let left = ACTIONS_LEFT + lead_w + if lead_w > 0.0 { 8.0 } else { 0.0 };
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
                .left(px(ACTIONS_LEFT))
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
        "arrow-up-right",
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
            d.child(icon("check", 14.0, theme.color(&color::ACCENT)))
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
        icon(glyph, 14.0, theme.color(&color::TEXT2)).into_any_element(),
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
    // The panel hangs under the label, from the content column's left (the Swift popover starts 21 past the sidebar's edge).
    let left = if shell.root.shell.sidebar_open {
        21.0
    } else {
        sidebar::toggle_left() + metrics::size::TOOLBAR_ROUND + 16.0
    };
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
    let groups_shown = TargetGroup::ALL
        .into_iter()
        .filter(|g| state.in_group(*g).count() > 0)
        .count();
    let only_machines = state.connection_rows().next().is_none();
    let sentence = if only_machines {
        "Each machine has its own containers, images, volumes and networks."
    } else {
        "Each target has its own containers, images, volumes and networks."
    };
    let has_list = !state.targets.is_empty();
    let mut body = div()
        .w(px(PICKER_WIDTH))
        .floating_panel(&theme)
        .child(
            text_style(div(), TextStyle::CaptionSemibold)
                .px(px(8.0))
                .pt(px(8.0))
                .pb(px(if has_list { 0.0 } else { 6.0 }))
                .text_color(theme.color(&color::TEXT2))
                .child(header_words(state.page)),
        )
        .when(has_list, |d| {
            d.child(
                text_style(div(), TextStyle::Caption)
                    .px(px(8.0))
                    .pb(px(6.0))
                    .w(px(300.0))
                    .text_color(theme.color(&color::TEXT3))
                    .child(sentence),
            )
        });
    if let TargetsLoad::Failed(e) = &state.load {
        // The read failed: the words and the way out in a soft block (gray for "not installed", red for the rest), then Try Again.
        let not_installed = e.code == desk_model::ErrorCode::ColimaNotInstalled;
        let (fill, rim) = if not_installed {
            (color::FILL, color::SEP)
        } else {
            (color::RED_BG, color::SEP)
        };
        body = body.child(
            div()
                .m(px(4.0))
                .p(px(12.0))
                .flex()
                .flex_col()
                .gap(px(4.0))
                .rounded(px(12.0))
                .bg(theme.color(&fill))
                .border(px(metrics::size::HAIRLINE))
                .border_color(theme.color(&rim))
                .child(
                    text_style(div(), TextStyle::BodyMedium)
                        .text_color(theme.color(&color::TEXT))
                        .child(e.message.clone())
                        .test_id("toolbar.target.error")
                        .text(e.message.clone()),
                )
                .when_some(e.recovery.clone(), |d, r| {
                    d.child(
                        text_style(div(), TextStyle::Caption)
                            .text_color(theme.color(&color::TEXT3))
                            .child(r),
                    )
                })
                .child(
                    div().flex().pt(px(6.0)).child(
                        Button::new("toolbar-target-retry", ButtonRole::Secondary)
                            .size(ButtonSize::Small)
                            .label("Try Again")
                            .on_click(cx.listener(|s, _, _, cx| s.act(ShellAction::Load, cx)))
                            .build(window, cx)
                            .test_id("toolbar.target.retry")
                            .text("Try Again"),
                    ),
                ),
        );
    } else if state.targets.is_empty() {
        body = body.child(
            div()
                .px(px(8.0))
                .pb(px(8.0))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    text_style(div(), TextStyle::Body)
                        .text_color(theme.color(&color::TEXT))
                        .child("No machine yet. A machine runs Docker and Kubernetes for the other pages."),
                )
                .child(
                    div().flex().child(
                        Button::new("toolbar-target-new", ButtonRole::Primary)
                            .size(ButtonSize::Small)
                            .label("New Machine…")
                            .on_click(cx.listener(|s, _, _, cx| {
                                s.act(
                                    ShellAction::Picker(PresentationAction::Presented(
                                        PickerAction::NewMachineTapped,
                                    )),
                                    cx,
                                )
                            }))
                            .build(window, cx)
                            .test_id("toolbar.target.new-machine")
                            .text("New Machine…"),
                    ),
                ),
        );
    }
    // A running machine docker does not use offers "Use for docker", in one slot for every row when any row does.
    let docker_known = !matches!(state.docker, desk_state::shell::DockerTarget::Unknown);
    let offers_use = docker_known
        && state.in_group(TargetGroup::Machine).any(|t| {
            t.reachability.is_reachable() && !machine_uses_docker(&state, &t.connection.kind)
        });
    for group in TargetGroup::ALL {
        let rows: Vec<_> = state
            .in_group(group)
            .map(|t| {
                (
                    t.connection.id(),
                    t.connection.name.clone(),
                    dot_tone(t),
                    reachability_words_picker(t),
                    machine_uses_docker(&state, &t.connection.kind),
                    t.reachability.is_reachable() && group == TargetGroup::Machine,
                )
            })
            .collect();
        if rows.is_empty() {
            continue;
        }
        if groups_shown > 1 {
            body = body.child(
                text_style(div(), TextStyle::CaptionSemibold)
                    .px(px(8.0))
                    .pt(px(8.0))
                    .pb(px(2.0))
                    .text_color(theme.color(&color::TEXT3))
                    .child(group.title()),
            );
        }
        for (target, name, tone, words, docker, running) in rows {
            let checked = state.target_id().as_ref() == Some(&target);
            let slug_ = slug(&name);
            let id = format!("toolbar.target.{slug_}");
            let tag = docker.then(|| docker_tag(">_ docker", &theme).into_any_element());
            let use_slot =
                (offers_use && running && !docker && state.creating.is_none()).then(|| {
                    let machine = name.clone();
                    use_for_docker_link(
                        format!("toolbar.target.use.{slug_}"),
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
                        Button::new("toolbar-target-use-other", ButtonRole::Secondary)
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
                            .test_id("toolbar.target.use")
                            .text("Use"),
                    ),
            );
        }
    }
    body = body
        .child(
            div()
                .h(px(1.0))
                .mx(px(4.0))
                .my(px(6.0))
                .bg(theme.color(&color::SEP)),
        )
        .children(has_list.then(|| {
            footer_row(
                "toolbar.target.new-machine",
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
            )
        }))
        .child(footer_row(
            "toolbar.target.manage",
            if only_machines { "server" } else { "plug" },
            if only_machines {
                "Manage Machines…"
            } else {
                "Manage Connections…"
            },
            |s, cx| {
                s.act(
                    ShellAction::Picker(PresentationAction::Presented(PickerAction::ManageTapped)),
                    cx,
                )
            },
            window,
            cx,
        ));
    body.test_id("toolbar.target.menu").into_any_element()
}

/// The words at the right of a row: the machine's state; a host or cluster says how it answers.
fn reachability_words_picker(t: &desk_model::ConnectionStatus) -> String {
    reachability_words(t)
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
