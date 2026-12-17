// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The detail pane of the Machines page: Info, Terminal, Stats and Logs; the step view of a create or a restart for Kubernetes; the
//! delete question. Twin of `Sources/FeatureMachines/Detail`.

use super::page::{Dispatch, MachinesView};
use super::words;
use castle_kit::TipExt as _;
use castle_kit::Tone;
use castle_kit::{
    charts::{format, meter, Series, StatsCard},
    forms::{FormCard, SheetRow, StepList, StepRow, StepStatus as KitStep},
    scroll_area::scroll_area,
    sentence_banner,
    test_id::TestIdExt as _,
    text_style, Button, ButtonRole, ButtonSize, SentenceTone, ThemeExt as _,
};
use castle_tokens::{color, metrics, TextStyle};
use desk_model::*;
use desk_state::machines::*;
use desk_state::PresentationAction;
use gpui::{div, prelude::*, px, AnyElement, App, Context, IntoElement, SharedString, Window};

fn body(text: impl Into<SharedString>, ink: &color::ColorToken, cx: &App) -> gpui::Div {
    text_style(div(), TextStyle::Body)
        .text_color(cx.theme().color(ink))
        .child(text.into())
}

/// The whole detail pane for the selected machine (or the create that has no machine yet).
pub fn detail(
    view: &mut MachinesView,
    d: &Dispatch,
    window: &mut Window,
    cx: &mut Context<MachinesView>,
) -> AnyElement {
    let s = &view.state;
    let name = s.selection.clone().unwrap_or_default();
    // A create from the press: never the Info of a machine that does not exist yet (S21).
    if s.creating.as_deref() == Some(name.as_str()) {
        return steps_view(view, &name, "Creating", d, window, cx);
    }
    let Some(m) = s.selected().cloned() else {
        return div().into_any_element();
    };
    if let Some(op) = s.op_of(&m.name) {
        if op.purpose.is_some() && op.kind == OperationKind::Edit {
            let title = match op.purpose {
                Some(OperationPurpose::KubernetesOn) => "Restarting {} to turn on Kubernetes",
                _ => "Restarting {} to turn off Kubernetes",
            };
            return steps_view(view, &m.name, title, d, window, cx);
        }
    }
    let tab = s.tab;
    let content = match tab {
        DetailTab::Info => info(view, &m, d, window, cx),
        DetailTab::Terminal => terminal(view, &m, d, window, cx),
        DetailTab::Stats => stats(view, &m, d, window, cx),
        DetailTab::Logs => logs(view, cx),
    };
    let col = div()
        .flex()
        .flex_col()
        .gap(px(metrics::S16))
        .px(px(metrics::S24))
        .pt(px(metrics::S12))
        .pb(px(metrics::S32))
        .child(content);
    let theme = cx.theme();
    div()
        .size_full()
        .child(scroll_area(
            "machines-detail-scroll",
            &view.scroll,
            Some(theme.color(&color::PAGE)),
            [col.into_any_element()],
        ))
        .test_id("machines-detail")
        .into_any_element()
}

fn info_row(
    label: &str,
    id: &str,
    value: String,
    copy: Option<(String, Dispatchable)>,
    last: bool,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let theme = cx.theme();
    let empty = value == "–";
    let mut right = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(metrics::S8))
        .child(
            text_style(div(), TextStyle::Body)
                .text_color(theme.color(if empty { &color::TEXT3 } else { &color::TEXT2 }))
                .text_right()
                .max_w(px(250.0))
                .truncate()
                .child(value.clone())
                .test_id(format!("machines-info-{id}"))
                .text(value.clone()),
        );
    if let Some((_, extra)) = copy {
        right = right.child(extra(window, cx));
    }
    SheetRow::new(label.to_string())
        .divider(!last)
        .control(right)
        .build(cx)
}

type Dispatchable = Box<dyn Fn(&mut Window, &mut App) -> AnyElement>;

fn copy_button(
    id: &str,
    label: &str,
    value: String,
    dispatch: &Dispatch,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let _ = window;
    let theme = cx.theme();
    let v = value.clone();
    let dispatch = dispatch.clone();
    div()
        .id(SharedString::from(format!("machines-copy-{id}")))
        .size(px(30.0))
        .rounded(px(metrics::RADIUS_CONTROL))
        .bg(theme.color(&color::FILL))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .on_click(move |_, _, cx| dispatch(Action::CopyTapped(v.clone()), cx))
        .tip(format!("Copy {label}"))
        // Swift `CopyButton(iconOnly:)`: `doc.on.doc` at body 13 medium.
        .child(
            castle_kit::icon("copy", 14.0, theme.color(&color::TEXT))
                .point(13.0)
                .weight(castle_kit::symbols::Weight::Medium),
        )
        .test_id(format!("machines-copy-{id}"))
        .into_any_element()
}

