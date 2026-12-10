// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The lists of the Kubernetes pages: the pods table (name over namespace, status, age; finished pods folded at the end) and the services
//! table (name over type and ports, an Open button), on the kit's data table with no column titles.

use super::page::KubePage;
use castle_kit::{
    table::{secondary_cell, status_cell, Align, Column, GroupHead, Table, TableRow},
    test_id::TestIdExt as _,
    text_style, Button, ButtonRole, ButtonSize, StatusShape, ThemeExt as _,
};
use castle_tokens::{color, TextStyle};
use desk_state::kube::{
    age, cannot_open, open_port_of, ports_of, status_of, KubeAction, KubeState, PodShape, Section,
};
use gpui::{div, prelude::*, AnyElement, App, Context, SharedString, WeakEntity, Window};
use std::rc::Rc;

pub const FINISHED: &str = "Finished";

pub fn shape_of(shape: PodShape) -> StatusShape {
    match shape {
        PodShape::Dot => StatusShape::Dot,
        PodShape::Diamond => StatusShape::Diamond,
        PodShape::Ring => StatusShape::Ring,
        PodShape::Arc => StatusShape::Arc,
        PodShape::Triangle => StatusShape::Triangle,
    }
}

/// The keys of the rows in the order to show them: the active pods, then the finished ones under their group.
pub fn pod_rows(state: &KubeState) -> Vec<TableRow> {
    let mut rows: Vec<TableRow> = state
        .active_pods()
        .iter()
        .map(|p| TableRow::new(p.id()))
        .collect();
    rows.extend(
        state
            .finished_pods()
            .iter()
            .map(|p| TableRow::new(p.id()).group(FINISHED)),
    );
    rows
}

pub fn service_rows(state: &KubeState) -> Vec<TableRow> {
    state
        .visible_services()
        .iter()
        .map(|s| TableRow::new(s.id()))
        .collect()
}

/// A name over a quiet line, in the 48 pt row.
fn two_lines(
    window: &Window,
    max_name: f32,
    name: String,
    line: String,
    line_ink: &castle_tokens::color::ColorToken,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    // A long name is cut in the middle (as the Swift list does), so two pods of one deployment stay apart.
    let name = castle_kit::text_fit::fit_middle(window, &name, TextStyle::BodyMedium, max_name);
    div()
        .flex()
        .flex_col()
        .min_w_0()
        .child(
            text_style(div(), TextStyle::BodyMedium)
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_color(theme.color(&color::TEXT))
                .child(name),
        )
        .child(
            text_style(div(), TextStyle::Caption)
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_color(theme.color(line_ink))
                .child(line),
        )
        .into_any_element()
}

/// The width of the Status column: the mark, its gap and the longest word (`CrashLoopBackOff`) whole.
const STATUS_COLUMN: f32 = 156.0;
/// What the status word may take of that column (the mark is 10 points and the gap 8, the rest is margin).
const STATUS_WORD_BUDGET: f32 = STATUS_COLUMN - 22.0;
/// How wide a pod name may be before it is cut in the middle (Swift cuts `api-5c7b8d6f9-m4t2q` to `api-5...m4t2q`).
const NAME_BUDGET: f32 = 112.0;

