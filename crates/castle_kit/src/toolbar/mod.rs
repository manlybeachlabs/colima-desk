// Colima Desk's own: written for castle_kit (MIT).
//! The page toolbar (KIT-006): one row, 52 points tall, with the page title over a quiet subtitle, a slot for the target chip, then
//! to the trailing side the search field and the page's actions. A page draws it above its content; the shell's own toolbar parts
//! (sidebar toggle, window buttons) are not here.
//!
//! Test ids for a toolbar whose id is `containers`: `containers-title`, `containers-subtitle`, `containers-search` (the field),
//! `containers-<action>` for each action (`containers-refresh`, `containers-new`).

mod spec;
pub use spec::{
    cluster_level, cluster_width, overflow_more, toolbar_cluster, ClusterLevel, OverflowLook,
    OverflowRow, TabsBuild, ToolbarSpec, GAP,
};

use crate::{
    test_id::TestIdExt as _, text_style, toolbar_icon_button, toolbar_label_button, ThemeExt as _,
};
use castle_tokens::{color, TextStyle};
use gpui::{div, prelude::*, px, AnyElement, App, ClickEvent, IntoElement, SharedString, Window};
use std::rc::Rc;

/// The toolbar band's height (`PageToolbarMetrics.band`).
pub const BAND_HEIGHT: f32 = 52.0;
/// The space at the band's sides (`CastleSpace.pageMargin`).
pub const SIDE_INSET: f32 = castle_tokens::size::PAGE_MARGIN;
/// The search field's width.
pub const SEARCH_WIDTH: f32 = 220.0;

type Click = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Builds a custom toolbar element each time the toolbar is drawn.
pub type CustomBuild = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

/// One thing in the toolbar's action group.
#[derive(Clone)]
pub enum ToolbarItem {
    /// A round glass button with an icon (`refresh`).
    Icon {
        id: SharedString,
        icon: &'static str,
        label: SharedString,
        /// The shortcut, shown after the words in the tooltip.
        chord: Option<SharedString>,
        on: bool,
        enabled: bool,
        on_click: Click,
    },
    /// A glass capsule with an icon and words (`New`).
    Label {
        id: SharedString,
        icon: &'static str,
        label: SharedString,
        /// The shortcut, shown after the words in the tooltip once the button folds to an icon.
        chord: Option<SharedString>,
        enabled: bool,
        on_click: Click,
    },
    /// Anything else (a menu button): it says how wide it is, so the toolbar can tell when it fits.
    Custom { width: f32, build: CustomBuild },
}

impl ToolbarItem {
    /// A round icon button. `label` is its tooltip words and what a screen reader says.
    pub fn icon(
        id: impl Into<SharedString>,
        icon: &'static str,
        label: impl Into<SharedString>,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        ToolbarItem::Icon {
            id: id.into(),
            icon,
            label: label.into(),
            chord: None,
            on: false,
            enabled: true,
            on_click: Rc::new(on_click),
        }
    }
    /// A capsule with an icon and a label.
    pub fn label(
        id: impl Into<SharedString>,
        icon: &'static str,
        label: impl Into<SharedString>,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        ToolbarItem::Label {
            id: id.into(),
            icon,
            label: label.into(),
            chord: None,
            enabled: true,
            on_click: Rc::new(on_click),
        }
    }
    /// Anything else; `width` is what it takes in the row, in points. It never folds into the overflow menu's icon-only form.
    pub fn custom(
        width: f32,
        build: impl Fn(&mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        ToolbarItem::Custom {
            width,
            build: Rc::new(build),
        }
    }
    /// The shortcut of the action ("Ctrl+N"): the tooltip of the button shows it after the words.
    pub fn chord(mut self, value: impl Into<SharedString>) -> Self {
        match &mut self {
            ToolbarItem::Icon { chord, .. } | ToolbarItem::Label { chord, .. } => {
                *chord = Some(value.into())
            }
            ToolbarItem::Custom { .. } => {}
        }
        self
    }
    /// Draws the round button as held on (a toggle such as the search).
    pub fn on(mut self, value: bool) -> Self {
        if let ToolbarItem::Icon { on, .. } = &mut self {
            *on = value;
        }
        self
    }
    pub fn enabled(mut self, value: bool) -> Self {
        match &mut self {
            ToolbarItem::Icon { enabled, .. } | ToolbarItem::Label { enabled, .. } => {
                *enabled = value
            }
            ToolbarItem::Custom { .. } => {}
        }
        self
    }
}

/// The page toolbar. `PageToolbar::new("containers", "Containers").subtitle("20 running").chip(chip).search(&editor).item(..)`.
#[derive(IntoElement)]
pub struct PageToolbar {
    id: SharedString,
    title: SharedString,
    subtitle: Option<SharedString>,
    chip: Option<AnyElement>,
    search: Option<AnyElement>,
    items: Vec<ToolbarItem>,
    leading: Vec<AnyElement>,
    split: Option<f32>,
    list_items: Vec<ToolbarItem>,
    detail_leading: Vec<ToolbarItem>,
    tabs: Option<AnyElement>,
}

impl PageToolbar {
    pub fn new(id: impl Into<SharedString>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            subtitle: None,
            chip: None,
            search: None,
            items: Vec::new(),
            leading: Vec::new(),
            split: None,
            list_items: Vec::new(),
            detail_leading: Vec::new(),
            tabs: None,
        }
    }
    /// A quiet line after the title ("20 running").
    pub fn subtitle(mut self, subtitle: impl Into<SharedString>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }
    /// The target chip (`desk_ui`'s chip) after the title.
    pub fn chip(mut self, chip: impl IntoElement) -> Self {
        self.chip = Some(chip.into_any_element());
        self
    }
    /// The search field: the page makes the editor once (`new_single_line("Search", ..)`) and passes `text_field(&editor).icon("search")
    /// .build(window, cx)` each frame.
    pub fn search(mut self, field: impl IntoElement) -> Self {
        self.search = Some(field.into_any_element());
        self
    }
    pub fn item(mut self, item: ToolbarItem) -> Self {
        self.items.push(item);
        self
    }
    pub fn items(mut self, items: impl IntoIterator<Item = ToolbarItem>) -> Self {
        self.items.extend(items);
        self
    }
    /// The layout of a list-and-detail page: the row is split at the list column's width (352), as `Sources/CastleDesign/PageToolbar.swift`
    /// does: over the list the title block and `list_item`s (sort, refresh); over the detail `detail_item`s (New), the tabs centred, then
    /// `item`s (the actions of the selected item) at the trailing end.
    pub fn split(mut self, list_width: f32) -> Self {
        self.split = Some(list_width);
        self
    }
    /// A button at the end of the list column (split layout), or before the other actions (plain layout).
    pub fn list_item(mut self, item: ToolbarItem) -> Self {
        self.list_items.push(item);
        self
    }
    /// A button at the start of the detail column (the New button; split layout only).
    pub fn detail_item(mut self, item: ToolbarItem) -> Self {
        self.detail_leading.push(item);
        self
    }
    /// The tabs, centred over the detail (build them with `list_detail::tab_bar`).
    pub fn tabs(mut self, tabs: impl IntoElement) -> Self {
        self.tabs = Some(tabs.into_any_element());
        self
    }
    /// Something at the very start, before the title.
    pub fn leading(mut self, el: impl IntoElement) -> Self {
        self.leading.push(el.into_any_element());
        self
    }
}