fn group(title: &str, rows: Vec<AnyElement>, cx: &App) -> AnyElement {
    let theme = cx.theme();
    div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(
            text_style(div(), TextStyle::CaptionSemibold)
                .pl(px(metrics::S4))
                .text_color(theme.color(&color::TEXT2))
                .child(title.to_string()),
        )
        .child(FormCard::new().children(rows))
        .into_any_element()
}

fn info(
    view: &mut MachinesView,
    m: &Machine,
    d: &Dispatch,
    window: &mut Window,
    cx: &mut Context<MachinesView>,
) -> AnyElement {
    let s = &view.state;
    let theme = cx.theme();
    let config = s.detail.config.clone();
    let busy = words::busy(s, m);
    let running = m.status == MachineStatus::Running;
    let facts_line = words::facts(m);
    let (shape, word) = match &busy {
        Some(b) => (castle_kit::StatusShape::Arc, b.word.clone()),
        None => (
            words::status_shape(m.status),
            words::status_word(m.status).to_string(),
        ),
    };
    let mut col = div().flex().flex_col().gap(px(metrics::S16));
    // The progress line, only when it says something the row does not (Swift: never the summary twice).
    if let Some(b) = &busy {
        if b.line != facts_line {
            col = col.child(
                body(b.line.clone(), &color::TEXT2, cx)
                    .test_id("machines-detail-progress")
                    .text(b.line.clone()),
            );
        }
    }
    col = col.child(
        div()
            .flex()
            .flex_row()
            .items_baseline()
            .justify_between()
            .child(
                text_style(div(), TextStyle::CalloutSemibold)
                    .text_color(theme.color(&color::TEXT))
                    .child(m.name.clone())
                    .test_id("machines-detail-name")
                    .text(m.name.clone()),
            )
            .child(
                castle_kit::status_view(
                    shape,
                    &word,
                    castle_kit::StatusSize::Row,
                    true,
                    false,
                    1.0,
                    "machines-detail-status",
                    &theme,
                )
                .test_id("machines-detail-state")
                .text(word.clone()),
            ),
    );
    // Edit, Containers, Delete.
    let (d1, d2, d3) = (d.clone(), d.clone(), d.clone());
    let (n1, n2, n3) = (m.name.clone(), m.name.clone(), m.name.clone());
    let is_busy = busy.is_some();
    col = col.child(
        div()
            .flex()
            .flex_row()
            // The 900 pt window: Delete goes to the next line whole, never cut to "D" (r07 M1).
            .flex_wrap()
            .gap(px(metrics::S8))
            .child(
                Button::new("machines-edit", ButtonRole::Secondary)
                    .glyph("sliders-horizontal")
                    .label("Edit")
                    .disabled(is_busy)
                    .on_click(move |_, _, cx| d1(Action::EditTapped(n1.clone()), cx))
                    .build(window, cx)
                    .test_id("machines-edit")
                    .text("Edit")
                    .enabled(!is_busy),
            )
            .child(
                Button::new("machines-show-containers", ButtonRole::Secondary)
                    .glyph("box")
                    .label("Containers")
                    .disabled(!running)
                    .on_click(move |_, _, cx| d2(Action::ShowContainersTapped(n2.clone()), cx))
                    .build(window, cx)
                    .test_id("machines-show-containers")
                    .text("Containers")
                    .enabled(running),
            )
            .child(div().flex_1())
            .child(
                Button::new("machines-delete", ButtonRole::Destructive)
                    .glyph("trash")
                    .label("Delete")
                    .disabled(is_busy)
                    .on_click(move |_, _, cx| d3(Action::DeleteTapped(n3.clone()), cx))
                    .build(window, cx)
                    .test_id("machines-delete")
                    .text("Delete")
                    .enabled(!is_busy),
            ),
    );
    // S35: docker commands go to another app.
    if let Some(other) = s.docker_elsewhere(&m.name) {
        let app = match other {
            "orbstack" => "OrbStack".to_string(),
            "desktop-linux" => "Docker Desktop".to_string(),
            // Docker's own context, never read as the machine `default` (R07 old-7).
            "default" => "Docker's own default context".to_string(),
            o => o.to_string(),
        };
        let (da, db) = (d.clone(), d.clone());
        let (na, nb) = (m.name.clone(), m.name.clone());
        col = col.child(
            sentence_banner(
                "machines-docker-banner",
                SentenceTone::Info,
                format!(
                    "{} is running. docker commands in Terminal still go to {app}.",
                    m.name
                ),
                Some((
                    "Use for docker commands".into(),
                    Box::new(move |_, _, cx| da(Action::UseForDockerTapped(na.clone()), cx)),
                )),
                &theme,
                window,
                cx,
            )
            // Both buttons in the card (r07 M2): Not now beside Use for docker commands.
            .child(
                div().flex_none().child(
                    Button::new("machines-docker-not-now", ButtonRole::Plain)
                        .size(castle_kit::ButtonSize::Small)
                        .label("Not now")
                        .on_click(move |_, _, cx| db(Action::DockerBannerDismissed(nb.clone()), cx))
                        .build(window, cx)
                        .test_id("machines-docker-not-now"),
                ),
            )
            .test_id("machines-docker-banner")
            .text(format!(
                "{} is running. docker commands in Terminal still go to {app}.",
                m.name
            )),
        );
    }
    // General.
    let mut rows: Vec<AnyElement> = vec![];
    let kube_text = if m.kubernetes {
        format!(
            "On{}",
            config
                .as_ref()
                .and_then(|c| c.kubernetes_version.clone())
                .map(|v| format!(" · {v}"))
                .unwrap_or_default()
        )
    } else {
        "Off".to_string()
    };
    let address = m.address.clone().filter(|a| !a.trim().is_empty());
    let waiting = address.is_none() && config.as_ref().is_some_and(|c| c.network_address);
    let mut table: Vec<(&str, &str, String, Option<String>)> = vec![
        (
            "State",
            "state",
            words::status_word(m.status)
                .trim_end_matches('…')
                .to_string(),
            None,
        ),
        (
            "Runtime",
            "runtime",
            words::runtime(m.runtime).to_string(),
            None,
        ),
        ("Architecture", "arch", m.arch.clone(), None),
        (
            "Engine",
            "engine",
            words::engine_name(m.vm_type).to_string(),
            None,
        ),
        ("CPUs", "cpus", m.cpus.to_string(), None),
        ("Memory", "memory", format::memory(m.memory_bytes), None),
        (
            "Disk",
            "disk",
            format::whole_disk(words::gib(m.disk_bytes)),
            None,
        ),
    ];
    if let Some(c) = &config {
        table.push((
            "Root disk",
            "root-disk",
            format::whole_disk(c.root_disk_gib as i64),
            None,
        ));
    }
    table.push(("Kubernetes", "kubernetes", kube_text, None));
    table.push((
        "Docker socket",
        "socket",
        m.docker_socket
            .clone()
            .unwrap_or_else(|| "Not available".into()),
        m.docker_socket.clone(),
    ));
    table.push((
        "Address",
        "address",
        address.clone().unwrap_or_else(|| {
            if waiting {
                "Assigned when it runs".into()
            } else {
                "–".into()
            }
        }),
        address.clone(),
    ));
    let n = table.len();
    for (i, (label, id, value, copy)) in table.into_iter().enumerate() {
        let extra: Option<(String, Dispatchable)> = if *id == *"kubernetes" {
            let on = m.kubernetes;
            let dk = d.clone();
            let name = m.name.clone();
            Some((
                String::new(),
                Box::new(move |window, cx| {
                    let dk = dk.clone();
                    let name = name.clone();
                    Button::new("machines-kubernetes-switch", ButtonRole::Secondary)
                        .size(ButtonSize::Small)
                        .label(if on { "Turn Off…" } else { "Turn On…" })
                        .disabled(is_busy)
                        .on_click(move |_, _, cx| {
                            dk(
                                Action::KubernetesToggleTapped {
                                    name: name.clone(),
                                    on: !on,
                                },
                                cx,
                            )
                        })
                        .build(window, cx)
                        .test_id("machines-kubernetes-switch")
                        .text(if on { "Turn Off…" } else { "Turn On…" })
                        .into_any_element()
                }),
            ))
        } else {
            copy.map(|v| {
                let id2 = id.to_string();
                let label2 = label.to_string();
                let dc = d.clone();
                (
                    v.clone(),
                    Box::new(move |window: &mut Window, cx: &mut App| {
                        copy_button(&id2, &label2, v.clone(), &dc, window, cx)
                    }) as Dispatchable,
                )
            })
        };
        rows.push(info_row(label, id, value, extra, i + 1 == n, window, cx));
    }
    col = col.child(group("General", rows, cx));
    // In use now.
    if let Some(u) = s.detail.usage.filter(|_| running) {
        let live = vec![
            (
                "CPU in use",
                "use-cpu",
                format!("{} %", u.cpu_percent.round() as i64),
            ),
            (
                "Memory in use",
                "use-memory",
                format!(
                    "{} of {}",
                    format::memory_in_use(u.memory_used_bytes),
                    format::memory(u.memory_total_bytes)
                ),
            ),
            (
                "Disk in use",
                "use-disk",
                format!(
                    "{} of {}",
                    format::memory(u.disk_used_bytes),
                    format::memory(u.disk_total_bytes)
                ),
            ),
            ("Up for", "use-uptime", uptime(u.uptime_seconds)),
        ];
        let n = live.len();
        let rows: Vec<AnyElement> = live
            .into_iter()
            .enumerate()
            .map(|(i, (l, id, v))| info_row(l, id, v, None, i + 1 == n, window, cx))
            .collect();
        col = col.child(group("In use now", rows, cx));
    }
    // Configuration.
    if let Some(c) = &config {
        let yesno = |b: bool, on: &str, off: &str| if b { on.to_string() } else { off.to_string() };
        let mounts = if c.mounts.is_empty() {
            "None".to_string()
        } else {
            c.mounts
                .iter()
                .map(|m| {
                    format!(
                        "{}{}",
                        m.location,
                        if m.writable { " (writable)" } else { "" }
                    )
                })
                .collect::<Vec<_>>()
                .join("\n")
        };
        let env = if c.env.is_empty() {
            "None".to_string()
        } else {
            c.env
                .iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect::<Vec<_>>()
                .join("\n")
        };
        let conf = vec![
            (
                "Mount type",
                "mount-type",
                words::mount_type(c.mount_type).to_string(),
            ),
            ("Mounts", "mounts", mounts),
            ("Rosetta", "rosetta", yesno(c.vz_rosetta, "On", "Off")),
            (
                "Network address",
                "network-address",
                yesno(c.network_address, "On", "Off"),
            ),
            (
                "DNS",
                "dns",
                if c.dns.is_empty() {
                    "Default".into()
                } else {
                    c.dns.join(", ")
                },
            ),
            ("Environment", "env", env),
            (
                "Hostname",
                "hostname",
                c.hostname.clone().unwrap_or_else(|| "Default".into()),
            ),
            (
                "SSH agent",
                "ssh-agent",
                yesno(c.ssh_agent, "Forwarded", "Off"),
            ),
            (
                "Port forwarder",
                "forwarder",
                match c.port_forwarder {
                    PortForwarder::Ssh => "ssh",
                    PortForwarder::Grpc => "grpc",
                    PortForwarder::None => "none",
                }
                .to_string(),
            ),
        ];
        let n = conf.len();
        let rows: Vec<AnyElement> = conf
            .into_iter()
            .enumerate()
            .map(|(i, (l, id, v))| info_row(l, id, v, None, i + 1 == n, window, cx))
            .collect();
        col = col.child(group("Configuration", rows, cx));
    }
    col.test_id("machines-info").into_any_element()
}

