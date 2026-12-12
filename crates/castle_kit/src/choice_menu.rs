// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! A small floating list of choices (the model, mode and add menus) and the pieces the `/` list shares with it.
//! Mac twin: `ChoiceMenu.swift` (`KitChoicePanel`, `ChoiceRowView`, `ChoiceSubmenuRow`, `ChoiceMetrics`). The model menu has
//! numbered rows, then "Effort" and "More models" rows that open a flyout beside the panel.

use crate::floating::FloatingSurfaceExt as _;
use crate::{hover_fade::HoverFade, icon, spring_config, text_style, Theme};
use castle_tokens::{color, size, Spring, TextStyle};
use gpui::{
    canvas, div, prelude::*, px, AnimationExt, App, Bounds, ClickEvent, ElementId, Hsla,
    IntoElement, Pixels, SharedString, SpringAnimation, Window,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// The picker's measures, in one place (`ChoiceMetrics` of the Mac).
pub mod metrics {
    pub const ROW_TITLE_TYPE: f32 = 13.0;
    pub const SENTENCE_TYPE: f32 = 11.0;
    /// The space between the model's name and its effort word.
    pub const WORD_GAP: f32 = 10.0;
    pub const BUTTON_TYPE: f32 = 13.0;
    pub const MODE_WIDTH: f32 = 380.0;
    pub const MODEL_MIN_WIDTH: f32 = 172.0;
    pub const FLYOUT_WIDTH: f32 = 168.0;
    pub const PANEL_PADDING: f32 = 4.0;
    pub const ROW_INSET: f32 = 12.0;
    pub const ROW_HEIGHT: f32 = 28.0;
    pub const DETAIL_ROW_HEIGHT: f32 = 44.0;
    /// A disabled menu row dims to the row opacity, 0.45 (`ChoiceMenu.swift:114`).
    pub const DIMMED: f32 = castle_tokens::DIMMED_ROW_OPACITY;
    /// The gap between the button and its menu.
    pub const GAP: f32 = 8.0;
    /// How far the flyout's edge sits beside the row it hangs from (it hangs outside the panel, `flyoutOverlap` of the Mac).
    pub const FLYOUT_OVERLAP: f32 = 12.0;
    /// The panel radius (`CastleRadius.container`: menus and popovers).
    pub const PANEL_RADIUS: f32 = castle_tokens::metrics::RADIUS_CONTAINER;
    /// The radius of a row's fill (`CastleRadius.control`).
    pub const ROW_RADIUS: f32 = castle_tokens::metrics::RADIUS_CONTROL;
    /// The room kept between a flyout and the window's edge (`ChoiceMetrics.edge`).
    pub const EDGE: f32 = 8.0;
}

/// Where a menu's panel and its flyout last stood in the window, by menu id, so the flyout can flip or shift on the next frame
/// (the Mac reads `panelFrame` and the flyout's frame the same way, `ChoiceMenu.swift:490-494,570-577`).
#[derive(Clone, Copy, Debug, Default)]
struct Frames {
    /// The panel's left and right edges and the window's width, when it has been painted.
    panel: Option<(f32, f32, f32)>,
    /// How far the flyout is pushed down now.
    shift: f32,
}

thread_local! {
    static FRAMES: RefCell<HashMap<SharedString, Frames>> = RefCell::new(HashMap::new());
}

/// Whether the flyout hangs on the left of the panel: the asked side (`asked_left`), the other when the window has no room on it
/// (`flyoutEdge`). `win_width` is the window's width.
pub fn flyout_hangs_left(
    asked_left: bool,
    panel_left: f32,
    panel_right: f32,
    win_width: f32,
) -> bool {
    let need = metrics::FLYOUT_WIDTH - metrics::FLYOUT_OVERLAP + metrics::EDGE;
    if asked_left && panel_left - need < 0.0 {
        return false;
    }
    if !asked_left && panel_right + need > win_width {
        return true;
    }
    asked_left
}

/// How far the flyout moves down when its top (as it stands now, with `applied` already in it) would be nearer the window's top than
/// the edge room allows (`flyoutShift`).
pub fn flyout_shift(top_now: f32, applied: f32) -> f32 {
    (metrics::EDGE - (top_now - applied)).max(0.0)
}

/// One row of a menu.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MenuRow {
    pub title: SharedString,
    /// A sentence under the title (the `/` list puts it to the right instead).
    pub detail: Option<SharedString>,
    /// An icon file name on the left (the `/` list and the add menu).
    pub icon: Option<&'static str>,
    /// The current choice: an accent check mark on the right.
    pub checked: bool,
    /// The number key that picks this row (`"1"`).
    pub key: Option<SharedString>,
    /// The title is drawn in the danger colour.
    pub danger: bool,
    /// A hairline above this row (a new group, for the sidebar's menus).
    pub rule_above: bool,
    /// A quiet group heading above this row (after the hairline).
    pub heading: Option<SharedString>,
    /// Dimmed, not pressable, skipped by the arrow keys and the number keys (`ChoiceMenu.swift:114`).
    pub disabled: bool,
}

