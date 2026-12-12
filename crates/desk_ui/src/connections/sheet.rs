// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Add connection sheet (SSH, Kubernetes, Import) and the Edit connection sheet.

use super::view::{sender, ConnectionsView};
use castle_kit::symbols::Weight;
use castle_kit::validation::{field_label, hint, problem};
use castle_kit::{
    checkbox, icon, status_dot, test_id::TestIdExt as _, text_field, text_segmented, text_style,
    Button, ButtonRole, ButtonSize, CheckState, Sheet, SheetButton, SheetRole, SheetWidth,
    TextSegment, ThemeExt as _, Tone,
};
use castle_tokens::{color, metrics, TextStyle};
use desk_model::{ErrorCode, Reachability, TestReport};
use desk_state::connections::{
    host_address, is_pattern, ConnectionsAction, Fetch, SheetAction, SheetTab, TestState,
};

type A = ConnectionsAction;
use gpui::{div, prelude::*, px, AnyElement, Context, IntoElement, SharedString, Window};
use std::rc::Rc;

/// "Reachable · 25 ms · Docker 28.4.0 on Ubuntu 24.04.3 LTS", or the cluster's version and namespaces.
pub fn report_line(r: &TestReport) -> String {
    let mut parts = vec!["Reachable".to_string()];
    if let Reachability::Reachable { latency_ms } = r.reachability {
        parts.push(format!("{latency_ms} ms"));
    }
    if let Some(e) = &r.engine {
        parts.push(format!("Docker {} on {}", e.version, e.os));
    }
    if let Some(v) = &r.kube_version {
        parts.push(format!("Kubernetes {v}"));
    }
    if !r.namespaces.is_empty() {
        parts.push(format!("namespaces {}", r.namespaces.join(", ")));
    }
    parts.join(" · ")
}

/// One line for a Test: the progress, the answer in green, or the failure in red with what to do.
fn test_line(
    id: &str,
    state: &TestState,
    theme: &castle_kit::Theme,
    extra: Option<AnyElement>,
) -> Option<AnyElement> {
    let (tone, text) = match state {
        TestState::Idle => return None,
        TestState::Testing => (Tone::Accent, "Testing…".to_string()),
        TestState::Done(r) => (Tone::Green, report_line(r)),
        TestState::Failed(e) => (Tone::Red, e.plain_text()),
    };
    let ink = match tone {
        Tone::Red => color::RED_INK,
        Tone::Green => color::GREEN_INK,
        _ => color::TEXT2,
    };
    Some(
        div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(metrics::S8))
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_start()
                    .gap(px(metrics::S8))
                    .child(
                        div()
                            .pt(px(4.0))
                            .child(status_dot(tone, metrics::size::DOT, theme)),
                    )
                    .child(
                        text_style(div(), TextStyle::Caption)
                            .flex_1()
                            .min_w_0()
                            .text_color(theme.color(&ink))
                            .child(text.clone()),
                    ),
            )
            .children(extra)
            .test_id(id.to_string())
            .text(text)
            .into_any_element(),
    )
}

fn tab_pick(view: &gpui::Entity<ConnectionsView>) -> castle_kit::text_segmented::SegmentChosen {
    let view = view.downgrade();
    Rc::new(move |i, _, cx| {
        let tab = SheetTab::ALL[i];
        view.update(cx, |this, cx| {
            this.dispatch(A::sheet(SheetAction::TabChosen(tab)), cx)
        })
        .ok();
    })
}

fn toggle_of(
    me: &gpui::Entity<ConnectionsView>,
    name: String,
    make: fn(String) -> A,
) -> castle_kit::interaction::Toggle {
    let me = me.downgrade();
    Rc::new(move |_, _, cx| {
        let name = name.clone();
        me.update(cx, |this, cx| this.dispatch(make(name), cx)).ok();
    })
}