fn uptime(seconds: u64) -> String {
    let (h, m) = (seconds / 3600, (seconds % 3600) / 60);
    if h >= 24 {
        format!("{} d {} h", h / 24, h % 24)
    } else if h > 0 {
        format!("{h} h {m} min")
    } else {
        format!("{m} min")
    }
}

// ---- Terminal --------------------------------------------------------------------------------------------------------------------

fn terminal(
    view: &mut MachinesView,
    m: &Machine,
    d: &Dispatch,
    window: &mut Window,
    cx: &mut Context<MachinesView>,
) -> AnyElement {
    let det = &view.state.detail;
    if m.status != MachineStatus::Running {
        let (d1, n1) = (d.clone(), m.name.clone());
        return notice_with_button(
            &format!("{} is not running", m.name),
            "Start it to open a shell in the machine.",
            "Start",
            "machines-terminal-start",
            move |cx| {
                d1(
                    Action::RowAction {
                        name: n1.clone(),
                        action: RowAction::Start,
                    },
                    cx,
                )
            },
            "machines-terminal-stopped",
            window,
            cx,
        );
    }
    if let Some(e) = &det.terminal_error {
        return body(e.clone(), &color::TEXT2, cx)
            .test_id("machines-terminal-error")
            .text(e.clone())
            .into_any_element();
    }
    // KIT-SWAP: the terminal view of job u6-kit-logs (grid, cursor, selection); lines of text until it is merged.
    let mut lines = div().flex().flex_col().gap(px(1.0));
    for l in det.terminal_lines.iter().rev().take(24).rev() {
        lines = lines.child(
            text_style(div(), TextStyle::Mono)
                .text_color(gpui::rgb(0xE6E6E6))
                .whitespace_nowrap()
                .child(if l.is_empty() {
                    " ".to_string()
                } else {
                    l.clone()
                }),
        );
    }
    let mut panel = div()
        .w_full()
        .min_h(px(240.0))
        .rounded(px(metrics::RADIUS_CARD))
        .bg(gpui::rgb(0x1B1B1D))
        .p(px(metrics::S12))
        .flex()
        .flex_col()
        .gap(px(metrics::S8))
        .child(lines);
    if let Some(code) = det.terminal_exit {
        let d1 = d.clone();
        panel = panel.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(metrics::S12))
                .child(
                    text_style(div(), TextStyle::Mono)
                        .text_color(gpui::rgb(0xA0A0A0))
                        .child(format!("Process exited with code {code}."))
                        .test_id("machines-terminal-ended")
                        .text(format!("Process exited with code {code}.")),
                )
                .child(
                    Button::new("machines-terminal-reconnect", ButtonRole::Secondary)
                        .size(ButtonSize::Small)
                        .label("Reconnect")
                        .on_click(move |_, _, cx| d1(Action::ReconnectTapped, cx))
                        .build(window, cx)
                        .test_id("machines-terminal-reconnect")
                        .text("Reconnect"),
                ),
        );
    } else {
        let field = castle_kit::text_field(&view.term_ed).build(window, cx);
        panel = panel.child(div().child(field).test_id("machines-terminal-input"));
    }
    let d2 = d.clone();
    let ed = view.term_ed.clone();
    div()
        .on_key_down(move |ev, window, cx| {
            if ev.keystroke.key == "enter" && ed.is_focused(window, cx) {
                let v = ed.value(cx);
                ed.set_value("", window, cx);
                d2(Action::TerminalInput(v), cx);
            }
        })
        .child(panel)
        .test_id("machines-terminal")
        .text(theme_text(&view.state.detail.terminal_lines))
        .into_any_element()
}

