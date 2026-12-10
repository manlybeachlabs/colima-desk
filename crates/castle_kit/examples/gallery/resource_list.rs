// Colima Desk's own: written for castle_kit (MIT).
//! The Containers page's look on the table: a 48 pt row of a colour tile with a status dot, the name over the image and buttons at the
//! end; a group header with the project's glyph, its name, "running/all" and its buttons; no column titles.

use crate::table_section::{Container, DemoTable};
use castle_kit::{
    table::{Column, GroupHead, RowAction, Table},
    text_style, ThemeExt as _,
};
use castle_tokens::{color, TextStyle};
use gpui::{div, prelude::*, px, SharedString};
use std::{collections::HashMap, rc::Rc};

impl DemoTable {
    pub fn resource_view(&self, id: &str) -> Table {
        let data: Rc<Vec<Container>> = Rc::new(self.data.clone());
        let by_name: Rc<HashMap<SharedString, usize>> = Rc::new(
            self.data
                .iter()
                .enumerate()
                .map(|(i, c)| (c.name.clone(), i))
                .collect(),
        );
        let counts: Rc<HashMap<&'static str, (usize, usize)>> = Rc::new({
            let mut m = HashMap::new();
            for c in &self.data {
                if let Some(g) = c.group {
                    let e = m.entry(g).or_insert((0, 0));
                    e.1 += 1;
                    if c.status == "Running" {
                        e.0 += 1;
                    }
                }
            }
            m
        });
        Table::new(id.to_string(), &self.state)
            .columns([Column::new("name", "Name").grow().sortable(false)])
            .rows(self.rows.clone())
            .header(false)
            .row_height(48.0)
            .actions_always(true)
            .cell(move |key, _, _, cx| {
                let c = &data[by_name[key]];
                let theme = cx.theme();
                let tile =
                    [&color::ORANGE, &color::GREEN, &color::RED, &color::ACCENT][c.name.len() % 4];
                let dot = if c.status == "Running" {
                    &color::GREEN
                } else {
                    &color::GRAY
                };
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .min_w_0()
                    .child(
                        div()
                            .relative()
                            .flex_none()
                            .size(px(28.0))
                            .rounded(px(7.0))
                            .bg(theme.color(tile))
                            .child(
                                div()
                                    .absolute()
                                    .right(px(-2.0))
                                    .bottom(px(-2.0))
                                    .size(px(9.0))
                                    .rounded_full()
                                    .border(px(1.5))
                                    .border_color(theme.color(&color::CARD))
                                    .bg(theme.color(dot)),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .child(
                                text_style(div(), TextStyle::BodyMedium)
                                    .text_color(theme.color(&color::TEXT))
                                    .child(c.name.clone()),
                            )
                            .child(
                                text_style(div(), TextStyle::Caption)
                                    .text_color(theme.color(&color::TEXT2))
                                    .child(c.image.clone()),
                            ),
                    )
                    .into_any_element()
            })
            .row_actions(|_, _| {
                vec![
                    RowAction::new("stop", "stop-fill", "Stop"),
                    RowAction::new("delete", "trash", "Delete"),
                ]
            })
            .group_head(move |g, _, _, _| {
                let (run, all) = counts.get(g).copied().unwrap_or((0, 0));
                GroupHead::new(g.to_string())
                    .leading(castle_kit::icon("layers", 18.0, gpui::rgb(0x3C9A5F).into()))
                    .trailing(format!("{run}/{all}"))
                    .action(RowAction::new("stop", "stop-fill", "Stop all"))
                    .action(RowAction::new("delete", "trash", "Delete all"))
            })
    }
}
