// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The cluster's health on the Overview (R07, `docs/spec-kube-remote.md` S25, S26): nodes ready and what they use, workloads not ready,
//! failing pods that open on Pods, recent warnings, namespaces and the server's version. Ids: `overview.health`,
//! `overview.health.<figure>`, `overview.health.pod.<ns>/<name>`.

use castle_kit::{table::status_cell, test_id::TestIdExt as _, text_style, StatusShape, Theme};
use castle_tokens::{color, metrics, TextStyle};
use desk_state::kube::{age, status_of};
use desk_state::kube_more::{cpu_words, memory_words};
use desk_state::overview::OverviewState;
use gpui::{
    div, prelude::*, px, AnyElement, App, ClickEvent, ElementId, FontWeight, SharedString, Window,
};

/// What a press on a failing pod does.
pub type Press = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

fn figure(theme: &Theme, id: &str, value: String, label: &str, warn: bool) -> AnyElement {
    div()
        .flex_1()
        .min_w(px(96.0))
        .p(px(12.0))
        .flex()
        .flex_col()
        .gap(px(2.0))
        .rounded(px(metrics::RADIUS_CONTROL))
        .bg(theme.color(&color::FILL))
        .child(
            text_style(div(), TextStyle::Title)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.color(if warn {
                    &color::ORANGE_INK
                } else {
                    &color::TEXT
                }))
                .child(value.clone()),
        )
        .child(
            text_style(div(), TextStyle::Caption)
                .text_color(theme.color(&color::TEXT2))
                .child(label.to_string()),
        )
        .test_id(format!("overview.health.{id}"))
        .text(format!("{value} {label}"))
        .into_any_element()
}

fn section_title(theme: &Theme, t: &str) -> AnyElement {
    text_style(div(), TextStyle::CaptionSemibold)
        .pt(px(4.0))
        .text_color(theme.color(&color::TEXT2))
        .child(t.to_string())
        .into_any_element()
}

fn row(theme: &Theme, left: AnyElement, middle: String, right: String) -> gpui::Div {
    div()
        .w_full()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .py(px(4.0))
        .child(div().flex_none().w(px(190.0)).overflow_hidden().child(left))
        .child(
            text_style(div(), TextStyle::Body)
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_color(theme.color(&color::TEXT))
                .child(middle),
        )
        .child(
            text_style(div(), TextStyle::Caption)
                .flex_none()
                .text_color(theme.color(&color::TEXT2))
                .child(right),
        )
}

fn pct(part: f64, whole: f64) -> u64 {
    if whole <= 0.0 {
        0
    } else {
        ((part / whole) * 100.0).round() as u64
    }
}