fn theme_text(lines: &[String]) -> String {
    lines.join("\n")
}

#[allow(clippy::too_many_arguments)]
fn notice_with_button(
    title: &str,
    message: &str,
    button: &str,
    button_id: &'static str,
    on: impl Fn(&mut App) + 'static,
    id: &'static str,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let theme = cx.theme();
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(metrics::S8))
        .pt(px(metrics::S32))
        .child(
            text_style(div(), TextStyle::CalloutSemibold)
                .text_color(theme.color(&color::TEXT))
                .child(title.to_string()),
        )
        .child(
            text_style(div(), TextStyle::Body)
                .text_color(theme.color(&color::TEXT2))
                .child(message.to_string()),
        )
        .child(
            Button::new(button_id, ButtonRole::Primary)
                .label(button.to_string())
                .on_click(move |_, _, cx| on(cx))
                .build(window, cx)
                .test_id(button_id)
                .text(button.to_string()),
        )
        .test_id(id)
        .text(title.to_string())
        .into_any_element()
}

// ---- Stats -----------------------------------------------------------------------------------------------------------------------

/// The seconds between two readings of the machine's use (the fake stream and the live agent both read about every 2 s).
pub const READ_EVERY: f64 = 2.0;
pub const WINDOW: f64 = 300.0;

