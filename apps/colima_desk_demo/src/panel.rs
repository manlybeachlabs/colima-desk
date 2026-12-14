// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Scenarios window: every scenario of this system by group, the one on show checked, and Start Again. A press on a row switches the
//! main window to that scenario. Test ids: `demo.scenario.<id>` per row, `demo.again`, `demo.current`.

use crate::scenarios::{self, Group};
use crate::Demo;
use castle_kit::test_id::TestIdExt as _;
use castle_kit::{icon, section_label, text_style, Button, ButtonRole, Theme, ThemeExt as _};
use castle_tokens::{color, TextStyle};
use gpui::{
    div, prelude::*, px, size, App, Bounds, Context, Pixels, Point, TitlebarOptions, Window,
    WindowBounds, WindowHandle, WindowOptions,
};
use std::rc::{Rc, Weak};

pub const SIZE: (f32, f32) = (380.0, 720.0);

pub struct ScenarioPanel {
    demo: Weak<Demo>,
    scroll: gpui::ScrollHandle,
}

/// Opens the window: on the right of the main window (`beside`) when it fits, else centred.
pub fn open(
    demo: Weak<Demo>,
    beside: Option<Bounds<Pixels>>,
    cx: &mut App,
) -> Result<WindowHandle<ScenarioPanel>, String> {
    let (w, h) = SIZE;
    let bounds = match beside {
        Some(main) => {
            let origin = Point::new(main.origin.x + main.size.width + px(12.0), main.origin.y);
            Bounds::new(origin, size(px(w), px(h)))
        }
        None => Bounds::centered(None, size(px(w), px(h)), cx),
    };
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(320.0), px(360.0))),
        titlebar: Some(TitlebarOptions {
            title: Some("Scenarios — Colima Desk Demo".into()),
            ..Default::default()
        }),
        app_id: Some("colima-desk-demo".into()),
        ..Default::default()
    };
    cx.open_window(options, move |_, cx| {
        cx.new(|_| ScenarioPanel {
            demo,
            scroll: gpui::ScrollHandle::new(),
        })
    })
    .map_err(|e| format!("{e:#}"))
}

fn row(
    demo: &Rc<Demo>,
    s: &'static scenarios::Scenario,
    on: bool,
    theme: &Theme,
) -> impl IntoElement {
    let ink = theme.color(&color::TEXT);
    let quiet = theme.color(&color::TEXT2);
    let fill = theme.color(&color::LIST_SELECTED);
    let hover = theme.color(&color::ROW_HOVER);
    let accent = theme.color(&color::ACCENT);
    let demo = demo.clone();
    div()
        .id(format!("demo.scenario.{}", s.id))
        .flex()
        .flex_row()
        .items_start()
        .gap(px(8.0))
        .px(px(10.0))
        .py(px(7.0))
        .rounded(px(castle_tokens::metrics::RADIUS_CONTROL))
        .cursor_pointer()
        .when(on, |d| d.bg(fill))
        .when(!on, |d| d.hover(move |d| d.bg(hover)))
        .on_click(move |_, _, cx| {
            let demo = demo.clone();
            cx.defer(move |cx| demo.choose(s, cx));
        })
        .child(
            div()
                .w(px(14.0))
                .pt(px(2.0))
                .flex_none()
                .when(on, |d| d.child(icon("check", 13.0, accent))),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(2.0))
                .child(
                    text_style(div(), TextStyle::BodyMedium)
                        .text_color(ink)
                        .child(s.title),
                )
                .child(
                    text_style(div(), TextStyle::Caption)
                        .text_color(quiet)
                        .child(s.about),
                ),
        )
        .test_id(format!("demo.scenario.{}", s.id))
        .text(s.title)
}

impl Render for ScenarioPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let Some(demo) = self.demo.upgrade() else {
            return div().into_any_element();
        };
        let current = demo.current();
        let mut list = div()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .px(px(10.0))
            .pb(px(16.0));
        for group in Group::ALL {
            let rows: Vec<_> = scenarios::offered(demo.host)
                .into_iter()
                .filter(|s| s.group == group)
                .collect();
            if rows.is_empty() {
                continue;
            }
            list = list.child(
                div()
                    .px(px(10.0))
                    .pt(px(14.0))
                    .pb(px(4.0))
                    .child(section_label(group.title(), None, &theme)),
            );
            for s in rows {
                list = list.child(row(&demo, s, s.id == current.id, &theme));
            }
        }
        let again = {
            let demo = demo.clone();
            Button::new("demo.again", ButtonRole::Secondary)
                .label("Start Again")
                .on_click(move |_, _, cx| {
                    let demo = demo.clone();
                    cx.defer(move |cx| demo.choose(demo.current(), cx));
                })
                .build(window, cx)
                .test_id("demo.again")
                .text("Start Again")
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.color(&color::PAGE))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .px(px(20.0))
                    .pt(px(16.0))
                    .pb(px(12.0))
                    .border_b_1()
                    .border_color(theme.color(&color::SEP))
                    .child(
                        text_style(div(), TextStyle::CalloutSemibold)
                            .text_color(theme.color(&color::TEXT))
                            .child("Colima Desk Demo"),
                    )
                    .child(
                        text_style(div(), TextStyle::Caption)
                            .text_color(theme.color(&color::TEXT2))
                            .child("Made-up engines: nothing on this computer is read or changed. Choose a scenario and the window starts again on it."),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .pt(px(4.0))
                            .child(
                                text_style(div(), TextStyle::Caption)
                                    .text_color(theme.color(&color::TEXT3))
                                    .child(format!("Now: {}", current.title))
                                    .test_id("demo.current")
                                    .text(current.title),
                            )
                            .child(again),
                    ),
            )
            .child(
                div()
                    .id("demo.list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .child(list),
            )
            .into_any_element()
    }
}