/// The health card, once read; a calm line while it reads.
pub fn card<V: 'static>(
    state: &OverviewState,
    theme: &Theme,
    cx: &mut gpui::Context<V>,
    press: &dyn Fn(String, &mut gpui::Context<V>) -> Press,
) -> Option<AnyElement> {
    state.health_target()?;
    let mut card = div()
        .w_full()
        .flex()
        .flex_col()
        .p(px(16.0))
        .gap(px(10.0))
        .rounded(px(metrics::RADIUS_CARD))
        .bg(theme.color(&color::CARD))
        .border(px(metrics::size::HAIRLINE))
        .border_color(theme.color(&color::SEP))
        .child(
            text_style(div(), TextStyle::BodySemibold)
                .text_color(theme.color(&color::TEXT))
                .child("Cluster health"),
        );
    let health = match &state.health {
        None => {
            return Some(
                card.child(
                    text_style(div(), TextStyle::Caption)
                        .text_color(theme.color(&color::TEXT2))
                        .child("Reading nodes, workloads, pods and events…"),
                )
                .test_id("overview.health")
                .text("Cluster health")
                .into_any_element(),
            )
        }
        Some(Err(e)) => {
            return Some(
                card.child(
                    text_style(div(), TextStyle::Caption)
                        .text_color(theme.color(&color::ORANGE_INK))
                        .child(format!("The cluster's health could not be read: {e}")),
                )
                .test_id("overview.health")
                .text("Cluster health")
                .into_any_element(),
            )
        }
        Some(Ok(h)) => h.clone(),
    };
    let mut figures = div().w_full().flex().flex_row().flex_wrap().gap(px(8.0));
    figures = figures.child(figure(
        theme,
        "nodes",
        format!("{}/{}", health.nodes_ready, health.nodes),
        "nodes ready",
        health.nodes_ready < health.nodes,
    ));
    match health.usage {
        Some(u) => {
            figures = figures
                .child(figure(
                    theme,
                    "cpu",
                    format!(
                        "{}%",
                        pct(u.cpu_millicores as f64, health.cpu_millicores as f64)
                    ),
                    &format!("CPU of {}", cpu_words(health.cpu_millicores)),
                    false,
                ))
                .child(figure(
                    theme,
                    "memory",
                    format!(
                        "{}%",
                        pct(u.memory_bytes as f64, health.memory_bytes as f64)
                    ),
                    &format!("memory of {}", memory_words(health.memory_bytes)),
                    false,
                ));
        }
        None => {
            figures = figures.child(figure(
                theme,
                "capacity",
                cpu_words(health.cpu_millicores),
                &format!(
                    "{} memory · no metrics-server",
                    memory_words(health.memory_bytes)
                ),
                false,
            ));
        }
    }
    let ready_workloads = health
        .workloads
        .saturating_sub(health.workloads_not_ready.len());
    figures = figures
        .child(figure(
            theme,
            "workloads",
            format!("{ready_workloads}/{}", health.workloads),
            "workloads ready",
            !health.workloads_not_ready.is_empty(),
        ))
        .child(figure(
            theme,
            "pods",
            format!("{}/{}", health.pods_running, health.pods),
            "pods running",
            false,
        ))
        .child(figure(
            theme,
            "failing",
            health.failing_count.to_string(),
            "pods failing",
            health.failing_count > 0,
        ));
    card = card.child(figures);
    let version = health.version.clone().unwrap_or_else(|| "unknown".into());
    card = card.child(
        text_style(div(), TextStyle::Caption)
            .text_color(theme.color(&color::TEXT2))
            .child(format!(
                "{} namespaces · Kubernetes {version}",
                health.namespaces
            ))
            .test_id("overview.health.facts")
            .text(format!(
                "{} namespaces · Kubernetes {version}",
                health.namespaces
            )),
    );
    if !health.nodes_not_ready.is_empty() {
        card = card.child(
            text_style(div(), TextStyle::Body)
                .text_color(theme.color(&color::ORANGE_INK))
                .child(format!("Not ready: {}", health.nodes_not_ready.join(", "))),
        );
    }
    if !health.failing_pods.is_empty() {
        card = card.child(section_title(
            theme,
            &format!(
                "Failing pods{}",
                if health.failing_count > health.failing_pods.len() {
                    format!(
                        " · {} of {}",
                        health.failing_pods.len(),
                        health.failing_count
                    )
                } else {
                    String::new()
                }
            ),
        ));
        for p in &health.failing_pods {
            let s = status_of(p);
            let id = p.id();
            let key = format!("overview.health.pod.{id}");
            let on = press(id.clone(), cx);
            let line = row(
                theme,
                status_cell(
                    SharedString::from(format!("{key}.status")),
                    StatusShape::Triangle,
                    &s.word,
                    cx,
                ),
                p.name.clone(),
                format!("{} · {} restarts", p.namespace, p.restarts),
            )
            .id(ElementId::from(SharedString::from(key.clone())))
            .cursor_pointer()
            .rounded(px(6.0))
            .hover(|d| d.bg(theme.color(&color::ROW_HOVER)))
            .on_click(move |e, w, cx| on(e, w, cx));
            card = card.child(line.test_id(key).text(p.name.clone()));
        }
    }
    if !health.workloads_not_ready.is_empty() {
        card = card.child(section_title(theme, "Workloads not ready"));
        for w in health
            .workloads_not_ready
            .iter()
            .take(desk_state::kube_more::HEALTH_LIST)
        {
            card = card.child(row(
                theme,
                status_cell(
                    SharedString::from(format!("overview.health.workload.{}", w.id())),
                    StatusShape::Diamond,
                    &format!("{}/{}", w.ready, w.desired),
                    cx,
                ),
                w.name.clone(),
                format!("{} · {}", w.namespace, w.kind.kind()),
            ));
        }
    }
    if !health.warnings.is_empty() {
        card = card.child(section_title(theme, "Recent warnings"));
        for e in &health.warnings {
            card = card.child(row(
                theme,
                status_cell(
                    SharedString::from(format!(
                        "overview.health.event.{}.{}",
                        e.namespace, e.object_name
                    )),
                    StatusShape::Triangle,
                    &e.reason,
                    cx,
                ),
                format!("{}: {}", e.object_name, e.message),
                format!("{} ago", age(e.last_seen, health.now)),
            ));
        }
    }
    Some(
        card.test_id("overview.health")
            .text("Cluster health")
            .into_any_element(),
    )
}
