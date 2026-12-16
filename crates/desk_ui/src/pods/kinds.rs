// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The lists and details of the other kinds of a cluster (R07, `docs/spec-kube-remote.md` S15 to S24): Workloads (with Scale, Restart
//! and its pods), Ingresses, ConfigMaps, Secrets (keys only; one value on request), Nodes and Events. Ids start with the section's id
//! (`workloads.row.<id>` is the table's `workloads-table-row-<id>`).

use super::form::{info_group, quiet_note};
use super::page::KubePage;
use super::rows::shape_of;
use castle_kit::{
    table::{secondary_cell, status_cell, Align, Column, Table, TableRow},
    test_id::TestIdExt as _,
    text_style, Button, ButtonRole, ButtonSize, StatusShape, ThemeExt as _,
};
use castle_tokens::{color, metrics, TextStyle};
use desk_model::{
    KubeConfigMap, KubeEvent, KubeIngress, KubeNode, KubeSecret, Workload, WorkloadKind,
};
use desk_state::kube::{age, status_of, KubeAction, Section};
use desk_state::kube_more::{cpu_words, event_id, memory_words, MoreAction};
use gpui::{div, prelude::*, px, AnyElement, App, Context, SharedString, Window};
use std::collections::HashMap;
use std::rc::Rc;

/// What the rows of a page of another kind come from: they are filtered and built again only when one of these changes
/// (kube-remote-S01): a new list read (`revision`), the namespace, the search, the Workloads kind or Warnings Only. A quiet read that
/// brings the same lists changes nothing here.
#[derive(Clone, PartialEq)]
struct KindsKey {
    section: Section,
    revision: u64,
    listed: bool,
    namespace: Option<String>,
    filter: String,
    workload_kind: WorkloadKind,
    warnings_only: bool,
}

/// The list on show of one kind.
pub enum KindList {
    Workloads(Vec<Workload>),
    Ingresses(Vec<KubeIngress>),
    ConfigMaps(Vec<KubeConfigMap>),
    Secrets(Vec<KubeSecret>),
    Nodes(Vec<KubeNode>),
    Events(Vec<KubeEvent>),
    None,
}

/// The rows of a page of another kind, kept between frames; a cell finds its item by index, not by a walk of the list.
pub struct KindsMemo {
    key: KindsKey,
    pub list: Rc<KindList>,
    pub index: Rc<HashMap<String, usize>>,
    pub rows: Rc<[TableRow]>,
}

/// The memo for the state now: the one kept, or a new one.
pub fn kinds_memo(page: &KubePage) -> Rc<KindsMemo> {
    let state = &page.state;
    let key = KindsKey {
        section: state.section,
        revision: state.more.revision,
        listed: state.more.resources.is_some(),
        namespace: state.namespace.clone(),
        filter: state.more.filter.clone(),
        workload_kind: state.more.workload_kind,
        warnings_only: state.more.warnings_only,
    };
    if let Some(m) = page.kinds_memo.borrow().as_ref() {
        if m.key == key {
            return m.clone();
        }
    }
    let ns_id = |ns: &str, name: &str| format!("{ns}/{name}");
    let (list, ids): (KindList, Vec<String>) = match state.section {
        Section::Workloads => {
            let v = state.visible_workloads();
            let ids = v.iter().map(|w| w.id()).collect();
            (KindList::Workloads(v), ids)
        }
        Section::Ingresses => {
            let v = state.visible_ingresses();
            let ids = v.iter().map(|i| ns_id(&i.namespace, &i.name)).collect();
            (KindList::Ingresses(v), ids)
        }
        Section::ConfigMaps => {
            let v = state.visible_config_maps();
            let ids = v.iter().map(|i| ns_id(&i.namespace, &i.name)).collect();
            (KindList::ConfigMaps(v), ids)
        }
        Section::Secrets => {
            let v = state.visible_secrets();
            let ids = v.iter().map(|i| ns_id(&i.namespace, &i.name)).collect();
            (KindList::Secrets(v), ids)
        }
        Section::Nodes => {
            let v = state.visible_nodes();
            let ids = v.iter().map(|n| n.name.clone()).collect();
            (KindList::Nodes(v), ids)
        }
        Section::Events => {
            let v = state.visible_events();
            let ids = v.iter().enumerate().map(|(i, e)| event_id(e, i)).collect();
            (KindList::Events(v), ids)
        }
        Section::Pods | Section::Services => (KindList::None, vec![]),
    };
    let index = ids
        .iter()
        .enumerate()
        .map(|(i, id)| (id.clone(), i))
        .collect::<HashMap<_, _>>();
    let rows: Rc<[TableRow]> = ids
        .into_iter()
        .map(TableRow::new)
        .collect::<Vec<_>>()
        .into();
    let memo = Rc::new(KindsMemo {
        key,
        list: Rc::new(list),
        index: Rc::new(index),
        rows,
    });
    *page.kinds_memo.borrow_mut() = Some(memo.clone());
    memo
}