pub fn add_sheet(
    this: &mut ConnectionsView,
    window: &mut Window,
    cx: &mut Context<ConnectionsView>,
) -> AnyElement {
    let theme = cx.theme();
    let me = cx.entity();
    let sheet = this
        .state
        .sheet
        .as_ref()
        .cloned()
        .expect("the sheet is open");
    // The sheet opens on its first field (the typed address), a frame after the host places the keyboard on the first stop.
    let placed = window.use_keyed_state("connections-add-first-field", cx, |_, _| false);
    if !*placed.read(cx) {
        placed.update(cx, |p, _| *p = true);
        let field = this.typed.clone();
        window.on_next_frame(move |window, _cx| {
            window.on_next_frame(move |window, cx| field.focus(window, cx));
        });
    }
    let segments: Vec<TextSegment> = SheetTab::ALL
        .iter()
        .map(|t| TextSegment {
            title: t.title().to_string(),
            icon: None,
            disabled: false,
            test_id: Some(format!("connections.sheet.tab.{}", t.id()).into()),
        })
        .collect();
    let chosen = SheetTab::ALL
        .iter()
        .position(|t| *t == sheet.tab)
        .unwrap_or(0);
    let tabs = text_segmented(
        "connections-sheet-tabs",
        &segments,
        chosen,
        false,
        &theme,
        window,
        cx,
        tab_pick(&me),
    );
    let mut body: Vec<AnyElement> = vec![];
    match sheet.tab {
        SheetTab::Ssh => {
            match &sheet.ssh.hosts {
                Fetch::Loading => {
                    body.push(hint("Reading ~/.ssh/config", &theme).into_any_element())
                }
                Fetch::Failed(e) => body.push(problem(e.plain_text(), &theme).into_any_element()),
                Fetch::Ready(hosts) if hosts.is_empty() => body.push(
                    hint("No hosts in ~/.ssh/config. Type an address below.", &theme)
                        .into_any_element(),
                ),
                Fetch::Ready(hosts) => {
                    let n_hosts = hosts.iter().filter(|h| !is_pattern(&h.alias)).count();
                    body.push(
                        field_label(
                            format!(
                                "Hosts in ~/.ssh/config · {n_hosts} host{}",
                                if n_hosts == 1 { "" } else { "s" }
                            ),
                            &theme,
                        )
                        .test_id("connections.sheet.hosts-title")
                        .into_any_element(),
                    );
                    body.push(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(metrics::S8))
                            .child(
                                div().flex_1().min_w_0().child(
                                    text_field(&this.host_filter)
                                        .icon("search")
                                        .test_id("connections.sheet.host-filter")
                                        .build(window, cx),
                                ),
                            )
                            .child(
                                Button::new("connections-sheet-select-all", ButtonRole::Secondary)
                                    .label(if sheet.ssh.ticked.is_empty() {
                                        "Select All"
                                    } else {
                                        "Select None"
                                    })
                                    .disabled(
                                        sheet.ssh.ticked.is_empty()
                                            && sheet.tickable_hosts().is_empty(),
                                    )
                                    .on_click(sender(
                                        &me,
                                        A::sheet(if sheet.ssh.ticked.is_empty() {
                                            SheetAction::SshSelectAll
                                        } else {
                                            SheetAction::SshSelectNone
                                        }),
                                    ))
                                    .build(window, cx)
                                    .test_id("connections.sheet.select-all"),
                            )
                            .into_any_element(),
                    );
                    let mut list = div()
                        .rounded(px(metrics::RADIUS_CONTROL))
                        .bg(theme.color(&color::CARD))
                        .h(px(204.0))
                        .id("connections-sheet-hosts")
                        .overflow_y_scroll()
                        .flex()
                        .flex_col();
                    let shown = sheet.ssh.shown_hosts();
                    if shown.is_empty() {
                        list = list.child(
                            div()
                                .p(px(metrics::S16))
                                .child(hint("No host in ~/.ssh/config matches.", &theme)),
                        );
                    }
                    for h in shown {
                        let pattern = is_pattern(&h.alias);
                        let on = sheet.ssh.ticked.contains(&h.alias);
                        let added = !pattern && sheet.config_host_added(&h.alias);
                        let test = sheet.ssh.tests.get(&h.alias).cloned().unwrap_or_default();
                        let id = format!("connections.sheet.host.{}", h.alias);
                        let name_ink = if pattern || added {
                            &color::TEXT3
                        } else {
                            &color::TEXT
                        };
                        let lead: AnyElement = if pattern {
                            div()
                                .w(px(24.0))
                                .flex()
                                .justify_center()
                                // A pattern host has no box to tick: `minus` as Swift's popover mark (`EngineChoiceView.swift:177`, 10 semibold).
                                .child(
                                    icon("minus", 14.0, theme.color(&color::TEXT3))
                                        .point(10.0)
                                        .weight(Weight::Semibold),
                                )
                                .into_any_element()
                        } else {
                            checkbox(
                                SharedString::from(format!("connections-host-{}", h.alias)),
                                "",
                                on,
                                CheckState {
                                    disabled: added,
                                    ..Default::default()
                                },
                                &theme,
                                window,
                                cx,
                                toggle_of(&me, h.alias.clone(), |n| {
                                    A::sheet(SheetAction::SshTicked(n))
                                }),
                            )
                            .into_any_element()
                        };
                        let result_id = format!("connections.sheet.result.{}", h.alias);
                        // A click on the name or the address of a host ticks it, as a click on its box does.
                        let tick_row = {
                            let me = me.downgrade();
                            let alias = h.alias.clone();
                            Rc::new(
                                move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut gpui::App| {
                                    let alias = alias.clone();
                                    me.update(cx, |this, cx| {
                                        this.dispatch(A::sheet(SheetAction::SshTicked(alias)), cx)
                                    })
                                    .ok();
                                },
                            )
                        };
                        let result: Option<AnyElement> = match &test {
                            TestState::Idle => None,
                            TestState::Testing => Some(
                                text_style(div(), TextStyle::Caption)
                                    .text_color(theme.color(&color::TEXT2))
                                    .child("Testing…")
                                    .into_any_element(),
                            ),
                            TestState::Done(r) => Some(
                                text_style(div(), TextStyle::Caption)
                                    .text_color(theme.color(&color::GREEN_INK))
                                    .child(match r.reachability {
                                        Reachability::Reachable { latency_ms } => {
                                            format!("Reachable · {latency_ms} ms")
                                        }
                                        _ => "Reachable".to_string(),
                                    })
                                    .into_any_element(),
                            ),
                            TestState::Failed(e) => Some(
                                text_style(div(), TextStyle::Caption)
                                    .text_color(theme.color(&color::RED_INK))
                                    .truncate()
                                    .child(e.message.clone())
                                    .into_any_element(),
                            ),
                        };
                        let result_text = match &test {
                            TestState::Idle => String::new(),
                            TestState::Testing => "Testing…".to_string(),
                            TestState::Done(r) => match r.reachability {
                                Reachability::Reachable { latency_ms } => {
                                    format!("Reachable · {latency_ms} ms")
                                }
                                _ => "Reachable".to_string(),
                            },
                            TestState::Failed(e) => e.message.clone(),
                        };
                        let result = result.map(|r| {
                            div()
                                .flex_none()
                                .child(r)
                                .test_id(result_id)
                                .text(result_text)
                                .into_any_element()
                        });
                        list = list.child(
                            div()
                                .h(px(34.0))
                                .flex_none()
                                .pl(px(metrics::S8))
                                .pr(px(metrics::S12))
                                .flex()
                                .items_center()
                                .gap(px(metrics::S8))
                                .border_b(px(metrics::size::HAIRLINE))
                                .border_color(theme.color(&color::SEP))
                                .child(div().w(px(28.0)).flex_none().child(lead))
                                .child(
                                    text_style(div(), TextStyle::Body)
                                        .w(px(150.0))
                                        .flex_none()
                                        .truncate()
                                        .text_color(theme.color(name_ink))
                                        .child(h.alias.clone())
                                        .id(SharedString::from(format!(
                                            "connections-host-name-{}",
                                            h.alias
                                        )))
                                        .when(!pattern && !added, |d| {
                                            d.cursor_pointer().on_click({
                                                let t = tick_row.clone();
                                                move |e, w, cx| t(e, w, cx)
                                            })
                                        }),
                                )
                                .child(
                                    text_style(div(), TextStyle::Body)
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_color(theme.color(&color::TEXT2))
                                        .child(host_address(h))
                                        .id(SharedString::from(format!(
                                            "connections-host-address-{}",
                                            h.alias
                                        )))
                                        .when(!pattern && !added, |d| {
                                            d.cursor_pointer().on_click({
                                                let t = tick_row.clone();
                                                move |e, w, cx| t(e, w, cx)
                                            })
                                        }),
                                )
                                .children(result)
                                .when(added, |d| {
                                    d.child(
                                        text_style(div(), TextStyle::Caption)
                                            .text_color(theme.color(&color::TEXT3))
                                            .child("Added"),
                                    )
                                })
                                .test_id(id)
                                .enabled(!pattern && !added)
                                .text(h.alias.clone()),
                        );
                    }
                    body.push(list.into_any_element());
                }
            }
            let typed_field = div()
                .flex()
                .flex_col()
                .gap(px(metrics::S4))
                .flex_1()
                .min_w_0()
                .child(field_label("Or type user@host:port", &theme))
                .child(
                    div().child(
                        text_field(&this.typed)
                            .error(sheet.typed_problem().is_some())
                            .test_id("connections.sheet.typed")
                            .build(window, cx),
                    ),
                )
                .children(sheet.typed_problem().map(|p| {
                    problem(p, &theme)
                        .test_id("connections.sheet.typed-problem")
                        .into_any_element()
                }));
            let socket_field = div()
                .flex()
                .flex_col()
                .gap(px(metrics::S4))
                .flex_1()
                .min_w_0()
                .child(field_label("Docker socket (optional)", &theme))
                .child(
                    div().child(
                        text_field(&this.socket)
                            .test_id("connections.sheet.socket")
                            .build(window, cx),
                    ),
                );
            body.push(
                div()
                    .flex()
                    .items_start()
                    .gap(px(metrics::S8))
                    .child(typed_field)
                    .child(socket_field)
                    .into_any_element(),
            );
            body.push(
                div()
                    .flex()
                    .items_center()
                    .gap(px(metrics::S8))
                    .child(
                        text_style(div(), TextStyle::Body)
                            .flex_none()
                            .text_color(theme.color(&color::TEXT2))
                            .child(sheet.tag_label())
                            .test_id("connections.sheet.tag-label")
                            .text(sheet.tag_label()),
                    )
                    .child(
                        div().w(px(180.0)).child(
                            text_field(&this.ssh_tag)
                                .test_id("connections.sheet.tag")
                                .build(window, cx),
                        ),
                    )
                    .into_any_element(),
            );
            let host_key = matches!(&sheet.ssh.test, TestState::Failed(e) if e.code == ErrorCode::HostKeyUnknown)
                || sheet.ssh.tests.values().any(
                    |t| matches!(t, TestState::Failed(e) if e.code == ErrorCode::HostKeyUnknown),
                );
            let extra = host_key.then(|| {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(metrics::S4))
                    .child(
                        div().flex().child(
                            Button::new("connections-terminal", ButtonRole::Secondary)
                                .size(ButtonSize::Small)
                                .glyph("terminal")
                                .label("Open a terminal to accept the key")
                                .on_click(sender(&me, A::sheet(SheetAction::OpenTerminalPressed)))
                                .build(window, cx)
                                .test_id("connections.sheet.terminal"),
                        ),
                    )
                    .children(sheet.note.clone().map(|n| {
                        hint(n.clone(), &theme)
                            .test_id("connections.sheet.note")
                            .text(n)
                    }))
                    .into_any_element()
            });
            // The typed address has its own line; a ticked host that failed shows its row's short cause, and this line says it in full with
            // what to do (connections-S21), and offers the terminal for an unknown host key.
            let line_state = match &sheet.ssh.test {
                TestState::Idle => sheet
                    .ssh
                    .tests
                    .values()
                    .find(|t| matches!(t, TestState::Failed(_)))
                    .unwrap_or(&sheet.ssh.test),
                typed => typed,
            };
            body.extend(test_line(
                "connections.sheet.test-result",
                line_state,
                &theme,
                extra,
            ));
        }
        SheetTab::Kubernetes => {
            body.push(field_label("Kubeconfig file", &theme).into_any_element());
            body.push(
                div()
                    .flex()
                    .gap(px(metrics::S8))
                    .child(
                        div().flex_1().child(
                            text_field(&this.kube_path)
                                .mono(true)
                                .test_id("connections.sheet.kube-path")
                                .build(window, cx),
                        ),
                    )
                    .child(
                        Button::new("connections-kube-read", ButtonRole::Secondary)
                            .label("Read")
                            .on_click(sender(&me, A::sheet(SheetAction::KubeReadPressed)))
                            .build(window, cx)
                            .test_id("connections.sheet.kube-read"),
                    )
                    .into_any_element(),
            );
            match &sheet.kube.config {
                Fetch::Loading => {
                    body.push(hint("Reading the kubeconfig", &theme).into_any_element())
                }
                Fetch::Failed(e) => body.push(
                    problem(e.plain_text(), &theme)
                        .test_id("connections.sheet.kube-error")
                        .into_any_element(),
                ),
                Fetch::Ready(cfg) => {
                    body.push(field_label("Contexts", &theme).into_any_element());
                    let mut list = div()
                        .rounded(px(metrics::RADIUS_CONTROL))
                        .bg(theme.color(&color::CARD))
                        .flex()
                        .flex_col();
                    for c in &cfg.contexts {
                        let added = sheet.has_id(&desk_model::TargetId::kube(&cfg.path, &c.name));
                        let on = sheet.kube.ticked.contains(&c.name);
                        let label = if c.is_current {
                            format!("{} (current)", c.name)
                        } else {
                            c.name.clone()
                        };
                        let test = sheet.kube.tests.get(&c.name).cloned().unwrap_or_default();
                        let check = checkbox(
                            SharedString::from(format!("connections-kube-{}", c.name)),
                            label,
                            on,
                            CheckState {
                                disabled: added,
                                ..Default::default()
                            },
                            &theme,
                            window,
                            cx,
                            toggle_of(&me, c.name.clone(), |n| {
                                A::sheet(SheetAction::KubeTicked(n))
                            }),
                        );
                        list = list.child(
                            div()
                                .px(px(metrics::S12))
                                .py(px(6.0))
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .child(check)
                                        .child(
                                            text_style(div(), TextStyle::Caption)
                                                .text_color(theme.color(&color::TEXT3))
                                                .child(if added {
                                                    "Added".to_string()
                                                } else {
                                                    c.cluster.clone()
                                                }),
                                        ),
                                )
                                .child(
                                    text_style(div(), TextStyle::Caption)
                                        .pl(px(24.0))
                                        .truncate()
                                        .text_color(theme.color(&color::TEXT3))
                                        .child(c.server.clone()),
                                )
                                .children(
                                    test_line(
                                        &format!("connections.sheet.kube-test.{}", c.name),
                                        &test,
                                        &theme,
                                        None,
                                    )
                                    .map(|l| div().pl(px(24.0)).child(l).into_any_element()),
                                )
                                .test_id(format!("connections.sheet.context.{}", c.name))
                                .enabled(!added)
                                .text(c.name.clone()),
                        );
                    }
                    body.push(list.into_any_element());
                    let busy = sheet
                        .kube
                        .tests
                        .values()
                        .any(|t| matches!(t, TestState::Testing));
                    body.push(
                        div()
                            .flex()
                            .child(
                                Button::new("connections-sheet-test", ButtonRole::Secondary)
                                    .label(if busy { "Testing…" } else { "Test" })
                                    .disabled(!sheet.can_test())
                                    .on_click(sender(&me, A::sheet(SheetAction::TestPressed)))
                                    .build(window, cx)
                                    .test_id("connections.sheet.test")
                                    .enabled(sheet.can_test()),
                            )
                            .into_any_element(),
                    );
                }
            }
        }
        SheetTab::Import => match &sheet.import.contexts {
            Fetch::Loading => body.push(hint("Reading Docker contexts", &theme).into_any_element()),
            Fetch::Failed(e) => body.push(problem(e.plain_text(), &theme).into_any_element()),
            Fetch::Ready(list) if list.is_empty() => body.push(
                div()
                    .py(px(metrics::S16))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(metrics::S4))
                    // The empty Machines page's mark (`MachinesView.swift:151`: `server.rack`, system 28 regular).
                    .child(
                        icon("plug:server.rack", 28.0, theme.color(&color::TEXT3))
                            .point(28.0)
                            .weight(Weight::Regular),
                    )
                    .child(
                        text_style(div(), TextStyle::BodyMedium)
                            .text_color(theme.color(&color::TEXT))
                            .child("No remote Docker contexts to import")
                            .test_id("connections.sheet.import-none")
                            .text("No remote Docker contexts to import"),
                    )
                    .child(hint(
                        "Contexts with an ssh:// or tcp:// endpoint show here.",
                        &theme,
                    ))
                    .into_any_element(),
            ),
            Fetch::Ready(list) => {
                body.push(
                    field_label("Docker contexts with a remote endpoint", &theme)
                        .into_any_element(),
                );
                let mut col = div()
                    .rounded(px(metrics::RADIUS_CONTROL))
                    .bg(theme.color(&color::CARD))
                    .flex()
                    .flex_col();
                for c in list {
                    let on = sheet.import.ticked.contains(&c.name);
                    let check = checkbox(
                        SharedString::from(format!("connections-import-{}", c.name)),
                        c.name.clone(),
                        on,
                        CheckState::default(),
                        &theme,
                        window,
                        cx,
                        toggle_of(&me, c.name.clone(), |n| {
                            A::sheet(SheetAction::ImportTicked(n))
                        }),
                    );
                    col = col.child(
                        div()
                            .px(px(metrics::S12))
                            .py(px(6.0))
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(check)
                            .child(
                                text_style(div(), TextStyle::Caption)
                                    .pl(px(24.0))
                                    .text_color(theme.color(&color::TEXT3))
                                    .child(c.endpoint.clone()),
                            )
                            .test_id(format!("connections.sheet.import.{}", c.name))
                            .text(c.name.clone()),
                    );
                }
                body.push(col.into_any_element());
            }
        },
    }
    if let Some(e) = &sheet.error {
        body.push(
            problem(e.plain_text(), &theme)
                .test_id("connections.sheet.error")
                .text(e.plain_text())
                .into_any_element(),
        );
    }
    let add = SheetButton::new(
        sheet.add_title(),
        SheetRole::Action,
        sender(&me, A::sheet(SheetAction::AddConfirmed)),
    )
    .default_button(true)
    .enabled(sheet.can_add())
    .test_id("connections.sheet.add");
    let cancel = SheetButton::new("Cancel", SheetRole::Cancel, sender(&me, A::dismiss_sheet()))
        .test_id("connections.sheet.cancel");
    let mut buttons = vec![cancel];
    if sheet.tab == SheetTab::Ssh {
        buttons.push(
            SheetButton::new(
                if sheet.ssh.test == TestState::Testing
                    || sheet
                        .ssh
                        .tests
                        .values()
                        .any(|t| matches!(t, TestState::Testing))
                {
                    "Testing…".to_string()
                } else {
                    sheet.test_title()
                },
                SheetRole::Secondary,
                sender(&me, A::sheet(SheetAction::TestPressed)),
            )
            .enabled(sheet.can_test())
            .test_id("connections.sheet.test"),
        );
    }
    buttons.push(add);
    Sheet::new("connections-add-sheet", "Add connection", SheetWidth::Form)
        .buttons(buttons)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(metrics::S12))
                .child(tabs)
                .children(body)
                .into_any_element(),
        )
        .into_any_element()
}

