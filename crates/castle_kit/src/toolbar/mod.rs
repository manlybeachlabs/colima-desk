// Colima Desk's own: written for castle_kit (MIT).
//! The page toolbar (KIT-006): one row, 52 points tall, with the page title (and a quiet subtitle), a slot for the target chip, then
//! to the trailing side the search field and the page's actions. A page draws it above its content; the shell's own toolbar parts
//! (sidebar toggle, window buttons) are not here.
//!
//! Test ids for a toolbar whose id is `containers`: `containers-title`, `containers-subtitle`, `containers-search` (the field),
//! `containers-<action>` for each action (`containers-refresh`, `containers-new`).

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

/// One thing in the toolbar's action group.
pub enum ToolbarItem {
    /// A round glass button with an icon (`refresh`).
    Icon {
        id: SharedString,
        icon: &'static str,
        label: SharedString,
        on: bool,
        enabled: bool,
        on_click: Click,
    },
    /// A glass capsule with an icon and words (`New`).
    Label {
        id: SharedString,
        icon: &'static str,
        label: SharedString,
        enabled: bool,
        on_click: Click,
    },
    /// Anything else (a menu button, the tabs).
    Custom(AnyElement),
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
            enabled: true,
            on_click: Rc::new(on_click),
        }
    }
    pub fn custom(el: impl IntoElement) -> Self {
        ToolbarItem::Custom(el.into_any_element())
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
            ToolbarItem::Custom(_) => {}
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
    /// Something at the very start, before the title.
    pub fn leading(mut self, el: impl IntoElement) -> Self {
        self.leading.push(el.into_any_element());
        self
    }
}

impl RenderOnce for PageToolbar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let id = self.id;
        let mut title = div()
            .flex()
            .flex_row()
            .items_baseline()
            .gap(px(8.0))
            .min_w_0()
            .child(
                text_style(div(), TextStyle::Title)
                    .text_color(theme.color(&color::TEXT))
                    .whitespace_nowrap()
                    .child(self.title.clone())
                    .test_id(format!("{id}-title"))
                    .text(self.title),
            );
        if let Some(sub) = self.subtitle {
            title = title.child(
                text_style(div(), TextStyle::Body)
                    .text_color(theme.color(&color::TEXT2))
                    .whitespace_nowrap()
                    .child(sub.clone())
                    .test_id(format!("{id}-subtitle"))
                    .text(sub),
            );
        }
        let mut band = div()
            .flex_none()
            .w_full()
            .h(px(BAND_HEIGHT))
            .px(px(SIDE_INSET))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(12.0));
        for lead in self.leading {
            band = band.child(lead);
        }
        band = band.child(title);
        if let Some(chip) = self.chip {
            band = band.child(div().flex_none().child(chip));
        }
        band = band.child(div().flex_1());
        if let Some(field) = self.search {
            band = band.child(
                div()
                    .flex_none()
                    .w(px(SEARCH_WIDTH))
                    .child(field)
                    .test_id(format!("{id}-search")),
            );
        }
        for item in self.items {
            band = band.child(match item {
                ToolbarItem::Icon {
                    id: item_id,
                    icon,
                    label,
                    on,
                    enabled,
                    on_click,
                } => {
                    let full = format!("{id}-{item_id}");
                    let b = toolbar_icon_button(
                        SharedString::from(full.clone()),
                        icon,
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
                } => {
                    let full = format!("{id}-{item_id}");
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
                    b.test_id(full)
                        .text(label)
                        .enabled(enabled)
                        .into_any_element()
                }
                ToolbarItem::Custom(el) => el,
            });
        }
        band
    }
}
