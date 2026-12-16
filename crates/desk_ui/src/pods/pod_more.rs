// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The whole of one pod (R07, `docs/spec-kube-remote.md` S07 to S14): the Info tab with its containers, env (Secrets and ConfigMaps by
//! reference), ports with Open, labels and conditions; the Logs bar (container, filter, copy); the Exec tab (one command, its output,
//! a shell in Terminal); the Events tab; the YAML tab.

use super::form::quiet_note;
use super::kinds::{card, kv_row, long_text, mono_text};
use super::page::KubePage;
use super::rows::shape_of;
use castle_kit::{
    table::status_cell, test_id::TestIdExt as _, text_field, text_style, Button, ButtonRole,
    ButtonSize, ThemeExt as _,
};
use castle_tokens::{color, metrics, TextStyle};
use desk_model::{EnvValue, Pod, PodDetail};
use desk_state::kube::{age, status_of, KubeAction};
use desk_state::kube_more::{uptime, MoreAction};
use gpui::{div, prelude::*, px, AnyElement, App, Context, Entity, SharedString, Window};

fn more(action: MoreAction) -> KubeAction {
    KubeAction::More(action)
}

fn small(
    id: impl Into<String>,
    label: impl Into<String>,
    page: &Entity<KubePage>,
    action: KubeAction,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let id: String = id.into();
    let label: String = label.into();
    let page = page.clone();
    Button::new(SharedString::from(id.clone()), ButtonRole::Secondary)
        .size(ButtonSize::Small)
        .label(label.clone())
        .on_click(move |_, _, cx| {
            let action = action.clone();
            page.update(cx, |p, cx| p.dispatch(action, cx));
        })
        .build(window, cx)
        .test_id(id)
        .text(label)
        .into_any_element()
}

fn scroll(id: &'static str, el: impl IntoElement) -> AnyElement {
    div()
        .id(id)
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
        .test_id(id)
        .into_any_element()
}

fn env_words(v: &EnvValue) -> String {
    match v {
        EnvValue::Plain { value } => value.clone(),
        other => other.words(),
    }
}

