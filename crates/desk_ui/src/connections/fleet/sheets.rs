// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The overlays of the fleet feature: "Run on N connections", the second question for a prod target, and the progress sheet.

use super::parts::send;
use crate::connections::view::ConnectionsView;
use castle_kit::forms::stepper::StepperRow;
use castle_kit::symbols::Weight;
use castle_kit::validation::{field_label, hint, problem};
use castle_kit::{
    badge::text_badge, checkbox, icon, status_dot, status_shape, test_id::TestIdExt as _,
    text_field, text_segmented, text_style, CheckState, Sheet, SheetButton, SheetRole, SheetWidth,
    StatusShape, TextSegment, ThemeExt as _, Tone,
};
use castle_tokens::{color, metrics, TextStyle};
use desk_state::binding;
use desk_state::compose::{ButtonRole as AlertRole, PresentationAction};
use desk_state::fleet::{
    list_words, ChooseAction, ChooseSheet, FleetAction, OpKind, ProgressAction, ProgressRow,
    RestartBy, TargetState, MAX_LIMIT,
};
use gpui::{div, prelude::*, px, AnyElement, Context, SharedString, Window};
use std::rc::Rc;

/// The overlay to show now and the kind it counts as for the sheet host (4, 5 and 6 follow the page's own 1, 2 and 3), if one is open.
pub(in crate::connections) fn overlay(
    this: &mut ConnectionsView,
    window: &mut Window,
    cx: &mut Context<ConnectionsView>,
) -> Option<(u8, AnyElement)> {
    if this.state.fleet.progress.is_presented() {
        Some((6, progress_sheet(this, cx)))
    } else if this.state.fleet.confirm.is_presented() {
        Some((5, confirm_alert(this, cx)))
    } else if this.state.fleet.choose.is_presented() {
        Some((4, choose_sheet(this, window, cx)))
    } else {
        None
    }
}

fn pick(
    me: &gpui::Entity<ConnectionsView>,
    action: FleetAction,
) -> impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static {
    send(me, action)
}