/// The item of `key` in the memo's list, when the list is of that kind.
macro_rules! item_of {
    ($memo_list:expr, $index:expr, $key:expr, $variant:ident) => {
        match &*$memo_list {
            KindList::$variant(v) => $index.get($key).and_then(|i| v.get(*i)),
            _ => None,
        }
    };
}

fn more(action: MoreAction) -> KubeAction {
    KubeAction::More(action)
}

/// A label and a value on one line of a card, the value free to wrap (env values, rules).
pub fn kv_row(
    label: impl Into<SharedString>,
    value: impl IntoElement,
    divider: bool,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    div()
        .w_full()
        .px(px(metrics::S12))
        .py(px(7.0))
        .flex()
        .flex_row()
        .items_start()
        .gap(px(metrics::S12))
        .when(divider, |d| {
            d.border_b(px(0.5)).border_color(theme.color(&color::SEP))
        })
        .child(
            text_style(div(), TextStyle::Body)
                .flex_shrink_0()
                .min_w(px(150.0))
                .max_w(px(300.0))
                .overflow_hidden()
                .text_ellipsis()
                .whitespace_nowrap()
                .text_color(theme.color(&color::TEXT))
                .child(label.into()),
        )
        .child(div().flex_1().min_w_0().flex().justify_end().child(value))
        .into_any_element()
}

/// A label and controls on one line (a status and a button, a secret's value and its buttons): the controls keep their size and the
/// label gives way, cut with an ellipsis, so the two never draw over each other in a narrow detail.
pub fn kv_row_controls(
    label: impl Into<SharedString>,
    value: impl IntoElement,
    divider: bool,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let label: SharedString = label.into();
    div()
        .id(SharedString::from(format!("kv-{label}")))
        .w_full()
        .px(px(metrics::S12))
        .py(px(7.0))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(metrics::S12))
        .when(divider, |d| {
            d.border_b(px(0.5)).border_color(theme.color(&color::SEP))
        })
        .child(
            text_style(div(), TextStyle::Body)
                .flex_1()
                .min_w(px(40.0))
                .overflow_hidden()
                .text_ellipsis()
                .whitespace_nowrap()
                .text_color(theme.color(&color::TEXT))
                .child(label.clone()),
        )
        .child(div().flex_none().child(value))
        .tooltip(castle_kit::tooltip::Tooltip::text(label.to_string()))
        .into_any_element()
}

/// A value that may be long: quiet ink, wraps, selectable words.
pub fn long_text(text: impl Into<SharedString>, cx: &App) -> AnyElement {
    let theme = cx.theme();
    text_style(div(), TextStyle::Body)
        .min_w_0()
        .text_right()
        .text_color(theme.color(&color::TEXT2))
        .child(text.into())
        .into_any_element()
}

pub fn mono_text(text: impl Into<SharedString>, cx: &App) -> AnyElement {
    let theme = cx.theme();
    text_style(div(), TextStyle::Mono)
        .min_w_0()
        .text_color(theme.color(&color::TEXT2))
        .child(text.into())
        .into_any_element()
}

pub fn card(title: Option<&str>, rows: Vec<AnyElement>, cx: &App) -> AnyElement {
    info_group(title, rows, cx).into_any_element()
}

fn name_cell(
    window: &Window,
    id: &str,
    key: &str,
    name: &str,
    line: String,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let fitted = castle_kit::text_fit::fit_middle(window, name, TextStyle::BodyMedium, 300.0);
    div()
        .id(SharedString::from(format!("{id}.name-tip.{key}")))
        .min_w_0()
        .flex()
        .flex_col()
        .when(fitted != name, |d| {
            d.tooltip(castle_kit::tooltip::Tooltip::text(name.to_string()))
        })
        .child(
            text_style(div(), TextStyle::BodyMedium)
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_color(theme.color(&color::TEXT))
                .child(fitted.clone())
                .test_id(format!("{id}.name.{key}"))
                .text(fitted),
        )
        .child(
            text_style(div(), TextStyle::Caption)
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_color(theme.color(&color::TEXT2))
                .child(line),
        )
        .into_any_element()
}

/// The Ready cell of a workload: quiet words when it is as it should be; else a mark (a diamond for not ready yet, a triangle for a
/// failed job) and the words in the warning (or error) ink, so it never reads by colour alone, in light or dark.
fn ready_cell(w: &Workload, key: &str, cx: &App) -> AnyElement {
    let words = ready_words(w);
    if w.healthy() {
        return secondary_cell(words.clone(), cx);
    }
    let theme = cx.theme();
    let (shape, ink) = if w.kind == WorkloadKind::Job && w.failed > 0 {
        (StatusShape::Triangle, &color::RED_INK)
    } else {
        (StatusShape::Diamond, &color::ORANGE_INK)
    };
    let mark = castle_kit::status_mark::status_view(
        shape,
        "",
        castle_kit::status_mark::StatusSize::Row,
        false,
        true,
        1.0,
        SharedString::from(format!("workloads.ready-mark.{key}")),
        &theme,
    );
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .min_w_0()
        .child(mark)
        .child(
            text_style(div(), TextStyle::BodyMedium)
                .whitespace_nowrap()
                .text_color(theme.color(ink))
                .child(words.clone()),
        )
        .test_id(format!("workloads.ready.{key}"))
        .text(format!("{words} (not ready)"))
        .into_any_element()
}

