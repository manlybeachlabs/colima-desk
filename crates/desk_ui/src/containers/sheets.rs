// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The sheets of the page: the remove question and the New Container sheet.

use super::page::{ContainersView, NewUi, SheetKind};
use castle_kit::{
    forms::{FormCard, Picker, SheetRow, ToggleRow},
    icon,
    test_id::TestIdExt as _,
    text_field,
    text_field::new_single_line,
    text_segmented_choice, text_style, validation, FieldEditor, Sheet, SheetButton, SheetRole,
    SheetWidth, TextSegment, Theme, ThemeExt as _,
};
use castle_tokens::{color, metrics, TextStyle};
use desk_model::TargetId;
use desk_state::containers::*;
use desk_state::{AlertState, PresentationAction};
use gpui::{div, prelude::*, px, AnyElement, App, ClickEvent, Entity, SharedString, Window};

/// Where the help button of the sheet goes (what `docker run` takes).
/// The width of a one-value field in a row of the first cards (Swift `NewContainerSheet.fieldWidth`).
const FIELD_WIDTH: f32 = 220.0;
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
        .message(c.message.clone().unwrap_or_default())
        .left_aligned(true)
        // A question: the keyboard starts on Cancel (Return and Space press it), Esc answers it, Tab stays in the sheet.
        .focus(castle_kit::sheet::SheetFocus::Cancel)
        .layout(castle_kit::sheet::SheetButtonLayout::Row)
        .buttons(vec![
            SheetButton::new("Cancel", SheetRole::Cancel, move |_, _, cx| {
                v1.update(cx, |this, cx| {
                    this.dispatch(ContainersAction::Remove(PresentationAction::Dismiss), cx)
                });
            })
            .test_id("containers.confirm-cancel"),
            SheetButton::new("Delete", SheetRole::Danger, move |_, _, cx| {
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

/// The editor of a field of the sheet, made when the sheet first draws it and kept in the page's `NewUi` (never made in an event handler:
/// a key press or a click has no current view to key a state to).
fn field(
    key: &str,
    placeholder: &str,
    ui: &NewUi,
    window: &mut Window,
    cx: &mut App,
) -> FieldEditor {
    if let Some(e) = ui.fields.borrow().get(key) {
        return e.clone();
    }
    let e = new_single_line(placeholder, window, cx);
    if let Some(input) = e.single_state() {
        cx.subscribe(
            input,
            |_, _: &castle_kit::gpui_base::input::InputEvent, cx| cx.refresh_windows(),
        )
        .detach();
    }
    if let Some((_, v)) = ui.prefill.iter().find(|(k, _)| k == key) {
        e.set_value(v, window, cx);
    }
    ui.fields.borrow_mut().insert(key.to_string(), e.clone());
    e
}

/// What a field holds now (empty when the sheet has not drawn it).
fn value_of(ui: &NewUi, key: &str, cx: &App) -> String {
    ui.fields
        .borrow()
        .get(key)
        .map(|e| e.value(cx))
        .unwrap_or_default()
}

/// A field with the id a scenario presses it by, `width` points wide (or filling the row).
fn boxed(
    e: &FieldEditor,
    id: impl Into<SharedString>,
    width: Option<f32>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let d = div().min_w_0().child(text_field(e).build(window, cx));
    match width {
        Some(w) => d.w(px(w)).flex_none(),
        None => d.flex_1(),
    }
    .test_id(id)
    // The ids table says what the field holds and whether it has the keyboard (`expectText`, `expectFocused`).
    .focus(&e.focus_handle(cx))
    .text(e.value(cx))
    .into_any_element()
}

/// Reads the fields into a form (at the moment of the press, and at each draw for the buttons).
#[allow(clippy::field_reassign_with_default)]
pub(super) fn read_form(ui: &NewUi, cx: &App) -> NewForm {
    let get = |key: &str| value_of(ui, key, cx);
    let mut f = NewForm::default();
    f.image = get("image").trim().to_string();
    f.platform = ["auto", "linux/arm64", "linux/amd64"][ui.platform.min(2)].to_string();
    f.name = get("name").trim().to_string();
    f.auto_remove = ui.auto_remove;
    f.restart = ["no", "always", "unless-stopped", "on-failure"][ui.restart.min(3)].to_string();
    for i in 0..ui.ports {
        f.ports.push(PortRow {
            host: get(&format!("port-{i}-host")).trim().to_string(),
            container: get(&format!("port-{i}-container")).trim().to_string(),
            udp: ui.port_udp.get(i).copied().unwrap_or(false),
        });
    }
    for i in 0..ui.env {
        f.env.push((
            get(&format!("env-{i}-key")).trim().to_string(),
            get(&format!("env-{i}-value")),
        ));
    }
    for i in 0..ui.volumes {
        f.volumes.push((
            get(&format!("volume-{i}-source")).trim().to_string(),
            get(&format!("volume-{i}-target")).trim().to_string(),
        ));
    }
    f.command = get("command");
    f.entrypoint = get("entrypoint");
    f.workdir = get("workdir").trim().to_string();
    f.privileged = ui.privileged;
    f
}

/// Which list of rows a minus button belongs to.
#[derive(Clone, Copy)]
enum Rows {
    Ports,
    Env,
    Volumes,
}

impl Rows {
    fn prefix(self) -> &'static str {
        match self {
            Rows::Ports => "port",
            Rows::Env => "env",
            Rows::Volumes => "volume",
        }
    }
    fn parts(self) -> [&'static str; 2] {
        match self {
            Rows::Ports => ["host", "container"],
            Rows::Env => ["key", "value"],
            Rows::Volumes => ["source", "target"],
        }
    }
}

/// Takes row `i` out of its list: the rows below move up (their fields' text moves with them) and the list is one shorter.
fn remove_row(ui: &mut NewUi, rows: Rows, i: usize, window: &mut Window, cx: &mut App) {
    let count = match rows {
        Rows::Ports => &mut ui.ports,
        Rows::Env => &mut ui.env,
        Rows::Volumes => &mut ui.volumes,
    };
    if i >= *count {
        return;
    }
    let last = *count - 1;
    *count = last;
    let key = |j: usize, part: &str| format!("{}-{j}-{part}", rows.prefix());
    for j in i..last {
        for part in rows.parts() {
            let next = value_of(ui, &key(j + 1, part), cx);
            if let Some(e) = ui.fields.borrow().get(&key(j, part)) {
                e.set_value(&next, window, cx);
            }
        }
    }
    for part in rows.parts() {
        if let Some(e) = ui.fields.borrow().get(&key(last, part)) {
            e.set_value("", window, cx);
        }
    }
    if matches!(rows, Rows::Ports) && i < ui.port_udp.len() {
        ui.port_udp.remove(i);
    }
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

/// "+ Add Port": an accent line at the foot of a card.
fn add_row(
    id: &'static str,
    label: &str,
    view: &Entity<ContainersView>,
    theme: &Theme,
    f: impl Fn(&mut ContainersView) + 'static,
) -> AnyElement {
    let v = view.clone();
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(metrics::S4))
        .px(px(metrics::S16))
        .min_h(px(36.0))
        .cursor_pointer()
        .child(icon("plus", 12.0, theme.color(&color::ACCENT)))
        .child(
            text_style(div(), TextStyle::Body)
                .text_color(theme.color(&color::ACCENT))
                .child(label.to_string()),
        )
        .on_click(move |_: &ClickEvent, _, cx| {
            v.update(cx, |this, cx| {
                f(this);
                cx.notify();
            });
        })
        .test_id(id)
        .text(label.to_string())
        .into_any_element()
}

/// The grey line under the rows of a card.
fn help_line(text: &str, theme: &Theme) -> AnyElement {
    text_style(div(), TextStyle::Caption)
        .px(px(metrics::S16))
        .pb(px(metrics::S8))
        .text_color(theme.color(&color::TEXT2))
        .child(text.to_string())
        .into_any_element()
}

/// One row of fields of a list card, with the problem under it.
fn field_line(
    children: Vec<AnyElement>,
    problem: Option<(String, String)>,
    theme: &Theme,
) -> AnyElement {
    let mut col = div()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .px(px(metrics::S16))
        .py(px(metrics::S4))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(metrics::S8))
                .children(children),
        );
    if let Some((text, id)) = problem {
        col = col.child(validation::problem(text, theme).test_id(id));
    }
    col.into_any_element()
}

fn sep(text: &str, theme: &Theme) -> AnyElement {
    text_style(div(), TextStyle::Body)
        .flex_none()
        .text_color(theme.color(&color::TEXT2))
        .child(text.to_string())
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
        (None, Some(t)) => format!("the Colima machine {}", target_name_of(t)),
        _ => "this computer".to_string(),
    };
    let mut ui = ui.clone();
    if ui.prefill.is_empty() && !sheet.image.is_empty() {
        ui.prefill.push(("image".into(), sheet.image.clone()));
    }
    // Every field of the sheet, made now (while the sheet draws) so the buttons and the problems can read them.
    let image = field("image", "nginx:latest", &ui, window, cx);
    let name = field("name", "Docker picks a name", &ui, window, cx);
    let command = field("command", "default", &ui, window, cx);
    let entrypoint = field("entrypoint", "default", &ui, window, cx);
    let workdir = field("workdir", "default", &ui, window, cx);
    for i in 0..ui.ports {
        field(&format!("port-{i}-host"), "8080", &ui, window, cx);
        field(&format!("port-{i}-container"), "80", &ui, window, cx);
    }
    for i in 0..ui.env {
        field(&format!("env-{i}-key"), "KEY", &ui, window, cx);
        field(&format!("env-{i}-value"), "value", &ui, window, cx);
    }
    for i in 0..ui.volumes {
        field(
            &format!("volume-{i}-source"),
            "volume or folder",
            &ui,
            window,
            cx,
        );
        field(&format!("volume-{i}-target"), "/data", &ui, window, cx);
    }
    let form = read_form(&ui, cx);
    let problems = form.problems();
    let ok = problems.none() && !working;

    let mut body: Vec<AnyElement> = vec![];

    // Image and platform.
    let image_problem = if form.image.is_empty() {
        None
    } else {
        problems.image.clone()
    };
    let v = view.clone();
    let mut card = div().flex().flex_col().gap(px(metrics::S4)).child(
        FormCard::new()
            .child(
                SheetRow::new("Image")
                    .divider(false)
                    .control(boxed(
                        &image,
                        "containers.new.image",
                        Some(FIELD_WIDTH),
                        window,
                        cx,
                    ))
                    .build(cx),
            )
            .child(
                Picker::new(
                    "containers.new.platform",
                    "Platform",
                    ["auto", "linux/arm64", "linux/amd64"],
                    ui.platform,
                )
                .on_change(move |i, _, cx| {
                    v.update(cx, |this, cx| {
                        this.new_ui.platform = i;
                        cx.notify()
                    });
                })
                .build(window, cx),
            ),
    );
    if let Some(p) = image_problem {
        card = card.child(validation::problem(p, &theme).test_id("containers.new.image-problem"));
    }
    body.push(card.into_any_element());

    // Name, remove after stop, restart policy.
    let name_problem = sheet.name_problem.clone().or(problems.name.clone());
    let (v1, v2) = (view.clone(), view.clone());
    let mut card = div().flex().flex_col().gap(px(metrics::S4)).child(
        FormCard::new()
            .child(
                SheetRow::new("Name")
                    .divider(false)
                    .control(boxed(
                        &name,
                        "containers.new.name",
                        Some(FIELD_WIDTH),
                        window,
                        cx,
                    ))
                    .build(cx),
            )
            .child(
                ToggleRow::new(
                    "containers.new.remove-after-stop",
                    "Remove after stop",
                    ui.auto_remove,
                )
                .help("Automatically delete the container after it stops. (--rm)")
                .on_change(move |on, _, cx| {
                    v1.update(cx, |this, cx| {
                        this.new_ui.auto_remove = on;
                        cx.notify()
                    });
                })
                .build(window, cx)
                .test_id("containers.new.remove-after-stop"),
            )
            .child(
                Picker::new(
                    "containers.new.restart",
                    "Restart policy",
                    ["no", "always", "unless-stopped", "on-failure"],
                    if ui.auto_remove { 0 } else { ui.restart },
                )
                .disabled(ui.auto_remove)
                .on_change(move |i, _, cx| {
                    v2.update(cx, |this, cx| {
                        this.new_ui.restart = i;
                        cx.notify()
                    });
                })
                .build(window, cx),
            )
            // The help is a line of its own under the row, as Swift's: beside the pop-up it wraps to four lines and the sheet is
            // taller than the window lets it be (L-new 6).
            .child(
                help_line(
                    "Whether to restart the container automatically if it stops or if Colima restarts. (--restart)",
                    &theme,
                )
                .test_id("containers.new.restart-help"),
            ),
    );
    if let Some(p) = name_problem {
        card = card.child(validation::problem(p, &theme).test_id("containers.new.name-problem"));
    }
    body.push(card.into_any_element());

    // Ports.
    let mut ports = FormCard::new().title("Ports");
    for i in 0..ui.ports {
        let host = field(&format!("port-{i}-host"), "8080", &ui, window, cx);
        let cont = field(&format!("port-{i}-container"), "80", &ui, window, cx);
        let (v, vr) = (view.clone(), view.clone());
        let proto = div()
            .flex_none()
            .w(px(104.0))
            .child(text_segmented_choice(
                format!("containers.new.port-{i}-proto"),
                &segments(&["tcp", "udp"], &format!("containers.new.port-{i}-proto")),
                usize::from(ui.port_udp.get(i).copied().unwrap_or(false)),
                false,
                &theme,
                window,
                cx,
                Rc::new(move |pick, _, cx| {
                    v.update(cx, |this, cx| {
                        let udp = &mut this.new_ui.port_udp;
                        if udp.len() <= i {
                            udp.resize(i + 1, false);
                        }
                        udp[i] = pick == 1;
                        cx.notify()
                    });
                }),
            ))
            .test_id(format!("containers.new.port-{i}-proto"))
            .into_any_element();
        let line = vec![
            boxed(
                &host,
                format!("containers.new.port-{i}-host"),
                Some(90.0),
                window,
                cx,
            ),
            icon("arrow-right", 12.0, theme.color(&color::TEXT2)).into_any_element(),
            boxed(
                &cont,
                format!("containers.new.port-{i}-container"),
                Some(90.0),
                window,
                cx,
            ),
            proto,
            div().flex_1().into_any_element(),
            remove_button(
                format!("containers.new.port-{i}-remove"),
                &theme,
                move |this, window, cx| remove_row(&mut this.new_ui, Rows::Ports, i, window, cx),
                vr,
            ),
        ];
        let problem = problems
            .ports
            .get(i)
            .cloned()
            .flatten()
            .map(|p| (p, format!("containers.new.port-{i}-problem")));
        ports = ports.child(field_line(line, problem, &theme));
    }
    ports = ports
        .child(add_row(
            "containers.new.port-add",
            "Add Port",
            view,
            &theme,
            |this| {
                this.new_ui.ports += 1;
                let n = this.new_ui.ports;
                this.new_ui.port_udp.resize(n, false);
            },
        ))
        .child(help_line(
            "Reach a port on this computer at localhost:<host port>. (-p)",
            &theme,
        ));
    body.push(ports.into_any_element());

    // Environment.
    let mut env = FormCard::new().title("Environment");
    for i in 0..ui.env {
        let k = field(&format!("env-{i}-key"), "KEY", &ui, window, cx);
        let val = field(&format!("env-{i}-value"), "value", &ui, window, cx);
        let vr = view.clone();
        let line = vec![
            boxed(
                &k,
                format!("containers.new.env-{i}-key"),
                Some(150.0),
                window,
                cx,
            ),
            sep("=", &theme),
            boxed(
                &val,
                format!("containers.new.env-{i}-value"),
                None,
                window,
                cx,
            ),
            remove_button(
                format!("containers.new.env-{i}-remove"),
                &theme,
                move |this, window, cx| remove_row(&mut this.new_ui, Rows::Env, i, window, cx),
                vr,
            ),
        ];
        let problem = problems
            .env
            .get(i)
            .cloned()
            .flatten()
            .map(|p| (p, format!("containers.new.env-{i}-problem")));
        env = env.child(field_line(line, problem, &theme));
    }
    env = env
        .child(add_row(
            "containers.new.env-add",
            "Add Variable",
            view,
            &theme,
            |this| this.new_ui.env += 1,
        ))
        .child(help_line("Set with -e in docker run.", &theme));
    body.push(env.into_any_element());

    // Volumes.
    let mut vols = FormCard::new().title("Volumes");
    for i in 0..ui.volumes {
        let s = field(
            &format!("volume-{i}-source"),
            "volume or folder",
            &ui,
            window,
            cx,
        );
        let t = field(&format!("volume-{i}-target"), "/data", &ui, window, cx);
        let vr = view.clone();
        let line = vec![
            boxed(
                &s,
                format!("containers.new.volume-{i}-source"),
                Some(160.0),
                window,
                cx,
            ),
            sep(":", &theme),
            boxed(
                &t,
                format!("containers.new.volume-{i}-target"),
                None,
                window,
                cx,
            ),
            remove_button(
                format!("containers.new.volume-{i}-remove"),
                &theme,
                move |this, window, cx| remove_row(&mut this.new_ui, Rows::Volumes, i, window, cx),
                vr,
            ),
        ];
        let problem = problems
            .volumes
            .get(i)
            .cloned()
            .flatten()
            .map(|p| (p, format!("containers.new.volume-{i}-problem")));
        vols = vols.child(field_line(line, problem, &theme));
    }
    vols = vols
        .child(add_row(
            "containers.new.volume-add",
            "Add Volume or Folder",
            view,
            &theme,
            |this| this.new_ui.volumes += 1,
        ))
        .child(help_line(
            "Folders must be inside a folder the machine shares with this computer.",
            &theme,
        ));
    body.push(vols.into_any_element());

    // Payload.
    let mut payload = div().flex().flex_col().gap(px(metrics::S4)).child(
        FormCard::new()
            .title("Payload")
            .child(
                SheetRow::new("Command")
                    .divider(false)
                    .control(boxed(
                        &command,
                        "containers.new.command",
                        Some(FIELD_WIDTH),
                        window,
                        cx,
                    ))
                    .build(cx),
            )
            .child(
                SheetRow::new("Entrypoint")
                    .control(boxed(
                        &entrypoint,
                        "containers.new.entrypoint",
                        Some(FIELD_WIDTH),
                        window,
                        cx,
                    ))
                    .build(cx),
            )
            .child(
                SheetRow::new("Working directory")
                    .control(boxed(
                        &workdir,
                        "containers.new.workdir",
                        Some(FIELD_WIDTH),
                        window,
                        cx,
                    ))
                    .build(cx),
            ),
    );
    if let Some(p) = problems.workdir.clone() {
        payload =
            payload.child(validation::problem(p, &theme).test_id("containers.new.workdir-problem"));
    }
    body.push(payload.into_any_element());

    // Advanced.
    let v = view.clone();
    body.push(
        FormCard::new()
            .title("Advanced")
            .child(
                ToggleRow::new("containers.new.privileged", "Privileged", ui.privileged)
                    .divider(false)
                    .help("Allow access to privileged APIs and resources. (--privileged)")
                    .on_change(move |on, _, cx| {
                        v.update(cx, |this, cx| {
                            this.new_ui.privileged = on;
                            cx.notify()
                        });
                    })
                    .build(window, cx)
                    .test_id("containers.new.privileged"),
            )
            .into_any_element(),
    );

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
                SheetButton::new("Create", SheetRole::Secondary, move |_, _, cx| {
                    // The form as the page holds it now (a pick made a moment ago is in it).
                    b.update(cx, |this, cx| {
                        let f = read_form(&this.new_ui, cx);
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
                SheetButton::new("Create & Start", SheetRole::Action, move |_, _, cx| {
                    c.update(cx, |this, cx| {
                        let f = read_form(&this.new_ui, cx);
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
    // The Swift sheet's fields scroll within 520 points (`NewContainerSheet`: `ScrollView { fields }.frame(maxHeight: 520)`), so the
    // first Environment row shows in a window of 800 (L-new 6); the kit's usual 448 cuts it at the heading.
    let mut s = Sheet::new("containers.new.sheet", "New Container", SheetWidth::Form)
        .body_cap(520.0)
        .message(format!("Runs on {place}."))
        .foot_leading(help_button(&theme, view.clone()))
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

/// The round ? at the left of the foot: opens the page that explains what the sheet sets.
fn help_button(theme: &Theme, view: Entity<ContainersView>) -> AnyElement {
    div()
        .id("containers.new.help")
        .size(px(24.0))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(theme.color(&color::FILL))
        .border_1()
        .border_color(theme.color(&color::SEP))
        .cursor_pointer()
        .child(
            text_style(div(), TextStyle::BodyMedium)
                .text_color(theme.color(&color::TEXT))
                .child("?"),
        )
        .on_click(move |_: &ClickEvent, _, cx| {
            view.update(cx, |this, cx| {
                this.dispatch(super::page::nw(NewAction::HelpTapped), cx)
            })
        })
        .test_id("containers.new.help")
        .text("Help")
        .into_any_element()
}

fn remove_button(
    id: String,
    theme: &Theme,
    f: impl Fn(&mut ContainersView, &mut Window, &mut App) + 'static,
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
        .child(icon("circle-minus", 14.0, theme.color(&color::TEXT2)))
        .on_click(move |_: &ClickEvent, window, cx| {
            view.update(cx, |this, cx| {
                f(this, window, cx);
                cx.notify();
            });
        })
        .test_id(id)
        .into_any_element()
}