impl MenuRow {
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Starts a new group at this row: a hairline above it and an optional heading.
    pub fn group(mut self, heading: Option<&str>) -> Self {
        self.rule_above = true;
        self.heading = heading.map(|h| SharedString::from(h.to_string()));
        self
    }

    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            ..Self::default()
        }
    }

    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    pub fn icon(mut self, name: &'static str) -> Self {
        self.icon = Some(name);
        self
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    pub fn key(mut self, key: impl Into<SharedString>) -> Self {
        self.key = Some(key.into());
        self
    }

    pub fn danger(mut self, danger: bool) -> Self {
        self.danger = danger;
        self
    }
}

/// A row that opens a list of its own beside the panel: its title, the current value and a chevron (`KitChoiceSubmenu`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MenuSubmenu {
    pub title: SharedString,
    /// The chosen row's title, in secondary ink before the chevron.
    pub value: Option<SharedString>,
    pub rows: Vec<MenuRow>,
    pub enabled: bool,
}

/// A whole menu: an optional header, rows, then rows that open a flyout (`KitChoiceMenu`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MenuSpec {
    pub header: Option<SharedString>,
    pub rows: Vec<MenuRow>,
    /// Show the number on the chosen row too (the mode menu does).
    pub numbers_chosen: bool,
    pub submenus: Vec<MenuSubmenu>,
}

impl MenuSpec {
    /// The panel's width: fixed for a menu whose rows carry a sentence, otherwise it fits its content (`None`).
    pub fn width(&self) -> Option<f32> {
        self.rows
            .iter()
            .any(|r| r.detail.is_some())
            .then_some(metrics::MODE_WIDTH)
    }
}

/// What the keys or the pointer are on: a row of the panel, a row that opens a flyout, or a row inside the flyout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuCursor {
    Row(usize),
    Submenu(usize),
}

/// The live state of an open menu (kept by the caller): the cursor, the flyout that is open and its cursor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MenuView {
    pub cursor: Option<MenuCursor>,
    pub open_sub: Option<usize>,
    pub sub_cursor: Option<usize>,
    /// RUI-GLASS0: the caller draws the panel's glass itself (a morph from the button that opened it); the panel draws none.
    pub glass_by_caller: bool,
}

/// What a click or a hover on the menu means. The caller owns the state and answers each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuEvent {
    /// A row of the panel was clicked.
    Pick(usize),
    /// A row inside the flyout of submenu `0` was clicked.
    PickSub(usize, usize),
    /// A click on a row that opens a flyout.
    OpenSub(usize),
    /// The pointer came onto a row of the panel (it closes any flyout).
    HoverRow(usize),
    /// The pointer came onto a row that opens a flyout (it opens it).
    HoverSubmenu(usize),
    /// The pointer came onto a row inside the flyout.
    HoverSubRow(usize),
    /// The pointer entered (`true`) or left the flyout (a click inside it is not a click outside the panel).
    FlyoutHover(bool),
}

pub type MenuHandler = Rc<dyn Fn(MenuEvent, &mut Window, &mut App)>;

/// How the rows of a menu fade their highlight out (M31). `level(key, lit)` gives the strength of the row's fill, 0 to 1, for the
/// row under `key`; `speed` is the `--speed` factor and also times the flyout's fade-in. A menu drawn without one snaps, as before.
pub struct MenuFade<'a> {
    pub speed: f32,
    pub level: &'a mut dyn FnMut(&str, bool) -> f32,
}

/// The strength of a lit row's fill under `key`: in at once, out eased on `snappy` (a [`HoverFade`] kept in the window).
pub fn lit_fade(
    key: impl Into<ElementId>,
    lit: bool,
    speed: f32,
    window: &mut Window,
    cx: &mut App,
) -> f32 {
    let state = window.use_keyed_state(key, cx, |_, _| HoverFade::new());
    let (level, settled) = state.update(cx, |s, _| {
        s.set_hovered(lit);
        (s.advance(speed), s.is_settled())
    });
    if !settled {
        window.request_animation_frame();
    }
    level
}

fn with_alpha(c: Hsla, a: f32) -> Hsla {
    Hsla { a: c.a * a, ..c }
}

/// Called with the section and row that were clicked (the `/` list).
pub type PickHandler = Rc<dyn Fn(usize, usize, &mut Window, &mut App)>;

/// The floating surface with the menu's padding.
pub fn popover(theme: &Theme) -> gpui::Div {
    // Floating glass when on (RUI-GLASS0), else the opaque floating surface.
    div()
        .floating_surface(theme, metrics::PANEL_RADIUS)
        .p(px(4.0))
        .flex()
        .flex_col()
        .occlude()
}

/// A quiet header over the `/` list.
pub fn menu_header(text: impl Into<SharedString>, theme: &Theme) -> impl IntoElement {
    text_style(div(), TextStyle::Caption)
        .px(px(8.0))
        .py(px(4.0))
        .text_color(theme.color(&color::TEXT3))
        .child(text.into())
}