fn ready_words(w: &Workload) -> String {
    match w.kind {
        WorkloadKind::Job => {
            if w.complete {
                "Complete".into()
            } else if w.failed > 0 {
                format!("{} failed", w.failed)
            } else {
                format!("{}/{}", w.ready, w.desired.max(1))
            }
        }
        WorkloadKind::CronJob => {
            if w.suspended {
                "Suspended".into()
            } else {
                format!("{} active", w.active)
            }
        }
        _ => format!("{}/{}", w.ready, w.desired),
    }
}

/// The table of the page's kind.
pub fn table(page: &KubePage, _window: &Window, _cx: &mut Context<KubePage>) -> Table {
    let state = &page.state;
    let section = state.section;
    let id = section.id();
    let now = state.now;
    let all_ns = state.namespace.is_none();
    let scope = move |ns: &str, rest: String| -> String {
        if all_ns {
            if rest.is_empty() {
                ns.to_string()
            } else {
                format!("{ns} · {rest}")
            }
        } else {
            rest
        }
    };
    let memo = kinds_memo(page);
    let (list, index, rows) = (memo.list.clone(), memo.index.clone(), memo.rows.clone());
    // Beside an open detail in a small window, the columns the detail says again give way so the name keeps its room.
    let narrow = state.more.selected.is_some() && page.list_beside.get() < 440.0;
    let t = Table::new(format!("{id}-table"), &page.table)
        .header(true)
        .row_height(47.0);
    match section {
        Section::Workloads => {
            let cron = state.more.workload_kind == WorkloadKind::CronJob;
            t.columns([
                Column::new("name", "Name")
                    .grow()
                    .sortable(false)
                    .min_width(120.0),
                Column::new("ready", if cron { "Active" } else { "Ready" })
                    .width(96.0)
                    .sortable(false)
                    .resizable(false),
                Column::new("age", "Age")
                    .width(52.0)
                    .sortable(false)
                    .resizable(false)
                    .align(Align::End),
            ])
            .rows(rows)
            .cell(move |key, column, window: &mut Window, cx| {
                let Some(w) = item_of!(list, index, key, Workloads) else {
                    return div().into_any_element();
                };
                match column {
                    "name" => {
                        let line = match (&w.schedule, w.images.first()) {
                            (Some(s), _) => s.clone(),
                            (None, Some(i)) => i.clone(),
                            _ => String::new(),
                        };
                        name_cell(
                            window,
                            "workloads",
                            key,
                            &w.name,
                            scope(&w.namespace, line),
                            cx,
                        )
                    }
                    "ready" => ready_cell(w, key, cx),
                    _ => secondary_cell(age(w.created, now), cx),
                }
            })
        }
        Section::Ingresses => t
            .columns([
                Column::new("name", "Name")
                    .grow()
                    .sortable(false)
                    .min_width(120.0),
                Column::new("age", "Age")
                    .width(52.0)
                    .sortable(false)
                    .resizable(false)
                    .align(Align::End),
            ])
            .rows(rows)
            .cell(move |key, column, window: &mut Window, cx| {
                let Some(i) = item_of!(list, index, key, Ingresses) else {
                    return div().into_any_element();
                };
                match column {
                    "name" => {
                        let hosts: Vec<String> =
                            i.rules.iter().filter_map(|r| r.host.clone()).collect();
                        let line = if hosts.is_empty() {
                            "any host".to_string()
                        } else {
                            hosts.join(", ")
                        };
                        name_cell(
                            window,
                            "ingresses",
                            key,
                            &i.name,
                            scope(&i.namespace, line),
                            cx,
                        )
                    }
                    _ => secondary_cell(age(i.created, now), cx),
                }
            }),
        Section::ConfigMaps => t
            .columns([
                Column::new("name", "Name")
                    .grow()
                    .sortable(false)
                    .min_width(120.0),
                Column::new("age", "Age")
                    .width(52.0)
                    .sortable(false)
                    .resizable(false)
                    .align(Align::End),
            ])
            .rows(rows)
            .cell(move |key, column, window: &mut Window, cx| {
                let Some(c) = item_of!(list, index, key, ConfigMaps) else {
                    return div().into_any_element();
                };
                match column {
                    "name" => {
                        let n = c.data.len();
                        let line = format!("{n} {}", if n == 1 { "key" } else { "keys" });
                        name_cell(
                            window,
                            "configmaps",
                            key,
                            &c.name,
                            scope(&c.namespace, line),
                            cx,
                        )
                    }
                    _ => secondary_cell(age(c.created, now), cx),
                }
            }),
        Section::Secrets => t
            .columns([
                Column::new("name", "Name")
                    .grow()
                    .sortable(false)
                    .min_width(120.0),
                Column::new("age", "Age")
                    .width(52.0)
                    .sortable(false)
                    .resizable(false)
                    .align(Align::End),
            ])
            .rows(rows)
            .cell(move |key, column, window: &mut Window, cx| {
                let Some(c) = item_of!(list, index, key, Secrets) else {
                    return div().into_any_element();
                };
                match column {
                    "name" => {
                        let n = c.keys.len();
                        let line =
                            format!("{} · {n} {}", c.kind, if n == 1 { "key" } else { "keys" });
                        name_cell(
                            window,
                            "secrets",
                            key,
                            &c.name,
                            scope(&c.namespace, line),
                            cx,
                        )
                    }
                    _ => secondary_cell(age(c.created, now), cx),
                }
            }),
        Section::Nodes => {
            let metrics = state
                .more
                .resources
                .as_ref()
                .and_then(|r| r.node_metrics.clone())
                .unwrap_or_default();
            let metrics = Rc::new(metrics);
            let mut columns = vec![
                Column::new("name", "Name")
                    .grow()
                    .sortable(false)
                    .min_width(if narrow { 90.0 } else { 120.0 }),
                Column::new("status", "Status")
                    .width(110.0)
                    .sortable(false)
                    .resizable(false),
            ];
            if !narrow {
                columns.push(
                    Column::new("use", "CPU · Memory")
                        .width(150.0)
                        .sortable(false)
                        .resizable(false),
                );
                columns.push(
                    Column::new("age", "Age")
                        .width(52.0)
                        .sortable(false)
                        .resizable(false)
                        .align(Align::End),
                );
            }
            t.columns(columns)
                .rows(rows)
                .cell(move |key, column, window: &mut Window, cx| {
                    let Some(n) = item_of!(list, index, key, Nodes) else {
                        return div().into_any_element();
                    };
                    match column {
                        "name" => {
                            let roles = if n.roles.is_empty() {
                                "worker".to_string()
                            } else {
                                n.roles.join(", ")
                            };
                            name_cell(
                                window,
                                "nodes",
                                key,
                                &n.name,
                                format!("{roles} · {}", n.version),
                                cx,
                            )
                        }
                        "status" => node_status(n, cx),
                        "use" => {
                            let words = match metrics.iter().find(|m| m.name == n.name) {
                                Some(m) => format!(
                                    "{}% · {}%",
                                    percent(m.cpu_millicores as f64, n.cpu_millicores as f64),
                                    percent(m.memory_bytes as f64, n.memory_bytes as f64)
                                ),
                                None => format!(
                                    "{} · {}",
                                    cpu_words(n.cpu_millicores),
                                    memory_words(n.memory_bytes)
                                ),
                            };
                            secondary_cell(words, cx)
                        }
                        _ => secondary_cell(age(n.created, now), cx),
                    }
                })
        }
        Section::Events => t
            .columns({
                let mut columns = vec![
                    Column::new("name", "Object")
                        .grow()
                        .sortable(false)
                        .min_width(if narrow { 100.0 } else { 160.0 }),
                    Column::new("reason", "Reason")
                        .width(if narrow { 140.0 } else { 150.0 })
                        .sortable(false)
                        .resizable(false),
                ];
                if !narrow {
                    columns.push(
                        Column::new("age", "Last Seen")
                            .width(72.0)
                            .sortable(false)
                            .resizable(false)
                            .align(Align::End),
                    );
                }
                columns
            })
            .rows(rows)
            .cell(move |key, column, window: &mut Window, cx| {
                let Some(e) = item_of!(list, index, key, Events) else {
                    return div().into_any_element();
                };
                match column {
                    "name" => name_cell(
                        window,
                        "events",
                        key,
                        &format!("{}/{}", e.object_kind.to_lowercase(), e.object_name),
                        scope(&e.namespace, e.message.clone()),
                        cx,
                    ),
                    "reason" => event_reason(e, key, cx),
                    _ => secondary_cell(age(e.last_seen, now), cx),
                }
            }),
        Section::Pods | Section::Services => t,
    }
}

