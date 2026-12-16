// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The detail panes: a pod's Info, Logs, Terminal and Stats tabs and a service's details with its forwards and ports.
//!
//! KIT-SWAP: the log lines and the terminal lines are drawn by simple mono panes here; the log view and the terminal view of
//! job u6-kit-logs replace `logs_pane` and `terminal_pane`.

use super::form::{info_group, info_row, quiet_note, value_text};
use super::page::KubePage;
use super::rows::shape_of;
use castle_kit::{
    checkbox, table::status_cell, test_id::TestIdExt as _, text_style, Button, ButtonRole,
    ButtonSize, CheckState, ThemeExt as _,
};
use castle_tokens::{color, metrics, TextStyle};
use desk_model::{KubeService, LogStream, Pod};
use desk_state::kube::{
    age, cannot_open, cannot_open_port, cluster_ip_of, cpu_percent, memory_text, status_of,
    KubeAction, PodStats, PodTab,
};
use gpui::{div, prelude::*, px, AnyElement, Context, SharedString, Window};
use std::rc::Rc;

fn pad(el: impl IntoElement) -> gpui::Div {
    div()
        .size_full()
        .px(px(metrics::S24))
        .py(px(metrics::S12))
        .flex()
        .flex_col()
        .gap(px(metrics::S12))
        .child(el)
}

/// The Info tab.
pub fn pod_info(page: &KubePage, pod: &Pod, cx: &mut Context<KubePage>) -> AnyElement {
    let theme = cx.theme();
    let s = status_of(pod);
    let rows = vec![
        info_row(
            "Name",
            None,
            text_style(div(), TextStyle::BodySemibold)
                .text_color(theme.color(&color::TEXT))
                .child(pod.name.clone())
                .test_id("pods.info.name")
                .text(pod.name.clone()),
            true,
            cx,
        ),
        info_row(
            "Namespace",
            None,
            value_text(pod.namespace.clone(), cx),
            true,
            cx,
        ),
        info_row(
            "Status",
            None,
            status_cell(
                SharedString::from(format!("pods.info.status.{}", pod.id())),
                shape_of(s.shape),
                &s.word,
                cx,
            ),
            true,
            cx,
        ),
        info_row(
            "Ready",
            None,
            value_text(format!("{}/{}", pod.ready, pod.total), cx),
            true,
            cx,
        ),
        info_row(
            "Restarts",
            None,
            value_text(pod.restarts.to_string(), cx),
            true,
            cx,
        ),
        info_row(
            "IP",
            None,
            value_text(pod.ip.clone().unwrap_or_else(|| "-".into()), cx),
            true,
            cx,
        ),
        info_row(
            "Node",
            None,
            value_text(pod.node.clone().unwrap_or_else(|| "-".into()), cx),
            true,
            cx,
        ),
        info_row(
            "Containers",
            None,
            value_text(pod.containers.join(", "), cx),
            true,
            cx,
        ),
        info_row(
            "Age",
            None,
            value_text(age(pod.created, page.state.now), cx),
            false,
            cx,
        ),
    ];
    div()
        .id("pods.info")
        .size_full()
        .overflow_y_scroll()
        .child(pad(info_group(None, rows, cx)))
        .test_id("pods.info")
        .into_any_element()
}

