// Colima Desk's own: written for castle_kit (MIT).
//! The gallery section of the data table, the list-and-detail layout and the page toolbar (KIT-T2), every state:
//! `gallery --section table`.

use castle_kit::{
    list_detail::{DetailTab, ListDetail, ListDetailState},
    new_single_line,
    table::{
        mono_cell, secondary_cell, status_cell, text_cell, Align, ClickMods, Column, RowAction,
        SortDir, Table, TableEvent, TableRow, TableState,
    },
    text_field, text_style,
    toolbar::{PageToolbar, ToolbarItem},
    EmptyState, MenuRow, StatusShape, ThemeExt as _,
};
use castle_tokens::{color, metrics, TextStyle};
use gpui::{
    div, prelude::*, px, AnyElement, Context, Entity, IntoElement, Render, SharedString, Window,
};
use std::rc::Rc;

#[derive(Clone)]
pub struct Container {
    pub name: SharedString,
    pub group: Option<&'static str>,
    pub image: SharedString,
    pub status: &'static str,
    pub ports: SharedString,
    pub age: u32,
}

pub fn fake(n: usize) -> Vec<Container> {
    let groups = [Some("blog"), Some("metrics"), Some("shop"), None];
    let images = [
        "nginx:1.27",
        "postgres:16",
        "redis:7",
        "grafana:11",
        "node:22",
        "traefik:3",
    ];
    (0..n)
        .map(|i| Container {
            name: format!(
                "{}-{:04}",
                ["web", "db", "cache", "worker", "proxy"][i % 5],
                i
            )
            .into(),
            group: groups[(i * 7 / 3) % 4].filter(|_| i < n),
            image: images[i % 6].into(),
            status: ["Running", "Stopped", "Paused", "Starting", "Error"][(i * 3 / 2) % 5],
            ports: if i % 3 == 0 {
                format!("{}:80", 8000 + i % 900).into()
            } else {
                "".into()
            },
            age: (i as u32 * 37) % 900,
        })
        .collect()
}

fn shape(status: &str) -> StatusShape {
    match status {
        "Running" => StatusShape::Dot,
        "Paused" => StatusShape::Bars,
        "Starting" => StatusShape::Arc,
        "Error" => StatusShape::Triangle,
        _ => StatusShape::Ring,
    }
}

pub fn columns(compact: bool) -> Vec<Column> {
    if compact {
        return vec![
            Column::new("name", "Name").grow().min_width(120.0),
            Column::new("status", "Status").width(96.0),
        ];
    }
    vec![
        Column::new("name", "Name").grow().min_width(140.0),
        Column::new("status", "Status").width(100.0),
        Column::new("image", "Image").width(110.0),
        Column::new("ports", "Ports").width(90.0).sortable(false),
        Column::new("age", "Age").width(60.0).align(Align::End),
    ]
}

pub struct DemoTable {
    pub data: Vec<Container>,
    pub rows: Rc<[TableRow]>,
    pub state: Entity<TableState>,
}

impl DemoTable {
    pub fn new(data: Vec<Container>, cx: &mut Context<TableGallery>) -> Self {
        let state = cx.new(TableState::new);
        cx.observe(&state, |_, _, cx| cx.notify()).detach();
        let mut me = Self {
            rows: Rc::from(Vec::new()),
            data,
            state,
        };
        me.resort(None);
        me
    }
    pub fn resort(&mut self, sort: Option<(&str, SortDir)>) {
        if let Some((col, dir)) = sort {
            self.data.sort_by(|a, b| {
                let o = match col {
                    "name" => a.name.cmp(&b.name),
                    "status" => a.status.cmp(b.status),
                    "image" => a.image.cmp(&b.image),
                    "age" => a.age.cmp(&b.age),
                    _ => std::cmp::Ordering::Equal,
                };
                if dir == SortDir::Descending {
                    o.reverse()
                } else {
                    o
                }
            });
        }
        // Rows of one group sit together: the group's name orders them first, the order inside stays.
        self.data
            .sort_by_key(|c| c.group.map(|g| g.to_string()).unwrap_or_else(|| "~".into()));
        self.rows = self
            .data
            .iter()
            .map(|c| match c.group {
                Some(g) => TableRow::new(c.name.clone()).group(g),
                None => TableRow::new(c.name.clone()),
            })
            .collect::<Vec<_>>()
            .into();
    }
    pub fn view(&self, id: &str, empty: bool) -> Table {
        self.view_with(id, empty, false)
    }
    pub fn view_with(&self, id: &str, empty: bool, compact: bool) -> Table {
        let data: Rc<Vec<Container>> = Rc::new(self.data.clone());
        let by_name: Rc<std::collections::HashMap<SharedString, usize>> = Rc::new(
            self.data
                .iter()
                .enumerate()
                .map(|(i, c)| (c.name.clone(), i))
                .collect(),
        );
        let mut t = Table::new(id.to_string(), &self.state)
            .columns(columns(compact))
            .rows(if empty {
                Rc::from(Vec::new())
            } else {
                self.rows.clone()
            })
            .cell(move |key, col, _, cx| {
                let c = &data[by_name[key]];
                match col {
                    "name" => text_cell(c.name.clone(), cx),
                    "status" => status_cell(format!("st-{key}"), shape(c.status), c.status, cx),
                    "image" => mono_cell(c.image.clone(), cx),
                    "ports" => mono_cell(c.ports.clone(), cx),
                    _ => secondary_cell(format!("{}d", c.age), cx),
                }
            })
            .row_actions(|_, _| {
                vec![
                    RowAction::new("stop", "stop-fill", "Stop"),
                    RowAction::new("delete", "trash", "Delete"),
                ]
            })
            .context_menu(|keys, _| {
                vec![
                    MenuRow::new(if keys.len() > 1 { "Stop all" } else { "Stop" }),
                    MenuRow::new("Restart"),
                    MenuRow::new("Delete").danger(true).group(None),
                ]
            })
            .group_label(|g, _| g.to_string().into());
        if empty {
            t = t.empty_state(
                EmptyState::new("gallery-empty", "No containers")
                    .glyph("box")
                    .message("Run a container and it shows here."),
            );
        }
        t
    }
}