/// The test id of a button: `<toolbar id>-<button id>` (`containers-refresh`), or the button's own id when it holds a dot
/// (`monitor.pause`: a page whose ids are dotted names its buttons whole).
fn full_id(toolbar: &str, item: &str) -> String {
    if item.contains('.') {
        item.to_string()
    } else {
        format!("{toolbar}-{item}")
    }
}

pub(crate) fn item_element(
    id: &str,
    item: ToolbarItem,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let theme = cx.theme();
    match item {
        ToolbarItem::Icon {
            id: item_id,
            icon,
            label,
            chord,
            on,
            enabled,
            on_click,
        } => {
            let full = full_id(id, &item_id);
            let tip = match &chord {
                Some(c) => crate::Tip::new(label.clone()).chord(c.clone()),
                None => crate::Tip::new(label.clone()),
            };
            let b = toolbar_icon_button(
                SharedString::from(full.clone()),
                icon,
                tip,
                on,
                1.0,
                &theme,
                window,
                cx,
            )
            .on_click(move |e, w, c| {
                if enabled {
                    on_click(e, w, c)
                }
            });
            // A button that does nothing looks like it (the one disabled opacity, as in Swift).
            let b = if enabled {
                b
            } else {
                b.opacity(castle_tokens::DISABLED_OPACITY)
            };
            b.test_id(full)
                .text(label)
                .enabled(enabled)
                .into_any_element()
        }
        ToolbarItem::Label {
            id: item_id,
            icon,
            label,
            enabled,
            on_click,
            ..
        } => {
            let full = full_id(id, &item_id);
            let b = toolbar_label_button(
                SharedString::from(full.clone()),
                icon,
                label.clone(),
                false,
                1.0,
                &theme,
                window,
                cx,
            )
            .on_click(move |e, w, c| {
                if enabled {
                    on_click(e, w, c)
                }
            });
            // A button that does nothing looks like it (the one disabled opacity, as in Swift).
            let b = if enabled {
                b
            } else {
                b.opacity(castle_tokens::DISABLED_OPACITY)
            };
            b.test_id(full)
                .text(label)
                .enabled(enabled)
                .into_any_element()
        }
        ToolbarItem::Custom { build, .. } => build(window, cx),
    }
}