/// The Logs tab.
pub fn logs_pane(
    page: &KubePage,
    pod: &Pod,
    window: &mut Window,
    cx: &mut Context<KubePage>,
) -> AnyElement {
    let theme = cx.theme();
    let this = cx.entity();
    let state = &page.state;
    let mut col = div().flex().flex_col().gap(px(2.0)).p(px(metrics::S8));
    if pod.restarts > 0 {
        let on = state.previous_logs;
        let this = this.clone();
        col = col.child(
            checkbox(
                "pods.logs-previous",
                "Previous container",
                on,
                CheckState::default(),
                &theme,
                window,
                cx,
                Rc::new(move |value, _, cx| {
                    this.update(cx, |p, cx| {
                        p.dispatch(KubeAction::SetPreviousLogs(value), cx)
                    });
                }),
            )
            .test_id("pods.logs-previous")
            .text("Previous container"),
        );
    }
    let logs = state.logs.as_ref();
    if let Some(error) = logs.and_then(|l| l.error.clone()) {
        let this = this.clone();
        col = col
            .child(
                text_style(div(), TextStyle::Caption)
                    .text_color(theme.color(&color::ORANGE_INK))
                    .child(format!("Logs could not be read: {error}"))
                    .test_id("pods.logs-error")
                    .text(format!("Logs could not be read: {error}")),
            )
            .child(
                div().pt(px(4.0)).child(
                    Button::new("pods.logs-retry", ButtonRole::Secondary)
                        .size(ButtonSize::Small)
                        .label("Try Again")
                        .on_click(move |_, _, cx| {
                            this.update(cx, |p, cx| p.dispatch(KubeAction::RetryLogs, cx));
                        })
                        .build(window, cx)
                        .test_id("pods.logs-retry")
                        .text("Try Again"),
                ),
            );
    } else if logs.is_none_or(|l| l.lines.is_empty()) {
        let words = if logs.is_some_and(|l| l.ended) {
            "No log lines yet"
        } else {
            "Waiting for log lines…"
        };
        col = col.child(
            text_style(div(), TextStyle::Caption)
                .text_color(theme.color(&color::TEXT2))
                .child(words)
                .test_id("pods.logs-empty")
                .text(words),
        );
    }
    if let Some(logs) = logs {
        let filter = state.more.log_filter.to_lowercase();
        for line in logs
            .lines
            .iter()
            .filter(|l| filter.is_empty() || l.text.to_lowercase().contains(&filter))
        {
            let ink = if line.stream == LogStream::Stderr {
                &color::ORANGE_INK
            } else {
                &color::TEXT
            };
            col = col.child(
                text_style(div(), TextStyle::Mono)
                    .w_full()
                    .text_color(theme.color(ink))
                    .child(line.text.clone()),
            );
        }
    }
    div()
        .size_full()
        .px(px(metrics::S24))
        .py(px(metrics::S12))
        .child(
            // A long log says where it is with a thin indicator at its right edge, that the pointer can drag (R08).
            div()
                .relative()
                .size_full()
                .rounded(px(metrics::RADIUS_CONTROL))
                .bg(theme.color(&color::FILL))
                .child(
                    div()
                        .id("pods.logs-scroll")
                        .size_full()
                        .overflow_y_scroll()
                        .track_scroll(&page.log_scroll)
                        .child(col),
                )
                .child(castle_kit::scroll_indicator::scroll_indicator(
                    "pods.logs-scroll-indicator",
                    page.log_scroll.clone(),
                    theme.color(&color::TEXT),
                    window,
                    cx,
                )),
        )
        .test_id("pods.logs")
        .into_any_element()
}

/// The Terminal tab: a shell in the pod's first container.
pub fn terminal_pane(page: &KubePage, pod: &Pod, cx: &mut Context<KubePage>) -> AnyElement {
    let theme = cx.theme();
    if pod.phase != "Running" {
        return quiet_note(
            format!(
                "{} is not running, so it has no shell. Its terminal opens once it runs.",
                pod.name
            ),
            "pods.terminal-not-running",
            cx,
        );
    }
    let mut col = div().flex().flex_col().p(px(metrics::S12));
    if let Some(t) = &page.state.terminal {
        for line in &t.lines {
            col = col.child(
                text_style(div(), TextStyle::Mono)
                    .w_full()
                    .whitespace_nowrap()
                    .text_color(theme.color(&color::TEXT))
                    .child(line.trim_start_matches('\u{0}').to_string()),
            );
        }
        if let Some(error) = &t.error {
            col = col.child(
                text_style(div(), TextStyle::Caption)
                    .text_color(theme.color(&color::ORANGE_INK))
                    .child(format!("The shell could not open: {error}")),
            );
        }
    }
    div()
        .size_full()
        .px(px(metrics::S24))
        .py(px(metrics::S12))
        .child(
            div()
                .id("pods.terminal-scroll")
                .size_full()
                .overflow_y_scroll()
                .rounded(px(metrics::RADIUS_CONTROL))
                .bg(theme.color(&color::FILL))
                .child(col),
        )
        .test_id("pods.terminal")
        .into_any_element()
}