fn choose_sheet(
    this: &mut ConnectionsView,
    window: &mut Window,
    cx: &mut Context<ConnectionsView>,
) -> AnyElement {
    let theme = cx.theme();
    let me = cx.entity();
    let sheet = this
        .state
        .fleet
        .choose
        .as_ref()
        .cloned()
        .expect("the sheet is open");
    let names: Vec<String> = sheet.targets.iter().map(|t| t.name.clone()).collect();

    // What to run: one row per action, the chosen one with its options under it.
    let mut kinds = div()
        .rounded(px(metrics::RADIUS_CONTROL))
        .bg(theme.color(&color::CARD))
        .flex()
        .flex_col();
    let last = OpKind::ALL.len() - 1;
    for (i, kind) in OpKind::ALL.iter().enumerate() {
        let on = sheet.kind == *kind;
        let id = format!("connections.run.kind.{}", kind.id());
        let k = *kind;
        let meh = me.downgrade();
        kinds = kinds.child(
            div()
                .id(SharedString::from(id.clone()))
                .min_h(px(48.0))
                .px(px(metrics::S12))
                .py(px(metrics::S8))
                .flex()
                .items_center()
                .gap(px(metrics::S8))
                .cursor_pointer()
                .when(on, |d| d.bg(theme.color(&color::LIST_SELECTED)))
                .hover(|d| d.bg(theme.color(&color::ROW_HOVER)))
                .when(i < last, |d| {
                    d.border_b(px(metrics::size::HAIRLINE))
                        .border_color(theme.color(&color::SEP))
                })
                .on_click(move |_, _, cx| {
                    meh.update(cx, |this, cx| {
                        this.fleet_dispatch(
                            FleetAction::choose(ChooseAction::Binding(binding!(
                                ChooseSheet,
                                kind,
                                k
                            ))),
                            cx,
                        )
                    })
                    .ok();
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            text_style(div(), TextStyle::BodyMedium)
                                .text_color(theme.color(&color::TEXT))
                                .child(kind.title()),
                        )
                        .child(
                            text_style(div(), TextStyle::Caption)
                                .text_color(theme.color(&color::TEXT3))
                                .child(kind.about()),
                        ),
                )
                .when(on, |d| {
                    // The chosen row's check, as the target switcher's (`ShellView.swift:494`: caption 11 semibold, accent).
                    d.child(
                        icon("check", 14.0, theme.color(&color::ACCENT))
                            .point(11.0)
                            .weight(Weight::Semibold),
                    )
                })
                .test_id(id)
                .text(kind.title()),
        );
    }

    // The options of the chosen action.
    let mut options: Vec<AnyElement> = vec![];
    match sheet.kind {
        OpKind::PruneImages => {
            let meh = me.downgrade();
            let now = sheet.prune_all;
            let toggle: castle_kit::interaction::Toggle = Rc::new(move |value, _, cx| {
                meh.update(cx, |this, cx| {
                    this.fleet_dispatch(
                        FleetAction::choose(ChooseAction::Binding(binding!(
                            ChooseSheet,
                            prune_all,
                            value
                        ))),
                        cx,
                    )
                })
                .ok();
            });
            options.push(
                checkbox(
                    "connections-run-prune-all",
                    "Also remove images no container uses",
                    now,
                    CheckState::default(),
                    &theme,
                    window,
                    cx,
                    toggle,
                )
                .test_id("connections.run.prune-all")
                .into_any_element(),
            );
        }
        OpKind::PullImage => {
            options.push(field_label("Image", &theme).into_any_element());
            options.push(
                div()
                    .child(
                        text_field(&this.fleet.reference)
                            .error(sheet.problem().is_some())
                            .test_id("connections.run.reference")
                            .build(window, cx),
                    )
                    .into_any_element(),
            );
            if let Some(p) = sheet.problem() {
                options.push(problem(p, &theme).into_any_element());
            }
        }
        OpKind::RestartContainers => {
            let segments = [
                TextSegment::new("By name").test_id("connections.run.by-name"),
                TextSegment::new("By label").test_id("connections.run.by-label"),
            ];
            let chosen = usize::from(sheet.restart_by == RestartBy::Label);
            let meh = me.downgrade();
            options.push(
                text_segmented(
                    "connections-run-restart-by",
                    &segments,
                    chosen,
                    false,
                    &theme,
                    window,
                    cx,
                    Rc::new(move |i, _, cx| {
                        let by = if i == 0 {
                            RestartBy::Names
                        } else {
                            RestartBy::Label
                        };
                        meh.update(cx, |this, cx| {
                            this.fleet_dispatch(
                                FleetAction::choose(ChooseAction::Binding(binding!(
                                    ChooseSheet,
                                    restart_by,
                                    by
                                ))),
                                cx,
                            )
                        })
                        .ok();
                    }),
                )
                .into_any_element(),
            );
            let (editor, id, help) = match sheet.restart_by {
                RestartBy::Names => (
                    &this.fleet.names,
                    "connections.run.names",
                    "Container names, separated by commas",
                ),
                RestartBy::Label => (
                    &this.fleet.label,
                    "connections.run.label",
                    "A label key, or key=value",
                ),
            };
            options.push(
                div()
                    .child(text_field(editor).test_id(id).build(window, cx))
                    .into_any_element(),
            );
            options.push(hint(help, &theme).into_any_element());
        }
        OpKind::CheckConnections => {}
    }

    // How many run together.
    let meh = me.downgrade();
    let stepper = StepperRow::new(
        "connections-run-limit",
        "At a time",
        sheet.limit as i64,
        1..=MAX_LIMIT as i64,
    )
    .on_change(move |value, _, cx| {
        let value = value as usize;
        meh.update(cx, |this, cx| {
            this.fleet_dispatch(
                FleetAction::choose(ChooseAction::Binding(binding!(ChooseSheet, limit, value))),
                cx,
            )
        })
        .ok();
    })
    .control(window, cx);
    let limit_row = div()
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .flex()
                .flex_col()
                .child(
                    text_style(div(), TextStyle::Body)
                        .text_color(theme.color(&color::TEXT))
                        .child("Run at most this many at a time"),
                )
                .child(
                    text_style(div(), TextStyle::Caption)
                        .text_color(theme.color(&color::TEXT3))
                        .child("The rest wait their turn."),
                ),
        )
        .child(stepper);

    let ok = sheet.op().is_some();
    Sheet::new("connections-run-sheet", sheet.run_title(), SheetWidth::Form)
        .message(list_words(&names))
        .buttons(vec![
            SheetButton::new(
                "Cancel",
                SheetRole::Cancel,
                pick(&me, FleetAction::Choose(PresentationAction::Dismiss)),
            )
            .test_id("connections.run.cancel"),
            SheetButton::new(
                "Run",
                SheetRole::Action,
                pick(&me, FleetAction::choose(ChooseAction::RunTapped)),
            )
            .default_button(true)
            .enabled(ok)
            .test_id("connections.run.run"),
        ])
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(metrics::S12))
                .child(kinds)
                .children(options)
                .child(limit_row)
                .into_any_element(),
        )
        .into_any_element()
}