pub struct TableGallery {
    sorted: DemoTable,
    selected: DemoTable,
    hover_menu: DemoTable,
    empty: DemoTable,
    big: DemoTable,
    resource: DemoTable,
    list_state: Entity<ListDetailState>,
    list_table: DemoTable,
    search: castle_kit::FieldEditor,
}

impl TableGallery {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut sorted = DemoTable::new(fake(200), cx);
        sorted.state.update(cx, |s, cx| {
            s.set_sort(
                Some(castle_kit::table::Sort {
                    column: "image".into(),
                    dir: SortDir::Descending,
                }),
                cx,
            )
        });
        sorted.resort(Some(("image", SortDir::Descending)));
        let selected = DemoTable::new(fake(200), cx);
        {
            let rows = selected.rows.clone();
            selected.state.update(cx, |s, cx| {
                let keys: Vec<SharedString> = rows.iter().map(|r| r.key.clone()).collect();
                s.click_row(&keys[1], ClickMods::default(), &rows, cx);
                s.click_row(
                    &keys[3],
                    ClickMods {
                        range: true,
                        toggle: false,
                    },
                    &rows,
                    cx,
                );
                s.set_collapsed("shop", true, cx);
            });
        }
        let hover_menu = DemoTable::new(fake(60), cx);
        {
            let rows = hover_menu.rows.clone();
            hover_menu.state.update(cx, |s, cx| {
                s.click_row(&rows[2].key.clone(), ClickMods::default(), &rows, cx);
                s.set_hovered(Some(rows[5].key.clone()), cx);
                s.open_menu(
                    &rows[2].key.clone(),
                    &rows,
                    gpui::point(px(150.0), px(720.0)),
                    cx,
                );
            });
        }
        let empty = DemoTable::new(fake(0), cx);
        let big = DemoTable::new(fake(10_000), cx);
        let resource = DemoTable::new(fake(40), cx);
        {
            let rows = resource.rows.clone();
            resource.state.update(cx, |s, cx| {
                s.click_row(&rows[2].key.clone(), ClickMods::default(), &rows, cx)
            });
        }
        let list_state = cx.new(ListDetailState::new);
        let list_table = DemoTable::new(fake(12), cx);
        list_table.state.update(cx, |s, cx| {
            s.select(&list_table.rows[1].key.clone(), cx);
        });
        let focus = list_table.state.read(cx).focus_handle().clone();
        list_state.update(cx, |s, _| s.set_list_focus(focus));
        cx.observe(&list_state, |_, _, cx| cx.notify()).detach();
        let search = new_single_line("Search", window, cx);
        let mut me = Self {
            sorted,
            selected,
            hover_menu,
            empty,
            big,
            resource,
            list_state,
            list_table,
            search,
        };
        for (ix, state) in [me.sorted.state.clone(), me.big.state.clone()]
            .into_iter()
            .enumerate()
        {
            cx.subscribe(&state, move |this, _, ev: &TableEvent, cx| {
                if let TableEvent::SortChanged(s) = ev {
                    let t = if ix == 0 {
                        &mut this.sorted
                    } else {
                        &mut this.big
                    };
                    t.resort(Some((&s.column, s.dir)));
                    cx.notify();
                }
            })
            .detach();
        }
        me.big.resort(None);
        me
    }
}

fn card(
    title: &str,
    theme: &castle_kit::Theme,
    w: f32,
    h: f32,
    body: impl IntoElement,
) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap(px(metrics::S4))
        .child(
            div().pl(px(metrics::S4)).child(
                text_style(div(), TextStyle::CaptionSemibold)
                    .text_color(theme.color(&color::TEXT2))
                    .child(title.to_string()),
            ),
        )
        .child(
            div()
                .w(px(w))
                .h(px(h))
                .rounded(px(metrics::RADIUS_CARD))
                .bg(theme.color(&color::CARD))
                .border(px(0.5))
                .border_color(theme.color(&color::SEP))
                .overflow_hidden()
                .child(body),
        )
}