/// The Info tab: the pod, its containers and their env, its labels and conditions (S07, S08).
pub fn info(
    page: &KubePage,
    pod: &Pod,
    window: &mut Window,
    cx: &mut Context<KubePage>,
) -> AnyElement {
    let theme = cx.theme();
    let this = cx.entity();
    let state = &page.state;
    let now = state.now;
    let detail: Option<PodDetail> = state
        .more
        .info
        .as_ref()
        .filter(|i| i.pod_id == pod.id())
        .and_then(|i| i.detail.clone())
        .and_then(Result::ok);
    let failed = state
        .more
        .info
        .as_ref()
        .filter(|i| i.pod_id == pod.id())
        .and_then(|i| i.detail.clone())
        .and_then(Result::err);
    let s = status_of(pod);
    let mut head = div().flex().flex_row().items_center().gap(px(8.0)).child(
        text_style(div(), TextStyle::CalloutSemibold)
            .flex_1()
            .min_w_0()
            .text_color(theme.color(&color::TEXT))
            .child(pod.name.clone())
            .test_id("pods.info.name")
            .text(pod.name.clone()),
    );
    head = head.child(small(
        "pods.copy-name",
        "Copy Name",
        &this,
        KubeAction::CopyTapped(pod.name.clone()),
        window,
        cx,
    ));
    let started = detail
        .as_ref()
        .and_then(|d| d.started)
        .unwrap_or(pod.created);
    let mut rows = vec![
        kv_row(
            "Status",
            status_cell(
                SharedString::from(format!("pods.info.status.{}", pod.id())),
                shape_of(s.shape),
                &s.word,
                cx,
            ),
            true,
            cx,
        ),
        kv_row("Namespace", long_text(pod.namespace.clone(), cx), true, cx),
        kv_row(
            "Ready",
            long_text(format!("{} of {}", pod.ready, pod.total), cx),
            true,
            cx,
        ),
        kv_row(
            "Restarts",
            long_text(pod.restarts.to_string(), cx),
            true,
            cx,
        ),
        kv_row(
            "Age",
            long_text(
                format!("{} · up {}", age(pod.created, now), uptime(started, now)),
                cx,
            ),
            true,
            cx,
        ),
        kv_row(
            "Node",
            long_text(pod.node.clone().unwrap_or_else(|| "-".into()), cx),
            true,
            cx,
        ),
        kv_row(
            "Pod IP",
            long_text(pod.ip.clone().unwrap_or_else(|| "-".into()), cx),
            true,
            cx,
        ),
    ];
    if let Some(d) = &detail {
        let owner = d
            .owner
            .as_ref()
            .map(|(k, n)| format!("{k} {n}"))
            .unwrap_or_else(|| "None (a bare pod)".into());
        rows.push(kv_row("Owner", long_text(owner, cx), true, cx));
        rows.push(kv_row(
            "Service account",
            long_text(d.service_account.clone().unwrap_or_else(|| "-".into()), cx),
            true,
            cx,
        ));
        rows.push(kv_row(
            "QoS",
            long_text(d.qos.clone().unwrap_or_else(|| "-".into()), cx),
            false,
            cx,
        ));
    } else if let Some(last) = rows.pop() {
        let _ = last;
        rows.push(kv_row(
            "Pod IP",
            long_text(pod.ip.clone().unwrap_or_else(|| "-".into()), cx),
            false,
            cx,
        ));
    }
    let mut col = div()
        .flex()
        .flex_col()
        .gap(px(metrics::S12))
        .child(head)
        .child(card(None, rows, cx));

    // Forwards of this pod.
    let forwards: Vec<_> = state
        .forwards
        .iter()
        .filter(|f| f.namespace == pod.namespace && f.service == format!("pod/{}", pod.name))
        .cloned()
        .collect();
    if !forwards.is_empty() {
        let last = forwards.len() - 1;
        let rows = forwards
            .iter()
            .enumerate()
            .map(|(i, f)| {
                kv_row(
                    format!("localhost:{}", f.local_port),
                    small(
                        format!("pods.stop-forward.{}", f.remote_port),
                        "Stop",
                        &this,
                        KubeAction::StopForward(f.id.clone()),
                        window,
                        cx,
                    ),
                    i < last,
                    cx,
                )
            })
            .collect();
        col = col.child(card(Some("Forwarding"), rows, cx));
    }

    match (&detail, failed) {
        (Some(d), _) => {
            for c in &d.containers {
                let mut rows = vec![
                    kv_row("Image", mono_text(c.image.clone(), cx), true, cx),
                    kv_row(
                        "State",
                        long_text(
                            format!(
                                "{}{}",
                                c.state,
                                c.started_at
                                    .map(|t| format!(" · up {}", uptime(t, now)))
                                    .unwrap_or_default()
                            ),
                            cx,
                        ),
                        true,
                        cx,
                    ),
                    kv_row(
                        "Ready · Restarts",
                        long_text(
                            format!("{} · {}", if c.ready { "Yes" } else { "No" }, c.restarts),
                            cx,
                        ),
                        c.last_terminated.is_some()
                            || !c.ports.is_empty()
                            || !c.requests.is_empty()
                            || !c.limits.is_empty(),
                        cx,
                    ),
                ];
                if let Some(t) = &c.last_terminated {
                    rows.push(kv_row(
                        "Last ended",
                        long_text(t.clone(), cx),
                        !c.ports.is_empty() || !c.requests.is_empty(),
                        cx,
                    ));
                }
                if !c.requests.is_empty() || !c.limits.is_empty() {
                    let words = |m: &std::collections::BTreeMap<String, String>| {
                        if m.is_empty() {
                            "-".to_string()
                        } else {
                            m.iter()
                                .map(|(k, v)| format!("{k} {v}"))
                                .collect::<Vec<_>>()
                                .join(", ")
                        }
                    };
                    rows.push(kv_row(
                        "Requests · Limits",
                        long_text(format!("{} · {}", words(&c.requests), words(&c.limits)), cx),
                        !c.ports.is_empty(),
                        cx,
                    ));
                }
                let last_port = c.ports.len().saturating_sub(1);
                for (i, p) in c.ports.iter().enumerate() {
                    let label = match &p.name {
                        Some(n) => format!("Port {} ({n})", p.port),
                        None => format!("Port {}", p.port),
                    };
                    let value: AnyElement = if p.proto == "TCP" && pod.phase == "Running" {
                        small(
                            format!("pods.open-port.{}", p.port),
                            "Open",
                            &this,
                            more(MoreAction::ForwardPodPort(p.port)),
                            window,
                            cx,
                        )
                    } else {
                        long_text(p.proto.clone(), cx)
                    };
                    rows.push(kv_row(label, value, i < last_port, cx));
                }
                let title = if c.init {
                    format!("Init container {}", c.name)
                } else {
                    format!("Container {}", c.name)
                };
                col = col.child(card(Some(&title), rows, cx));
                if !c.env.is_empty() || !c.env_from.is_empty() {
                    let total = c.env.len() + c.env_from.len();
                    let mut env_rows: Vec<AnyElement> = vec![];
                    for (i, e) in c.env.iter().enumerate() {
                        let words = env_words(&e.value);
                        let by_ref = !matches!(e.value, EnvValue::Plain { .. });
                        let value = text_style(div(), TextStyle::Mono)
                            .min_w_0()
                            .text_right()
                            .text_color(theme.color(if by_ref {
                                &color::TEXT3
                            } else {
                                &color::TEXT2
                            }))
                            .child(words.clone())
                            .test_id(format!("pods.env.{}.{}", c.name, e.name))
                            .text(words);
                        env_rows.push(kv_row(e.name.clone(), value, i + 1 < total, cx));
                    }
                    for (i, f) in c.env_from.iter().enumerate() {
                        env_rows.push(kv_row(
                            "All keys",
                            long_text(f.clone(), cx),
                            c.env.len() + i + 1 < total,
                            cx,
                        ));
                    }
                    col = col.child(card(
                        Some(&format!("Environment of {}", c.name)),
                        env_rows,
                        cx,
                    ));
                }
            }
            if !pod.labels.is_empty() {
                let last = pod.labels.len() - 1;
                let rows = pod
                    .labels
                    .iter()
                    .enumerate()
                    .map(|(i, (k, v))| kv_row(k.clone(), mono_text(v.clone(), cx), i < last, cx))
                    .collect();
                col = col.child(card(Some("Labels"), rows, cx));
            }
            if !d.conditions.is_empty() {
                let last = d.conditions.len() - 1;
                let rows = d
                    .conditions
                    .iter()
                    .enumerate()
                    .map(|(i, c)| {
                        let mut words = c.status.clone();
                        if let Some(r) = c.reason.as_deref().filter(|r| !r.is_empty()) {
                            words.push_str(&format!(" · {r}"));
                        }
                        kv_row(c.kind.clone(), long_text(words, cx), i < last, cx)
                    })
                    .collect();
                col = col.child(card(Some("Conditions"), rows, cx));
            }
        }
        (None, Some(e)) => {
            col = col.child(quiet_note(
                format!("The pod's details could not be read: {e}"),
                "pods.info-error",
                cx,
            ));
        }
        (None, None) => {
            col = col.child(
                text_style(div(), TextStyle::Caption)
                    .text_color(theme.color(&color::TEXT3))
                    .child("Reading containers and env…")
                    .test_id("pods.info-loading")
                    .text("Reading containers and env…"),
            );
        }
    }
    scroll("pods.info", col)
}