/// A row of the `/` and `@` list: 32 pt (`ListRow`), the accent fill when highlighted, else a hover fill that fades out; pressed
/// darkens it (`ListRow.swift:260-263`). The title gives way first when the row is narrow; the detail is right-aligned after a
/// spacer (`ListRow.swift:130-137`, `CompletionMenu.swift:45-53`).
#[allow(clippy::too_many_arguments)]
pub fn menu_row(
    id: impl Into<ElementId>,
    row: &MenuRow,
    highlighted: bool,
    theme: &Theme,
    speed: f32,
    window: &mut Window,
    cx: &mut App,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let id: ElementId = id.into();
    let ink = theme.color(&color::TEXT);
    let quiet = theme.color(&color::TEXT3);
    let el = text_style(div().id(id.clone()), TextStyle::Body)
        .h(px(size::ROW_MIN))
        .px(px(8.0))
        .gap(px(8.0))
        .flex()
        .items_center()
        .rounded(px(metrics::ROW_RADIUS))
        .cursor_pointer()
        .text_color(ink)
        .on_click(on_click);
    let mut el = if highlighted {
        el.bg(theme.color(&color::ACCENT_SOFT))
    } else {
        crate::hover_fade::hover_fade(
            el,
            SharedString::from(format!("{id}-fade")),
            theme.color(&color::HOVER),
            speed,
            false,
            window,
            cx,
        )
        .0
    };
    el = el.active(|s| s.bg(theme.color(&color::FILL2)));
    if let Some(name) = row.icon {
        el = el.child(icon(name, castle_tokens::icon::SMALL, quiet).point(13.0));
    }
    el = el.child(div().min_w(px(0.0)).truncate().child(row.title.clone()));
    el = el.child(div().flex_1().min_w(px(4.0)));
    if let Some(detail) = &row.detail {
        el = el.child(
            text_style(div(), TextStyle::Caption)
                .flex_none()
                .whitespace_nowrap()
                .text_color(quiet)
                .child(detail.clone()),
        );
    }
    el
}

fn sized(el: gpui::Div, points: f32) -> gpui::Div {
    el.text_size(px(castle_tokens::scaled(points)))
        .font_family(castle_tokens::text_family())
}

/// One row of a choice menu (`ChoiceRowView`): the title (16 pt) with a sentence (15 pt) under it, the accent check on the chosen
/// row, and the number on the others (on every row when `numbers_chosen`).
fn choice_row(
    id: impl Into<ElementId>,
    row: &MenuRow,
    lit: f32,
    numbers_chosen: bool,
    theme: &Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_hover: impl Fn(&bool, &mut Window, &mut App) + 'static,
) -> gpui::Stateful<gpui::Div> {
    let ink = theme.color(&color::TEXT);
    let secondary = theme.color(&color::TEXT2);
    let hover = theme.color(&color::HOVER);
    let pressed = theme.color(&color::FILL2);
    let title_color = if row.danger {
        theme.color(&color::RED)
    } else {
        ink
    };
    let has_detail = row.detail.is_some();
    let title_line = metrics::ROW_TITLE_TYPE * 1.25;

    let mut text = div().flex().flex_col().gap(px(1.0)).min_w(px(0.0)).child(
        sized(div(), metrics::ROW_TITLE_TYPE)
            .text_color(title_color)
            .whitespace_nowrap()
            .child(row.title.clone()),
    );
    if let Some(detail) = &row.detail {
        text = text.child(
            sized(div(), metrics::SENTENCE_TYPE)
                .text_color(secondary)
                .whitespace_nowrap()
                .child(detail.clone()),
        );
    }
    let mut trailing = div()
        .h(px(title_line))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(12.0))
        .flex_none();
    if row.checked {
        trailing = trailing.child(
            icon(
                "check",
                castle_tokens::icon::REGULAR,
                theme.color(&color::ACCENT),
            )
            .point(11.0)
            .weight(crate::symbols::Weight::Semibold),
        );
    }
    if let Some(key) = &row.key {
        if !row.checked || numbers_chosen {
            trailing = trailing.child(
                sized(div(), metrics::ROW_TITLE_TYPE)
                    .text_color(secondary)
                    .child(key.clone()),
            );
        }
    }
    div()
        .id(id)
        .min_h(px(if has_detail {
            metrics::DETAIL_ROW_HEIGHT
        } else {
            metrics::ROW_HEIGHT
        }))
        .px(px(metrics::ROW_INSET))
        .flex()
        .items_center()
        .rounded(px(metrics::ROW_RADIUS))
        .when(row.disabled, |d| d.opacity(metrics::DIMMED))
        .when(!row.disabled, |d| {
            d.cursor_pointer()
                .bg(with_alpha(hover, lit))
                .active(|s| s.bg(pressed))
                .on_click(on_click)
                .on_hover(on_hover)
        })
        .child(
            div()
                .w_full()
                .flex()
                .flex_row()
                .items_start()
                .gap(px(12.0))
                .child(text)
                .child(div().flex_1().min_w(px(8.0)))
                .child(trailing),
        )
}

/// A row that opens a flyout (`ChoiceSubmenuRow`).
fn submenu_row(
    id: impl Into<ElementId>,
    sub: &MenuSubmenu,
    lit: f32,
    theme: &Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_hover: impl Fn(&bool, &mut Window, &mut App) + 'static,
) -> gpui::Stateful<gpui::Div> {
    let hover = theme.color(&color::HOVER);
    let secondary = theme.color(&color::TEXT2);
    let mut row = div()
        .id(id)
        .relative()
        .min_h(px(metrics::ROW_HEIGHT))
        .px(px(metrics::ROW_INSET))
        .gap(px(8.0))
        .flex()
        .flex_row()
        .items_center()
        .rounded(px(metrics::ROW_RADIUS))
        .when(sub.enabled, |d| d.bg(with_alpha(hover, lit)))
        .when(!sub.enabled, |d| d.opacity(metrics::DIMMED))
        .when(sub.enabled, |d| {
            d.cursor_pointer().on_click(on_click).on_hover(on_hover)
        })
        .child(
            sized(div(), metrics::ROW_TITLE_TYPE)
                .text_color(theme.color(&color::TEXT))
                .whitespace_nowrap()
                .child(sub.title.clone()),
        )
        .child(div().flex_1().min_w(px(8.0)));
    if let Some(value) = &sub.value {
        row = row.child(
            sized(div(), metrics::ROW_TITLE_TYPE)
                .text_color(secondary)
                .whitespace_nowrap()
                .child(value.clone()),
        );
    }
    row.child(crate::disclosure_chevron::still_chevron(false, theme))
}

