// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Migrate sheet (see the module). One view for the choices and for the read-only steps and result of a copy.

use crate::runtime::EffectRunner;
use castle_kit::{
    forms::{FormCard, Picker, SheetRow, StepList, StepRow, StepStatus, ToggleRow},
    icon,
    sheet::{Sheet, SheetButton, SheetRole, SheetWidth},
    sheet_host::sheet_host,
    symbols::Weight,
    test_id::TestIdExt as _,
    text_style, ThemeExt as _,
};
use castle_tokens::{color, metrics, TextStyle};
use desk_model::{DeskClients, MigrationKind, TargetId};
use desk_state::migrate::{
    reduce, words, MigrateAction, MigrateDelegate, MigrateState, MigrationRun, Phase, StepState,
};
use desk_state::{JobId, JobKind, Jobs, JobsAction};
use gpui::{
    div, prelude::*, px, AnyElement, App, ClickEvent, Context, FontWeight, Render, SharedString,
    Window,
};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Closed,
    /// The choices (a fresh `MigrateState`).
    Choose,
    /// A copy's steps and result, read from the job.
    Details(JobId),
}

pub struct MigrateView {
    state: MigrateState,
    runner: EffectRunner<MigrateAction>,
    mode: Mode,
    jobs: Jobs,
    target: Option<TargetId>,
    host_name: String,
    /// The failed items whose Details are open (by their number in the list).
    shown: BTreeSet<usize>,
}

impl MigrateView {
    pub fn new(clients: DeskClients, jobs: Jobs) -> Self {
        Self {
            state: MigrateState::default(),
            runner: EffectRunner::new(clients),
            mode: Mode::Closed,
            jobs,
            target: None,
            host_name: String::new(),
            shown: BTreeSet::new(),
        }
    }

    pub fn is_open(&self) -> bool {
        self.mode != Mode::Closed
    }

    /// File > Migrate from Docker Desktop…: the choices, from the start (Docker Desktop is looked for again).
    pub fn open(&mut self, target: Option<TargetId>, host_name: String, cx: &mut Context<Self>) {
        self.open_from(target, host_name, None, cx);
    }

    /// The same, starting on `source` ("OrbStack") when it is found (ia-S68).
    pub fn open_from(
        &mut self,
        target: Option<TargetId>,
        host_name: String,
        source: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if self.mode == Mode::Choose {
            return;
        }
        self.target = target;
        self.host_name = host_name;
        self.state = MigrateState::preferring(source);
        self.shown.clear();
        self.mode = Mode::Choose;
        self.dispatch(MigrateAction::OnAppear, cx);
    }

    /// The row's Details: the steps and the result of that copy.
    pub fn open_details(&mut self, id: JobId, open_failures: bool, cx: &mut Context<Self>) {
        self.mode = Mode::Details(id);
        self.shown.clear();
        if open_failures {
            self.shown = (1..=8).collect();
        }
        cx.notify();
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        if self.mode == Mode::Choose {
            self.runner.cancel_all();
        }
        self.mode = Mode::Closed;
        cx.notify();
    }

    /// The sheet's state, for tests and the Shell's named states.
    pub fn state(&self) -> &MigrateState {
        &self.state
    }

    pub fn dispatch(&mut self, action: MigrateAction, cx: &mut Context<Self>) {
        if let MigrateAction::Delegate(d) = &action {
            match d {
                MigrateDelegate::Close => self.close(cx),
                MigrateDelegate::Started(request) => {
                    self.jobs.send(JobsAction::Start {
                        kind: JobKind::Migrate {
                            request: Box::new(request.clone()),
                        },
                        target: self
                            .target
                            .clone()
                            .unwrap_or_else(|| TargetId("local".into())),
                        host_name: self.host_name.clone(),
                    });
                    self.close(cx);
                }
            }
            return;
        }
        let effect = reduce(&mut self.state, action);
        self.runner
            .run_effect(effect, cx, |this, action, cx| this.dispatch(action, cx));
        cx.notify();
    }