/// The bar over the log lines: the container, the filter, Copy (S09).
pub fn logs_bar(
    page: &KubePage,
    pod: &Pod,
    window: &mut Window,
    cx: &mut Context<KubePage>,
) -> AnyElement {
    let this = cx.entity();
    let state = &page.state;
    let mut bar = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(6.0));
    if pod.containers.len() > 1 {
        let chosen = state
            .more
            .log_container
            .clone()
            .unwrap_or_else(|| pod.containers[0].clone());
        for c in &pod.containers {
            let on = *c == chosen;
            let page = this.clone();
            let name = c.clone();
            let id = format!("pods.logs-container.{c}");
            bar = bar.child(
                Button::new(
                    SharedString::from(id.clone()),
                    if on {
                        ButtonRole::Primary
                    } else {
                        ButtonRole::Secondary
                    },
                )
                .size(ButtonSize::Small)
                .label(c.clone())
                .on_click(move |_, _, cx| {
                    let name = name.clone();
                    page.update(cx, |p, cx| {
                        p.dispatch(more(MoreAction::SetLogContainer(Some(name))), cx)
                    });
                })
                .build(window, cx)
                .test_id(id)
                .text(c.clone()),
            );
        }
    }
    let field = text_field(&page.log_filter)
        .icon("search")
        .build(window, cx);
    bar = bar.child(
        div()
            .flex_1()
            .min_w(px(160.0))
            .child(field)
            .test_id("pods.logs-filter"),
    );
    let lines = visible_log_text(page);
    bar = bar.child(small(
        "pods.logs-copy",
        "Copy",
        &this,
        KubeAction::CopyTapped(lines),
        window,
        cx,
    ));
    div()
        .px(px(metrics::S24))
        .pt(px(metrics::S8))
        .child(bar)
        .into_any_element()
}