fn percent(part: f64, whole: f64) -> u64 {
    if whole <= 0.0 {
        0
    } else {
        ((part / whole) * 100.0).round() as u64
    }
}

fn node_status(n: &KubeNode, cx: &App) -> AnyElement {
    let (shape, word) = if !n.ready {
        (StatusShape::Triangle, "Not Ready")
    } else if n.unschedulable {
        (StatusShape::Ring, "Cordoned")
    } else {
        (StatusShape::Dot, "Ready")
    };
    status_cell(
        SharedString::from(format!("nodes.status.{}", n.name)),
        shape,
        word,
        cx,
    )
}

fn event_reason(e: &KubeEvent, key: &str, cx: &App) -> AnyElement {
    let shape = if e.is_warning() {
        StatusShape::Triangle
    } else {
        StatusShape::Dot
    };
    let word = if e.count > 1 {
        format!("{} ×{}", e.reason, e.count)
    } else {
        e.reason.clone()
    };
    status_cell(
        SharedString::from(format!("events.reason.{key}")),
        shape,
        &word,
        cx,
    )
}

fn button(
    id: impl Into<String>,
    label: &str,
    role: ButtonRole,
    page: &gpui::Entity<KubePage>,
    action: KubeAction,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let id: String = id.into();
    let page = page.clone();
    Button::new(SharedString::from(id.clone()), role)
        .size(ButtonSize::Small)
        .label(label.to_string())
        .on_click(move |_, _, cx| {
            let action = action.clone();
            page.update(cx, |p, cx| p.dispatch(action, cx));
        })
        .build(window, cx)
        .test_id(id)
        .text(label.to_string())
        .into_any_element()
}

