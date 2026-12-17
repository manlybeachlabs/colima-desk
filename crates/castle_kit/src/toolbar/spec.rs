// Colima Desk's own: written for castle_kit (MIT).
//! The toolbar a page hands to the window's toolbar row (the Swift app's `pageToolbar`), and the compact mode that keeps every button
//! in view in a narrow window.
//!
//! A page builds a [`ToolbarSpec`] each time it renders: the buttons over the list column (`list_item`), the buttons that start the
//! detail column (`lead_item`, the `+`), the tabs, and the buttons at the trailing end (`tail_item`). The window draws them with
//! [`toolbar_cluster`], which fits a group of buttons into the room it is given:
//!
//! 1. **Full**: round icon buttons and capsules with their words.
//! 2. **Icon only**: a capsule shrinks to its icon (its words stay as the tooltip and the screen-reader label).
//! 3. **Overflow**: the buttons that still do not fit go behind a round "…" button, as menu rows with their words.
//!
//! The level is a function of the room and the buttons' widths ([`cluster_level`]), so it is the same on every platform.

use super::{item_element, ToolbarItem};
use crate::choice_menu::{choice_menu, MenuEvent, MenuHandler, MenuRow, MenuSpec, MenuView};
use crate::{
    label_button_width, test_id::TestIdExt as _, text_fit::text_width, toolbar_icon_button,
    ThemeExt as _,
};
use crate::{Button, ButtonRole};
use castle_tokens::{metrics::size::TOOLBAR_ROUND, TextStyle};
use gpui::{
    deferred, div, prelude::*, px, AnyElement, App, ClickEvent, ElementId, MouseButton,
    MouseDownEvent, SharedString, Window,
};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

/// The space between two buttons of a group.
pub const GAP: f32 = 8.0;

/// Builds the tabs each time the toolbar is drawn.
pub type TabsBuild = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

/// How a group of buttons is drawn in the room it has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClusterLevel {
    /// Every button as it is: capsules with their words.
    Full,
    /// Capsules shrunk to their icon.
    IconOnly,
    /// This many buttons (the ones that can fold, from the front) stay; the rest are in the "…" menu.
    Overflow(usize),
}

impl ToolbarItem {
    /// The width the button takes in the row, with its words (`compact` false) or as an icon only.
    pub fn width(&self, window: &Window, compact: bool) -> f32 {
        match self {
            ToolbarItem::Icon { .. } => TOOLBAR_ROUND,
            ToolbarItem::Label { label, .. } => {
                if compact {
                    TOOLBAR_ROUND
                } else {
                    label_button_width(text_width(window, label, TextStyle::Caption))
                }
            }
            ToolbarItem::Custom { width, .. } => *width,
        }
    }

    fn folds(&self) -> bool {
        !matches!(self, ToolbarItem::Custom { .. })
    }

    /// A capsule as a round icon button with the same id, icon and words.
    pub fn icon_only(self) -> Self {
        match self {
            ToolbarItem::Label {
                id,
                icon,
                label,
                chord,
                enabled,
                on_click,
            } => ToolbarItem::Icon {
                id,
                icon,
                label,
                chord,
                on: false,
                enabled,
                on_click,
            },
            other => other,
        }
    }

    fn signature(&self, h: &mut impl Hasher) {
        match self {
            ToolbarItem::Icon {
                id,
                icon,
                label,
                on,
                enabled,
                ..
            } => (0u8, id, icon, label, on, enabled).hash(h),
            ToolbarItem::Label {
                id,
                icon,
                label,
                enabled,
                ..
            } => (1u8, id, icon, label, enabled).hash(h),
            ToolbarItem::Custom { width, .. } => (2u8, width.to_bits()).hash(h),
        }
    }
}

/// The level a group of buttons is drawn at. `full` and `icon` are the buttons' widths with and without their words; `fold` says which
/// buttons may go into the menu (a custom button may not). Pure, so a test can check it without a window.
pub fn cluster_level(full: &[f32], icon: &[f32], fold: &[bool], available: f32) -> ClusterLevel {
    let row = |w: &[f32]| w.iter().sum::<f32>() + GAP * w.len().saturating_sub(1) as f32;
    if row(full) <= available + 0.5 {
        return ClusterLevel::Full;
    }
    if row(icon) <= available + 0.5 {
        return ClusterLevel::IconOnly;
    }
    // The "…" button takes a slot; keep the buttons that cannot fold, then as many foldable ones from the front as still fit.
    let fixed: f32 = icon
        .iter()
        .zip(fold)
        .filter(|(_, f)| !**f)
        .map(|(w, _)| *w + GAP)
        .sum();
    let mut room = available - TOOLBAR_ROUND - fixed;
    let mut kept = 0;
    for (w, f) in icon.iter().zip(fold) {
        if !*f {
            continue;
        }
        if room >= *w + GAP {
            room -= *w + GAP;
            kept += 1;
        } else {
            break;
        }
    }
    ClusterLevel::Overflow(kept)
}