impl Render for TableGallery {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let search = text_field(&self.search).icon("search").build(window, cx);
        let bar_full = PageToolbar::new("containers", "Containers")
            .subtitle("20 running")
            .chip(
                div()
                    .px(px(10.0))
                    .py(px(3.0))
                    .rounded(px(10.0))
                    .bg(theme.color(&color::FILL))
                    .child(text_style(div(), TextStyle::Caption).child("colima: default")),
            )
            .search(search)
            .item(ToolbarItem::icon(
                "refresh",
                "refresh-cw",
                "Refresh",
                |_, _, _| {},
            ))
            .item(ToolbarItem::label("new", "plus", "New", |_, _, _| {}));
        let bar_min = PageToolbar::new("images", "Images")
            .item(ToolbarItem::icon("refresh", "refresh-cw", "Refresh", |_, _, _| {}).on(true))
            .item(ToolbarItem::icon("filter", "funnel", "Filter", |_, _, _| {}).enabled(false));

        let split_bar = PageToolbar::new("containers", "Containers")
            .subtitle("default · 14 running")
            .split(castle_kit::list_detail::LIST_WIDTH)
            .list_item(ToolbarItem::icon(
                "filter",
                "list-filter-sf",
                "Sort and filter",
                |_, _, _| {},
            ))
            .list_item(ToolbarItem::icon(
                "refresh",
                "refresh-cw",
                "Refresh",
                |_, _, _| {},
            ))
            .detail_item(ToolbarItem::icon(
                "new",
                "plus",
                "New container",
                |_, _, _| {},
            ))
            .tabs(castle_kit::list_detail::tab_bar(
                "containers",
                &self.list_state,
                &["Info", "Stats", "Logs", "Terminal", "Files"]
                    .map(|t| DetailTab::new(t.to_lowercase(), t)),
                window,
                cx,
            ))
            .item(ToolbarItem::icon(
                "window",
                "panel-right",
                "Open in new window",
                |_, _, _| {},
            ));
        let detail_pane = div().p(px(24.0)).child(
            text_style(div(), TextStyle::Body)
                .text_color(theme.color(&color::TEXT))
                .child("web-0001 · Info"),
        );
        let tabs = ["Info", "Logs", "Terminal", "Stats", "Files"]
            .map(|t| DetailTab::new(t.to_lowercase(), t));
        let ld_open = ListDetail::new("containers", &self.list_state)
            .list(self.list_table.view_with("ld", false, true))
            .detail(Some(detail_pane))
            .tabs(tabs.clone());
        let ld_empty = ListDetail::new("images", &self.list_state)
            .list(self.empty.view_with("ld2", true, true))
            .detail(None::<AnyElement>);

        div()
            .size_full()
            .bg(theme.color(&color::PAGE))
            .p(px(24.0))
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(card(
                "Page toolbar: title, subtitle, target chip, search, actions",
                &theme,
                1232.0,
                52.0,
                bar_full,
            ))
            .child(card(
                "Page toolbar, list-and-detail split (title block and list buttons over the list, New, tabs and actions over the detail)",
                &theme,
                1232.0,
                52.0,
                split_bar,
            ))
            .child(card(
                "Page toolbar: title and two actions (one on, one disabled)",
                &theme,
                1232.0,
                52.0,
                bar_min,
            ))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(16.0))
                    .child(card(
                        "Table: sorted by Image descending, 200 rows",
                        &theme,
                        604.0,
                        330.0,
                        self.sorted.view("t-sorted", false),
                    ))
                    .child(card(
                        "Table: rows 2 to 4 selected, shop folded",
                        &theme,
                        604.0,
                        330.0,
                        self.selected.view("t-selected", false),
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(16.0))
                    .child(card(
                        "Table: row 6 hovered (actions), row 3 selected, context menu open",
                        &theme,
                        604.0,
                        330.0,
                        self.hover_menu.view("t-menu", false),
                    ))
                    .child(card(
                        "Table: empty",
                        &theme,
                        604.0,
                        330.0,
                        self.empty.view("t-empty", true),
                    )),
            )
            .child(card(
                "Table: 10,000 rows (scroll)",
                &theme,
                1232.0,
                330.0,
                self.big.view("t-big", false),
            ))
            .child(card(
                "Resource list (the Containers look): 48 pt rows, tile and two lines, buttons, project header",
                &theme,
                400.0,
                420.0,
                self.resource.resource_view("t-res"),
            ))
            .child(card(
                "List and detail: row selected, tab bar",
                &theme,
                1232.0,
                330.0,
                ld_open,
            ))
            .child(card(
                "List and detail: nothing selected",
                &theme,
                1232.0,
                200.0,
                ld_empty,
            ))
    }
}

/// The window's root: the whole gallery, or this section.
pub struct Root(pub gpui::AnyView);

impl Render for Root {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.0.clone()
    }
}