/// The controls above the list of a kind: the Workloads kinds, Warnings Only of Events.
pub fn list_controls(
    page: &KubePage,
    window: &mut Window,
    cx: &mut Context<KubePage>,
) -> Option<AnyElement> {
    let this = cx.entity();
    match page.state.section {
        Section::Workloads => {
            let mut row = div().flex().flex_row().flex_wrap().gap(px(6.0));
            for kind in WorkloadKind::ALL {
                let on = page.state.more.workload_kind == kind;
                row = row.child(button(
                    format!("workloads.kind.{}", kind.resource()),
                    kind.plural(),
                    if on {
                        ButtonRole::Primary
                    } else {
                        ButtonRole::Secondary
                    },
                    &this,
                    more(MoreAction::SetWorkloadKind(kind)),
                    window,
                    cx,
                ));
            }
            Some(row.into_any_element())
        }
        Section::Events => {
            let on = page.state.more.warnings_only;
            Some(
                div()
                    .flex()
                    .flex_row()
                    .child(button(
                        "events.warnings-only",
                        if on { "Warnings Only" } else { "All Events" },
                        if on {
                            ButtonRole::Primary
                        } else {
                            ButtonRole::Secondary
                        },
                        &this,
                        more(MoreAction::SetWarningsOnly(!on)),
                        window,
                        cx,
                    ))
                    .into_any_element(),
            )
        }
        _ => None,
    }
}

fn pad(el: impl IntoElement, id: &str) -> AnyElement {
    div()
        .id(SharedString::from(format!("{id}.detail-scroll")))
        .size_full()
        .overflow_y_scroll()
        .child(
            div()
                .w_full()
                .px(px(metrics::S24))
                .py(px(metrics::S12))
                .flex()
                .flex_col()
                .gap(px(metrics::S12))
                .child(el),
        )
        .test_id(format!("{id}.detail"))
        .into_any_element()
}

fn title_row(name: &str, id: &str, buttons: Vec<AnyElement>, cx: &App) -> AnyElement {
    let theme = cx.theme();
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(
            text_style(div(), TextStyle::CalloutSemibold)
                .flex_1()
                .min_w_0()
                .text_color(theme.color(&color::TEXT))
                .child(name.to_string())
                .test_id(format!("{id}.info.name"))
                .text(name.to_string()),
        )
        .children(buttons)
        .into_any_element()
}

