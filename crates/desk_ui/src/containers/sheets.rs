// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The sheets of the page: the remove question and the New Container sheet.

use super::page::{ContainersView, NewUi, SheetKind};
use castle_kit::{
    kit_switch, test_id::TestIdExt as _, text_field, text_field::keyed_single_line, text_segmented,
    text_style, validation, Button, ButtonRole, ButtonSize, FieldEditor, Sheet, SheetButton,
    SheetRole, SheetWidth, SwitchState, TextSegment, Theme, ThemeExt as _,
};
use castle_tokens::{color, metrics, TextStyle};
use desk_model::TargetId;
use desk_state::containers::*;
use desk_state::{AlertState, PresentationAction};
use gpui::{div, prelude::*, px, AnyElement, App, ClickEvent, Entity, SharedString, Window};
use std::rc::Rc;

pub(super) type Snapshot = (
    Option<AlertState<ConfirmAction>>,
    Option<NewSheet>,
    Option<String>,
    Option<TargetId>,
);

pub(super) fn build(
    kind: &SheetKind,
    snap: &Snapshot,
    ui: &NewUi,
    view: &Entity<ContainersView>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    match kind {
        SheetKind::Confirm => confirm(
            snap.0.clone().unwrap_or_else(|| AlertState::new("")),
            view,
            cx,
        ),
        SheetKind::New => match &snap.1 {
            Some(sheet) => new_sheet(sheet, snap, ui, view, window, cx),
            None => div().into_any_element(),
        },
    }
}

fn confirm(
    c: AlertState<ConfirmAction>,
    view: &Entity<ContainersView>,
    _cx: &mut App,
) -> AnyElement {
    let (v1, v2) = (view.clone(), view.clone());
    let confirm_action = c.buttons.iter().find_map(|b| b.action.clone());
    Sheet::new("containers.confirm", c.title.clone(), SheetWidth::Alert)
        .message("Running containers are stopped first. This can't be undone.")
        .buttons(vec![
            SheetButton::new("Cancel", SheetRole::Cancel, move |_, _, cx| {
                v1.update(cx, |this, cx| {
                    this.dispatch(ContainersAction::Remove(PresentationAction::Dismiss), cx)
                });
            })
            .test_id("containers.confirm-cancel"),
            SheetButton::new("Remove", SheetRole::Danger, move |_, _, cx| {
                v2.update(cx, |this, cx| {
                    if let Some(action) = confirm_action.clone() {
                        this.dispatch(
                            ContainersAction::Remove(PresentationAction::Presented(action)),
                            cx,
                        )
                    }
                });
            })
            .test_id("containers.confirm-confirm"),
        ])
        .into_any_element()
}

fn field(
    key: &str,
    placeholder: &str,
    ui: &NewUi,
    window: &mut Window,
    cx: &mut App,
) -> FieldEditor {
    let e = keyed_single_line(
        SharedString::from(format!("containers.new.{key}")),
        placeholder,
        window,
        cx,
    );
    if let Some((_, v)) = ui.prefill.iter().find(|(k, _)| k == key) {
        if e.value(cx).is_empty() {
            e.set_value(v, window, cx);
        }
    }
    e
}

fn row_of(key: &str, e: &FieldEditor, id: String, window: &mut Window, cx: &mut App) -> AnyElement {
    let _ = key;
    div()
        .flex_1()
        .min_w_0()
        .child(text_field(e).build(window, cx))
        .test_id(id)
        .into_any_element()
}

fn label_row(text: &str, theme: &Theme, child: AnyElement, hint: Option<&str>) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(metrics::S4))
        .child(validation::field_label(text.to_string(), theme))
        .child(child)
        .when_some(hint, |d, h| d.child(validation::hint(h.to_string(), theme)))
        .into_any_element()
}