    /// The run a Details sheet shows, and whether its job is still going.
    fn run_of(&self, id: JobId) -> Option<(MigrationRun, bool)> {
        let state = self.jobs.state();
        let job = state.job(id)?;
        Some((job.migration.clone()?, job.is_running()))
    }
}

impl Render for MigrateView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let me = cx.entity();
        let current = (self.mode != Mode::Closed).then_some(self.mode);
        let this: &Self = self;
        let overlay = sheet_host(
            "migrate-sheets",
            current,
            &theme,
            window,
            cx,
            |mode, window, cx| match mode {
                Mode::Details(id) => this.details_sheet(*id, &me, window, cx),
                _ => this.choose_sheet(&me, window, cx),
            },
        );
        match overlay {
            // The host fills the window: the sheet is centred on it and the scrim eats the clicks.
            Some(overlay) => div().absolute().top_0().left_0().size_full().child(overlay),
            None => div().absolute().size_0(),
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Pieces

fn click(
    me: &gpui::Entity<MigrateView>,
    action: MigrateAction,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let me = me.clone();
    move |_, _, app| {
        let a = action.clone();
        me.update(app, |v, cx| v.dispatch(a, cx));
    }
}

fn busy(text: &str, id: &str, cx: &App) -> AnyElement {
    let theme = cx.theme();
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(metrics::S8))
        .min_h(px(80.0))
        .child(icon("loader", 16.0, theme.color(&color::ACCENT)))
        .child(
            text_style(div(), TextStyle::Body)
                .text_color(theme.color(&color::TEXT2))
                .child(text.to_string()),
        )
        .test_id(id.to_string())
        .text(text.to_string())
        .into_any_element()
}

/// A box with a title and a line (Swift `NoticeBox`): grey when nothing is wrong, orange when the person has to do something.
fn notice(title: &str, line: &str, id: &str, warn: bool, cx: &App) -> AnyElement {
    let theme = cx.theme();
    div()
        .flex()
        .flex_row()
        .items_start()
        .gap(px(metrics::S8))
        .px(px(12.0))
        .py(px(10.0))
        .rounded(px(metrics::RADIUS_CONTROL))
        .bg(theme.color(&color::HOVER))
        .children(warn.then(|| {
            // Swift's orange `NoticeBox` carries text only (no symbol): the Lucide mark stays.
            div()
                .pt(px(2.0))
                .child(icon("triangle-alert-fill", 14.0, theme.color(&color::ORANGE)).lucide())
        }))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(metrics::S4))
                .child(
                    text_style(div(), TextStyle::BodyMedium)
                        .text_color(theme.color(&color::TEXT))
                        .child(title.to_string()),
                )
                .child(
                    text_style(div(), TextStyle::Body)
                        .text_color(theme.color(&color::TEXT2))
                        .child(line.to_string()),
                ),
        )
        .test_id(id.to_string())
        .text(format!("{title} {line}"))
        .into_any_element()
}

fn caption(text: String, id: &str, cx: &App) -> AnyElement {
    let theme = cx.theme();
    text_style(div(), TextStyle::Caption)
        .text_color(theme.color(&color::TEXT2))
        .child(text.clone())
        .test_id(id.to_string())
        .text(text)
        .into_any_element()
}

fn step_rows(run: &MigrationRun) -> Vec<StepRow> {
    run.steps()
        .into_iter()
        .map(|s| {
            StepRow::new(
                s.title,
                match s.state {
                    StepState::Waiting => StepStatus::Waiting,
                    StepState::Running => StepStatus::Running,
                    StepState::Done => StepStatus::Done,
                    StepState::Failed => StepStatus::Failed,
                },
            )
        })
        .collect()
}

impl MigrateView {
    /// The sheet, titled with its source ("Migrate from OrbStack", ia-S68).
    fn sheet(&self, source: &str) -> Sheet {
        Sheet::new("migrate-sheet", words::title(source), SheetWidth::Read)
            .message(words::message(source))
    }

    // The choices ----------------------------------------------------------------------------------------------------------------

