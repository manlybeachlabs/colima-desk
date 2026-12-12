// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The small pieces of the fleet feature on the page: the selection bar over the list, the checkbox in front of a row, the summary that
//! takes the detail pane's place while rows are ticked, and the banners of favourites that went down or came back.

use super::A;
use crate::connections::view::ConnectionsView;
use crate::job_row::{job_rows_with, ExtraButton, JobRowAction, JobRowActions};
use castle_kit::{
    badge::text_badge, checkbox, sentence_banner, status_dot, test_id::TestIdExt as _, text_style,
    Button, ButtonRole, ButtonSize, CheckState, SentenceTone, ThemeExt as _, Tone,
};
use castle_tokens::{color, metrics, TextStyle};
use desk_model::TargetId;
use desk_state::fleet::{list_words, run_title, FleetAction};
use desk_state::JobId;
use gpui::{
    div, prelude::*, px, AnyElement, App, ClickEvent, Context, Entity, SharedString, Window,
};
use std::rc::Rc;

/// Sends a fleet action from a handler that has only the app.
pub(super) fn send(
    view: &Entity<ConnectionsView>,
    action: FleetAction,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let view = view.downgrade();
    move |_, _, cx| {
        let action = action.clone();
        view.update(cx, |this, cx| this.fleet_dispatch(action, cx))
            .ok();
    }
}

/// The checkbox in front of a row while the column shows; the whole row's content follows it.
pub(in crate::connections) fn with_check(
    me: &Entity<ConnectionsView>,
    id: TargetId,
    name: &str,
    on: bool,
    content: AnyElement,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let theme = cx.theme();
    let me = me.downgrade();
    // The element's id is the connection's unique id, not its name: two engines can have one name (R4-1).
    let id_for_element = id.clone();
    let toggle: castle_kit::interaction::Toggle = Rc::new(move |_, _, cx| {
        let id = id.clone();
        me.update(cx, |this, cx| this.fleet_dispatch(A::Toggled(id), cx))
            .ok();
    });
    let check = checkbox(
        SharedString::from(check_element_id(&id_for_element)),
        "",
        on,
        CheckState::default(),
        &theme,
        window,
        cx,
        toggle,
    )
    .test_id(format!("connections.check.{name}"));
    div()
        .flex()
        .items_center()
        .gap(px(metrics::S8))
        .min_w_0()
        // A press on the box is the box's, not the row's (the row would select itself alone).
        .child(
            div()
                .flex_none()
                .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(check),
        )
        .child(div().flex_1().min_w_0().child(content))
        .into_any_element()
}

/// "3 selected" with Select All, Select None and Done: over the list while the checkbox column shows.
pub(in crate::connections) fn selection_bar(
    this: &mut ConnectionsView,
    visible: Vec<TargetId>,
    window: &mut Window,
    cx: &mut Context<ConnectionsView>,
) -> Option<AnyElement> {
    if !this.state.fleet.selecting {
        return None;
    }
    let theme = cx.theme();
    let me = cx.entity();
    let text = this.state.fleet.selection_text();
    let small = |id: &'static str, label: &'static str, role: ButtonRole| {
        Button::new(id, role).size(ButtonSize::Small).label(label)
    };
    Some(
        div()
            .px(px(metrics::S16))
            .py(px(metrics::S8))
            .flex()
            .items_center()
            .gap(px(metrics::S8))
            .child(
                text_style(div(), TextStyle::BodyMedium)
                    .flex_1()
                    .text_color(theme.color(&color::TEXT))
                    .child(text.clone())
                    .test_id("connections.selection.count")
                    .text(text),
            )
            .child(
                small(
                    "connections-select-all",
                    "Select All",
                    ButtonRole::Secondary,
                )
                .on_click(send(&me, A::SelectAllPressed(visible)))
                .build(window, cx)
                .test_id("connections.selection.all"),
            )
            .child(
                small(
                    "connections-select-none",
                    "Select None",
                    ButtonRole::Secondary,
                )
                .on_click(send(&me, A::SelectNonePressed))
                .build(window, cx)
                .test_id("connections.selection.none"),
            )
            .child(
                Button::new("connections-select-remove", ButtonRole::Destructive)
                    .size(ButtonSize::Small)
                    .label("Remove…")
                    .disabled(this.state.fleet.selected.is_empty())
                    .on_click({
                        let me = me.downgrade();
                        move |_, _, cx| {
                            me.update(cx, |this, cx| {
                                this.dispatch(
                                    desk_state::connections::ConnectionsAction::RemoveManyPressed,
                                    cx,
                                )
                            })
                            .ok();
                        }
                    })
                    .build(window, cx)
                    .test_id("connections.selection.remove")
                    .enabled(!this.state.fleet.selected.is_empty()),
            )
            .child(
                small("connections-select-done", "Done", ButtonRole::Primary)
                    .on_click(send(&me, A::SelectDonePressed))
                    .build(window, cx)
                    .test_id("connections.selection.done"),
            )
            .into_any_element(),
    )
}

