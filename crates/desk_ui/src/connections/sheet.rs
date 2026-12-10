// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Add connection sheet (SSH, Kubernetes, Import) and the Edit connection sheet.

use super::view::{sender, ConnectionsView};
use castle_kit::validation::{field_label, hint, problem};
use castle_kit::{
    checkbox, icon, status_dot, test_id::TestIdExt as _, text_field, text_segmented, text_style,
    Button, ButtonRole, ButtonSize, CheckState, Sheet, SheetButton, SheetRole, SheetWidth,
    TextSegment, ThemeExt as _, Tone,
};
use castle_tokens::{color, metrics, TextStyle};
use desk_model::{ErrorCode, Reachability, SshHostEntry, TestReport};
use desk_state::connections::{
    ConnectionsAction, Fetch, SheetAction, SheetTab, TestState, SSH_TEST,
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

fn host_line(h: &SshHostEntry) -> String {
    let mut s = String::new();
    if let Some(u) = &h.user {
        s.push_str(u);
        s.push('@');
    }
    s.push_str(h.hostname.as_deref().unwrap_or(&h.alias));
    if let Some(p) = h.port {
        s.push_str(&format!(":{p}"));
    }
    s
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
            body.push(field_label("Hosts in ~/.ssh/config", &theme).into_any_element());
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
                    let mut list = div()
                        .rounded(px(metrics::RADIUS_CONTROL))
                        .bg(theme.color(&color::CARD))
                        .max_h(px(136.0))
                        .id("connections-sheet-hosts")
                        .overflow_y_scroll()
                        .flex()
                        .flex_col();
                    for h in hosts {
                        let picked = sheet.ssh.picked.as_deref() == Some(h.alias.as_str());
                        let probe = desk_model::Connection::new(
                            h.alias.clone(),
                            desk_model::TargetKind::Docker {
                                endpoint: desk_model::DockerEndpoint::Ssh {
                                    destination: desk_model::SshDestination::alias(h.alias.clone()),
                                    socket: None,
                                },
                            },
                        );
                        let added = sheet.has_connection(&probe);
                        let alias = h.alias.clone();
                        let id = format!("connections.sheet.host.{}", h.alias);
                        list = list.child(
                            div()
                                .id(SharedString::from(id.clone()))
                                .h(px(34.0))
                                .px(px(metrics::S12))
                                .flex()
                                .items_center()
                                .gap(px(metrics::S8))
                                .when(picked, |d| d.bg(theme.color(&color::LIST_SELECTED)))
                                .when(!added, |d| {
                                    d.cursor_pointer()
                                        .hover(|d| d.bg(theme.color(&color::ROW_HOVER)))
                                })
                                .when(!added, |d| {
                                    let me = me.downgrade();
                                    d.on_click(move |_, _, cx| {
                                        let alias = alias.clone();
                                        me.update(cx, |this, cx| {
                                            this.dispatch(
                                                A::sheet(SheetAction::SshPicked(Some(alias))),
                                                cx,
                                            )
                                        })
                                        .ok();
                                    })
                                })
                                .child(icon("server", 14.0, theme.color(&color::TEXT2)))
                                .child(
                                    text_style(div(), TextStyle::Body)
                                        .text_color(theme.color(if added {
                                            &color::TEXT3
                                        } else {
                                            &color::TEXT
                                        }))
                                        .child(h.alias.clone()),
                                )
                                .child(
                                    text_style(div(), TextStyle::Caption)
                                        .flex_1()
                                        .truncate()
                                        .text_color(theme.color(&color::TEXT3))
                                        .child(host_line(h)),
                                )
                                .when(added, |d| {
                                    d.child(
                                        text_style(div(), TextStyle::Caption)
                                            .text_color(theme.color(&color::TEXT3))
                                            .child("Added"),
                                    )
                                })
                                .when(picked, |d| {
                                    d.child(icon("check", 14.0, theme.color(&color::ACCENT)))
                                })
                                .test_id(id)
                                .enabled(!added)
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
            let host_key = matches!(&sheet.ssh.test, TestState::Failed(e) if e.code == ErrorCode::HostKeyUnknown);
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
            body.push(test_row(
                &me,
                &sheet.ssh.test,
                sheet.can_test(),
                SSH_TEST,
                extra,
                window,
                cx,
                &theme,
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
                    .child(icon("plug", 28.0, theme.color(&color::TEXT3)))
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
    Sheet::new("connections-add-sheet", "Add connection", SheetWidth::Form)
        .buttons(vec![cancel, add])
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

#[allow(clippy::too_many_arguments)]
fn test_row(
    me: &gpui::Entity<ConnectionsView>,
    test: &TestState,
    can_test: bool,
    _key: &str,
    extra: Option<AnyElement>,
    window: &mut Window,
    cx: &mut Context<ConnectionsView>,
    theme: &castle_kit::Theme,
) -> AnyElement {
    let busy = matches!(test, TestState::Testing);
    div()
        .flex()
        .flex_col()
        .gap(px(metrics::S8))
        .child(
            div().flex().child(
                Button::new("connections-sheet-test", ButtonRole::Secondary)
                    .label(if busy { "Testing…" } else { "Test" })
                    .disabled(!can_test)
                    .on_click(sender(me, A::sheet(SheetAction::TestPressed)))
                    .build(window, cx)
                    .test_id("connections.sheet.test")
                    .enabled(can_test),
            ),
        )
        .children(test_line(
            "connections.sheet.test-result",
            test,
            theme,
            extra,
        ))
        .into_any_element()
}

pub fn edit_sheet(
    this: &mut ConnectionsView,
    window: &mut Window,
    cx: &mut Context<ConnectionsView>,
) -> AnyElement {
    let theme = cx.theme();
    let me = cx.entity();
    let ok = this
        .state
        .edit
        .as_ref()
        .is_some_and(|e| !e.name.trim().is_empty());
    Sheet::new("connections-edit-sheet", "Edit connection", SheetWidth::Form)
        .buttons(vec![
            SheetButton::new("Cancel", SheetRole::Cancel, sender(&me, A::dismiss_edit()))
                .test_id("connections.edit.cancel"),
            SheetButton::new("Save", SheetRole::Action, sender(&me, A::edit(desk_state::connections::EditAction::SaveTapped)))
                .default_button(true)
                .enabled(ok)
                .test_id("connections.edit.save"),
        ])
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(metrics::S8))
                .child(field_label("Name", &theme))
                .child(
                    div()
                        .child(text_field(&this.edit_name).test_id("connections.edit.name").build(window, cx)),
                )
                .child(field_label("Tags", &theme))
                .child(
                    div()
                        .child(text_field(&this.edit_tags).test_id("connections.edit.tags").build(window, cx)),
                )
                .child(hint(
                    "Separate tags with commas. Connections tagged prod ask twice before a destructive action.",
                    &theme,
                ))
                .into_any_element(),
        )
        .into_any_element()
}
