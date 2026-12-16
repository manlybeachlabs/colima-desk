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
use std::collections::HashMap;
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

/// A name over a quiet line, in the 48 pt row.
fn two_lines(
    window: &Window,
    key: &str,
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
                .child(name.clone())
                .test_id(format!("pods.name.{key}"))
                .text(name),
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

/// A status word in a row is drawn in this style (`StatusSize::Row`): it is measured in it too, or a long word runs into the next column.
const STATUS_TEXT: TextStyle = TextStyle::BodyMedium;
/// The mark of a status in a row is 14 points wide and its gap 8, and 12 more part the word from the next column: what the column keeps beyond the word.
const STATUS_MARK_ROOM: f32 = 34.0;
/// The status column is never narrower than this ("Pending") nor wider than this.
const STATUS_COLUMN_RANGE: (f32, f32) = (96.0, 200.0);
/// The width of the age column ("196d").
const AGE_COLUMN: f32 = 30.0;
/// What of the list's width the margins, the card and the gaps take.
const LIST_MARGINS: f32 = 96.0;

/// The status column is as wide as the longest status word on show (so `CrashLoopBackOff` is written whole when a pod has it, and a list of
/// `Running` pods leaves the room to the names): the word's width and the room of its mark.
fn status_column(window: &Window, words: impl Iterator<Item = String>) -> f32 {
    let widest = words
        .map(|w| castle_kit::text_fit::text_width(window, &w, STATUS_TEXT))
        .fold(0.0_f32, f32::max);
    (widest + STATUS_MARK_ROOM)
        .ceil()
        .clamp(STATUS_COLUMN_RANGE.0, STATUS_COLUMN_RANGE.1)
}

/// The rows of the pods list, made again only when what they come from changes (kube-remote-S01): a list of 1550 pods is sorted,
/// filtered and measured once per change, not at every frame of a scroll, and a cell finds its pod by index.
pub struct PodsMemo {
    key: MemoKey,
    pub pods: Rc<Vec<desk_model::Pod>>,
    pub index: Rc<HashMap<String, usize>>,
    pub rows: Rc<[TableRow]>,
    pub finished: usize,
    pub failing: usize,
    status_width: f32,
}

#[derive(Clone, PartialEq)]
struct MemoKey {
    pods: (usize, usize),
    namespace: Option<String>,
    sort: desk_state::kube::PodSort,
    filter: desk_state::kube::PodFilter,
    search: String,
    column: Option<(desk_state::kube_more::PodColumn, bool)>,
    failing_only: bool,
    now: desk_model::Timestamp,
    first: Option<(String, String)>,
}

fn memo_key(state: &KubeState) -> MemoKey {
    MemoKey {
        pods: (state.pods.as_ptr() as usize, state.pods.len()),
        namespace: state.namespace.clone(),
        sort: state.pod_sort,
        filter: state.pod_filter,
        search: state.more.search.clone(),
        column: state.more.column,
        failing_only: state.more.failing_only,
        now: state.now,
        first: state.pods.first().map(|p| (p.id(), p.phase.clone())),
    }
}

/// The memo for the state now: the one kept, or a new one.
pub fn pods_memo(page: &KubePage, window: &Window) -> Rc<PodsMemo> {
    let key = memo_key(&page.state);
    if let Some(m) = page.memo.borrow().as_ref() {
        if m.key == key {
            return m.clone();
        }
    }
    let state = &page.state;
    let visible = state.visible_pods();
    let mut active: Vec<desk_model::Pod> = vec![];
    let mut finished: Vec<desk_model::Pod> = vec![];
    for p in visible {
        if desk_state::kube::is_finished(&p) {
            finished.push(p);
        } else {
            active.push(p);
        }
    }
    let mut rows: Vec<TableRow> = active.iter().map(|p| TableRow::new(p.id())).collect();
    rows.extend(
        finished
            .iter()
            .map(|p| TableRow::new(p.id()).group(FINISHED)),
    );
    let finished_count = finished.len();
    active.extend(finished);
    let index = active
        .iter()
        .enumerate()
        .map(|(i, p)| (p.id(), i))
        .collect::<HashMap<_, _>>();
    // Each status word is measured once, however many pods have it.
    let words: std::collections::BTreeSet<String> =
        active.iter().map(|p| status_of(p).word).collect();
    let status_width = status_column(window, words.into_iter());
    let failing = state.failing_count();
    let memo = Rc::new(PodsMemo {
        key,
        pods: Rc::new(active),
        index: Rc::new(index),
        rows: rows.into(),
        finished: finished_count,
        failing,
        status_width,
    });
    *page.memo.borrow_mut() = Some(memo.clone());
    memo
}

/// A name with its whole self in a tooltip, cut in the middle to the room it has.
fn pod_name(
    window: &Window,
    key: &str,
    max_name: f32,
    name: &str,
    line: String,
    line_ink: &castle_tokens::color::ColorToken,
    cx: &App,
) -> AnyElement {
    let fitted = castle_kit::text_fit::fit_middle(window, name, TextStyle::BodyMedium, max_name);
    let cut = fitted != name;
    let el = two_lines(window, key, max_name, name.to_string(), line, line_ink, cx);
    if !cut {
        return el;
    }
    div()
        .id(SharedString::from(format!("pods.name-tip.{key}")))
        .min_w_0()
        .tooltip(castle_kit::tooltip::Tooltip::text(name.to_string()))
        .child(el)
        .into_any_element()
}

/// The pods table: the whole width with every column while no pod is open (kube-remote-S02), the name, status and age beside a pod's
/// detail. The column titles sort (S04).
pub fn pods_table(page: &KubePage, window: &Window, _cx: &mut Context<KubePage>) -> Table {
    use desk_state::kube_more::is_failing;
    let state = &page.state;
    let memo = pods_memo(page, window);
    let pods = memo.pods.clone();
    let index = memo.index.clone();
    let namespace = state.namespace.clone();
    let now = state.now;
    let finished_count = memo.finished;
    let wide = state.pod_detail().is_none();
    // Beside a pod's detail the status column gives way too (its word is cut in the middle), so the age stays in the list.
    let status_width = if wide {
        memo.status_width
    } else {
        memo.status_width.min(NARROW_STATUS)
    };
    let status_budget = status_width - STATUS_MARK_ROOM;
    let list = if wide {
        page.width.get().max(castle_kit::list_detail::list_width())
    } else {
        page.list_beside.get()
    };
    // In a small window the Node column gives way (the pod's detail says it), so a pod's name is not cut to a few letters.
    let with_node = wide && list >= NODE_FROM;
    let fixed = if wide {
        status_width
            + READY_COLUMN
            + RESTARTS_COLUMN
            + AGE_WIDE
            + if with_node { NODE_COLUMN } else { 0.0 }
    } else {
        status_width + AGE_COLUMN
    };
    // The cells' own padding and the sort mark take room too (the narrow list was cut twice without it).
    let name_budget = (list - LIST_MARGINS - fixed - if wide { 24.0 } else { 56.0 }).max(64.0);
    let mut columns = vec![
        Column::new("name", "Name")
            .grow()
            .sortable(true)
            .min_width(70.0),
        Column::new("status", "Status")
            .width(status_width)
            .sortable(true)
            .resizable(false),
    ];
    if wide {
        columns.push(
            Column::new("ready", "Ready")
                .width(READY_COLUMN)
                .sortable(true)
                .resizable(false),
        );
        columns.push(
            Column::new("restarts", "Restarts")
                .width(RESTARTS_COLUMN)
                .sortable(true)
                .resizable(false)
                .align(Align::End),
        );
    }
    columns.push(
        Column::new("age", "Age")
            .width(if wide { AGE_WIDE } else { AGE_COLUMN })
            .sortable(true)
            .resizable(false)
            // Centred between Restarts (right-aligned) and Node (left-aligned), so their titles and figures never touch.
            .align(if wide { Align::Center } else { Align::End }),
    );
    if with_node {
        columns.push(
            Column::new("node", "Node")
                .width(NODE_COLUMN)
                .sortable(true)
                .resizable(false),
        );
    }
    Table::new("pods-table", &page.table)
        .columns(columns)
        .rows(memo.rows.clone())
        .header(true)
        .row_height(47.0)
        .cell(move |key, column, window: &mut Window, cx| {
            let Some(pod) = index.get(key).and_then(|i| pods.get(*i)) else {
                return div().into_any_element();
            };
            match column {
                "name" => {
                    let (line, ink) = match &namespace {
                        None => (pod.namespace.clone(), &color::TEXT2),
                        Some(_) if pod.restarts > 0 && !wide => {
                            (format!("{} restarts", pod.restarts), &color::ORANGE_INK)
                        }
                        Some(_) if wide => (pod.containers.join(", "), &color::TEXT2),
                        Some(_) => ("No restarts".to_string(), &color::TEXT2),
                    };
                    pod_name(window, key, name_budget, &pod.name, line, ink, cx)
                }
                "status" => {
                    let s = status_of(pod);
                    let word = castle_kit::text_fit::fit_middle(
                        window,
                        &s.word,
                        STATUS_TEXT,
                        status_budget,
                    );
                    let _ = is_failing;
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
                "ready" => {
                    let words = format!("{}/{}", pod.ready, pod.total);
                    if pod.ready < pod.total && pod.phase == "Running" {
                        cell_ink(words, &color::ORANGE_INK, cx)
                    } else {
                        secondary_cell(words, cx)
                    }
                }
                "restarts" => {
                    if pod.restarts > 0 {
                        cell_ink(pod.restarts.to_string(), &color::ORANGE_INK, cx)
                    } else {
                        secondary_cell("0", cx)
                    }
                }
                "node" => secondary_cell(pod.node.clone().unwrap_or_else(|| "-".into()), cx),
                _ => secondary_cell(age(pod.created, now), cx),
            }
        })
        .group_head(move |_, _, _, _| GroupHead::new(FINISHED).trailing(finished_count.to_string()))
        .empty_state(castle_kit::empty_state::EmptyState::new(
            "pods.empty",
            "No pods here",
        ))
}

fn cell_ink(text: String, ink: &castle_tokens::color::ColorToken, cx: &App) -> AnyElement {
    let theme = cx.theme();
    text_style(div(), TextStyle::Body)
        .min_w_0()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_color(theme.color(ink))
        .child(text)
        .into_any_element()
}

/// The width of the list beside a pod's detail.
pub const NARROW_LIST: f32 = 440.0;
const READY_COLUMN: f32 = 56.0;
const RESTARTS_COLUMN: f32 = 72.0;
const AGE_WIDE: f32 = 60.0;
const NODE_COLUMN: f32 = 150.0;
/// The status column beside a pod's detail is never wider than this.
const NARROW_STATUS: f32 = 104.0;
/// The list is this wide at least before it shows the Node column.
const NODE_FROM: f32 = 820.0;

/// The rows of Services, made again only when the services read, the namespace or the search change (kube-remote-S01).
pub struct ServicesMemo {
    source: Vec<desk_model::KubeService>,
    namespace: Option<String>,
    filter: String,
    pub services: Rc<Vec<desk_model::KubeService>>,
    pub index: Rc<HashMap<String, usize>>,
    pub rows: Rc<[TableRow]>,
}

pub fn services_memo(page: &KubePage) -> Rc<ServicesMemo> {
    let state = &page.state;
    if let Some(m) = page.services_memo.borrow().as_ref() {
        if m.namespace == state.namespace
            && m.filter == state.more.filter
            && m.source == state.services
        {
            return m.clone();
        }
    }
    let services = state.visible_services();
    let index = services
        .iter()
        .enumerate()
        .map(|(i, s)| (s.id(), i))
        .collect::<HashMap<_, _>>();
    let rows: Rc<[TableRow]> = services
        .iter()
        .map(|s| TableRow::new(s.id()))
        .collect::<Vec<_>>()
        .into();
    let memo = Rc::new(ServicesMemo {
        source: state.services.clone(),
        namespace: state.namespace.clone(),
        filter: state.more.filter.clone(),
        services: Rc::new(services),
        index: Rc::new(index),
        rows,
    });
    *page.services_memo.borrow_mut() = Some(memo.clone());
    memo
}

/// The services table.
pub fn services_table(page: &KubePage, cx: &mut Context<KubePage>) -> Table {
    let state = &page.state;
    let memo = services_memo(page);
    let (services, index) = (memo.services.clone(), memo.index.clone());
    let namespace = state.namespace.clone();
    let view: WeakEntity<KubePage> = cx.entity().downgrade();
    let rows: Rc<[TableRow]> = memo.rows.clone();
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
            let Some(service) = index.get(key).and_then(|i| services.get(*i)) else {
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
                    key,
                    180.0,
                    service.name.clone(),
                    format!("{scope}{} · {}", service.kind, ports_of(service)),
                    &color::TEXT2,
                    cx,
                );
            }
            let id = service.id();
            // A service no pod answers for has no Open at all (old-4); its detail says why.
            if cannot_open(service).is_some() {
                return div().into_any_element();
            }
            let disabled = open_port_of(service).is_none();
            let view = view.clone();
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
pub fn table(page: &KubePage, window: &Window, cx: &mut Context<KubePage>) -> Table {
    match page.state.section {
        Section::Pods => pods_table(page, window, cx),
        Section::Services => services_table(page, cx),
        _ => super::kinds::table(page, window, cx),
    }
}
