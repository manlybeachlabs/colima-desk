// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The row a background job shows in a list (`desk_state::jobs`; `docs/rust-page-contract.md`, "Work that takes time"): one look for
//! every page, so a pull, a new container, a new volume and a new network read the same.
//!
//! Running: a loader, the name, the progress words under it ("Pulling nginx:latest · 12 of 40 MB") and a thin bar when the work knows how
//! far it is; Cancel where the work can be cancelled. Failed: a red triangle, the reason under the name, Retry and Edit… (Edit… only
//! when there is something to edit), and Dismiss. Done: a green check and what was made, for a few seconds.
//!
//! Test ids: `<prefix>.job.<id>` (its text is "name — words"), and `.cancel`, `.retry`, `.edit`, `.dismiss` after it.

use castle_kit::symbols::Weight;
use castle_kit::{
    icon, test_id::TestIdExt as _, text_style, Button, ButtonRole, ButtonSize, Theme, ThemeExt as _,
};
use castle_tokens::{color, metrics, TextStyle};
use desk_state::{Job, JobId, JobPhase};
use gpui::{div, prelude::*, px, AnyElement, App, ClickEvent, SharedString, Window};
use std::rc::Rc;

/// What one button of a row does, given the job.
pub type JobRowAction = Rc<dyn Fn(JobId, &mut Window, &mut App)>;

/// What the buttons of a row do; the page turns each into its own action.
#[derive(Clone)]
pub struct JobRowActions {
    pub retry: JobRowAction,
    pub edit: JobRowAction,
    pub cancel: JobRowAction,
    pub dismiss: JobRowAction,
}

/// A button a page adds to a finished row besides Retry, Edit… and Dismiss (the Connections fleet's Details): its test id suffix, its
/// label and what it does.
#[derive(Clone)]
pub struct ExtraButton {
    pub suffix: &'static str,
    pub label: &'static str,
    pub act: JobRowAction,
    /// Also on a row that is still running (a migration's Details, so the steps can be watched).
    pub while_running: bool,
}

/// The rows of one page, stacked above its list; `None` when there are none.
pub fn job_rows(
    prefix: &str,
    rows: &[Job],
    actions: &JobRowActions,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    job_rows_with(prefix, rows, actions, &[], window, cx)
}

/// [`job_rows`] with extra buttons on the rows that have ended.
pub fn job_rows_with(
    prefix: &str,
    rows: &[Job],
    actions: &JobRowActions,
    extra: &[ExtraButton],
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    if rows.is_empty() {
        return None;
    }
    Some(
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(metrics::S4))
            .px(px(metrics::S8))
            .pt(px(metrics::S8))
            .pb(px(metrics::S4))
            .children(
                rows.iter()
                    .map(|j| job_row_with(prefix, j, actions, extra, window, cx)),
            )
            .test_id(format!("{prefix}.jobs"))
            .into_any_element(),
    )
}

pub fn job_row(
    prefix: &str,
    job: &Job,
    actions: &JobRowActions,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    job_row_with(prefix, job, actions, &[], window, cx)
}