/// The second question of a run that touches a prod-tagged connection.
fn confirm_alert(this: &mut ConnectionsView, cx: &mut Context<ConnectionsView>) -> AnyElement {
    let me = cx.entity();
    let alert = this
        .state
        .fleet
        .confirm
        .as_ref()
        .cloned()
        .expect("the alert is open");
    let buttons = alert
        .buttons
        .iter()
        .map(|b| {
            let (role, id) = match b.role {
                AlertRole::Destructive => (SheetRole::Danger, "connections.run.confirm"),
                AlertRole::Cancel => (SheetRole::Cancel, "connections.run.confirm-cancel"),
                AlertRole::Default => (SheetRole::Action, "connections.run.confirm-default"),
            };
            let action = match &b.action {
                Some(a) => FleetAction::Confirm(PresentationAction::Presented(a.clone())),
                None => FleetAction::Confirm(PresentationAction::Dismiss),
            };
            SheetButton::new(b.label.clone(), role, send(&me, action)).test_id(id)
        })
        .collect::<Vec<_>>();
    let mut sheet = Sheet::new(
        "connections-run-confirm",
        alert.title.clone(),
        SheetWidth::Alert,
    );
    if let Some(m) = alert.message.clone() {
        sheet = sheet.message(m);
    }
    sheet.buttons(buttons).into_any_element()
}