fn stats(
    view: &mut MachinesView,
    m: &Machine,
    d: &Dispatch,
    window: &mut Window,
    cx: &mut Context<MachinesView>,
) -> AnyElement {
    let theme = cx.theme();
    if m.status != MachineStatus::Running {
        let (d1, n1) = (d.clone(), m.name.clone());
        return notice_with_button(
            &format!("Start {} to see its usage", m.name),
            "",
            "Start",
            "machines-stats-start",
            move |cx| {
                d1(
                    Action::RowAction {
                        name: n1.clone(),
                        action: RowAction::Start,
                    },
                    cx,
                )
            },
            "machines-stats-stopped",
            window,
            cx,
        );
    }
    let det = &view.state.detail;
    let heading = |t: &str| {
        text_style(div(), TextStyle::CaptionSemibold)
            .pl(px(metrics::S4))
            .text_color(theme.color(&color::TEXT2))
            .child(t.to_string())
    };
    let Some(last) = det.history.last().copied().or(det.usage) else {
        return body("Reading the machine's usage…", &color::TEXT2, cx)
            .test_id("machines-stats-reading")
            .text("Reading the machine's usage…")
            .into_any_element();
    };
    let mut cpu = Series::new("CPU", Tone::Accent, WINDOW);
    let mut mem = Series::new("Memory", Tone::Accent, WINDOW);
    let n = det.history.len();
    for (i, u) in det.history.iter().enumerate() {
        let t = i as f64 * READ_EVERY;
        cpu.push(t, u.cpu_percent);
        mem.push(t, u.memory_used_bytes as f64);
    }
    let now = n.saturating_sub(1) as f64 * READ_EVERY;
    let cpu_card = StatsCard::new(
        "machines-stats",
        "cpu",
        "CPU",
        format::percent(last.cpu_percent),
        WINDOW,
        cx,
    )
    .series(&cpu)
    .fixed_top(100.0)
    .now(now)
    .axis_label(|v| format!("{} %", v.round() as i64))
    .build();
    let mem_card = StatsCard::new(
        "machines-stats",
        "memory",
        "Memory",
        format::memory_in_use(last.memory_used_bytes),
        WINDOW,
        cx,
    )
    .series(&mem)
    .fixed_top(last.memory_total_bytes.max(1) as f64)
    .now(now)
    .axis_label(|v| format::memory_in_use(v as i64))
    .build();
    let bar = |label: &str, id: &str, used: i64, total: i64| {
        let f = if total > 0 {
            used as f32 / total as f32
        } else {
            0.0
        };
        let words = format!(
            "{} of {}",
            format::memory_in_use(used),
            format::memory(total)
        );
        SheetRow::new(label.to_string())
            .divider(id == "disk")
            .control(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(metrics::S12))
                    .child(div().w(px(160.0)).child(meter(f, 6.0, &theme)))
                    .child(
                        text_style(div(), TextStyle::Body)
                            .text_color(theme.color(&color::TEXT2))
                            .child(words.clone())
                            .test_id(format!("machines-stats-{id}"))
                            .text(words),
                    ),
            )
            .build(cx)
    };
    div()
        .flex()
        .flex_col()
        .gap(px(metrics::S12))
        .child(heading("Machine process on your Mac"))
        .child(
            div()
                .flex()
                .flex_row()
                .gap(px(metrics::S12))
                .child(div().flex_1().child(cpu_card))
                .child(div().flex_1().child(mem_card)),
        )
        .child(
            div()
                .pt(px(metrics::S4))
                .child(heading("Inside the machine")),
        )
        .child(
            FormCard::new()
                .child(bar(
                    "Disk",
                    "disk",
                    last.disk_used_bytes,
                    last.disk_total_bytes,
                ))
                .child(bar(
                    "Memory",
                    "memory",
                    last.memory_used_bytes,
                    last.memory_total_bytes,
                )),
        )
        .test_id("machines-stats")
        .into_any_element()
}