/// The pods table.
pub fn pods_table(page: &KubePage, _cx: &mut Context<KubePage>) -> Table {
    let state = &page.state;
    let pods = Rc::new(state.visible_pods());
    let namespace = state.namespace.clone();
    let now = state.now;
    let finished_count = state.finished_pods().len();
    let rows: Rc<[TableRow]> = pod_rows(state).into();
    Table::new("pods-table", &page.table)
        .columns([
            Column::new("name", "Name")
                .grow()
                .sortable(false)
                .min_width(70.0),
            Column::new("status", "Status")
                .width(STATUS_COLUMN)
                .sortable(false)
                .resizable(false),
            Column::new("age", "Age")
                .width(30.0)
                .sortable(false)
                .resizable(false)
                .align(Align::End),
        ])
        .rows(rows)
        .header(false)
        .row_height(47.0)
        .cell(move |key, column, window: &mut Window, cx| {
            let Some(pod) = pods.iter().find(|p| p.id() == key) else {
                return div().into_any_element();
            };
            match column {
                "name" => {
                    let (line, ink) = match &namespace {
                        None => (pod.namespace.clone(), &color::TEXT2),
                        Some(_) if pod.restarts > 0 => {
                            (format!("{} restarts", pod.restarts), &color::ORANGE_INK)
                        }
                        Some(_) => ("No restarts".to_string(), &color::TEXT2),
                    };
                    two_lines(window, NAME_BUDGET, pod.name.clone(), line, ink, cx)
                }
                "status" => {
                    let s = status_of(pod);
                    let word = castle_kit::text_fit::fit_middle(
                        window,
                        &s.word,
                        TextStyle::Body,
                        STATUS_WORD_BUDGET,
                    );
                    div()
                        .child(status_cell(
                            SharedString::from(format!("pods.status.{key}")),
                            shape_of(s.shape),
                            &word,
                            cx,
                        ))
                        .test_id(format!("pods.status-word.{key}"))
                        .text(word)
                        .into_any_element()
                }
                _ => secondary_cell(age(pod.created, now), cx),
            }
        })
        .group_head(move |_, _, _, _| GroupHead::new(FINISHED).trailing(finished_count.to_string()))
        .empty_state(castle_kit::empty_state::EmptyState::new(
            "pods.empty",
            "No pods here",
        ))
}

/// The services table.
pub fn services_table(page: &KubePage, cx: &mut Context<KubePage>) -> Table {
    let state = &page.state;
    let services = Rc::new(state.visible_services());
    let namespace = state.namespace.clone();
    let view: WeakEntity<KubePage> = cx.entity().downgrade();
    let rows: Rc<[TableRow]> = service_rows(state).into();
    Table::new("services-table", &page.table)
        .columns([
            Column::new("name", "Name")
                .grow()
                .sortable(false)
                .min_width(70.0),
            Column::new("open", "")
                .width(58.0)
                .sortable(false)
                .resizable(false)
                .align(Align::End),
        ])
        .rows(rows)
        .header(false)
        .row_height(47.0)
        .cell(move |key, column, window: &mut Window, cx| {
            let Some(service) = services.iter().find(|s| s.id() == key) else {
                return div().into_any_element();
            };
            if column == "name" {
                let scope = if namespace.is_none() {
                    format!("{} · ", service.namespace)
                } else {
                    String::new()
                };
                return two_lines(
                    window,
                    180.0,
                    service.name.clone(),
                    format!("{scope}{} · {}", service.kind, ports_of(service)),
                    &color::TEXT2,
                    cx,
                );
            }
            let id = service.id();
            let disabled = open_port_of(service).is_none();
            let view = view.clone();
            let _ = cannot_open(service);
            let label: SharedString = "Open".into();
            Button::new(
                SharedString::from(format!("services.open-btn.{id}")),
                ButtonRole::Secondary,
            )
            .size(ButtonSize::Small)
            .label(label.clone())
            .disabled(disabled)
            .on_click({
                let id = id.clone();
                move |_, _, cx| {
                    let id = id.clone();
                    let _ = view.update(cx, |p, cx| {
                        p.dispatch(KubeAction::OpenService { id, port: None }, cx)
                    });
                }
            })
            .build(window, cx)
            .test_id(format!("services.open.{id}"))
            .text(label)
            .enabled(!disabled)
            .into_any_element()
        })
        .empty_state(castle_kit::empty_state::EmptyState::new(
            "services.empty",
            "No services here",
        ))
}

/// Which table the page shows.
pub fn table(page: &KubePage, cx: &mut Context<KubePage>) -> Table {
    match page.state.section {
        Section::Pods => pods_table(page, cx),
        Section::Services => services_table(page, cx),
    }
}