impl RenderOnce for PageToolbar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let id = self.id;
        // The title block: the title over a quiet subtitle (the Swift page toolbar), or the title alone, centred.
        let mut title = div().flex().flex_col().justify_center().min_w_0().child(
            text_style(div(), TextStyle::CalloutSemibold)
                .text_color(theme.color(&color::TEXT))
                .whitespace_nowrap()
                .child(self.title.clone())
                .test_id(format!("{id}-title"))
                .text(self.title),
        );
        if let Some(sub) = self.subtitle {
            title = title.child(
                text_style(div(), TextStyle::Caption)
                    .text_color(theme.color(&color::TEXT2))
                    .whitespace_nowrap()
                    .child(sub.clone())
                    .test_id(format!("{id}-subtitle"))
                    .text(sub),
            );
        }
        let mut head = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(10.0))
            .min_w_0();
        for lead in self.leading {
            head = head.child(lead);
        }
        head = head.child(title);
        if let Some(chip) = self.chip {
            head = head.child(div().flex_none().child(chip));
        }
        let search = self.search.map(|field| {
            div()
                .flex_none()
                .w(px(SEARCH_WIDTH))
                .child(field)
                .test_id(format!("{id}-search"))
        });
        let row = || {
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .h(px(BAND_HEIGHT))
        };
        let band = div()
            .flex_none()
            .w_full()
            .h(px(BAND_HEIGHT))
            .flex()
            .flex_row()
            .items_center();
        match self.split {
            // One row over the list column and the detail column of a `ListDetail`.
            Some(list_width) => {
                let mut left = row()
                    .flex_none()
                    .w(px(list_width))
                    .pl(px(SIDE_INSET - 4.0))
                    .pr(px(8.0))
                    .child(head)
                    .child(div().flex_1());
                for item in self.list_items {
                    left = left.child(item_element(&id, item, window, cx));
                }
                let mut right = row().flex_1().min_w_0().px(px(8.0));
                for item in self.detail_leading {
                    right = right.child(item_element(&id, item, window, cx));
                }
                right = right.child(div().flex_1());
                if let Some(tabs) = self.tabs {
                    right = right.child(div().flex_none().child(tabs));
                }
                right = right.child(div().flex_1());
                if let Some(s) = search {
                    right = right.child(s);
                }
                for item in self.items {
                    right = right.child(item_element(&id, item, window, cx));
                }
                band.child(left).child(right)
            }
            // A page with no detail: the title, then to the trailing side the search and the actions.
            None => {
                let mut all = row()
                    .flex_1()
                    .min_w_0()
                    .px(px(SIDE_INSET))
                    .child(head)
                    .child(div().flex_1());
                if let Some(tabs) = self.tabs {
                    all = all.child(div().flex_none().child(tabs));
                }
                if let Some(s) = search {
                    all = all.child(s);
                }
                for item in self.list_items.into_iter().chain(self.items) {
                    all = all.child(item_element(&id, item, window, cx));
                }
                band.child(all)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{test_id, Theme};
    use castle_tokens::Appearance;
    use gpui::{point, px, size, Context, Modifiers, Render, TestAppContext};
    use std::cell::Cell;

    struct Host(Rc<Cell<u32>>);
    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let n = self.0.clone();
            PageToolbar::new("p", "Containers")
                .subtitle("3 running")
                .chip(div().child("chip"))
                .search(div().h(px(30.0)).child("search"))
                .item(ToolbarItem::icon(
                    "refresh",
                    "refresh-cw",
                    "Refresh",
                    move |_, _, _| n.set(n.get() + 1),
                ))
                .item(ToolbarItem::label("new", "plus", "New", |_, _, _| {}))
        }
    }

    #[gpui::test]
    fn the_toolbar_is_one_row_with_every_part(cx: &mut TestAppContext) {
        test_id::enable();
        cx.update(|app| app.set_global(Theme::new(Appearance::Light)));
        let hits = Rc::new(Cell::new(0));
        let h = hits.clone();
        let (_, vcx) = cx.add_window_view(move |_, _| Host(h));
        vcx.simulate_resize(size(px(1000.0), px(200.0)));
        vcx.run_until_parked();
        let at = |id: &str| {
            test_id::snapshot()
                .into_iter()
                .rev()
                .find(|e| e.id == id)
                .unwrap_or_else(|| panic!("{id}"))
        };
        let title = at("p-title");
        let sub = at("p-subtitle");
        let search = at("p-search");
        let refresh = at("p-refresh");
        let new = at("p-new");
        // The subtitle stands under the title, at its start; then the search and the actions, left to right.
        assert!(sub.y > title.y && (sub.x - title.x).abs() < 1.0);
        assert!(title.x < search.x && search.x < refresh.x && refresh.x < new.x);
        for e in [&title, &search, &refresh, &new] {
            let mid = e.y + e.h / 2.0;
            assert!(
                (mid - BAND_HEIGHT / 2.0).abs() < 12.0,
                "{} sits in the one row (y {mid})",
                e.id
            );
        }
        assert!(
            sub.y + sub.h <= BAND_HEIGHT,
            "the two title lines fit the band"
        );
        vcx.simulate_click(
            point(px(refresh.x + 5.0), px(refresh.y + 5.0)),
            Modifiers::default(),
        );
        assert_eq!(hits.get(), 1);
    }
}