/// The detail pane while rows are ticked: what is selected, and the button that runs something on it.
pub(in crate::connections) fn selection_detail(
    this: &mut ConnectionsView,
    window: &mut Window,
    cx: &mut Context<ConnectionsView>,
) -> AnyElement {
    let theme = cx.theme();
    let me = cx.entity();
    let state = &this.state.fleet;
    let rows: Vec<_> = state
        .rows
        .iter()
        .filter(|r| state.is_selected(&r.connection.id()))
        .cloned()
        .collect();
    let n = rows.len();
    let title = if n == 0 {
        "Nothing selected".to_string()
    } else {
        format!("{n} connection{} selected", if n == 1 { "" } else { "s" })
    };
    let prod: Vec<String> = rows
        .iter()
        .filter(|r| r.connection.is_prod())
        .map(|r| r.connection.name.clone())
        .collect();
    let mut list = div()
        .rounded(px(metrics::RADIUS_CARD))
        .bg(theme.color(&color::CARD))
        .flex()
        .flex_col();
    let count = rows.len();
    for (i, r) in rows.iter().enumerate() {
        let tone = match r.reachability {
            desk_model::Reachability::Reachable { .. } => Tone::Green,
            desk_model::Reachability::Connecting => Tone::Orange,
            desk_model::Reachability::Unreachable { .. } => Tone::Red,
        };
        list = list.child(
            div()
                .h(px(40.0))
                .px(px(metrics::S16))
                .flex()
                .items_center()
                .gap(px(metrics::S8))
                .when(i + 1 < count, |d| {
                    d.border_b(px(metrics::size::HAIRLINE))
                        .border_color(theme.color(&color::SEP))
                })
                .child(
                    text_style(div(), TextStyle::Body)
                        .text_color(theme.color(&color::TEXT))
                        .child(r.connection.name.clone()),
                )
                .when(r.connection.is_prod(), |d| {
                    d.child(text_badge("prod", Tone::Red, false, &theme))
                })
                .child(div().flex_1())
                .child(status_dot(tone, metrics::size::DOT, &theme)),
        );
    }
    let button = Button::new("connections-run", ButtonRole::Primary)
        .glyph("play:play.fill")
        .label(run_title(n))
        .disabled(n == 0)
        .on_click(send(&me, A::RunOnPressed))
        .build(window, cx)
        .test_id("connections.selection.run")
        .enabled(n > 0);
    div()
        .flex_1()
        .min_w_0()
        .h_full()
        .flex()
        .flex_col()
        .gap(px(metrics::S12))
        .p(px(metrics::size::PAGE_MARGIN))
        .child(
            text_style(div(), TextStyle::CalloutSemibold)
                .text_color(theme.color(&color::TEXT))
                .child(title.clone())
                .test_id("connections.selection.title")
                .text(title),
        )
        .child(div().flex().child(button))
        .children((!prod.is_empty()).then(|| {
            let words = format!(
                "{} {} tagged prod. It asks again before anything runs.",
                list_words(&prod),
                if prod.len() == 1 { "is" } else { "are" }
            );
            text_style(div(), TextStyle::Caption)
                .text_color(theme.color(&color::TEXT2))
                .child(words.clone())
                .test_id("connections.selection.prod")
                .text(words)
        }))
        .child(list)
        .test_id("connections.selection")
        .into_any_element()
}