/// What a page puts in the window's toolbar row.
#[derive(Clone, Default)]
pub struct ToolbarSpec {
    pub(crate) list: Vec<ToolbarItem>,
    pub(crate) lead: Vec<ToolbarItem>,
    pub(crate) tail: Vec<ToolbarItem>,
    pub(crate) tabs: Option<TabsBuild>,
    pub(crate) search: Option<TabsBuild>,
    /// What the tabs stand for in `signature` (the page names the tab set; the tab chosen is read live when they are drawn).
    pub(crate) tabs_key: SharedString,
    pub(crate) tabs_width: f32,
}

impl ToolbarSpec {
    pub fn new() -> Self {
        Self::default()
    }
    /// A button over the list column, right-aligned to its end (sort, refresh, prune).
    pub fn list_item(mut self, item: ToolbarItem) -> Self {
        self.list.push(item);
        self
    }
    /// A button that starts the detail column (the `+`).
    pub fn lead_item(mut self, item: ToolbarItem) -> Self {
        self.lead.push(item);
        self
    }
    /// A button at the trailing end (the actions of the chosen item).
    pub fn tail_item(mut self, item: ToolbarItem) -> Self {
        self.tail.push(item);
        self
    }
    /// The tabs, centred over the detail column. `key` names the tab set (a change of it redraws the window's toolbar); `width` is what they take.
    pub fn tabs(
        mut self,
        key: impl Into<SharedString>,
        width: f32,
        build: impl Fn(&mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        self.tabs_key = key.into();
        self.tabs_width = width;
        self.tabs = Some(Rc::new(build));
        self
    }
    /// The page's search field at the trailing end, before the open-window button (it is 220 points wide: `SEARCH_WIDTH`).
    pub fn search(mut self, build: impl Fn(&mut Window, &mut App) -> AnyElement + 'static) -> Self {
        self.search = Some(Rc::new(build));
        self
    }
    pub fn search_build(&self) -> Option<TabsBuild> {
        self.search.clone()
    }
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
            && self.lead.is_empty()
            && self.tail.is_empty()
            && self.tabs.is_none()
            && self.search.is_none()
    }
    pub fn list(&self) -> &[ToolbarItem] {
        &self.list
    }
    pub fn lead(&self) -> &[ToolbarItem] {
        &self.lead
    }
    pub fn tail(&self) -> &[ToolbarItem] {
        &self.tail
    }
    /// How wide the tabs are (`list_detail::tab_bar_width`).
    pub fn tabs_width(&self) -> f32 {
        self.tabs_width
    }
    pub fn tabs_build(&self) -> Option<TabsBuild> {
        self.tabs.clone()
    }
    /// The widths of a group with their words and as icons: the pieces `cluster_level` takes.
    pub fn widths(items: &[ToolbarItem], window: &Window) -> (Vec<f32>, Vec<f32>, Vec<bool>) {
        (
            items.iter().map(|i| i.width(window, false)).collect(),
            items.iter().map(|i| i.width(window, true)).collect(),
            items.iter().map(|i| i.folds()).collect(),
        )
    }
    /// A number that changes when what the toolbar shows changes (the buttons, their words, whether they are on or enabled, the tab
    /// set). The click handlers are not in it: a page puts new ones in every render, and the window draws with the latest.
    pub fn signature(&self) -> u64 {
        let mut h = DefaultHasher::new();
        for group in [&self.list, &self.lead, &self.tail] {
            group.len().hash(&mut h);
            for item in group {
                item.signature(&mut h);
            }
        }
        (self.tabs.is_some(), self.search.is_some(), &self.tabs_key).hash(&mut h);
        h.finish()
    }
}