/// Reads the fields into a form (at the moment of the press, and at each draw for the buttons).
fn read_form(ui: &NewUi, window: &mut Window, cx: &mut App) -> NewForm {
    let get =
        |key: &str, window: &mut Window, cx: &mut App| field(key, "", ui, window, cx).value(cx);
    #[allow(clippy::field_reassign_with_default)]
    let mut f = NewForm::default();
    f.image = get("image", window, cx).trim().to_string();
    f.platform = ["auto", "linux/arm64", "linux/amd64"][ui.platform.min(2)].to_string();
    f.name = get("name", window, cx).trim().to_string();
    f.auto_remove = ui.auto_remove;
    f.restart = ["no", "always", "unless-stopped", "on-failure"][ui.restart.min(3)].to_string();
    for i in 0..ui.ports {
        f.ports.push(PortRow {
            host: get(&format!("port-{i}-host"), window, cx)
                .trim()
                .to_string(),
            container: get(&format!("port-{i}-container"), window, cx)
                .trim()
                .to_string(),
            udp: false,
        });
    }
    for i in 0..ui.env {
        f.env.push((
            get(&format!("env-{i}-key"), window, cx).trim().to_string(),
            get(&format!("env-{i}-value"), window, cx),
        ));
    }
    for i in 0..ui.volumes {
        f.volumes.push((
            get(&format!("volume-{i}-source"), window, cx)
                .trim()
                .to_string(),
            get(&format!("volume-{i}-target"), window, cx)
                .trim()
                .to_string(),
        ));
    }
    f.command = get("command", window, cx);
    f.entrypoint = get("entrypoint", window, cx);
    f.workdir = get("workdir", window, cx).trim().to_string();
    f.privileged = ui.privileged;
    f
}

fn segments(items: &[&str], prefix: &str) -> Vec<TextSegment> {
    items
        .iter()
        .map(|t| TextSegment {
            title: t.to_string(),
            icon: None,
            disabled: false,
            test_id: Some(SharedString::from(format!(
                "{prefix}.{}",
                t.replace('/', "-")
            ))),
        })
        .collect()
}

fn small_button(
    id: &'static str,
    label: &str,
    view: &Entity<ContainersView>,
    window: &mut Window,
    cx: &mut App,
    f: impl Fn(&mut ContainersView) + 'static,
) -> AnyElement {
    let v = view.clone();
    Button::new(id, ButtonRole::Secondary)
        .size(ButtonSize::Small)
        .glyph("plus")
        .label(label.to_string())
        .on_click(move |_: &ClickEvent, _, cx| {
            v.update(cx, |this, cx| {
                f(this);
                cx.notify();
            });
        })
        .build(window, cx)
        .test_id(id)
        .into_any_element()
}