/// The log lines the filter leaves, as text.
pub fn visible_log_text(page: &KubePage) -> String {
    let filter = page.state.more.log_filter.to_lowercase();
    page.state
        .logs
        .as_ref()
        .map(|l| {
            l.lines
                .iter()
                .filter(|line| filter.is_empty() || line.text.to_lowercase().contains(&filter))
                .map(|line| line.text.clone())
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default()
}

/// The Exec tab: one command at a time in the pod, its output, and a shell in the system terminal (S12).
pub fn exec(
    page: &KubePage,
    pod: &Pod,
    window: &mut Window,
    cx: &mut Context<KubePage>,
) -> AnyElement {
    let theme = cx.theme();
    let this = cx.entity();
    if pod.phase != "Running" {
        return quiet_note(
            format!(
                "{} is not running, so it can't run a command. Exec works once it runs.",
                pod.name
            ),
            "pods.terminal-not-running",
            cx,
        );
    }
    let pane = page
        .state
        .more
        .exec
        .clone()
        .filter(|p| p.pod_id == pod.id())
        .unwrap_or_default();
    let mut controls = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(6.0));
    if pod.containers.len() > 1 {
        let chosen = pane
            .container
            .clone()
            .unwrap_or_else(|| pod.containers[0].clone());
        for c in &pod.containers {
            let on = *c == chosen;
            let page = this.clone();
            let name = c.clone();
            let id = format!("pods.exec-container.{c}");
            controls = controls.child(
                Button::new(
                    SharedString::from(id.clone()),
                    if on {
                        ButtonRole::Primary
                    } else {
                        ButtonRole::Secondary
                    },
                )
                .size(ButtonSize::Small)
                .label(c.clone())
                .on_click(move |_, _, cx| {
                    let name = name.clone();
                    page.update(cx, |p, cx| {
                        p.dispatch(more(MoreAction::SetExecContainer(Some(name))), cx)
                    });
                })
                .build(window, cx)
                .test_id(id)
                .text(c.clone()),
            );
        }
    }
    let field = text_field(&page.exec_field)
        .icon("terminal")
        .build(window, cx);
    // In a narrow detail Open Shell in Terminal goes to a line of its own rather than off the edge.
    let command_row = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(6.0))
        .child(
            div()
                .flex_1()
                .min_w(px(160.0))
                .child(field)
                .test_id("pods.exec-command"),
        )
        .child({
            let page = this.clone();
            let label = if pane.running { "Running…" } else { "Run" };
            Button::new("pods.exec-run", ButtonRole::Primary)
                .size(ButtonSize::Small)
                .label(label)
                .disabled(pane.running)
                .on_click(move |_, window, cx| {
                    page.update(cx, |p, cx| p.run_exec(window, cx));
                })
                .build(window, cx)
                .test_id("pods.exec-run")
                .text(label)
        })
        .child(small(
            "pods.open-shell",
            "Open Shell in Terminal",
            &this,
            more(MoreAction::OpenShellTapped),
            window,
            cx,
        ));
    let mut out = div().flex().flex_col().gap(px(2.0)).p(px(metrics::S12));
    if pane.runs.is_empty() {
        out = out.child(
            text_style(div(), TextStyle::Caption)
                .text_color(theme.color(&color::TEXT2))
                .child("Type a command (ls, env, cat /etc/os-release) and press Run. Each runs on its own with sh -c; for a whole session use Open Shell in Terminal.")
                .test_id("pods.exec-empty")
                .text("Type a command"),
        );
    }
    for (i, run) in pane.runs.iter().enumerate() {
        out = out.child(
            text_style(div(), TextStyle::Mono)
                .text_color(theme.color(&color::TEXT3))
                .child(format!("$ {}", run.command)),
        );
        match &run.output {
            Ok(o) => {
                if !o.stdout.is_empty() {
                    out = out.child(
                        text_style(div(), TextStyle::Mono)
                            .w_full()
                            .text_color(theme.color(&color::TEXT))
                            .child(o.stdout.trim_end().to_string())
                            .test_id(format!("pods.exec-output.{i}"))
                            .text(o.stdout.trim_end().to_string()),
                    );
                }
                if !o.stderr.is_empty() {
                    out = out.child(
                        text_style(div(), TextStyle::Mono)
                            .w_full()
                            .text_color(theme.color(&color::ORANGE_INK))
                            .child(o.stderr.trim_end().to_string()),
                    );
                }
                if o.code != 0 {
                    out = out.child(
                        text_style(div(), TextStyle::Caption)
                            .text_color(theme.color(&color::ORANGE_INK))
                            .child(format!("exit {}", o.code))
                            .test_id(format!("pods.exec-code.{i}"))
                            .text(format!("exit {}", o.code)),
                    );
                }
            }
            Err(e) => {
                out = out.child(
                    text_style(div(), TextStyle::Caption)
                        .text_color(theme.color(&color::ORANGE_INK))
                        .child(e.clone()),
                );
            }
        }
    }
    div()
        .size_full()
        .flex()
        .flex_col()
        .gap(px(metrics::S8))
        .px(px(metrics::S24))
        .py(px(metrics::S12))
        .child(controls)
        .child(command_row)
        .child(
            div()
                .relative()
                .flex_1()
                .min_h_0()
                .rounded(px(metrics::RADIUS_CONTROL))
                .bg(theme.color(&color::FILL))
                .child(
                    div()
                        .id("pods.exec-scroll")
                        .size_full()
                        .overflow_y_scroll()
                        .track_scroll(&page.exec_scroll)
                        .child(out),
                )
                .child(castle_kit::scroll_indicator::scroll_indicator(
                    "pods.exec-scroll-indicator",
                    page.exec_scroll.clone(),
                    theme.color(&color::TEXT),
                    window,
                    cx,
                )),
        )
        .test_id("pods.terminal")
        .into_any_element()
}