// ---- Logs ------------------------------------------------------------------------------------------------------------------------

fn logs(view: &mut MachinesView, cx: &mut Context<MachinesView>) -> AnyElement {
    let theme = cx.theme();
    let det = &view.state.detail;
    if !det.logs_loaded {
        return body("Reading the logs…", &color::TEXT2, cx).into_any_element();
    }
    // KIT-SWAP: the log view of job u6-kit-logs (search, follow, wrap); plain lines until it is merged.
    let mut col = div().flex().flex_col().gap(px(metrics::S16));
    for log in &det.logs {
        let mut lines = div().flex().flex_col().gap(px(1.0)).p(px(metrics::S12));
        if log.exists && !log.lines.is_empty() {
            for l in log.lines.iter().rev().take(40).rev() {
                lines = lines.child(
                    text_style(div(), TextStyle::Mono)
                        .text_color(theme.color(&color::TEXT2))
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .child(l.clone()),
                );
            }
        } else {
            lines = lines.child(
                text_style(div(), TextStyle::Body)
                    .text_color(theme.color(&color::TEXT3))
                    .child("Nothing logged yet."),
            );
        }
        col = col.child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_between()
                        .pl(px(metrics::S4))
                        .child(
                            text_style(div(), TextStyle::CaptionSemibold)
                                .text_color(theme.color(&color::TEXT2))
                                .child(log.title.clone()),
                        )
                        .child(
                            text_style(div(), TextStyle::Caption)
                                .text_color(theme.color(&color::TEXT3))
                                .child(log.path.clone()),
                        ),
                )
                .child(
                    div()
                        .rounded(px(metrics::RADIUS_CARD))
                        .bg(theme.color(&color::CARD))
                        .child(lines),
                )
                .test_id(format!(
                    "machines-log-{}",
                    log.title.to_lowercase().replace(' ', "-")
                )),
        );
    }
    col.test_id("machines-logs").into_any_element()
}

// ---- Steps of a create or a restart ----------------------------------------------------------------------------------------------