/// The banners of favourites that went down or came back, over the list and the detail.
pub(in crate::connections) fn banners(
    this: &mut ConnectionsView,
    window: &mut Window,
    cx: &mut Context<ConnectionsView>,
) -> Option<AnyElement> {
    if this.state.fleet.banners.is_empty() {
        return None;
    }
    let theme = cx.theme();
    let me = cx.entity();
    let mut col = div()
        .px(px(metrics::size::PAGE_MARGIN))
        .pt(px(metrics::S8))
        .flex()
        .flex_col()
        .gap(px(metrics::S8));
    for b in this.state.fleet.banners.clone() {
        let text = b.text();
        let tone = match b.note {
            desk_state::fleet::WatchNote::Down(_) => SentenceTone::Error,
            desk_state::fleet::WatchNote::Back => SentenceTone::Info,
        };
        let id = b.id.clone();
        let me = me.downgrade();
        col = col.child(
            sentence_banner(
                SharedString::from(watch_element_id(&b.id)),
                tone,
                text.clone(),
                Some((
                    "Dismiss".into(),
                    Box::new(move |_, _, cx| {
                        let id = id.clone();
                        me.update(cx, |this, cx| {
                            this.fleet_dispatch(A::BannerDismissed(id), cx)
                        })
                        .ok();
                    }),
                )),
                &theme,
                window,
                cx,
            )
            .test_id(format!("connections.watch.{}", b.name))
            .text(text),
        );
    }
    Some(col.into_any_element())
}

/// The runs of "Run on N connections", as rows above the table: a spinner, "Prune images on 3 connections", "2 of 3 done" and a thin
/// bar, with Cancel; when it ends, the summary with Details (the per-target sheet) and Dismiss, and Retry when something failed.
pub(in crate::connections) fn job_rows(
    this: &mut ConnectionsView,
    window: &mut Window,
    cx: &mut Context<ConnectionsView>,
) -> Option<AnyElement> {
    let rows = this.state.fleet.job_rows();
    if rows.is_empty() {
        return None;
    }
    let me = cx.entity();
    let act = |make: fn(JobId) -> FleetAction| -> JobRowAction {
        let me = me.downgrade();
        Rc::new(move |id, _: &mut Window, cx: &mut App| {
            me.update(cx, |this, cx| this.fleet_dispatch(make(id), cx))
                .ok();
        })
    };
    let actions = JobRowActions {
        retry: act(FleetAction::RetryTapped),
        // A run has nothing to edit (`can_edit` is false); Details is its own button below.
        edit: Rc::new(|_, _, _| {}),
        cancel: act(FleetAction::CancelTapped),
        dismiss: act(FleetAction::DismissTapped),
    };
    let extra = [ExtraButton {
        suffix: "details",
        label: "Details",
        act: act(FleetAction::DetailsTapped),
        while_running: false,
    }];
    let rows = job_rows_with("connections", &rows, &actions, &extra, window, cx)?;
    // The page's margin is 24; the rows bring 8 of their own.
    Some(
        div()
            .px(px(metrics::size::PAGE_MARGIN - metrics::S8))
            .child(rows)
            .into_any_element(),
    )
}

/// The element id of a row's checkbox: from the connection's unique id (R4-1: a list keyed by name misbehaves when two rows share one).
pub(in crate::connections) fn check_element_id(id: &TargetId) -> String {
    format!("connections-check-{}", id.as_str())
}

/// The element id of a connection's watch banner, likewise from its unique id.
pub(in crate::connections) fn watch_element_id(id: &impl std::fmt::Display) -> String {
    format!("connections-watch-{id}")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two engines called "Docker" (the system socket and a saved one) are two rows with two checkboxes.
    #[test]
    fn case_fr1_24_two_rows_with_one_name_have_two_element_ids() {
        let a = TargetId::new("docker/unix:///var/run/docker.sock");
        let b = TargetId::new("docker/unix:///Users/name/.kiri/run/docker.sock");
        assert_ne!(check_element_id(&a), check_element_id(&b));
    }
}