/// The Events tab: what Kubernetes said about the pod, newest first (S10).
pub fn events(page: &KubePage, pod: &Pod, cx: &mut Context<KubePage>) -> AnyElement {
    let theme = cx.theme();
    let now = page.state.now;
    let events = page
        .state
        .more
        .info
        .as_ref()
        .filter(|i| i.pod_id == pod.id())
        .and_then(|i| i.events.clone());
    match events {
        None => quiet_note("Reading events…", "pods.events-loading", cx),
        Some(Err(e)) => quiet_note(
            format!("Events could not be read: {e}"),
            "pods.events-error",
            cx,
        ),
        Some(Ok(list)) if list.is_empty() => quiet_note(
            "No events for this pod. Kubernetes keeps events for about an hour.",
            "pods.events-none",
            cx,
        ),
        Some(Ok(list)) => {
            let last = list.len() - 1;
            let rows = list
                .iter()
                .enumerate()
                .map(|(i, e)| {
                    let shape = if e.is_warning() {
                        castle_kit::StatusShape::Triangle
                    } else {
                        castle_kit::StatusShape::Dot
                    };
                    let count = if e.count > 1 {
                        format!(" ×{}", e.count)
                    } else {
                        String::new()
                    };
                    div()
                        .w_full()
                        .px(px(metrics::S12))
                        .py(px(8.0))
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .when(i < last, |d| {
                            d.border_b(px(0.5)).border_color(theme.color(&color::SEP))
                        })
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(8.0))
                                .child(status_cell(
                                    SharedString::from(format!("pods.event.{i}")),
                                    shape,
                                    &format!("{}{count}", e.reason),
                                    cx,
                                ))
                                .child(div().flex_1())
                                .child(
                                    text_style(div(), TextStyle::Caption)
                                        .text_color(theme.color(&color::TEXT2))
                                        .child(format!("{} ago", age(e.last_seen, now))),
                                ),
                        )
                        .child(
                            text_style(div(), TextStyle::Body)
                                .text_color(theme.color(&color::TEXT2))
                                .child(e.message.clone()),
                        )
                        .into_any_element()
                })
                .collect();
            scroll("pods.events", card(None, rows, cx))
        }
    }
}