/// The step view: "Creating default", the configuration being made, the steps with the current one moving (S21, S34). The same words and
/// `StepList` as the sheet.
fn steps_view(
    view: &mut MachinesView,
    name: &str,
    title: &str,
    d: &Dispatch,
    window: &mut Window,
    cx: &mut Context<MachinesView>,
) -> AnyElement {
    let theme = cx.theme();
    let s = &view.state;
    let op = s
        .ops
        .iter()
        .rev()
        .find(|o| o.target == TargetId::colima(name) && !o.state.is_finished())
        .cloned();
    let heading = if title.contains("{}") {
        title.replace("{}", name)
    } else {
        format!("{title} {name}")
    };
    let elapsed = format::clock(s.elapsed_of(name).unwrap_or(s.create_elapsed));
    let cfg_line = s
        .creating_config
        .clone()
        .or_else(|| s.detail.config.clone())
        .map(|c| config_line(&c))
        .unwrap_or_default();
    let (rows, line, fraction) = step_rows(op.as_ref(), name, &elapsed);
    let total = castle_kit::forms::steps::total_words(&rows, &elapsed);
    let mut list = StepList::new("machines-create", rows).total(total);
    if let Some(l) = &line {
        list = list.line(format!("Colima: {l}"));
    }
    if let Some(f) = fraction {
        list = list.fraction(f);
    }
    let d1 = d.clone();
    div()
        .flex()
        .flex_col()
        .gap(px(metrics::S12))
        .p(px(metrics::S24))
        .child(
            text_style(div(), TextStyle::Title)
                .text_color(theme.color(&color::TEXT))
                .child(heading.clone())
                .test_id("machines-creating-title")
                .text(heading),
        )
        .child(
            text_style(div(), TextStyle::Body)
                .text_color(theme.color(&color::TEXT2))
                .child(cfg_line),
        )
        .child(list.build(window, cx))
        .child(
            text_style(div(), TextStyle::Caption)
                .text_color(theme.color(&color::TEXT2))
                .child(if s.creating.is_some() {
                    "The first machine takes 1 to 5 minutes. Progress also shows in the menu bar."
                } else {
                    "Colima downloads and starts Kubernetes, which can take several minutes on the first turn on; Colima Desk shows each step and the time so far. The other pages stay usable meanwhile."
                }),
        )
        .children((s.creating.is_some()).then(|| {
            div().child(
                Button::new("machines-creating-cancel", ButtonRole::Secondary)
                    .label("Cancel…")
                    .on_click(move |_, _, cx| d1(Action::StopCreatingTapped, cx))
                    .build(window, cx)
                    .test_id("machines-creating-cancel")
                    .text("Cancel…"),
            )
        }))
        .test_id("machines-creating")
        .into_any_element()
}

pub fn config_line(c: &MachineConfig) -> String {
    format!(
        "{} · {} CPU · {} GB · {} GB",
        words::runtime(c.runtime),
        c.cpus,
        c.memory_gib as i64,
        c.disk_gib
    )
}

/// The rows of a `StepList` from the operation's steps, the latest Colima line and the download fraction.
pub fn step_rows(
    op: Option<&DeskOperation>,
    name: &str,
    elapsed: &str,
) -> (Vec<StepRow>, Option<String>, Option<f32>) {
    let Some(op) = op else {
        return (
            vec![
                StepRow::new("Starting the machine", KitStep::Running).elapsed(elapsed.to_string())
            ],
            None,
            None,
        );
    };
    let rows = op
        .steps
        .iter()
        .map(|st| {
            let status = match st.status {
                StepStatus::Waiting => KitStep::Waiting,
                StepStatus::Running => KitStep::Running,
                StepStatus::Done => KitStep::Done,
                StepStatus::Failed => KitStep::Failed,
            };
            let title = match st.status {
                StepStatus::Done => st.step.done_title(name),
                StepStatus::Running => {
                    if st.step == MachineStep::Download {
                        match op.downloaded_bytes {
                            Some(b) => format!(
                                "Downloading the Linux image · {} of about 330 MB",
                                (b >> 20)
                            ),
                            None => st.step.running_title().trim_end_matches('…').to_string(),
                        }
                    } else {
                        st.step.running_title().trim_end_matches('…').to_string()
                    }
                }
                _ => st.step.title().to_string(),
            };
            let mut r = StepRow::new(title, status);
            if matches!(st.status, StepStatus::Running | StepStatus::Done) {
                r = r.elapsed(elapsed.to_string());
            }
            r
        })
        .collect();
    let fraction = op
        .steps
        .iter()
        .find(|s| s.status == StepStatus::Running && s.step == MachineStep::Download)
        .and_then(|_| op.fraction.map(|f| f as f32));
    (rows, op.progress.last().cloned(), fraction)
}

// ---- Delete ----------------------------------------------------------------------------------------------------------------------

/// "Delete work?" with the box "Also delete its data" (off), Cancel and Delete (S10 to S12).
pub fn delete_dialog(
    dd: &DeleteState,
    d: &Dispatch,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    use castle_kit::{sheet::SheetRole, Sheet, SheetButton, SheetWidth};
    let theme = cx.theme();
    let (d1, d2) = (d.clone(), d.clone());
    let with = dd.with_data;
    let d4 = d.clone();
    let check = castle_kit::checkbox(
        "machines-delete-data",
        "Also delete its data",
        with,
        castle_kit::checkbox::CheckState::default(),
        &theme,
        window,
        cx,
        std::rc::Rc::new(move |on, _, cx| {
            d4(
                Action::Delete(PresentationAction::Presented(
                    DeleteAction::WithDataToggled(on),
                )),
                cx,
            )
        }),
    );
    let row = check
        .test_id("machines-delete-data")
        .text("Also delete its data");
    let sheet = Sheet::new("machines-delete-dialog", format!("Delete {}?", dd.name), SheetWidth::Alert)
        .message("The machine is removed. Its containers and images stay on disk unless you also delete its data.")
        .buttons(vec![
            SheetButton::new("Delete", SheetRole::Danger, move |_, _, cx| {
                d1(Action::Delete(PresentationAction::Presented(DeleteAction::Confirm)), cx)
            })
            .test_id("machines-delete-confirm"),
            SheetButton::new("Cancel", SheetRole::Cancel, move |_, _, cx| {
                d2(Action::Delete(PresentationAction::Dismiss), cx)
            })
            .test_id("machines-delete-cancel"),
        ])
        .child(row.into_any_element());
    dialog_frame(
        "machines-delete-frame",
        &theme,
        sheet.into_any_element(),
        window,
        cx,
    )
}