    fn choose_sheet(
        &self,
        me: &gpui::Entity<Self>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let s = &self.state;
        let source = s.source_name().to_string();
        let body: AnyElement = match &s.phase {
            Phase::Finding => busy(words::FINDING, "migrate-finding", cx),
            Phase::Reading => busy(&words::reading(&source), "migrate-reading", cx),
            Phase::NotInstalled => notice(
                words::NOT_INSTALLED_TITLE,
                words::NOT_INSTALLED_LINE,
                "migrate-not-installed",
                false,
                cx,
            ),
            Phase::NotRunning => notice(
                words::NOT_RUNNING_TITLE,
                words::NOT_RUNNING_LINE,
                "migrate-not-running",
                true,
                cx,
            ),
            Phase::NoMachine => notice(
                words::NO_MACHINE_TITLE,
                words::NO_MACHINE_LINE,
                "migrate-no-machine",
                true,
                cx,
            ),
            Phase::ReadFailed(message) => notice(
                &words::read_failed_title(&source),
                message,
                "migrate-read-failed",
                true,
                cx,
            ),
            Phase::Ready if s.nothing_to_copy() => notice(
                &words::nothing_title(&source),
                words::NOTHING_LINE,
                "migrate-nothing",
                false,
                cx,
            ),
            Phase::Ready => self.choices(me, window, cx),
        };
        let go = |a: MigrateAction| click(me, a);
        let buttons = match &s.phase {
            Phase::NotInstalled | Phase::NotRunning | Phase::NoMachine | Phase::ReadFailed(_) => {
                vec![
                    SheetButton::new(
                        words::CANCEL,
                        SheetRole::Cancel,
                        go(MigrateAction::CancelTapped),
                    )
                    .test_id("migrate-cancel"),
                    SheetButton::new(
                        words::CHECK_AGAIN,
                        SheetRole::Action,
                        go(MigrateAction::CheckAgainTapped),
                    )
                    .default_button(true)
                    .test_id("migrate-check-again"),
                ]
            }
            _ => vec![
                SheetButton::new(
                    words::CANCEL,
                    SheetRole::Cancel,
                    go(MigrateAction::CancelTapped),
                )
                .test_id("migrate-cancel"),
                SheetButton::new(
                    words::COPY,
                    SheetRole::Action,
                    go(MigrateAction::CopyTapped),
                )
                .default_button(true)
                .enabled(s.can_copy())
                .test_id("migrate-copy"),
            ],
        };
        // Two sources (Docker Desktop and OrbStack): the choice heads the sheet whatever it shows (ia-S68).
        let body = match self.source_picker(me, window, cx) {
            Some(picker) => div()
                .flex()
                .flex_col()
                .gap(px(metrics::S8))
                .child(picker)
                .child(body)
                .into_any_element(),
            None => body,
        };
        self.sheet(&source)
            .child(body)
            .buttons(buttons)
            .foot_leading(help_button(cx))
            .into_any_element()
    }

    /// "Copy from" Docker Desktop or OrbStack, when both are found (`migrate-source`).
    fn source_picker(
        &self,
        me: &gpui::Entity<Self>,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        let names = self.state.source_choices();
        if names.is_empty() {
            return None;
        }
        let current = self.state.source_name().to_string();
        let at = names.iter().position(|n| *n == current).unwrap_or(0);
        let pick = {
            let me = me.clone();
            let names = names.clone();
            move |i: usize, _: &mut Window, app: &mut App| {
                if let Some(name) = names.get(i).cloned() {
                    me.update(app, |v, cx| {
                        v.dispatch(MigrateAction::SourceSelected(name), cx)
                    });
                }
            }
        };
        Some(
            FormCard::new()
                .child(
                    Picker::new("migrate-source", words::COPY_FROM, names, at)
                        .divider(false)
                        .on_change(pick)
                        .build(window, cx),
                )
                .into_any_element(),
        )
    }