/// The Stats tab: CPU and memory from metrics-server, or one calm line.
pub fn stats_pane(page: &KubePage, cx: &mut Context<KubePage>) -> AnyElement {
    let theme = cx.theme();
    match &page.state.pod_stats {
        Some(PodStats::Usage {
            cpu_millicores,
            memory_bytes,
        }) => {
            let rows = vec![
                info_row(
                    "CPU",
                    Some(format!("{cpu_millicores}m of one CPU").into()),
                    value_text(cpu_percent(*cpu_millicores), cx),
                    true,
                    cx,
                ),
                info_row("Memory", None, value_text(memory_text(*memory_bytes), cx), false, cx),
            ];
            div()
                .size_full()
                .child(
                    pad(info_group(None, rows, cx)).child(
                        text_style(div(), TextStyle::Caption)
                            .text_color(theme.color(&color::TEXT3))
                            .child("From metrics-server, every few seconds."),
                    ),
                )
                .test_id("pods.stats-figures")
                .into_any_element()
        }
        Some(PodStats::NoMetricsServer) => quiet_note(
            "Stats need metrics-server, which this cluster doesn't run.",
            "pods.stats-no-metrics",
            cx,
        ),
        Some(PodStats::NotYet) => quiet_note(
            "No figures for this pod yet. metrics-server reads running pods every 15 seconds or so.",
            "pods.stats-not-yet",
            cx,
        ),
        Some(PodStats::Failed(message)) => quiet_note(
            format!("Stats could not be read: {message}."),
            "pods.stats-error",
            cx,
        ),
        Some(PodStats::Loading) | None => quiet_note("Loading stats…", "pods.stats-loading", cx),
    }
}