/// A fact the sheet shows and does not let the person change.
fn read_only(label: &str, value: String, id: &str, theme: &castle_kit::Theme) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(metrics::S4))
        .child(field_label(label.to_string(), theme))
        .child(
            div()
                .h(px(28.0))
                .px(px(metrics::S8))
                .flex()
                .items_center()
                .rounded(px(metrics::RADIUS_CONTROL))
                .bg(theme.color(&color::FILL))
                .child(
                    text_style(div(), TextStyle::Body)
                        .truncate()
                        .text_color(theme.color(&color::TEXT2))
                        .child(value.clone()),
                ),
        )
        .test_id(id.to_string())
        .text(value)
        .into_any_element()
}

pub fn edit_sheet(
    this: &mut ConnectionsView,
    window: &mut Window,
    cx: &mut Context<ConnectionsView>,
) -> AnyElement {
    use desk_state::connections::EditKind;
    let theme = cx.theme();
    let me = cx.entity();
    let Some(edit) = this.state.edit.as_ref().cloned() else {
        return div().into_any_element();
    };
    let problem_text = this.state.edit_problem();
    let ok = problem_text.is_none();
    let mut col = div().flex().flex_col().gap(px(metrics::S8));
    col = col.child(field_label("Name", &theme)).child(
        div().child(
            text_field(&this.edit_name)
                .test_id("connections.edit.name")
                .build(window, cx),
        ),
    );
    let from_config = matches!(edit.kind, EditKind::SshConfig(_));
    if edit.address_editable() {
        col = col
            .child(field_label("Address (user@host:port)", &theme))
            .child(
                div().child(
                    text_field(&this.edit_address)
                        .error(edit.address_problem().is_some())
                        .test_id("connections.edit.address")
                        .build(window, cx),
                ),
            );
        if let Some(p) = edit.address_problem() {
            col = col.child(problem(p, &theme).test_id("connections.edit.address-problem"));
        }
        col = col.child(field_label("Identity file", &theme)).child(
            div().child(
                text_field(&this.edit_identity)
                    .mono(true)
                    .test_id("connections.edit.identity")
                    .build(window, cx),
            ),
        );
    } else {
        col = col.child(read_only(
            "Address",
            edit.address.clone(),
            "connections.edit.address-readonly",
            &theme,
        ));
        if from_config {
            col = col.child(read_only(
                "Identity file",
                "As ~/.ssh/config says".to_string(),
                "connections.edit.identity-readonly",
                &theme,
            ));
            col = col.child(
                div().flex().child(
                    Button::new("connections-edit-config", ButtonRole::Secondary)
                        .size(ButtonSize::Small)
                        .glyph("file-text")
                        .label("Edit in ~/.ssh/config…")
                        .on_click(sender(&me, A::EditConfigPressed))
                        .build(window, cx)
                        .test_id("connections.edit.open-config"),
                ),
            );
        }
    }
    if edit.socket_editable() {
        col = col
            .child(field_label("Docker socket on the host", &theme))
            .child(
                div().child(
                    text_field(&this.edit_socket)
                        .mono(true)
                        .test_id("connections.edit.socket")
                        .build(window, cx),
                ),
            );
    }
    col = col
        .child(field_label("Tags", &theme))
        .child(
            div().child(
                text_field(&this.edit_tags)
                    .test_id("connections.edit.tags")
                    .build(window, cx),
            ),
        )
        .child(hint(
            "Separate tags with commas. Connections tagged prod ask twice before a destructive action.",
            &theme,
        ));
    if let Some(p) = problem_text.filter(|_| edit.address_problem().is_none()) {
        col = col.child(
            problem(p.clone(), &theme)
                .test_id("connections.edit.problem")
                .text(p),
        );
    }
    Sheet::new(
        "connections-edit-sheet",
        "Edit connection",
        SheetWidth::Form,
    )
    .buttons(vec![
        SheetButton::new("Cancel", SheetRole::Cancel, sender(&me, A::dismiss_edit()))
            .test_id("connections.edit.cancel"),
        SheetButton::new(
            "Save",
            SheetRole::Action,
            sender(
                &me,
                A::edit(desk_state::connections::EditAction::SaveTapped),
            ),
        )
        .default_button(true)
        .enabled(ok)
        .test_id("connections.edit.save"),
    ])
    .child(col.into_any_element())
    .into_any_element()
}