/// The detail of the selected row of a kind.
pub fn detail(
    page: &KubePage,
    window: &mut Window,
    cx: &mut Context<KubePage>,
) -> Option<AnyElement> {
    let state = &page.state;
    let selected = state.more.selected.clone()?;
    let this = cx.entity();
    let theme = cx.theme();
    let now = state.now;
    let id = state.section.id();
    let memo = kinds_memo(page);
    let (list, index) = (memo.list.clone(), memo.index.clone());
    let selected_key = selected.as_str();
    let el: AnyElement = match state.section {
        Section::Workloads => {
            let w = state.workload_detail()?;
            let mut buttons = vec![];
            if w.kind.scales() {
                buttons.push(button(
                    "workloads.scale",
                    "Scale…",
                    ButtonRole::Secondary,
                    &this,
                    more(MoreAction::ScaleTapped),
                    window,
                    cx,
                ));
            }
            if w.kind.restarts() {
                buttons.push(button(
                    "workloads.restart",
                    "Restart…",
                    ButtonRole::Secondary,
                    &this,
                    more(MoreAction::RolloutTapped),
                    window,
                    cx,
                ));
            }
            let mut rows = vec![
                kv_row("Kind", long_text(w.kind.kind(), cx), true, cx),
                kv_row("Namespace", long_text(w.namespace.clone(), cx), true, cx),
            ];
            match w.kind {
                WorkloadKind::CronJob => {
                    rows.push(kv_row(
                        "Schedule",
                        mono_text(w.schedule.clone().unwrap_or_default(), cx),
                        true,
                        cx,
                    ));
                    rows.push(kv_row(
                        "Suspended",
                        long_text(if w.suspended { "Yes" } else { "No" }, cx),
                        true,
                        cx,
                    ));
                    rows.push(kv_row(
                        "Last run",
                        long_text(
                            w.last_schedule
                                .map(|t| format!("{} ago", age(t, now)))
                                .unwrap_or_else(|| "Never".into()),
                            cx,
                        ),
                        true,
                        cx,
                    ));
                }
                WorkloadKind::Job => {
                    rows.push(kv_row("Status", long_text(ready_words(&w), cx), true, cx));
                }
                _ => {
                    rows.push(kv_row(
                        "Ready",
                        long_text(format!("{} of {}", w.ready, w.desired), cx),
                        true,
                        cx,
                    ));
                    rows.push(kv_row(
                        "Up to date",
                        long_text(w.up_to_date.to_string(), cx),
                        true,
                        cx,
                    ));
                    rows.push(kv_row(
                        "Available",
                        long_text(w.available.to_string(), cx),
                        true,
                        cx,
                    ));
                }
            }
            if !w.selector.is_empty() {
                let sel = w
                    .selector
                    .iter()
                    .map(|(k, v)| format!("{k}={v}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                rows.push(kv_row("Selector", mono_text(sel, cx), true, cx));
            }
            rows.push(kv_row(
                "Images",
                mono_text(w.images.join("\n"), cx),
                true,
                cx,
            ));
            rows.push(kv_row("Age", long_text(age(w.created, now), cx), false, cx));
            let mut col = div()
                .flex()
                .flex_col()
                .gap(px(metrics::S12))
                .child(title_row(&w.name, id, buttons, cx))
                .child(card(None, rows, cx));
            // Its pods: each opens on Pods.
            let pods_el: AnyElement = match &state.more.workload_pods {
                None => quiet_note("Reading its pods…", "workloads.pods-loading", cx),
                Some(Err(e)) => quiet_note(
                    format!("Its pods could not be read: {e}"),
                    "workloads.pods-error",
                    cx,
                ),
                Some(Ok(pods)) if pods.is_empty() => {
                    quiet_note("No pods right now.", "workloads.pods-none", cx)
                }
                Some(Ok(pods)) => {
                    let last = pods.len().saturating_sub(1);
                    let rows = pods
                        .iter()
                        .enumerate()
                        .map(|(i, p)| {
                            let s = status_of(p);
                            let open_id = format!("workloads.pod.{}", p.id());
                            let page = this.clone();
                            let pid = p.id();
                            let value = div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(8.0))
                                .child(status_cell(
                                    SharedString::from(format!("workloads.pod-status.{}", p.id())),
                                    shape_of(s.shape),
                                    &s.word,
                                    cx,
                                ))
                                .child(
                                    Button::new(
                                        SharedString::from(open_id.clone()),
                                        ButtonRole::Secondary,
                                    )
                                    .size(ButtonSize::Small)
                                    .label("Show")
                                    .on_click(move |_, _, cx| {
                                        let pid = pid.clone();
                                        page.update(cx, |p, cx| {
                                            p.dispatch(more(MoreAction::OpenPod(pid)), cx)
                                        });
                                    })
                                    .build(window, cx)
                                    .test_id(open_id)
                                    .text("Show"),
                                );
                            kv_row_controls(p.name.clone(), value, i < last, cx)
                        })
                        .collect();
                    card(Some("Pods"), rows, cx)
                }
            };
            col = col.child(pods_el);
            col.into_any_element()
        }
        Section::Ingresses => {
            let i = item_of!(list, index, selected_key, Ingresses)?.clone();
            let mut buttons = vec![];
            if i.url().is_some() {
                buttons.push(button(
                    "ingresses.open",
                    "Open",
                    ButtonRole::Secondary,
                    &this,
                    more(MoreAction::OpenIngress(selected.clone())),
                    window,
                    cx,
                ));
            }
            let mut rows = vec![
                kv_row("Namespace", long_text(i.namespace.clone(), cx), true, cx),
                kv_row(
                    "Class",
                    long_text(i.class.clone().unwrap_or_else(|| "-".into()), cx),
                    true,
                    cx,
                ),
                kv_row(
                    "Address",
                    long_text(i.address.clone().unwrap_or_else(|| "-".into()), cx),
                    true,
                    cx,
                ),
                kv_row(
                    "TLS",
                    long_text(
                        if i.tls_hosts.is_empty() {
                            "-".into()
                        } else {
                            i.tls_hosts.join(", ")
                        },
                        cx,
                    ),
                    false,
                    cx,
                ),
            ];
            let last = i.rules.len().saturating_sub(1);
            let rules = i
                .rules
                .iter()
                .enumerate()
                .map(|(n, r)| {
                    kv_row(
                        format!("{}{}", r.host.clone().unwrap_or_else(|| "*".into()), r.path),
                        mono_text(format!("{}:{}", r.service, r.port), cx),
                        n < last,
                        cx,
                    )
                })
                .collect();
            rows.truncate(4);
            div()
                .flex()
                .flex_col()
                .gap(px(metrics::S12))
                .child(title_row(&i.name, id, buttons, cx))
                .child(card(None, rows, cx))
                .child(card(Some("Rules"), rules, cx))
                .into_any_element()
        }
        Section::ConfigMaps => {
            let c = item_of!(list, index, selected_key, ConfigMaps)?.clone();
            let last = c.data.len().saturating_sub(1);
            let rows: Vec<AnyElement> = c
                .data
                .iter()
                .enumerate()
                .map(|(n, (k, v))| {
                    let shown = if v.len() > 600 {
                        format!(
                            "{}…",
                            &v[..v.char_indices().nth(600).map(|(i, _)| i).unwrap_or(v.len())]
                        )
                    } else {
                        v.clone()
                    };
                    kv_row(k.clone(), mono_text(shown, cx), n < last, cx)
                })
                .collect();
            div()
                .flex()
                .flex_col()
                .gap(px(metrics::S12))
                .child(title_row(&c.name, id, vec![], cx))
                .child(card(
                    None,
                    vec![kv_row(
                        "Namespace",
                        long_text(c.namespace.clone(), cx),
                        false,
                        cx,
                    )],
                    cx,
                ))
                .child(if rows.is_empty() {
                    quiet_note("No keys.", "configmaps.no-keys", cx)
                } else {
                    card(Some("Data"), rows, cx)
                })
                .into_any_element()
        }
        Section::Secrets => {
            let c = item_of!(list, index, selected_key, Secrets)?.clone();
            let last = c.keys.len().saturating_sub(1);
            let revealed = state.more.revealed.clone();
            let rows: Vec<AnyElement> = c
                .keys
                .iter()
                .enumerate()
                .map(|(n, k)| {
                    let shown = revealed
                        .as_ref()
                        .filter(|r| r.secret_id == selected && &r.key == k);
                    let value: AnyElement = match shown {
                        Some(r) => {
                            let words = match &r.value {
                                None => "Reading…".to_string(),
                                Some(Ok(v)) => v.clone(),
                                Some(Err(e)) => e.clone(),
                            };
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    // A long value is cut here; Copy takes the whole of it.
                                    text_style(div(), TextStyle::Mono)
                                        .min_w_0()
                                        .max_w(px(120.0))
                                        .overflow_hidden()
                                        .text_ellipsis()
                                        .whitespace_nowrap()
                                        .text_color(theme.color(&color::TEXT))
                                        .child(words.clone())
                                        .test_id(format!("secrets.value.{k}"))
                                        .text(words),
                                )
                                .child(button(
                                    "secrets.copy",
                                    "Copy",
                                    ButtonRole::Secondary,
                                    &this,
                                    more(MoreAction::CopyValue),
                                    window,
                                    cx,
                                ))
                                .child(button(
                                    "secrets.hide",
                                    "Hide",
                                    ButtonRole::Secondary,
                                    &this,
                                    more(MoreAction::Hide),
                                    window,
                                    cx,
                                ))
                                .into_any_element()
                        }
                        None => div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.0))
                            .child(mono_text("••••••••", cx))
                            .child(button(
                                format!("secrets.reveal.{k}"),
                                "Reveal",
                                ButtonRole::Secondary,
                                &this,
                                more(MoreAction::Reveal {
                                    secret_id: selected.clone(),
                                    key: k.clone(),
                                }),
                                window,
                                cx,
                            ))
                            .into_any_element(),
                    };
                    kv_row_controls(k.clone(), value, n < last, cx)
                })
                .collect();
            div()
                .flex()
                .flex_col()
                .gap(px(metrics::S12))
                .child(title_row(&c.name, id, vec![], cx))
                .child(card(
                    None,
                    vec![
                        kv_row("Namespace", long_text(c.namespace.clone(), cx), true, cx),
                        kv_row("Type", long_text(c.kind.clone(), cx), false, cx),
                    ],
                    cx,
                ))
                .child(if rows.is_empty() { quiet_note("No keys.", "secrets.no-keys", cx) } else { card(Some("Keys"), rows, cx) })
                .child(
                    text_style(div(), TextStyle::Caption)
                        .text_color(theme.color(&color::TEXT3))
                        .child("Values stay hidden until you reveal one; leaving the page hides it again."),
                )
                .into_any_element()
        }
        Section::Nodes => {
            let n = item_of!(list, index, selected_key, Nodes)?.clone();
            let metric = state
                .more
                .resources
                .as_ref()
                .and_then(|r| r.node_metrics.as_ref())
                .and_then(|m| m.iter().find(|m| m.name == n.name).cloned());
            let mut rows = vec![
                kv_row("Status", node_status(&n, cx), true, cx),
                kv_row(
                    "Roles",
                    long_text(
                        if n.roles.is_empty() {
                            "worker".into()
                        } else {
                            n.roles.join(", ")
                        },
                        cx,
                    ),
                    true,
                    cx,
                ),
                kv_row("Kubelet", long_text(n.version.clone(), cx), true, cx),
                kv_row(
                    "Internal IP",
                    long_text(n.internal_ip.clone().unwrap_or_else(|| "-".into()), cx),
                    true,
                    cx,
                ),
                kv_row("OS", long_text(n.os_image.clone(), cx), true, cx),
                kv_row("Kernel", long_text(n.kernel.clone(), cx), true, cx),
                kv_row("Runtime", long_text(n.runtime.clone(), cx), true, cx),
                kv_row("CPU", long_text(cpu_words(n.cpu_millicores), cx), true, cx),
                kv_row(
                    "Memory",
                    long_text(memory_words(n.memory_bytes), cx),
                    true,
                    cx,
                ),
                kv_row("Pods", long_text(n.pods_capacity.to_string(), cx), true, cx),
            ];
            if let Some(m) = metric {
                rows.push(kv_row(
                    "In use",
                    long_text(
                        format!(
                            "CPU {} ({}%) · Memory {} ({}%)",
                            cpu_words(m.cpu_millicores),
                            percent(m.cpu_millicores as f64, n.cpu_millicores as f64),
                            memory_words(m.memory_bytes),
                            percent(m.memory_bytes as f64, n.memory_bytes as f64)
                        ),
                        cx,
                    ),
                    true,
                    cx,
                ));
            }
            rows.push(kv_row("Age", long_text(age(n.created, now), cx), false, cx));
            let last = n.conditions.len().saturating_sub(1);
            let conditions = n
                .conditions
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    let words = match c.message.as_deref().or(c.reason.as_deref()) {
                        Some(m) if !m.is_empty() => format!("{} · {m}", c.status),
                        _ => c.status.clone(),
                    };
                    kv_row(c.kind.clone(), long_text(words, cx), i < last, cx)
                })
                .collect();
            div()
                .flex()
                .flex_col()
                .gap(px(metrics::S12))
                .child(title_row(&n.name, id, vec![], cx))
                .child(card(None, rows, cx))
                .child(card(Some("Conditions"), conditions, cx))
                .into_any_element()
        }
        Section::Events => {
            let e = item_of!(list, index, selected_key, Events)?.clone();
            let mut buttons = vec![];
            if e.object_kind == "Pod" {
                buttons.push(button(
                    "events.show-pod",
                    "Show Pod",
                    ButtonRole::Secondary,
                    &this,
                    more(MoreAction::OpenPod(format!(
                        "{}/{}",
                        e.namespace, e.object_name
                    ))),
                    window,
                    cx,
                ));
            }
            let rows = vec![
                kv_row("Type", long_text(e.level.clone(), cx), true, cx),
                kv_row("Reason", long_text(e.reason.clone(), cx), true, cx),
                kv_row(
                    "Object",
                    long_text(format!("{} {}", e.object_kind, e.object_name), cx),
                    true,
                    cx,
                ),
                kv_row("Namespace", long_text(e.namespace.clone(), cx), true, cx),
                kv_row("Count", long_text(e.count.to_string(), cx), true, cx),
                kv_row(
                    "Last seen",
                    long_text(format!("{} ago", age(e.last_seen, now)), cx),
                    false,
                    cx,
                ),
            ];
            div()
                .flex()
                .flex_col()
                .gap(px(metrics::S12))
                .child(title_row(&e.reason, id, buttons, cx))
                .child(
                    text_style(div(), TextStyle::Body)
                        .text_color(theme.color(&color::TEXT))
                        .child(e.message.clone())
                        .test_id("events.message")
                        .text(e.message.clone()),
                )
                .child(card(None, rows, cx))
                .into_any_element()
        }
        Section::Pods | Section::Services => return None,
    };
    Some(pad(el, id))
}

/// The Scale sheet's body: the number of replicas with − and +.
pub fn scale_body(
    page: &KubePage,
    window: &mut Window,
    cx: &mut Context<KubePage>,
) -> Option<AnyElement> {
    let draft = page.state.more.scale.clone()?;
    let theme = cx.theme();
    let this = cx.entity();
    let n = draft.replicas;
    Some(
        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_center()
            .gap(px(16.0))
            .py(px(8.0))
            .child(button(
                "workloads.scale-less",
                "−",
                ButtonRole::Secondary,
                &this,
                more(MoreAction::SetScale(n.saturating_sub(1))),
                window,
                cx,
            ))
            .child(
                text_style(div(), TextStyle::Title)
                    .min_w(px(48.0))
                    .text_center()
                    .text_color(theme.color(&color::TEXT))
                    .child(n.to_string())
                    .test_id("workloads.scale-value")
                    .text(n.to_string()),
            )
            .child(button(
                "workloads.scale-more",
                "+",
                ButtonRole::Secondary,
                &this,
                more(MoreAction::SetScale(n + 1)),
                window,
                cx,
            ))
            .into_any_element(),
    )
}