/// The detail of the selected pod for the chosen tab.
pub fn pod_detail(
    page: &KubePage,
    pod: &Pod,
    window: &mut Window,
    cx: &mut Context<KubePage>,
) -> AnyElement {
    let body = match page.state.pod_tab {
        PodTab::Info => super::pod_more::info(page, pod, window, cx),
        PodTab::Logs => div()
            .size_full()
            .flex()
            .flex_col()
            .child(super::pod_more::logs_bar(page, pod, window, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .child(logs_pane(page, pod, window, cx)),
            )
            .into_any_element(),
        PodTab::Terminal => super::pod_more::exec(page, pod, window, cx),
        // One id for the tab whatever it shows (the list, none, reading, a failure): the flows wait for it.
        PodTab::Events => div()
            .size_full()
            .child(super::pod_more::events(page, pod, cx))
            .test_id("pods.events-tab")
            .into_any_element(),
        PodTab::Yaml => div()
            .size_full()
            .child(super::pod_more::yaml(page, pod, window, cx))
            .test_id("pods.yaml-tab")
            .into_any_element(),
        PodTab::Stats => stats_pane(page, cx),
    };
    let _ = (pod_info, terminal_pane);
    div()
        .size_full()
        .child(body)
        .test_id("pods.detail")
        .into_any_element()
}

/// The detail of the selected service.
pub fn service_detail(
    page: &KubePage,
    service: &KubeService,
    window: &mut Window,
    cx: &mut Context<KubePage>,
) -> AnyElement {
    let theme = cx.theme();
    let this = cx.entity();
    let state = &page.state;
    let selector = if service.selector.is_empty() {
        "-".to_string()
    } else {
        service
            .selector
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let rows = vec![
        info_row(
            "Name",
            None,
            text_style(div(), TextStyle::BodySemibold)
                .text_color(theme.color(&color::TEXT))
                .child(service.name.clone())
                .test_id("services.info.name")
                .text(service.name.clone()),
            true,
            cx,
        ),
        info_row(
            "Namespace",
            None,
            value_text(service.namespace.clone(), cx),
            true,
            cx,
        ),
        info_row("Type", None, value_text(service.kind.clone(), cx), true, cx),
        info_row(
            "Cluster IP",
            None,
            value_text(cluster_ip_of(service), cx),
            true,
            cx,
        ),
        info_row(
            "External IP",
            None,
            value_text(
                service.external_ip.clone().unwrap_or_else(|| "-".into()),
                cx,
            ),
            true,
            cx,
        ),
        info_row("Selector", None, value_text(selector, cx), false, cx),
    ];
    let mut col = div()
        .flex()
        .flex_col()
        .gap(px(metrics::S12))
        .child(info_group(None, rows, cx));
    if let Some(reason) = cannot_open(service) {
        col = col.child(
            text_style(div(), TextStyle::Body)
                .text_color(theme.color(&color::TEXT2))
                .child(reason.clone())
                .test_id("services.cannot-open")
                .text(reason),
        );
    } else if let Some(failure) = state
        .open_failure
        .as_ref()
        .filter(|f| f.service_id == service.id())
    {
        let open = page.details_open;
        let toggle = this.clone();
        col = col.child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    text_style(div(), TextStyle::Body)
                        .text_color(theme.color(&color::TEXT))
                        .child(failure.words.clone())
                        .test_id("services.open-failure")
                        .text(failure.words.clone()),
                )
                .child(
                    div()
                        .id("services.open-failure-disclosure")
                        .cursor_pointer()
                        .on_click(move |_, _, cx| {
                            toggle.update(cx, |p, cx| {
                                p.details_open = !p.details_open;
                                cx.notify();
                            });
                        })
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(4.0))
                        .child(castle_kit::disclosure_chevron(
                            open,
                            "services.open-failure-chevron",
                            1.0,
                            &theme,
                            window,
                            cx,
                        ))
                        .child(
                            text_style(div(), TextStyle::Caption)
                                .text_color(theme.color(&color::TEXT2))
                                .child("Details"),
                        )
                        .test_id("services.open-failure-disclosure"),
                )
                .when(open, |d| {
                    d.child(
                        text_style(div(), TextStyle::Caption)
                            .text_color(theme.color(&color::TEXT2))
                            .child(failure.details.clone())
                            .test_id("services.open-failure-details")
                            .text(failure.details.clone()),
                    )
                }),
        );
    }
    let forwards: Vec<_> = state
        .forwards
        .iter()
        .filter(|f| f.namespace == service.namespace && f.service == service.name)
        .cloned()
        .collect();
    if !forwards.is_empty() {
        let last = forwards.len() - 1;
        let rows = forwards
            .iter()
            .enumerate()
            .map(|(i, f)| {
                let this = this.clone();
                let id = f.id.clone();
                let stop_id = format!("services.stop-forward.{}-{}", f.service, f.remote_port);
                info_row(
                    format!("localhost:{}", f.local_port),
                    Some(format!("to port {}", f.remote_port).into()),
                    Button::new(SharedString::from(stop_id.clone()), ButtonRole::Secondary)
                        .size(ButtonSize::Small)
                        .label("Stop")
                        .on_click(move |_, _, cx| {
                            let id = id.clone();
                            this.update(cx, |p, cx| p.dispatch(KubeAction::StopForward(id), cx));
                        })
                        .build(window, cx)
                        .test_id(stop_id)
                        .text("Stop"),
                    i < last,
                    cx,
                )
            })
            .collect();
        col = col.child(info_group(Some("Forwarding"), rows, cx));
    }
    let last = service.ports.len().saturating_sub(1);
    let whole_reason = cannot_open(service);
    let rows = service
        .ports
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let reason = cannot_open_port(service, &p.proto);
            if whole_reason.is_some() {
                // A service that cannot be opened lists its ports without Open (old-4).
                return info_row(
                    match &p.name {
                        Some(n) => format!("{n} {}", p.port),
                        None => format!("Port {}", p.port),
                    },
                    Some(format!("to {}", p.target_port).into()),
                    value_text(p.proto.clone(), cx),
                    i < last,
                    cx,
                );
            }
            let label = match &p.name {
                Some(n) => format!("{n} {}", p.port),
                None => format!("Port {}", p.port),
            };
            let this = this.clone();
            let (id, port) = (service.id(), p.port);
            let suffix = if p.proto == "TCP" {
                String::new()
            } else {
                format!("-{}", p.proto.to_lowercase())
            };
            let test = format!("services.open.{}-{}{suffix}", service.id(), p.port);
            let disabled = reason.is_some();
            let mut value = div().flex().flex_row().items_center().gap(px(8.0));
            if p.proto != "TCP" {
                value = value.child(value_text(p.proto.clone(), cx));
            }
            value = value.child(
                Button::new(SharedString::from(test.clone()), ButtonRole::Secondary)
                    .size(ButtonSize::Small)
                    .label("Open")
                    .disabled(disabled)
                    .on_click(move |_, _, cx| {
                        let id = id.clone();
                        this.update(cx, |p, cx| {
                            p.dispatch(
                                KubeAction::OpenService {
                                    id,
                                    port: Some(port),
                                },
                                cx,
                            )
                        });
                    })
                    .build(window, cx)
                    .test_id(test)
                    .text("Open")
                    .enabled(!disabled),
            );
            info_row(
                label,
                Some(format!("to {}", p.target_port).into()),
                value,
                i < last,
                cx,
            )
        })
        .collect();
    col = col.child(info_group(Some("Ports"), rows, cx));
    div()
        .id("services.detail-scroll")
        .size_full()
        .overflow_y_scroll()
        .child(pad(col))
        .test_id("services.detail")
        .into_any_element()
}