    fn choices(&self, me: &gpui::Entity<Self>, window: &mut Window, cx: &mut App) -> AnyElement {
        let s = &self.state;
        let machine = s.machine.clone().unwrap_or_else(|| "default".into());
        let plan = s.plan();
        let at = s.machines.iter().position(|m| *m == machine).unwrap_or(0);
        let names = s.machines.clone();
        let pick = {
            let me = me.clone();
            let names = names.clone();
            move |i: usize, _: &mut Window, app: &mut App| {
                if let Some(name) = names.get(i).cloned() {
                    me.update(app, |v, cx| {
                        v.dispatch(MigrateAction::MachineSelected(name), cx)
                    });
                }
            }
        };
        let mut card = FormCard::new().child(
            Picker::new("migrate-machine", words::COPY_INTO, names, at)
                .divider(false)
                .on_change(pick)
                .build(window, cx),
        );
        for kind in MigrationKind::ALL {
            let own = s.plan_of(kind);
            let id = format!("migrate-kind-{}", kind.id());
            let on = s.kinds.contains(&kind);
            let toggle = {
                let me = me.clone();
                ToggleRow::new(id.clone(), words::kind_title(kind), on)
                    .on_change(move |_, _, app| {
                        me.update(app, |v, cx| {
                            v.dispatch(MigrateAction::KindToggled(kind), cx)
                        })
                    })
                    .control(window, cx)
            };
            // The switch answers to `migrate-kind-<kind>` (its text says which way it is turned).
            let toggle =
                div()
                    .child(toggle)
                    .test_id(id.clone())
                    .text(if on { "on" } else { "off" });
            card = card.child(
                SheetRow::new(words::kind_title(kind))
                    .help(words::kind_line(kind, &own, own.skipped.len(), &machine))
                    .switch_height()
                    .control(toggle)
                    .build(cx),
            );
        }
        let theme = cx.theme();
        let mut body = div().flex().flex_col().gap(px(metrics::S8)).child(card);
        if !plan.skipped.is_empty() {
            let names: Vec<String> = plan.skipped.iter().map(|i| i.name()).collect();
            body = body.child(caption(
                words::skipped(&names, &machine),
                "migrate-skipped",
                cx,
            ));
        }
        if !plan.warnings.is_empty() {
            body = body.child(
                div()
                    .flex()
                    .flex_row()
                    .items_start()
                    .gap(px(metrics::S8))
                    .px(px(12.0))
                    .py(px(10.0))
                    .rounded(px(metrics::RADIUS_CONTROL))
                    .bg(theme.color(&color::HOVER))
                    // Swift's orange `NoticeBox` of the warnings carries text only (no symbol): the Lucide mark stays.
                    .child(icon("triangle-alert-fill", 14.0, theme.color(&color::ORANGE)).lucide())
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(metrics::S4))
                            .children(plan.warnings.iter().map(|w| {
                                text_style(div(), TextStyle::Caption)
                                    .text_color(theme.color(&color::TEXT))
                                    .child(w.clone())
                            })),
                    )
                    .test_id("migrate-warnings")
                    .text(plan.warnings.join(" ")),
            );
        }
        // The copy does not fit on the machine (ia-S59): said before Copy, which stays off.
        if let Some(short) = self.state.disk_short() {
            body = body.child(notice(
                "Not enough disk room",
                &short,
                "migrate-disk",
                true,
                cx,
            ));
        } else if let Some(tight) = self.state.disk_tight() {
            // It may fit, as images share layers: said, and Copy stays on.
            body = body.child(notice(
                "Disk room may be tight",
                &tight,
                "migrate-disk-tight",
                false,
                cx,
            ));
        }
        body = body.child(caption(
            words::untouched(s.source_name()),
            "migrate-untouched",
            cx,
        ));
        body.into_any_element()
    }

    // A copy -----------------------------------------------------------------------------------------------------------------------

    fn details_sheet(
        &self,
        id: JobId,
        me: &gpui::Entity<Self>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let Some((run, running)) = self.run_of(id) else {
            // The row was dismissed under the sheet: it has nothing left to show.
            return self
                .sheet(self.state.source_name())
                .buttons(vec![SheetButton::new(
                    words::DONE,
                    SheetRole::Action,
                    close(me),
                )
                .default_button(true)
                .test_id("migrate-done")])
                .into_any_element();
        };
        let theme = cx.theme();
        let finished = run.is_finished() && !running;
        let mut body = div().flex().flex_col().gap(px(metrics::S8));
        if !finished {
            body = body
                .child(
                    text_style(div(), TextStyle::BodyMedium)
                        .text_color(theme.color(&color::TEXT))
                        .child(words::copying_title(&run.machine))
                        .test_id("migrate-progress-title")
                        .text(words::copying_title(&run.machine)),
                )
                .child({
                    let mut list = StepList::new("migrate", step_rows(&run))
                        .total(words::total(run.index, run.items.len()));
                    if let Some(f) = run.item_fraction() {
                        list = list.fraction(f as f32);
                    }
                    list.build(window, cx)
                });
            if run.is_finished() {
                body = body.child(caption(words::CHECKING.to_string(), "migrate-checking", cx));
            } else if let Some(item) = run.current() {
                body = body.child(
                    text_style(div(), TextStyle::Caption)
                        .font_family("monospace")
                        .truncate()
                        .text_color(theme.color(&color::TEXT2))
                        .child(item.name())
                        .test_id("migrate-current")
                        .text(item.name()),
                );
            }
        } else {
            let failures = run.failures();
            let not_copied = run.not_copied();
            let clean = failures.is_empty() && not_copied.is_empty();
            let title = words::result_title(&run.machine, failures.len(), !not_copied.is_empty());
            body = body
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(metrics::S8))
                        // Swift `MigrateSheet`: a bare `Image(systemName:)` (body 13, regular).
                        .child(if clean {
                            icon("circle-check-fill", 16.0, theme.color(&color::GREEN))
                                .point(13.0)
                                .weight(Weight::Regular)
                        } else {
                            icon("triangle-alert-fill", 16.0, theme.color(&color::ORANGE))
                                .point(13.0)
                                .weight(Weight::Regular)
                        })
                        .child(
                            text_style(div(), TextStyle::BodyMedium)
                                .text_color(theme.color(&color::TEXT))
                                .child(title.clone())
                                .test_id("migrate-result-title")
                                .text(title),
                        ),
                )
                .child(StepList::new("migrate", step_rows(&run)).build(window, cx))
                .child({
                    let line = words::result_line(run.copied_count(), run.items.len());
                    text_style(div(), TextStyle::Body)
                        .text_color(theme.color(&color::TEXT2))
                        .child(line.clone())
                        .test_id("migrate-result-line")
                        .text(line)
                });
            if !failures.is_empty() {
                body = body.child(self.failures_box(&failures, me, cx));
            }
            if !not_copied.is_empty() {
                body = body.child(caption(
                    words::not_copied(&not_copied),
                    "migrate-not-copied",
                    cx,
                ));
            }
            if !run.skipped.is_empty() {
                let names: Vec<String> = run.skipped.iter().map(|i| i.name()).collect();
                body = body.child(caption(
                    words::skipped(&names, &run.machine),
                    "migrate-skipped",
                    cx,
                ));
            }
            // What the machine was found to have after the copy, and how to go back (ia-S60).
            if let Some(line) = &run.checked {
                body = body.child(caption(line.clone(), "migrate-checked", cx));
            }
            body = body.child(caption(
                words::go_back(&run.source, &run.context),
                "migrate-go-back",
                cx,
            ));
        }
        let buttons = if finished {
            let mut b = vec![];
            if run.can_retry() {
                b.push(
                    SheetButton::new(words::TRY_AGAIN, SheetRole::Cancel, {
                        let me = me.clone();
                        move |_: &ClickEvent, _: &mut Window, app: &mut App| {
                            me.update(app, |v, cx| {
                                v.jobs.send(JobsAction::Retry(id));
                                v.close(cx);
                            })
                        }
                    })
                    .test_id("migrate-try-again"),
                );
            }
            b.push(
                SheetButton::new(words::DONE, SheetRole::Action, close(me))
                    .default_button(true)
                    .test_id("migrate-done"),
            );
            b
        } else {
            vec![
                SheetButton::new(
                    if run.cancel_requested {
                        words::STOPPING
                    } else {
                        words::CANCEL
                    },
                    SheetRole::Cancel,
                    {
                        let me = me.clone();
                        move |_: &ClickEvent, _: &mut Window, app: &mut App| {
                            me.update(app, |v, cx| {
                                v.jobs.send(JobsAction::Cancel(id));
                                cx.notify();
                            })
                        }
                    },
                )
                .enabled(!run.cancel_requested)
                .test_id("migrate-cancel"),
                // The sheet can go while the copy goes on: the row stays.
                SheetButton::new("Hide", SheetRole::Action, close(me))
                    .default_button(true)
                    .test_id("migrate-hide"),
            ]
        };
        self.sheet(&run.source)
            .child(body.into_any_element())
            .buttons(buttons)
            .into_any_element()
    }

    fn failures_box(
        &self,
        failures: &[words::Failure],
        me: &gpui::Entity<Self>,
        cx: &mut App,
    ) -> AnyElement {
        let theme = cx.theme();
        let mut col = div()
            .flex()
            .flex_col()
            .gap(px(metrics::S8))
            .flex_1()
            .min_w_0();
        for (i, f) in failures.iter().enumerate() {
            let n = i + 1;
            let open = self.shown.contains(&n);
            let toggle = {
                let me = me.clone();
                text_style(div(), TextStyle::Caption)
                    .id(SharedString::from(format!(
                        "migrate-failed-{n}-details-toggle"
                    )))
                    .cursor_pointer()
                    .text_color(theme.color(&color::LINK))
                    .child(if open {
                        words::HIDE_DETAILS
                    } else {
                        words::DETAILS
                    })
                    .on_click(move |_: &ClickEvent, _, app| {
                        me.update(app, |v, cx| {
                            if !v.shown.remove(&n) {
                                v.shown.insert(n);
                            }
                            cx.notify();
                        })
                    })
                    .test_id(format!("migrate-failed-{n}-details-toggle"))
                    .text(if open {
                        words::HIDE_DETAILS
                    } else {
                        words::DETAILS
                    })
            };
            col = col.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        text_style(div(), TextStyle::Caption)
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme.color(&color::TEXT))
                            .child(f.line.clone())
                            .test_id(format!("migrate-failed-{n}"))
                            .text(f.line.clone()),
                    )
                    .child(
                        text_style(div(), TextStyle::Caption)
                            .text_color(theme.color(&color::TEXT2))
                            .child(f.what_to_do.clone())
                            .test_id(format!("migrate-failed-{n}-what-to-do"))
                            .text(f.what_to_do.clone()),
                    )
                    .child(div().flex().flex_row().child(toggle))
                    .children(open.then(|| {
                        text_style(div(), TextStyle::Caption)
                            .font_family("monospace")
                            .text_color(theme.color(&color::TEXT2))
                            .child(f.details.clone())
                            .test_id(format!("migrate-failed-{n}-details"))
                            .text(f.details.clone())
                    })),
            );
        }
        div()
            .flex()
            .flex_row()
            .px(px(12.0))
            .py(px(10.0))
            .rounded(px(metrics::RADIUS_CONTROL))
            .bg(theme.color(&color::HOVER))
            .child(col)
            .test_id("migrate-failed")
            .into_any_element()
    }
}

fn close(me: &gpui::Entity<MigrateView>) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let me = me.clone();
    move |_, _, app| me.update(app, |v, cx| v.close(cx))
}

/// The round ? at the left of the foot: Colima's page on moving from Docker Desktop.
fn help_button(cx: &App) -> AnyElement {
    let theme = cx.theme();
    div()
        .id("migrate-help")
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
        .on_click(|_: &ClickEvent, _, cx| crate::launch::open_link(cx, words::HELP_URL))
        .test_id("migrate-help")
        .text("Help")
        .into_any_element()
}