/// One row of the progress sheet: the mark, the name, and what it is doing or what it did.
fn progress_row(row: &ProgressRow, last: bool, cx: &mut Context<ConnectionsView>) -> AnyElement {
    let theme = cx.theme();
    let (mark, detail, ink): (AnyElement, String, &color::ColorToken) = match &row.state {
        TargetState::Waiting => (
            div()
                .size(px(14.0))
                .flex_none()
                .rounded_full()
                .border(px(1.5))
                .border_color(theme.color(&color::TEXT3))
                .into_any_element(),
            "Waiting".to_string(),
            &color::TEXT3,
        ),
        TargetState::Running(line) => (
            status_shape(
                StatusShape::Arc,
                16.0,
                false,
                castle_kit::motion(cx).speed,
                SharedString::from(format!("connections-run-spin-{}", row.name)),
                &theme,
            ),
            line.clone().unwrap_or_else(|| "Running".to_string()),
            &color::TEXT2,
        ),
        TargetState::Done(text) => (
            // The marks of Swift's `StepMark` (`StepProgressView.swift:102-104`): system 15 regular, green or red.
            icon("circle-check-fill", 16.0, theme.color(&color::GREEN))
                .point(15.0)
                .weight(Weight::Regular)
                .into_any_element(),
            text.clone(),
            &color::TEXT2,
        ),
        TargetState::Failed(e) => (
            icon("circle-x", 16.0, theme.color(&color::RED))
                .point(15.0)
                .weight(Weight::Regular)
                .into_any_element(),
            e.message.clone(),
            &color::RED_INK,
        ),
        TargetState::Skipped(text) => (
            // No Swift step is "skipped": the circle family of the marks, `minus.circle` (`MachineSheetView.swift:194`).
            icon("minus:minus.circle", 16.0, theme.color(&color::TEXT3))
                .point(15.0)
                .weight(Weight::Regular)
                .into_any_element(),
            text.clone(),
            &color::TEXT3,
        ),
        TargetState::Cancelled => (
            // No Swift step is "cancelled": the same circle family.
            icon("circle-stop", 16.0, theme.color(&color::TEXT3))
                .point(15.0)
                .weight(Weight::Regular)
                .into_any_element(),
            "Cancelled".to_string(),
            &color::TEXT3,
        ),
    };
    let word = match &row.state {
        TargetState::Waiting => "waiting",
        TargetState::Running(_) => "running",
        TargetState::Done(_) => "done",
        TargetState::Failed(_) => "failed",
        TargetState::Skipped(_) => "skipped",
        TargetState::Cancelled => "cancelled",
    };
    div()
        .min_h(px(40.0))
        .px(px(metrics::S12))
        .py(px(metrics::S8))
        .flex()
        .items_center()
        .gap(px(metrics::S8))
        .when(!last, |d| {
            d.border_b(px(metrics::size::HAIRLINE))
                .border_color(theme.color(&color::SEP))
        })
        .child(div().w(px(16.0)).flex_none().child(mark))
        .child(
            text_style(div(), TextStyle::BodyMedium)
                .flex_none()
                .text_color(theme.color(if row.state == TargetState::Waiting {
                    &color::TEXT3
                } else {
                    &color::TEXT
                }))
                .child(row.name.clone()),
        )
        .when(row.prod, |d| {
            d.child(text_badge("prod", Tone::Red, false, &theme))
        })
        .child(
            text_style(div(), TextStyle::Caption)
                .flex_1()
                .min_w_0()
                .truncate()
                .text_color(theme.color(ink))
                .child(detail.clone()),
        )
        .test_id(format!("connections.run.row.{}.{word}", row.name))
        .text(format!("{}: {detail}", row.name))
        .into_any_element()
}

fn progress_sheet(this: &mut ConnectionsView, cx: &mut Context<ConnectionsView>) -> AnyElement {
    let theme = cx.theme();
    let me = cx.entity();
    let p = this
        .state
        .fleet
        .progress
        .as_ref()
        .cloned()
        .expect("the sheet is open");
    let mut list = div()
        .rounded(px(metrics::RADIUS_CONTROL))
        .bg(theme.color(&color::CARD))
        .flex()
        .flex_col();
    let n = p.rows.len();
    for (i, row) in p.rows.iter().enumerate() {
        list = list.child(progress_row(row, i + 1 == n, cx));
    }
    let summary = p.summary();
    let tone = if !p.finished {
        Tone::Accent
    } else if p.cancelled {
        Tone::Orange
    } else if p.failed() > 0 {
        Tone::Red
    } else {
        Tone::Green
    };
    let line = div()
        .flex()
        .items_start()
        .gap(px(metrics::S8))
        .child(
            div()
                .pt(px(4.0))
                .child(status_dot(tone, metrics::size::DOT, &theme)),
        )
        .child(
            text_style(div(), TextStyle::Body)
                .flex_1()
                .min_w_0()
                .text_color(theme.color(&color::TEXT))
                .child(summary.clone())
                .test_id("connections.run.summary")
                .text(summary),
        );
    // The sheet opens from a finished run's Details: Done closes it (the run's Cancel is on its row).
    let button = SheetButton::new(
        "Done",
        SheetRole::Action,
        send(&me, FleetAction::progress(ProgressAction::DoneTapped)),
    )
    .default_button(true)
    .answers_escape(true)
    .test_id("connections.run.done");
    Sheet::new(
        "connections-progress-sheet",
        p.title.clone(),
        SheetWidth::Read,
    )
    .buttons(vec![button])
    .child(
        div()
            .flex()
            .flex_col()
            .gap(px(metrics::S12))
            .child(list)
            .child(line)
            .into_any_element(),
    )
    .into_any_element()
}