/// A group of buttons in `available` points, as a row. `prefix` starts each button's test id (`containers` gives `containers-refresh`);
/// `key` is a stable id for the group (the "…" menu's open state is kept under it).
pub fn toolbar_cluster(
    key: &str,
    prefix: &str,
    items: &[ToolbarItem],
    available: f32,
    window: &mut Window,
    cx: &mut App,
) -> (AnyElement, f32) {
    let (full, icon, fold) = ToolbarSpec::widths(items, window);
    let level = cluster_level(&full, &icon, &fold, available);
    let width = cluster_width(&full, &icon, &fold, level);
    let row = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(GAP))
        .flex_none();
    match level {
        ClusterLevel::Full => (
            row.children(
                items
                    .iter()
                    .cloned()
                    .map(|i| item_element(prefix, i, window, cx)),
            )
            .into_any_element(),
            width,
        ),
        ClusterLevel::IconOnly => (
            row.children(
                items
                    .iter()
                    .cloned()
                    .map(|i| item_element(prefix, i.icon_only(), window, cx)),
            )
            .into_any_element(),
            width,
        ),
        ClusterLevel::Overflow(kept) => {
            let mut shown = row;
            let mut hidden: Vec<ToolbarItem> = Vec::new();
            let mut folded = 0;
            for item in items.iter().cloned() {
                if !item.folds() {
                    shown = shown.child(item_element(prefix, item, window, cx));
                } else if folded < kept {
                    folded += 1;
                    shown = shown.child(item_element(prefix, item.icon_only(), window, cx));
                } else {
                    hidden.push(item);
                }
            }
            (
                shown
                    .child(overflow_button(key, prefix, hidden, window, cx))
                    .into_any_element(),
                width,
            )
        }
    }
}

/// The width a group takes at `level`.
pub fn cluster_width(full: &[f32], icon: &[f32], fold: &[bool], level: ClusterLevel) -> f32 {
    let row = |w: Vec<f32>| w.iter().sum::<f32>() + GAP * w.len().saturating_sub(1) as f32;
    match level {
        ClusterLevel::Full => row(full.to_vec()),
        ClusterLevel::IconOnly => row(icon.to_vec()),
        ClusterLevel::Overflow(kept) => {
            let mut folded = 0;
            let mut shown = vec![TOOLBAR_ROUND];
            for (w, f) in icon.iter().zip(fold) {
                if !*f {
                    shown.push(*w);
                } else if folded < kept {
                    folded += 1;
                    shown.push(*w);
                }
            }
            row(shown)
        }
    }
}

/// What a press on an overflow row does.
pub type PickFn = Rc<dyn Fn(&mut Window, &mut App)>;

/// One row of an overflow menu.
#[derive(Clone)]
pub struct OverflowRow {
    pub label: SharedString,
    pub icon: Option<&'static str>,
    /// A check mark on the row (a switch that is on).
    pub checked: bool,
    /// A press on a row that is off does nothing.
    pub enabled: bool,
    pub on_pick: PickFn,
}

/// How the "…" button looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverflowLook {
    /// The raised round button of the window's toolbar.
    Toolbar,
    /// The 30 point round icon button of a tool row inside a pane.
    Round,
}