pub fn job_row_with(
    prefix: &str,
    job: &Job,
    actions: &JobRowActions,
    extra: &[ExtraButton],
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let theme = cx.theme();
    let id = job.id;
    let base = format!("{prefix}.job.{id}");
    // No Swift job row: the marks of `StepMark` (`StepProgressView.swift:102-104`, system 15 regular: `checkmark.circle.fill`,
    // `xmark.circle.fill`); a running job's mark is a spinner (Swift: `ProgressView`), so it stays Lucide.
    let (glyph, tint) = match &job.phase {
        JobPhase::Running => ("loader", color::ACCENT),
        JobPhase::Failed(_) => ("triangle-alert:xmark.circle.fill", color::RED_INK),
        JobPhase::Done(_) => ("circle-check:checkmark.circle.fill", color::GREEN_INK),
    };
    let running = matches!(job.phase, JobPhase::Running);
    let line_ink = match &job.phase {
        JobPhase::Failed(_) => theme.color(&color::RED_INK),
        _ => theme.color(&color::TEXT2),
    };
    let title = job.title();
    let line = job.line();
    let button = |suffix: &str,
                  label: &str,
                  role: ButtonRole,
                  act: &JobRowAction,
                  window: &mut Window,
                  cx: &mut App| {
        let act = act.clone();
        let bid = format!("{base}.{suffix}");
        Button::new(SharedString::from(bid.clone()), role)
            .size(ButtonSize::Small)
            .label(label.to_string())
            .on_click(move |_: &ClickEvent, window, cx| act(id, window, cx))
            .build(window, cx)
            .test_id(bid)
            .into_any_element()
    };
    let mut buttons: Vec<AnyElement> = vec![];
    if job.can_cancel() {
        buttons.push(button(
            "cancel",
            "Cancel",
            ButtonRole::Plain,
            &actions.cancel,
            window,
            cx,
        ));
    }
    if job.is_failed() {
        buttons.push(button(
            "retry",
            "Retry",
            ButtonRole::Secondary,
            &actions.retry,
            window,
            cx,
        ));
        if job.can_edit() {
            buttons.push(button(
                "edit",
                "Edit…",
                ButtonRole::Plain,
                &actions.edit,
                window,
                cx,
            ));
        }
    }
    if job.is_running() {
        for e in extra.iter().filter(|e| e.while_running) {
            buttons.push(button(
                e.suffix,
                e.label,
                ButtonRole::Plain,
                &e.act,
                window,
                cx,
            ));
        }
    }
    if !job.is_running() {
        for e in extra {
            buttons.push(button(
                e.suffix,
                e.label,
                // Next to Retry the extra button is the quiet one.
                if job.is_failed() {
                    ButtonRole::Plain
                } else {
                    ButtonRole::Secondary
                },
                &e.act,
                window,
                cx,
            ));
        }
        buttons.push(button(
            "dismiss",
            "Dismiss",
            ButtonRole::Plain,
            &actions.dismiss,
            window,
            cx,
        ));
    }
    let text = format!("{title} — {line}");
    // A failed row gives the reason the whole width (it wraps) and puts its buttons under it; the others keep their button beside.
    let stacked = job.is_failed();
    let body = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(3.0))
        .child(
            text_style(div(), TextStyle::BodyMedium)
                .truncate()
                .text_color(theme.color(&color::TEXT))
                .child(title),
        )
        .child({
            let l = text_style(div(), TextStyle::Caption)
                .text_color(line_ink)
                .child(line);
            if stacked {
                l
            } else {
                l.truncate()
            }
        })
        .children(
            (job.is_running())
                .then_some(job.fraction)
                .flatten()
                .map(|f| bar(f, &theme)),
        );
    let top = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .child({
            let mark = icon(glyph, 16.0, theme.color(&tint))
                .point(15.0)
                .weight(Weight::Regular);
            if running {
                mark.lucide()
            } else {
                mark
            }
        })
        .child(body)
        .when(!stacked, |d| d.children(std::mem::take(&mut buttons)));
    div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .px(px(12.0))
        .py(px(8.0))
        .min_h(px(52.0))
        .rounded(px(metrics::RADIUS_CONTROL))
        .bg(theme.color(&color::FILL))
        .child(top)
        .when(stacked, |d| {
            d.child(
                div()
                    .flex()
                    .flex_row()
                    .justify_end()
                    .gap(px(6.0))
                    .children(buttons),
            )
        })
        .test_id(base)
        .text(text)
        .into_any_element()
}

/// A thin progress bar (0..=1).
fn bar(fraction: f64, theme: &Theme) -> gpui::Div {
    let f = fraction.clamp(0.0, 1.0) as f32;
    div()
        .h(px(3.0))
        .w_full()
        .rounded_full()
        .bg(theme.color(&color::SEP_STRONG))
        .child(
            div()
                .h_full()
                .rounded_full()
                .bg(theme.color(&color::ACCENT))
                .w(gpui::relative(f.max(0.02))),
        )
}