fn new_sheet(
    sheet: &NewSheet,
    snap: &Snapshot,
    ui: &NewUi,
    view: &Entity<ContainersView>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let theme = cx.theme();
    let working = matches!(sheet.phase, NewPhase::Working(_));
    let place = match (&snap.2, &snap.3) {
        (Some(host), _) => host.clone(),
        (None, Some(t)) => format!(
            "the Colima machine {}",
            t.as_str().rsplit('/').next().unwrap_or("default")
        ),
        _ => "this computer".to_string(),
    };
    let mut ui = ui.clone();
    if ui.prefill.is_empty() && !sheet.image.is_empty() {
        ui.prefill.push(("image".into(), sheet.image.clone()));
    }
    let image = field("image", "nginx:1.27", &ui, window, cx);
    let name = field("name", "Docker picks a name", &ui, window, cx);
    let form = read_form(&ui, window, cx);
    let problems = form.problems();
    let ok = problems.none() && !working;

    let mut body: Vec<AnyElement> = vec![];
    let image_hint = if form.image.is_empty() {
        None
    } else {
        problems.image.clone()
    };
    body.push(label_row(
        "Image",
        &theme,
        row_of("image", &image, "containers.new.image".into(), window, cx),
        None,
    ));
    if let Some(p) = image_hint {
        body.push(
            validation::problem(p, &theme)
                .test_id("containers.new.image-problem")
                .into_any_element(),
        );
    }
    // Platform
    let v = view.clone();
    body.push(label_row(
        "Platform",
        &theme,
        text_segmented(
            "containers.new.platform",
            &segments(
                &["auto", "linux/arm64", "linux/amd64"],
                "containers.new.platform",
            ),
            ui.platform,
            false,
            &theme,
            window,
            cx,
            Rc::new(move |i, _, cx| {
                v.update(cx, |this, cx| {
                    this.new_ui.platform = i;
                    cx.notify()
                });
            }),
        )
        .into_any_element(),
        None,
    ));
    // Name
    let name_problem = sheet.name_problem.clone().or(problems.name.clone());
    body.push(label_row(
        "Name",
        &theme,
        row_of("name", &name, "containers.new.name".into(), window, cx),
        None,
    ));
    if let Some(p) = name_problem {
        body.push(
            validation::problem(p, &theme)
                .test_id("containers.new.name-problem")
                .into_any_element(),
        );
    }
    // Switches
    let v = view.clone();
    let auto = kit_switch(
        "containers.new.remove-after-stop",
        ui.auto_remove,
        SwitchState::default(),
        &theme,
        window,
        cx,
        Rc::new(move |on, _, cx| {
            v.update(cx, |this, cx| {
                this.new_ui.auto_remove = on;
                cx.notify()
            });
        }),
    );
    body.push(switch_row(
        "Remove after stop",
        "Automatically delete the container after it stops. (--rm)",
        auto.test_id("containers.new.remove-after-stop")
            .into_any_element(),
        &theme,
    ));
    let v = view.clone();
    body.push(label_row(
        "Restart policy",
        &theme,
        text_segmented("containers.new.restart", &segments(&["no", "always", "unless-stopped", "on-failure"], "containers.new.restart"), if ui.auto_remove { 0 } else { ui.restart }, ui.auto_remove, &theme, window, cx, Rc::new(move |i, _, cx| {
            v.update(cx, |this, cx| {
                this.new_ui.restart = i;
                cx.notify()
            });
        }))
        .into_any_element(),
        Some("Whether to restart the container automatically if it stops or if Colima restarts. (--restart)"),
    ));
    // Ports
    let mut ports = div().flex().flex_col().gap(px(metrics::S8));
    for i in 0..ui.ports {
        let host = field(&format!("port-{i}-host"), "Host port", &ui, window, cx);
        let cont = field(
            &format!("port-{i}-container"),
            "Container port",
            &ui,
            window,
            cx,
        );
        let v = view.clone();
        ports = ports.child(
            div()
                .flex()
                .items_center()
                .gap(px(metrics::S8))
                .child(row_of(
                    "",
                    &host,
                    format!("containers.new.port-{i}-host"),
                    window,
                    cx,
                ))
                .child(
                    text_style(div(), TextStyle::Body)
                        .text_color(theme.color(&color::TEXT3))
                        .child("→"),
                )
                .child(row_of(
                    "",
                    &cont,
                    format!("containers.new.port-{i}-container"),
                    window,
                    cx,
                ))
                .child(remove_button(
                    format!("containers.new.port-{i}-remove"),
                    &theme,
                    move |this| this.new_ui.ports = this.new_ui.ports.saturating_sub(1),
                    v,
                )),
        );
        if let Some(Some(p)) = problems.ports.get(i) {
            ports = ports.child(
                validation::problem(p.clone(), &theme)
                    .test_id(format!("containers.new.port-{i}-problem")),
            );
        }
    }
    ports = ports.child(small_button(
        "containers.new.port-add",
        "Add Port",
        view,
        window,
        cx,
        |this| this.new_ui.ports += 1,
    ));
    body.push(label_row(
        "Ports",
        &theme,
        ports.into_any_element(),
        Some("Reach a port on this computer at localhost:<host port>. (-p)"),
    ));
    // Environment
    let mut env = div().flex().flex_col().gap(px(metrics::S8));
    for i in 0..ui.env {
        let k = field(&format!("env-{i}-key"), "KEY", &ui, window, cx);
        let val = field(&format!("env-{i}-value"), "value", &ui, window, cx);
        let v = view.clone();
        env = env.child(
            div()
                .flex()
                .items_center()
                .gap(px(metrics::S8))
                .child(row_of(
                    "",
                    &k,
                    format!("containers.new.env-{i}-key"),
                    window,
                    cx,
                ))
                .child(
                    text_style(div(), TextStyle::Body)
                        .text_color(theme.color(&color::TEXT3))
                        .child("="),
                )
                .child(row_of(
                    "",
                    &val,
                    format!("containers.new.env-{i}-value"),
                    window,
                    cx,
                ))
                .child(remove_button(
                    format!("containers.new.env-{i}-remove"),
                    &theme,
                    move |this| this.new_ui.env = this.new_ui.env.saturating_sub(1),
                    v,
                )),
        );
    }
    env = env.child(small_button(
        "containers.new.env-add",
        "Add Variable",
        view,
        window,
        cx,
        |this| this.new_ui.env += 1,
    ));
    body.push(label_row(
        "Environment",
        &theme,
        env.into_any_element(),
        Some("(-e)"),
    ));
    // Volumes
    let mut vols = div().flex().flex_col().gap(px(metrics::S8));
    for i in 0..ui.volumes {
        let s = field(
            &format!("volume-{i}-source"),
            "Volume or folder",
            &ui,
            window,
            cx,
        );
        let t = field(
            &format!("volume-{i}-target"),
            "/path in container",
            &ui,
            window,
            cx,
        );
        let v = view.clone();
        vols = vols.child(
            div()
                .flex()
                .items_center()
                .gap(px(metrics::S8))
                .child(row_of(
                    "",
                    &s,
                    format!("containers.new.volume-{i}-source"),
                    window,
                    cx,
                ))
                .child(
                    text_style(div(), TextStyle::Body)
                        .text_color(theme.color(&color::TEXT3))
                        .child(":"),
                )
                .child(row_of(
                    "",
                    &t,
                    format!("containers.new.volume-{i}-target"),
                    window,
                    cx,
                ))
                .child(remove_button(
                    format!("containers.new.volume-{i}-remove"),
                    &theme,
                    move |this| this.new_ui.volumes = this.new_ui.volumes.saturating_sub(1),
                    v,
                )),
        );
    }
    vols = vols.child(small_button(
        "containers.new.volume-add",
        "Add Volume or Folder",
        view,
        window,
        cx,
        |this| this.new_ui.volumes += 1,
    ));
    body.push(label_row(
        "Volumes",
        &theme,
        vols.into_any_element(),
        Some("Folders must be inside a folder the machine shares with this computer."),
    ));
    // Payload
    for (key, label, ph) in [
        ("command", "Command", "default"),
        ("entrypoint", "Entrypoint", "default"),
        ("workdir", "Working directory", "default"),
    ] {
        let e = field(key, ph, &ui, window, cx);
        body.push(label_row(
            label,
            &theme,
            row_of(key, &e, format!("containers.new.{key}"), window, cx),
            None,
        ));
        if key == "workdir" {
            if let Some(p) = problems.workdir.clone() {
                body.push(
                    validation::problem(p, &theme)
                        .test_id("containers.new.workdir-problem")
                        .into_any_element(),
                );
            }
        }
    }
    let v = view.clone();
    let privileged = kit_switch(
        "containers.new.privileged",
        ui.privileged,
        SwitchState::default(),
        &theme,
        window,
        cx,
        Rc::new(move |on, _, cx| {
            v.update(cx, |this, cx| {
                this.new_ui.privileged = on;
                cx.notify()
            });
        }),
    );
    body.push(switch_row(
        "Privileged",
        "Allow access to privileged APIs and resources. (--privileged)",
        privileged
            .test_id("containers.new.privileged")
            .into_any_element(),
        &theme,
    ));

    // Footer
    let foot: Option<AnyElement> = match &sheet.phase {
        NewPhase::Working(text) => Some(
            text_style(div(), TextStyle::Body)
                .text_color(theme.color(&color::TEXT2))
                .child(text.clone())
                .test_id("containers.new.step")
                .text(text.clone())
                .into_any_element(),
        ),
        NewPhase::Failed(text) => Some(
            text_style(div(), TextStyle::Body)
                .text_color(theme.color(&color::RED_INK))
                .child(text.clone())
                .test_id("containers.new.failure")
                .text(text.clone())
                .into_any_element(),
        ),
        NewPhase::StartFailed { name, message, .. } => {
            let name = if name.is_empty() {
                "the container".to_string()
            } else {
                name.clone()
            };
            let t = format!("Created {name}, but it couldn't start: {message}");
            Some(
                text_style(div(), TextStyle::Body)
                    .text_color(theme.color(&color::RED_INK))
                    .child(t.clone())
                    .test_id("containers.new.start-failed")
                    .text(t)
                    .into_any_element(),
            )
        }
        NewPhase::Editing => None,
    };
    let buttons = match &sheet.phase {
        NewPhase::StartFailed { .. } => {
            let (a, b) = (view.clone(), view.clone());
            vec![
                SheetButton::new("Close", SheetRole::Cancel, move |_, _, cx| {
                    a.update(cx, |this, cx| {
                        this.dispatch(ContainersAction::New(PresentationAction::Dismiss), cx)
                    });
                })
                .test_id("containers.new.close"),
                SheetButton::new("Try Again", SheetRole::Action, move |_, _, cx| {
                    b.update(cx, |this, cx| {
                        this.dispatch(super::page::nw(NewAction::TryAgain), cx)
                    });
                })
                .default_button(true)
                .test_id("containers.new.try-again"),
            ]
        }
        _ => {
            let (a, b, c) = (view.clone(), view.clone(), view.clone());
            let (ui1, ui2) = (ui.clone(), ui.clone());
            vec![
                SheetButton::new("Cancel", SheetRole::Cancel, move |_, _, cx| {
                    a.update(cx, |this, cx| {
                        let a = if working {
                            super::page::nw(NewAction::Cancel)
                        } else {
                            ContainersAction::New(PresentationAction::Dismiss)
                        };
                        this.dispatch(a, cx)
                    });
                })
                .test_id("containers.new.cancel"),
                SheetButton::new("Create", SheetRole::Secondary, move |_, window, cx| {
                    let f = read_form(&ui1, window, cx);
                    b.update(cx, |this, cx| {
                        this.dispatch(
                            super::page::nw(NewAction::Submit {
                                form: Box::new(f),
                                start: false,
                            }),
                            cx,
                        )
                    });
                })
                .enabled(ok)
                .test_id("containers.new.create"),
                SheetButton::new("Create & Start", SheetRole::Action, move |_, window, cx| {
                    let f = read_form(&ui2, window, cx);
                    c.update(cx, |this, cx| {
                        this.dispatch(
                            super::page::nw(NewAction::Submit {
                                form: Box::new(f),
                                start: true,
                            }),
                            cx,
                        )
                    });
                })
                .default_button(true)
                .enabled(ok)
                .test_id("containers.new.create-start"),
            ]
        }
    };
    let name_edit = name.clone();
    let _ = name_edit;
    let mut s = Sheet::new("containers.new.sheet", "New Container", SheetWidth::Form)
        .message(format!("Runs on {place}."))
        .buttons(buttons);
    if let Some(f) = foot {
        s = s.foot_line(f);
    }
    s.child(
        div()
            .flex()
            .flex_col()
            .gap(px(metrics::S12))
            .children(body)
            .test_id("containers.new.form"),
    )
    .into_any_element()
}

fn switch_row(title: &str, hint: &str, switch: AnyElement, theme: &Theme) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(px(metrics::S12))
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(validation::field_label(title.to_string(), theme))
                .child(validation::hint(hint.to_string(), theme)),
        )
        .child(switch)
        .into_any_element()
}

fn remove_button(
    id: String,
    theme: &Theme,
    f: impl Fn(&mut ContainersView) + 'static,
    view: Entity<ContainersView>,
) -> AnyElement {
    div()
        .id(SharedString::from(id.clone()))
        .size(px(24.0))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(metrics::RADIUS_CONTROL))
        .cursor_pointer()
        .hover(|d| d.bg(theme.color(&color::HOVER)))
        .child(castle_kit::icon("minus", 14.0, theme.color(&color::TEXT2)))
        .on_click(move |_: &ClickEvent, _, cx| {
            view.update(cx, |this, cx| {
                f(this);
                cx.notify();
            });
        })
        .test_id(id)
        .into_any_element()
}