/// A sheet over a scrim, filling the page.
/// Keyboard-modal like every sheet: the keyboard goes into it when it opens, Tab stays inside, and it goes back when the dialog is gone
/// (`dialog_closed` with the same `key` on the frames it is not drawn).
pub fn dialog_frame(
    key: &'static str,
    theme: &castle_kit::Theme,
    sheet: AnyElement,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let frame = div()
        .id(key)
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(castle_kit::sheet_host::scrim(theme))
        .child(sheet);
    castle_kit::sheet_host::modal_keys(frame, key, false, window, cx)
        .test_id("sheet.scrim")
        .text(format!("{:.2}", castle_kit::sheet_host::scrim(theme).a))
        .into_any_element()
}

/// The one notice before Kubernetes turns on or off in a running machine: it restarts (S34).
pub fn kube_dialog(n: &KubeNotice, d: &Dispatch, window: &mut Window, cx: &mut App) -> AnyElement {
    use castle_kit::{sheet::SheetRole, Sheet, SheetButton, SheetWidth};
    let theme = cx.theme();
    let (d1, d2) = (d.clone(), d.clone());
    let verb = if n.on { "on" } else { "off" };
    let sheet = Sheet::new(
        "machines-kubernetes-notice",
        format!("Turn {verb} Kubernetes for {}?", n.name),
        SheetWidth::Alert,
    )
    .message(format!(
        "{} restarts to apply it. Containers in it stop and start again.{}",
        n.name,
        if n.on {
            " Colima downloads Kubernetes first; this takes a few minutes."
        } else {
            ""
        }
    ))
    .buttons(vec![
        SheetButton::new(
            if n.on { "Turn On" } else { "Turn Off" },
            SheetRole::Action,
            move |_, _, cx| {
                d1(
                    Action::KubeNotice(PresentationAction::Presented(KubeNoticeAction::Confirm)),
                    cx,
                )
            },
        )
        .default_button(true)
        .test_id("machines-kubernetes-confirm"),
        SheetButton::new("Cancel", SheetRole::Cancel, move |_, _, cx| {
            d2(Action::KubeNotice(PresentationAction::Dismiss), cx)
        })
        .test_id("machines-kubernetes-cancel"),
    ]);
    dialog_frame(
        "machines-kube-frame",
        &theme,
        sheet.into_any_element(),
        window,
        cx,
    )
}

/// The question over the list about a create: stop it (the partly made machine is deleted), or delete what a failed create left and
/// run it again.
pub fn question_dialog(
    q: &CreateQuestion,
    name: &str,
    d: &Dispatch,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    use castle_kit::{sheet::SheetRole, Sheet, SheetButton, SheetWidth};
    let theme = cx.theme();
    let (d1, d2) = (d.clone(), d.clone());
    let (title, message, keep, go, keep_id, go_id, a_keep, a_go) = match q {
        CreateQuestion::Stop(_) => (
            format!("Stop creating {name}?"),
            "The partly made machine is deleted.",
            "Keep Creating",
            "Stop and Delete",
            "machines-question-keep-creating",
            "machines-question-stop-delete",
            Action::KeepCreatingTapped,
            Action::StopCreatingConfirmed,
        ),
        CreateQuestion::DeleteAndTryAgain(_) => (
            format!("Delete the partly made {name} and try again?"),
            "Colima left a partly made machine. It is deleted with its data, then the create starts again.",
            "Cancel",
            "Delete and Try Again",
            "machines-question-retry-cancel",
            "machines-question-retry-delete",
            Action::KeepCreatingTapped,
            Action::DeleteAndTryAgainConfirmed,
        ),
    };
    let sheet = div()
        .child(
            Sheet::new("machines-question", title.clone(), SheetWidth::Alert)
                .message(message)
                .buttons(vec![
                    SheetButton::new(go, SheetRole::Danger, move |_, _, cx| d1(a_go.clone(), cx))
                        .test_id(go_id),
                    SheetButton::new(keep, SheetRole::Cancel, move |_, _, cx| {
                        d2(a_keep.clone(), cx)
                    })
                    .test_id(keep_id),
                ]),
        )
        .test_id("machines-question")
        .text(title)
        .into_any_element();
    dialog_frame("machines-question-frame", &theme, sheet, window, cx)
}