/// The round "…" button and its menu: one row per folded button, with its words. `test_id` is the button's id; the menu's is
/// `<test_id>-menu`. The open state is kept in the window under `key`.
pub fn overflow_more(
    key: &str,
    test_id: &str,
    rows: Vec<OverflowRow>,
    look: OverflowLook,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let theme = cx.theme();
    let open = window.use_keyed_state(
        ElementId::from(SharedString::from(format!("{key}-overflow-open"))),
        cx,
        |_, _| false,
    );
    let id = test_id.to_string();
    let is_open = *open.read(cx);
    let toggle = {
        let open = open.clone();
        move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
            open.update(cx, |o, cx| {
                *o = !*o;
                cx.notify();
            })
        }
    };
    let button = match look {
        OverflowLook::Toolbar => toolbar_icon_button(
            SharedString::from(id.clone()),
            "ellipsis",
            "More",
            is_open,
            1.0,
            &theme,
            window,
            cx,
        )
        .on_click(toggle)
        .test_id(id.clone())
        .text("More")
        .into_any_element(),
        OverflowLook::Round => Button::new(id.clone(), ButtonRole::RoundIcon)
            .glyph("ellipsis")
            .tip("More")
            .on(is_open)
            .on_click(toggle)
            .build(window, cx)
            .test_id(id.clone())
            .text("More")
            .into_any_element(),
    };
    let mut wrap = div().relative().flex_none().child(button);
    if is_open {
        let menu_rows: Vec<MenuRow> = rows
            .iter()
            .map(|r| {
                let mut row = MenuRow::new(r.label.clone()).checked(r.checked);
                row.icon = r.icon;
                row
            })
            .collect();
        let spec = MenuSpec {
            rows: menu_rows,
            ..Default::default()
        };
        let handler: MenuHandler = {
            let open = open.clone();
            Rc::new(move |ev, window, cx| {
                if let MenuEvent::Pick(i) = ev {
                    open.update(cx, |o, cx| {
                        *o = false;
                        cx.notify();
                    });
                    if let Some(row) = rows.get(i) {
                        if row.enabled {
                            (row.on_pick)(window, cx);
                        }
                    }
                }
            })
        };
        let backdrop = {
            let open = open.clone();
            div()
                .id(SharedString::from(format!("{id}-backdrop")))
                .absolute()
                .top(px(-400.0))
                .left(px(-3000.0))
                .w(px(6000.0))
                .h(px(4000.0))
                .occlude()
                .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, _, cx| {
                    open.update(cx, |o, cx| {
                        *o = false;
                        cx.notify();
                    })
                })
        };
        let side = match look {
            OverflowLook::Toolbar => TOOLBAR_ROUND,
            OverflowLook::Round => 30.0,
        };
        let menu = div()
            .absolute()
            .top(px(side + 4.0))
            .right_0()
            .w(px(200.0))
            .child(choice_menu(
                format!("{id}-menu"),
                &spec,
                &MenuView::default(),
                &theme,
                handler,
            ))
            .test_id(format!("{id}-menu"));
        wrap = wrap.child(deferred(
            div()
                .absolute()
                .top_0()
                .right_0()
                .child(backdrop)
                .child(menu),
        ));
    }
    wrap.into_any_element()
}

/// The "…" of a toolbar group: its folded buttons as menu rows.
fn overflow_button(
    key: &str,
    prefix: &str,
    hidden: Vec<ToolbarItem>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let rows: Vec<OverflowRow> = hidden
        .into_iter()
        .filter_map(|item| match item {
            ToolbarItem::Icon {
                label,
                icon,
                enabled,
                on,
                on_click,
                ..
            } => Some(OverflowRow {
                label,
                icon: Some(icon),
                checked: on,
                enabled,
                on_pick: Rc::new(move |w, c| on_click(&ClickEvent::default(), w, c)),
            }),
            ToolbarItem::Label {
                label,
                icon,
                enabled,
                on_click,
                ..
            } => Some(OverflowRow {
                label,
                icon: Some(icon),
                checked: false,
                enabled,
                on_pick: Rc::new(move |w, c| on_click(&ClickEvent::default(), w, c)),
            }),
            ToolbarItem::Custom { .. } => None,
        })
        .collect();
    overflow_more(
        key,
        &format!("{prefix}-overflow"),
        rows,
        OverflowLook::Toolbar,
        window,
        cx,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t_cluster_fits_in_full_when_there_is_room() {
        let level = cluster_level(&[40.0, 40.0, 120.0], &[40.0; 3], &[true; 3], 400.0);
        assert_eq!(level, ClusterLevel::Full);
    }

    #[test]
    fn t_cluster_shrinks_capsules_to_icons_first() {
        // 40 + 8 + 40 + 8 + 130 = 226 does not fit in 150; 3 icons are 40*3 + 16 = 136, which does.
        let level = cluster_level(&[40.0, 40.0, 130.0], &[40.0; 3], &[true; 3], 150.0);
        assert_eq!(level, ClusterLevel::IconOnly);
    }

    #[test]
    fn t_cluster_overflows_last_buttons_into_the_menu() {
        // Four icons need 184; in 120 the "…" takes 40 and two more buttons (48 each) fit: 40 + 2*48 = 136 > 120, so one stays.
        let level = cluster_level(&[40.0; 4], &[40.0; 4], &[true; 4], 120.0);
        assert_eq!(level, ClusterLevel::Overflow(1));
        let none = cluster_level(&[40.0; 4], &[40.0; 4], &[true; 4], 30.0);
        assert_eq!(none, ClusterLevel::Overflow(0));
    }

    #[test]
    fn t_cluster_keeps_a_custom_button_out_of_the_menu() {
        let level = cluster_level(
            &[60.0, 40.0, 40.0],
            &[60.0, 40.0, 40.0],
            &[false, true, true],
            110.0,
        );
        // The custom button (60 + 8) and the "…" (40) leave 2 points: no foldable button stays.
        assert_eq!(level, ClusterLevel::Overflow(0));
    }
}