/// The YAML tab: the pod as Kubernetes has it, read only, managed fields left out (S11).
pub fn yaml(
    page: &KubePage,
    pod: &Pod,
    window: &mut Window,
    cx: &mut Context<KubePage>,
) -> AnyElement {
    let theme = cx.theme();
    let this = cx.entity();
    let yaml = page
        .state
        .more
        .yaml
        .as_ref()
        .filter(|(id, _)| *id == pod.id())
        .and_then(|(_, y)| y.clone());
    match yaml {
        None => quiet_note("Reading the YAML…", "pods.yaml-loading", cx),
        Some(Err(e)) => quiet_note(
            format!("The YAML could not be read: {e}"),
            "pods.yaml-error",
            cx,
        ),
        Some(Ok(text)) => {
            let mut col = div().flex().flex_col().p(px(metrics::S12));
            for line in text.lines() {
                col = col.child(
                    text_style(div(), TextStyle::Mono)
                        .whitespace_nowrap()
                        .text_color(theme.color(&color::TEXT))
                        .child(if line.is_empty() {
                            " ".to_string()
                        } else {
                            line.to_string()
                        }),
                );
            }
            div()
                .size_full()
                .flex()
                .flex_col()
                .gap(px(metrics::S8))
                .px(px(metrics::S24))
                .py(px(metrics::S12))
                .child(div().flex().flex_row().child(div().flex_1()).child(small(
                    "pods.yaml-copy",
                    "Copy YAML",
                    &this,
                    KubeAction::CopyTapped(text.clone()),
                    window,
                    cx,
                )))
                .child(
                    div()
                        .id("pods.yaml-scroll")
                        .flex_1()
                        .min_h_0()
                        .overflow_scroll()
                        .rounded(px(metrics::RADIUS_CONTROL))
                        .bg(theme.color(&color::FILL))
                        .child(col),
                )
                .test_id("pods.yaml")
                .into_any_element()
        }
    }
}