/// The flyout of one submenu, hung beside the panel (`flyoutView`): its bottom edge level with the panel's, its right edge 12 pt
/// left of the row it hangs from, so it sits outside the panel (`ChoiceMenu.swift:522-531,582`). It fades in with the menu's `.floating` transition.
fn flyout(
    menu_id: &SharedString,
    si: usize,
    sub: &MenuSubmenu,
    view: &MenuView,
    theme: &Theme,
    on_event: &MenuHandler,
    fade: &mut Option<MenuFade>,
) -> impl IntoElement {
    let mut panel = div()
        .id(SharedString::from(format!("{menu_id}-flyout-{si}")))
        .debug_selector(|| format!("{menu_id}-flyout-panel"))
        .floating_surface(theme, metrics::PANEL_RADIUS)
        .p(px(metrics::PANEL_PADDING))
        .w(px(metrics::FLYOUT_WIDTH))
        .flex()
        .flex_col()
        .occlude()
        .on_hover({
            let on_event = on_event.clone();
            move |over, window, cx| on_event(MenuEvent::FlyoutHover(*over), window, cx)
        });
    for (ri, row) in sub.rows.iter().enumerate() {
        let (click, hover) = (on_event.clone(), on_event.clone());
        let el_id = SharedString::from(format!("{menu_id}-sub-{si}-{ri}"));
        let lit = level_of(fade, &el_id, view.sub_cursor == Some(ri));
        let (row_id, row_title, row_disabled) = (
            crate::test_id::menu_id(&row.title),
            row.title.clone(),
            row.disabled,
        );
        panel = panel.child(
            crate::test_id::TestIdExt::test_id(
                choice_row(
                    el_id,
                    row,
                    lit,
                    false,
                    theme,
                    move |_, window, cx| click(MenuEvent::PickSub(si, ri), window, cx),
                    move |over, window, cx| {
                        if *over {
                            hover(MenuEvent::HoverSubRow(ri), window, cx)
                        }
                    },
                ),
                row_id,
            )
            .text(row_title)
            .enabled(!row_disabled),
        );
    }
    // Measure the flyout's own top: with no room above, it moves down by what is missing.
    let measure_id = menu_id.clone();
    panel = panel.child(
        canvas(
            move |bounds: Bounds<Pixels>, window, _| {
                let top = f32::from(bounds.origin.y);
                FRAMES.with(|f| {
                    let mut f = f.borrow_mut();
                    let entry = f.entry(measure_id.clone()).or_default();
                    let want = flyout_shift(top, entry.shift);
                    if (want - entry.shift).abs() > 0.5 {
                        entry.shift = want;
                        window.refresh();
                    }
                });
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full(),
    );
    let frames = FRAMES.with(|f| f.borrow().get(menu_id).copied().unwrap_or_default());
    let left = match frames.panel {
        Some((l, r, w)) => flyout_hangs_left(true, l, r, w),
        None => true,
    };
    // A zero-size anchor on the row's outer bottom corner (the panel's padding below it), the flyout growing up and away from the panel.
    let shown = match fade {
        Some(f) => fade_in(
            panel,
            SharedString::from(format!("{menu_id}-flyout-{si}-fade")),
            f.speed,
        )
        .into_any_element(),
        None => panel.into_any_element(),
    };
    let anchor = div()
        .absolute()
        .bottom(px(-metrics::PANEL_PADDING))
        .w(px(0.0))
        .h(px(0.0));
    let inner = div().absolute().bottom(px(-frames.shift));
    if left {
        anchor
            .left_0()
            .child(inner.right(px(metrics::FLYOUT_OVERLAP)).child(shown))
    } else {
        anchor
            .right_0()
            .child(inner.left(px(metrics::FLYOUT_OVERLAP)).child(shown))
    }
}

/// A floating choice menu. `view` holds the cursor and the open flyout; every click and hover goes to `on_event`. `appear` plays
/// the fade-in when the menu is new on screen.
pub fn choice_menu(
    id: impl Into<SharedString>,
    spec: &MenuSpec,
    view: &MenuView,
    theme: &Theme,
    on_event: MenuHandler,
) -> gpui::Div {
    choice_menu_with(id, spec, view, theme, on_event, None)
}

fn level_of(fade: &mut Option<MenuFade>, key: &str, lit: bool) -> f32 {
    match fade {
        Some(f) => (f.level)(key, lit),
        None if lit => 1.0,
        None => 0.0,
    }
}

/// [`choice_menu`] whose highlight fades out and whose flyout fades in (M31, L19); with `fade` as `None` it is the plain one.
pub fn choice_menu_with(
    id: impl Into<SharedString>,
    spec: &MenuSpec,
    view: &MenuView,
    theme: &Theme,
    on_event: MenuHandler,
    mut fade: Option<MenuFade>,
) -> gpui::Div {
    let id: SharedString = id.into();
    let rule = theme.color(&color::SEP);
    // RUI-GLASS0: on floating glass when the prototype is on (the Mac's menus stay opaque; this is the prototype's "menu over text").
    // Floating glass when on (RUI-GLASS0), else the opaque floating surface; none when the caller draws a morph behind it.
    let mut menu = div()
        .when(!view.glass_by_caller, |d| {
            d.floating_surface(theme, metrics::PANEL_RADIUS)
        })
        .rounded(px(metrics::PANEL_RADIUS))
        .p(px(metrics::PANEL_PADDING))
        .flex()
        .flex_col()
        .occlude()
        .min_w(px(metrics::MODEL_MIN_WIDTH));
    if let Some(width) = spec.width() {
        menu = menu.w(px(width));
    }
    // Where the panel stands, for the flyout's side.
    let frame_id = id.clone();
    menu = menu.child(
        canvas(
            move |bounds: Bounds<Pixels>, window, _| {
                let frame = (
                    f32::from(bounds.origin.x),
                    f32::from(bounds.origin.x + bounds.size.width),
                    f32::from(window.viewport_size().width),
                );
                FRAMES.with(|f| {
                    let mut f = f.borrow_mut();
                    let entry = f.entry(frame_id.clone()).or_default();
                    if entry.panel.is_none_or(|old| {
                        (old.0 - frame.0).abs() > 0.5 || (old.2 - frame.2).abs() > 0.5
                    }) {
                        entry.panel = Some(frame);
                        window.refresh();
                    }
                });
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full(),
    );
    if let Some(header) = &spec.header {
        menu = menu.child(
            sized(div(), metrics::SENTENCE_TYPE)
                .text_color(theme.color(&color::TEXT2))
                .px(px(metrics::ROW_INSET))
                .pt(px(8.0))
                .pb(px(4.0))
                .child(header.clone()),
        );
    }
    for (ri, row) in spec.rows.iter().enumerate() {
        let (click, hover) = (on_event.clone(), on_event.clone());
        let el_id = SharedString::from(format!("{id}-{ri}"));
        if row.rule_above && ri > 0 {
            menu = menu.child(div().h(px(size::HAIRLINE)).mx(px(8.0)).my(px(4.0)).bg(rule));
        }
        if let Some(heading) = &row.heading {
            menu = menu.child(
                sized(div(), metrics::SENTENCE_TYPE)
                    .text_color(theme.color(&color::TEXT3))
                    .px(px(metrics::ROW_INSET))
                    .pt(px(6.0))
                    .pb(px(2.0))
                    .child(heading.clone()),
            );
        }
        let lit = level_of(
            &mut fade,
            &el_id,
            view.cursor == Some(MenuCursor::Row(ri)) && view.open_sub.is_none(),
        );
        let (row_id, row_title, row_disabled) = (
            crate::test_id::menu_id(&row.title),
            row.title.clone(),
            row.disabled,
        );
        menu = menu.child(
            crate::test_id::TestIdExt::test_id(
                choice_row(
                    el_id,
                    row,
                    lit,
                    spec.numbers_chosen,
                    theme,
                    move |_, window, cx| click(MenuEvent::Pick(ri), window, cx),
                    move |over, window, cx| {
                        if *over {
                            hover(MenuEvent::HoverRow(ri), window, cx)
                        }
                    },
                ),
                row_id,
            )
            .text(row_title)
            .enabled(!row_disabled),
        );
    }
    for (si, sub) in spec.submenus.iter().enumerate() {
        menu = menu.child(div().h(px(size::HAIRLINE)).mx(px(8.0)).my(px(4.0)).bg(rule));
        let (click, hover) = (on_event.clone(), on_event.clone());
        let key = format!("{id}-submenu-{si}");
        let lit = level_of(
            &mut fade,
            &key,
            view.open_sub == Some(si) || view.cursor == Some(MenuCursor::Submenu(si)),
        );
        let mut row = submenu_row(
            SharedString::from(format!("{id}-submenu-{si}")),
            sub,
            lit,
            theme,
            move |_, window, cx| click(MenuEvent::OpenSub(si), window, cx),
            move |over, window, cx| {
                if *over {
                    hover(MenuEvent::HoverSubmenu(si), window, cx)
                }
            },
        );
        if view.open_sub == Some(si) && sub.enabled {
            row = row.child(flyout(&id, si, sub, view, theme, &on_event, &mut fade));
        }
        // The id of the row that opens a flyout is `linux.menu.<slug>` too.
        menu = menu.child(
            crate::test_id::TestIdExt::test_id(row, crate::test_id::menu_id(&sub.title))
                .text(sub.title.clone())
                .enabled(sub.enabled),
        );
    }
    menu
}

/// Plays the fade-in of a floating thing that is new on screen (`Spring::Snappy`, slowed by `speed`). The id keeps the spring.
/// Under Reduce Motion or None the thing just appears (K-M10; the window's level is the one `continuous_motion_allowed` reports).
pub fn fade_in<E: IntoElement + Styled + 'static>(
    el: E,
    id: impl Into<ElementId>,
    speed: f32,
) -> gpui::AnyElement {
    if !crate::reduce_motion::continuous_motion_allowed() {
        return el.into_any_element();
    }
    el.with_spring(
        id,
        SpringAnimation::new(spring_config(Spring::Snappy, speed))
            .to(1.0)
            .from(0.0),
        |e, v: f32| e.opacity(v.clamp(0.0, 1.0)),
    )
    .into_any_element()
}

/// The leave of a floating thing: opacity only, on the exit spring (about half the entrance).
pub fn fade_out<E: IntoElement + Styled + 'static>(
    el: E,
    id: impl Into<ElementId>,
    speed: f32,
) -> gpui::AnyElement {
    if !crate::reduce_motion::continuous_motion_allowed() {
        return el.into_any_element();
    }
    el.with_spring(
        id,
        SpringAnimation::new(spring_config(Spring::Exit, speed))
            .to(0.0)
            .from(1.0),
        |e, v: f32| e.opacity(v.clamp(0.0, 1.0)),
    )
    .into_any_element()
}

/// What a key does inside an open kit menu (P7): the menu eats every key it answers, so none reaches the window under it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuKey {
    /// The cursor moves to this row (arrows, wrapping).
    Move(Option<usize>),
    /// Press this row (a digit, or Return on the lit row).
    Pick(usize),
    /// Esc: close, and the Esc stops here.
    Close,
    /// Right on a submenu row: its flyout opens.
    OpenSubmenu,
    /// Left or Esc with a flyout open: the flyout closes, the menu stays.
    CloseSubmenu,
    /// Not the menu's key: leave it to the others.
    Ignore,
}

/// The row a digit picks: the n-th row among the enabled ones (`ChoiceMenu.swift:630-665`), so a disabled row neither takes a number
/// nor shifts the others' meaning in the middle of a list.
pub fn row_for_digit(rows: &[MenuRow], key: &str) -> Option<usize> {
    let n: usize = key.parse().ok().filter(|n| (1..=9).contains(n))?;
    rows.iter()
        .enumerate()
        .filter(|(_, r)| !r.disabled)
        .map(|(i, _)| i)
        .nth(n - 1)
}

/// What a key does in an open menu that has rows (some disabled) and submenus: [`menu_key`] plus Right (open the submenu on the lit
/// row), Left (close it) and Esc closing an open submenu before the menu. `lit_is_submenu` tells whether the cursor is on a submenu
/// row; `submenu_open` whether a flyout shows.
pub fn menu_key_rows(
    key: &str,
    command_like: bool,
    rows: &[MenuRow],
    cursor: Option<usize>,
    lit_is_submenu: bool,
    submenu_open: bool,
) -> MenuKey {
    if command_like {
        return MenuKey::Ignore;
    }
    match key {
        "escape" if submenu_open => MenuKey::CloseSubmenu,
        "left" if submenu_open => MenuKey::CloseSubmenu,
        "right" if lit_is_submenu && !submenu_open => MenuKey::OpenSubmenu,
        "up" | "down" => {
            let step = if key == "down" { 1 } else { -1 };
            let mut at = cursor;
            for _ in 0..rows.len() {
                at = step_cursor_in(at, step, rows.len());
                if at.is_some_and(|i| !rows[i].disabled) {
                    return MenuKey::Move(at);
                }
            }
            MenuKey::Ignore
        }
        "enter" if cursor.is_some_and(|c| rows.get(c).is_some_and(|r| r.disabled)) => {
            MenuKey::Ignore
        }
        k => menu_key(k, false, rows.len(), cursor, |d| row_for_digit(rows, d)),
    }
}

/// A key in an open menu of `len` rows with the cursor on `cursor`. Digits pick their row, Up and Down move (wrapping, the first
/// press from nothing goes to the first or the last), Return picks the lit row, Esc closes. A key with ⌘, ⌃ or ⌥ is not the menu's.
pub fn menu_key(
    key: &str,
    command_like: bool,
    len: usize,
    cursor: Option<usize>,
    digit_row: impl Fn(&str) -> Option<usize>,
) -> MenuKey {
    if command_like {
        return MenuKey::Ignore;
    }
    match key {
        "escape" => MenuKey::Close,
        "up" => MenuKey::Move(step_cursor_in(cursor, -1, len)),
        "down" => MenuKey::Move(step_cursor_in(cursor, 1, len)),
        "enter" => cursor
            .filter(|c| *c < len)
            .map_or(MenuKey::Ignore, MenuKey::Pick),
        k if k.len() == 1 && k.as_bytes()[0].is_ascii_digit() => {
            digit_row(k).map_or(MenuKey::Ignore, MenuKey::Pick)
        }
        _ => MenuKey::Ignore,
    }
}

fn step_cursor_in(from: Option<usize>, step: isize, len: usize) -> Option<usize> {
    if len == 0 {
        return None;
    }
    Some(match from {
        Some(at) => (at as isize + step).rem_euclid(len as isize) as usize,
        None if step > 0 => 0,
        None => len - 1,
    })
}

/// A menu that grows in from scale 0.92 on a 0.12 s spring and leaves on the exit spring: wrap the menu in this where it is placed.
/// `opens_downward` is true for a menu below its anchor (it starts nearer the anchor, so higher). `None` once it has gone.
pub fn grow_menu(
    menu: impl IntoElement,
    key: impl Into<ElementId>,
    open: bool,
    opens_downward: bool,
    window: &mut Window,
    cx: &mut App,
) -> Option<gpui::AnyElement> {
    let frame = crate::popover::floating_phase(key, open, window, cx)?;
    // `ChoiceMenu.swift:285`: from the trailing corner nearest the opener.
    let anchor = if opens_downward {
        crate::popover::anchor::TOP_TRAILING
    } else {
        crate::popover::anchor::BOTTOM_TRAILING
    };
    Some(crate::popover::grown(&frame, anchor, menu))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::Window;

    #[test]
    fn digits_count_enabled_rows_and_arrows_skip_disabled_ones() {
        let rows = vec![
            MenuRow::new("A"),
            MenuRow::new("B").disabled(true),
            MenuRow::new("C"),
            MenuRow::new("D"),
        ];
        assert_eq!(row_for_digit(&rows, "1"), Some(0));
        assert_eq!(
            row_for_digit(&rows, "2"),
            Some(2),
            "the disabled B takes no number"
        );
        assert_eq!(row_for_digit(&rows, "3"), Some(3));
        assert_eq!(row_for_digit(&rows, "4"), None);
        assert_eq!(
            menu_key_rows("down", false, &rows, Some(0), false, false),
            MenuKey::Move(Some(2))
        );
        assert_eq!(
            menu_key_rows("up", false, &rows, Some(2), false, false),
            MenuKey::Move(Some(0))
        );
        assert_eq!(
            menu_key_rows("up", false, &rows, Some(0), false, false),
            MenuKey::Move(Some(3)),
            "wraps past nothing"
        );
        assert_eq!(
            menu_key_rows("enter", false, &rows, Some(1), false, false),
            MenuKey::Ignore
        );
    }

    #[test]
    fn submenu_keys_open_with_right_and_close_with_left_or_esc_first() {
        let rows = vec![MenuRow::new("A")];
        assert_eq!(
            menu_key_rows("right", false, &rows, Some(0), true, false),
            MenuKey::OpenSubmenu
        );
        assert_eq!(
            menu_key_rows("right", false, &rows, Some(0), false, false),
            MenuKey::Ignore
        );
        assert_eq!(
            menu_key_rows("left", false, &rows, Some(0), true, true),
            MenuKey::CloseSubmenu
        );
        assert_eq!(
            menu_key_rows("escape", false, &rows, Some(0), true, true),
            MenuKey::CloseSubmenu,
            "Esc closes the flyout first"
        );
        assert_eq!(
            menu_key_rows("escape", false, &rows, Some(0), false, false),
            MenuKey::Close
        );
    }

    #[test]
    fn width_follows_sentences() {
        let names = MenuSpec {
            rows: vec![MenuRow::new("Sonnet")],
            ..MenuSpec::default()
        };
        assert_eq!(names.width(), None, "names alone fit their content");
        let modes = MenuSpec {
            rows: vec![MenuRow::new("Manual").detail("Ask first")],
            ..MenuSpec::default()
        };
        assert_eq!(modes.width(), Some(380.0));
    }

    #[test]
    fn the_flyout_flips_to_the_other_side_when_there_is_no_room() {
        // 168 − 12 + 8 = 164 pt are needed on the asked side.
        assert!(
            flyout_hangs_left(true, 164.0, 400.0, 1200.0),
            "just enough room: stays on the left"
        );
        assert!(
            !flyout_hangs_left(true, 163.0, 400.0, 1200.0),
            "one point short: flips right"
        );
        assert!(!flyout_hangs_left(true, 10.0, 400.0, 1200.0));
        assert!(
            flyout_hangs_left(false, 100.0, 1100.0, 1200.0),
            "asked right but no room: flips left"
        );
        assert!(
            !flyout_hangs_left(false, 100.0, 1000.0, 1200.0),
            "asked right with room stays right"
        );
    }

    #[test]
    fn the_flyout_moves_down_by_what_is_missing_above() {
        assert_eq!(flyout_shift(100.0, 0.0), 0.0);
        assert_eq!(flyout_shift(2.0, 0.0), 6.0, "8 pt of edge room, 2 pt above");
        assert_eq!(flyout_shift(8.0, 0.0), 0.0);
        // Already moved by 6: the measured top includes it, so the same want stays 6.
        assert_eq!(flyout_shift(8.0, 6.0), 6.0);
        assert_eq!(flyout_shift(-30.0, 0.0), 38.0);
    }

    use crate::theme::Theme;
    use castle_tokens::Appearance;
    use gpui::TestAppContext;

    /// A window with one menu (id "menu") whose left edge is `x`, an effort flyout open.
    struct Host {
        x: f32,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, cx: &mut gpui::Context<Self>) -> impl IntoElement {
            let theme = *cx.global::<Theme>();
            let spec = MenuSpec {
                rows: vec![MenuRow::new("Opus"), MenuRow::new("Sonnet")],
                submenus: vec![MenuSubmenu {
                    title: "Effort".into(),
                    value: Some("High".into()),
                    rows: vec![MenuRow::new("Low"), MenuRow::new("High")],
                    enabled: true,
                }],
                ..MenuSpec::default()
            };
            let view = MenuView {
                cursor: Some(MenuCursor::Submenu(0)),
                open_sub: Some(0),
                sub_cursor: Some(0),
                ..Default::default()
            };
            let handler: MenuHandler = Rc::new(|_, _, _| {});
            div().size_full().child(
                div()
                    .absolute()
                    .left(px(self.x))
                    .bottom(px(200.0))
                    .debug_selector(|| "panel-box".to_string())
                    .child(choice_menu("menu", &spec, &view, &theme, handler)),
            )
        }
    }

    /// The panel's and the flyout's frames once the second frame has used the first one's measure.
    fn frames_at(cx: &mut TestAppContext, x: f32) -> (Bounds<Pixels>, Bounds<Pixels>) {
        FRAMES.with(|f| f.borrow_mut().clear());
        cx.update(|cx| cx.set_global(Theme::new(Appearance::Light)));
        let (_view, vcx) = cx.add_window_view(move |_, _| Host { x });
        for _ in 0..3 {
            vcx.update(|window, _| window.refresh());
            vcx.run_until_parked();
        }
        (
            vcx.debug_bounds("panel-box").unwrap(),
            vcx.debug_bounds("menu-flyout-panel").unwrap(),
        )
    }

    #[gpui::test]
    fn the_flyout_hangs_left_of_the_panel_when_there_is_room(cx: &mut TestAppContext) {
        let (panel, flyout) = frames_at(cx, 600.0);
        assert!(
            flyout.right() <= panel.left(),
            "left of the panel: flyout {flyout:?}, panel {panel:?}"
        );
        assert!(
            (f32::from(panel.left() - flyout.right())
                - (metrics::FLYOUT_OVERLAP - metrics::PANEL_PADDING))
                .abs()
                < 1.0
        );
    }

    #[gpui::test]
    fn the_flyout_flips_right_of_the_panel_when_the_window_has_no_room_on_the_left(
        cx: &mut TestAppContext,
    ) {
        let (panel, flyout) = frames_at(cx, 40.0);
        assert!(
            flyout.left() >= panel.right(),
            "right of the panel: flyout {flyout:?}, panel {panel:?}"
        );
    }

    #[test]
    fn menu_keys_pick_move_and_close() {
        let rows = vec![
            MenuRow::new("Opus").key("1"),
            MenuRow::new("Sonnet").key("2"),
            MenuRow::new("Haiku").key("3"),
        ];
        let digit = |k: &str| row_for_digit(&rows, k);
        assert_eq!(menu_key("2", false, 3, None, digit), MenuKey::Pick(1));
        assert_eq!(
            menu_key("9", false, 3, None, digit),
            MenuKey::Ignore,
            "a digit with no row is not the menu's"
        );
        assert_eq!(
            menu_key("down", false, 3, None, digit),
            MenuKey::Move(Some(0))
        );
        assert_eq!(
            menu_key("up", false, 3, None, digit),
            MenuKey::Move(Some(2))
        );
        assert_eq!(
            menu_key("down", false, 3, Some(2), digit),
            MenuKey::Move(Some(0)),
            "wraps"
        );
        assert_eq!(
            menu_key("enter", false, 3, Some(1), digit),
            MenuKey::Pick(1)
        );
        assert_eq!(
            menu_key("enter", false, 3, None, digit),
            MenuKey::Ignore,
            "Return with nothing lit does nothing"
        );
        assert_eq!(menu_key("escape", false, 3, None, digit), MenuKey::Close);
        assert_eq!(menu_key("escape", true, 3, None, digit), MenuKey::Ignore);
        assert_eq!(menu_key("down", false, 0, None, digit), MenuKey::Move(None));
    }

    struct Probe;
    impl gpui::Render for Probe {
        fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            let mute = MenuSubmenu {
                title: "Mute".into(),
                value: None,
                rows: vec![MenuRow::new("For 1 hour")],
                enabled: true,
            };
            let spec = MenuSpec {
                rows: vec![
                    MenuRow::new("Copy path"),
                    MenuRow::new("Remove project").disabled(true),
                ],
                submenus: vec![mute],
                ..MenuSpec::default()
            };
            let theme = Theme::new(castle_tokens::Appearance::Light);
            choice_menu(
                "probe-menu",
                &spec,
                &MenuView {
                    open_sub: Some(0),
                    ..MenuView::default()
                },
                &theme,
                Rc::new(|_, _, _| {}),
            )
        }
    }

    /// A row of a kit menu is in the ids table as `linux.menu.<slug>`, with its enabled state (xrun presses the sidebar menus by it).
    #[gpui::test]
    fn a_menu_row_is_in_the_ids_table(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| cx.set_global(Theme::new(castle_tokens::Appearance::Light)));
        crate::test_id::enable();
        let (_, cx) = cx.add_window_view(|_, _| Probe);
        cx.simulate_resize(gpui::size(px(600.0), px(500.0)));
        cx.run_until_parked();
        let all = crate::test_id::snapshot();
        let copy = all
            .iter()
            .find(|e| e.id == "linux.menu.copy-path")
            .expect("the row is named by its title");
        let remove = all
            .iter()
            .find(|e| e.id == "linux.menu.remove-project")
            .expect("a disabled row is named too");
        assert_eq!(
            (copy.text.as_str(), copy.enabled, remove.enabled),
            ("Copy path", true, false)
        );
        assert!(copy.w > 0.0 && remove.y > copy.y);
        // The row that opens a flyout, and a row inside the flyout, are named the same way.
        assert!(
            all.iter()
                .any(|e| e.id == "linux.menu.mute" && e.text == "Mute"),
            "the submenu row"
        );
        assert!(
            all.iter().any(|e| e.id == "linux.menu.for-1-hour"),
            "a row of the flyout"
        );
    }
}
