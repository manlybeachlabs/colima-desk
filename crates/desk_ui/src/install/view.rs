// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The install page: probe, plan, run, fail, retry, done. State and reducer are `desk_state::install`; this file only draws them and
//! sends actions. Pictures: the design's `o2-install-*` mocks.

use crate::runtime::EffectRunner;
use castle_kit::symbols::Weight;
use castle_kit::{
    icon, pill, test_id::TestIdExt as _, text_style, Button, ButtonRole, ButtonSize, Sheet,
    SheetButton, SheetRole, SheetWidth, ThemeExt as _, Tone,
};
use castle_tokens::{color, metrics, TextStyle};
use desk_model::{DeskClients, InstallPlanStep, Primary, StepRun};
use desk_state::install::{
    self as st, AlertAction, Copied, Delegate, InstallAction as A, InstallState, Stage, StepState,
};
use desk_state::{Deps, Navigator, PresentationAction};
use gpui::{
    div, prelude::*, px, AnyElement, App, ClickEvent, Context, Entity, EventEmitter, IntoElement,
    Render, Window,
};

/// What the view tells the page that holds it.
#[derive(Clone, Debug, PartialEq)]
pub enum InstallViewEvent {
    /// Every step is done and Colima is there.
    Installed,
    /// Create a Machine… was pressed.
    CreateMachine,
    /// The state moved on (a page shows the stage in its own subtitle).
    Changed,
}

pub struct InstallView {
    pub(crate) state: InstallState,
    runner: EffectRunner<A>,
    /// A picture: the state is made up and nothing the clients say changes it afterwards.
    frozen: bool,
    seed: Option<String>,
    scroll: gpui::ScrollHandle,
    /// Where the keyboard goes when the button that had it is gone (the primary button turns into Cancel, Retry or Create a Machine…).
    focus: gpui::FocusHandle,
}

impl EventEmitter<InstallViewEvent> for InstallView {}

impl InstallView {
    /// `host_name`: the SSH host the page is about (`None`: this computer). `seed`: a named state of a picture (`install-run`, …).
    pub fn new(
        clients: DeskClients,
        navigator: Option<Navigator>,
        host_name: Option<String>,
        seed: Option<String>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut deps = Deps::live(clients);
        if let Some(n) = navigator {
            deps = deps.with_navigator(n);
        }
        let mut me = Self {
            state: InstallState::new(host_name),
            runner: EffectRunner::with_deps(deps),
            frozen: false,
            seed,
            scroll: gpui::ScrollHandle::new(),
            focus: cx.focus_handle(),
        };
        me.dispatch(A::OnAppear, cx);
        me
    }

    pub fn state(&self) -> &InstallState {
        &self.state
    }

    pub fn dispatch(&mut self, action: A, cx: &mut Context<Self>) {
        if self.frozen {
            return;
        }
        let was = self.state.plan.is_some();
        let delegate = match &action {
            A::Delegate(d) => Some(d.clone()),
            _ => None,
        };
        let probed = matches!(&action, A::Probed(Ok(_)));
        let effects = st::reduce(&mut self.state, action);
        self.runner
            .run(effects, cx, |this, action, cx| this.dispatch(action, cx));
        if probed && !was {
            if let Some(seed) = self.seed.clone() {
                seed_state(&mut self.state, &seed);
                self.frozen = true;
            }
        }
        match delegate {
            Some(Delegate::Installed) => cx.emit(InstallViewEvent::Installed),
            Some(Delegate::CreateMachine) => cx.emit(InstallViewEvent::CreateMachine),
            None => {}
        }
        cx.emit(InstallViewEvent::Changed);
        cx.notify();
    }

    /// What the page's subtitle says about the install: `o2-install-*` ("installing Colima", "install stopped at step 2").
    pub fn subtitle(&self) -> String {
        match &self.state.stage {
            Stage::Running => "installing Colima".to_string(),
            Stage::Failed { step } => format!("install stopped at step {}", step + 1),
            Stage::Done => "no machine yet".to_string(),
            _ if self
                .state
                .plan
                .as_ref()
                .is_some_and(|p| p.case == Some(desk_model::InstallCase::TooOld)) =>
            {
                "Colima needs an update".to_string()
            }
            _ => "Colima is not installed".to_string(),
        }
    }
}

/// Puts the state a picture asks for over the plan the probe made: the design's `o2-install-{run,fail,done}`.
fn seed_state(state: &mut InstallState, name: &str) {
    let Some(plan) = state.plan.clone() else {
        return;
    };
    let runnable: Vec<usize> = plan.runnable().into_iter().map(|(i, _)| i).collect();
    let lines = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    match name {
        "install-run" => {
            state.stage = Stage::Running;
            for (n, i) in runnable.iter().enumerate() {
                state.steps[*i] = match n {
                    0 if runnable.len() > 1 => StepState::Done,
                    0 => StepState::Running {
                        progress: Some(0.62),
                    },
                    1 => StepState::Running {
                        progress: Some(0.62),
                    },
                    _ => StepState::Todo,
                };
            }
            state.output = lines(&[
                "Unpacking qemu-system-x86 (1:8.2.2+ds-0ubuntu1.4) ...",
                "Setting up qemu-utils (1:8.2.2+ds-0ubuntu1.4) ...",
                "Setting up qemu-system-x86 (1:8.2.2+ds-0ubuntu1.4) ...",
                "  % Total    % Received  Time    Speed",
                " 62 41.2M   62 25.6M  0:00:04  6.3M",
            ]);
            state.show_output = true;
        }
        "install-fail" => {
            let at = runnable.get(1).or(runnable.first()).copied().unwrap_or(0);
            for i in &runnable {
                if *i < at {
                    state.steps[*i] = StepState::Done;
                }
            }
            state.steps[at] = StepState::Failed(
                "github.com could not be reached. Check the network, then press Retry.".into(),
            );
            state.stage = Stage::Failed { step: at };
            state.output = lines(&[
                "curl: (6) Could not resolve host: github.com",
                "Step 2 stopped. Nothing was moved into ~/.local.",
            ]);
        }
        "install-done" => {
            for i in &runnable {
                state.steps[*i] = StepState::Done;
            }
            state.stage = Stage::Done;
            // The picture of Linux shows the one-time kvm note.
            let kvm = plan.steps.iter().any(|s| s.id == "kvm")
                || state.facts.as_ref().is_some_and(|f| !f.is_mac());
            state.finished = Some(st::Finished {
                version: state.versions.colima.clone(),
                kvm_added: kvm,
                path_line: None,
            });
        }
        _ => {}
    }
}

type Press = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

fn send(this: &Entity<InstallView>, action: A) -> Press {
    let this = this.clone();
    // These actions replace the buttons of the foot, the one that was pressed included: the page takes the keyboard so that Tab goes on
    // from here and does not find a button that is gone.
    let moves_focus = matches!(
        action,
        A::InstallTapped
            | A::RetryTapped
            | A::CancelTapped
            | A::CheckAgain
            | A::CreateMachineTapped
    );
    Box::new(move |_, window, cx| {
        this.update(cx, |s, cx| {
            s.dispatch(action.clone(), cx);
            if moves_focus {
                window.focus(&s.focus, cx);
            }
        })
    })
}

fn tile(theme: &castle_kit::Theme, glyph: &'static str, warn: bool, ok: bool) -> AnyElement {
    let (bg, ink) = if warn {
        (
            theme.color(&color::ORANGE_BG),
            theme.color(&color::ORANGE_INK),
        )
    } else {
        // The design's tile is the accent's soft tint in every state but a failure (`o2-install-*`).
        let _ = ok;
        (
            theme.color(&color::ACCENT_SOFT),
            theme.color(&color::ACCENT),
        )
    };
    div()
        .size(px(56.0))
        .flex_none()
        .rounded(px(metrics::tile_radius(56.0)))
        .bg(bg)
        .flex()
        .items_center()
        .justify_center()
        // ErrorScreen and NotInstalledScreen: the symbol at 28, regular.
        .child(icon(glyph, 28.0, ink).point(28.0).weight(Weight::Regular))
        .into_any_element()
}

fn button(
    id: &str,
    label: &str,
    role: ButtonRole,
    size: ButtonSize,
    window: &mut Window,
    cx: &mut App,
    press: Press,
) -> AnyElement {
    Button::new(id.to_string(), role)
        .size(size)
        .label(label.to_string())
        .on_click(press)
        .build(window, cx)
        .test_id(id.to_string())
        .text(label.to_string())
        .into_any_element()
}

/// A code block: one line of text per line of the command, monospace on the page colour.
fn code_block(id: String, text: &str, muted: bool, theme: &castle_kit::Theme) -> AnyElement {
    let ink = if muted { &color::TEXT2 } else { &color::TEXT };
    div()
        .id(gpui::SharedString::from(id.clone()))
        .w_full()
        .rounded(px(6.0))
        .bg(theme.color(&color::PAGE))
        .px(px(metrics::S12))
        .py(px(metrics::S8))
        .flex()
        .flex_col()
        .children(text.lines().map(|l| {
            text_style(div(), TextStyle::Mono)
                .text_color(theme.color(ink))
                .child(l.to_string())
        }))
        .test_id(id)
        .text(text.to_string())
        .into_any_element()
}

/// The bar of a download (0..=1); `None` is a quiet empty track.
fn bar(fraction: Option<f32>, theme: &castle_kit::Theme) -> gpui::Div {
    let f = fraction.unwrap_or(0.0).clamp(0.0, 1.0);
    div()
        .h(px(5.0))
        .w_full()
        .rounded_full()
        .bg(theme.color(&color::FILL))
        .child(
            div()
                .h_full()
                .rounded_full()
                .bg(theme.color(&color::ACCENT))
                .w(gpui::relative(f.max(0.012))),
        )
}

fn dialog_frame(
    key: &'static str,
    sheet: AnyElement,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let theme = cx.theme();
    let frame = div()
        .id(key)
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(castle_kit::sheet_host::scrim(&theme))
        .child(sheet);
    castle_kit::sheet_host::modal_keys(frame, key, false, window, cx)
        .test_id("sheet.scrim")
        .into_any_element()
}

impl Render for InstallView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let theme = cx.theme();
        let place = match self.state.host_label() {
            Some(h) => h.to_string(),
            None => "this computer".to_string(),
        };
        let body: AnyElement = match &self.state.stage {
            Stage::Idle | Stage::Probing => {
                let title = format!("Looking at {place}…");
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(metrics::S12))
                    .child(tile(&theme, "loader", false, false))
                    .child(
                        text_style(div(), TextStyle::Title)
                            .text_color(theme.color(&color::TEXT))
                            .child(title.clone())
                            .test_id("install.title")
                            .text(title),
                    )
                    .into_any_element()
            }
            Stage::ProbeFailed(e) => {
                let title = format!("Colima Desk could not look at {place}");
                let line = match &e.recovery {
                    Some(r) => format!("{} {r}", e.message),
                    None => e.message.clone(),
                };
                let retry = button(
                    "install.try-again",
                    "Try Again",
                    ButtonRole::Primary,
                    ButtonSize::Large,
                    window,
                    cx,
                    send(&this, A::CheckAgain),
                );
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(metrics::S12))
                    .child(tile(&theme, "triangle-alert", true, false))
                    .child(
                        text_style(div(), TextStyle::Title)
                            .text_color(theme.color(&color::TEXT))
                            .child(title.clone())
                            .test_id("install.title")
                            .text(title),
                    )
                    .child(
                        text_style(div(), TextStyle::Body)
                            .max_w(px(470.0))
                            .text_center()
                            .text_color(theme.color(&color::TEXT2))
                            .child(line),
                    )
                    .child(retry)
                    .into_any_element()
            }
            _ => self.page(&this, &theme, window, cx),
        };
        let alert = self.state.alert.as_ref().cloned().map(|a| {
            let (d1, d2) = (this.clone(), this.clone());
            let mut sheet = Sheet::new("install.alert", a.title.clone(), SheetWidth::Alert);
            if let Some(m) = a.message.clone() {
                sheet = sheet.message(m);
            }
            let sheet = sheet.buttons(vec![
                SheetButton::new("Install", SheetRole::Action, move |_, _, cx| {
                    d1.update(cx, |s, cx| {
                        s.dispatch(
                            A::Alert(PresentationAction::Presented(AlertAction::Confirm)),
                            cx,
                        )
                    })
                })
                .default_button(true)
                .test_id("install.alert-confirm"),
                SheetButton::new("Cancel", SheetRole::Cancel, move |_, _, cx| {
                    d2.update(cx, |s, cx| {
                        s.dispatch(A::Alert(PresentationAction::Dismiss), cx)
                    })
                })
                .test_id("install.alert-cancel"),
            ]);
            dialog_frame("install-alert-frame", sheet.into_any_element(), window, cx)
        });
        if alert.is_none() {
            castle_kit::sheet_host::modal_closed("install-alert-frame", window, cx);
        }
        div()
            .id("install.page")
            .track_focus(&self.focus)
            .size_full()
            .relative()
            .child(
                // The page does not scroll: a long plan scrolls inside its card, so the head and the foot (the primary button) stay in view.
                div()
                    .id("install.frame")
                    .size_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .overflow_hidden()
                    .py(px(metrics::S24))
                    .px(px(metrics::S24))
                    .child(body),
            )
            .children(alert)
            .test_id("install.page")
    }
}

impl InstallView {
    /// The plan, the run, the failure and the end.
    fn page(
        &mut self,
        this: &Entity<Self>,
        theme: &castle_kit::Theme,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let s = self.state.clone();
        let Some(plan) = s.plan.clone() else {
            return div().into_any_element();
        };
        let running = s.stage == Stage::Running;
        let failed = s.failed_step();
        let done = s.stage == Stage::Done;
        let installed = plan.case == Some(desk_model::InstallCase::Installed);
        let host = s.host_label().map(String::from);

        // The head.
        let (glyph, warn, ok, title, line) = if done {
            let v = s
                .finished
                .as_ref()
                .map(|f| f.version.clone())
                .unwrap_or_default();
            let on = host
                .as_ref()
                .map(|h| format!(" on {h}"))
                .unwrap_or_default();
            (
                "circle-check",
                false,
                true,
                format!("Colima {v} is installed{on}"),
                match &host {
                    Some(h) => format!(
                        "Next, create a machine on {h}: Colima starts a small Linux machine that runs Docker for you."
                    ),
                    None => "Next, create a machine: Colima starts a small Linux machine that runs Docker for you.".to_string(),
                },
            )
        } else if running {
            let t = if s.cancelling {
                "Stopping after this step…".to_string()
            } else {
                "Installing Colima…".to_string()
            };
            (
                "box",
                false,
                false,
                t,
                "You can use the other pages while this runs.".to_string(),
            )
        } else if let Some(step) = failed {
            let line = if step == 0 || !plan.steps[..step].iter().any(|p| !p.already_there()) {
                format!(
                    "Nothing was installed. Retry starts again at step {}.",
                    step + 1
                )
            } else {
                format!(
                    "Step {} is done and stays done. Retry starts again at step {}.",
                    step,
                    step + 1
                )
            };
            (
                "triangle-alert",
                true,
                false,
                "Colima is not installed yet".to_string(),
                line,
            )
        } else {
            (
                if plan.case == Some(desk_model::InstallCase::TooOld) {
                    "triangle-alert"
                } else {
                    "box"
                },
                plan.case == Some(desk_model::InstallCase::TooOld),
                false,
                plan.title.clone(),
                plan.line.clone(),
            )
        };

        let head = div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(metrics::S12))
            .child(tile(theme, glyph, warn, ok))
            .child(
                text_style(div(), TextStyle::Title)
                    .text_color(theme.color(&color::TEXT))
                    .child(title.clone())
                    .test_id("install.title")
                    .text(title),
            )
            .child(
                div().max_w(px(470.0)).text_center().child(
                    text_style(div(), TextStyle::Body)
                        .text_color(theme.color(&color::TEXT2))
                        .child(line.clone())
                        .test_id("install.line")
                        .text(line),
                ),
            );

        if done {
            return self.done_page(this, theme, head, window, cx);
        }
        if installed {
            return head.into_any_element();
        }

        // The steps.
        let n = plan.steps.len();
        let mut rows = vec![];
        for (i, step) in plan.steps.iter().enumerate() {
            let state = s.steps.get(i).cloned().unwrap_or(StepState::Todo);
            rows.push(self.step_row(this, theme, i, step, &state, i + 1 < n, &s, window, cx));
        }
        // The streamed output.
        let mut card = div()
            .id("install.card")
            .w(px(600.0))
            .max_w_full()
            .rounded(px(metrics::RADIUS_CARD))
            .bg(theme.color(&color::CARD))
            .p(px(metrics::S16))
            .flex()
            .flex_col()
            .flex_shrink(1.0)
            .min_h_0()
            .gap(px(metrics::S8));
        // The steps scroll when the card is taller than the window.
        let mut steps = div()
            .id("install.steps")
            .flex()
            .flex_col()
            .flex_shrink(1.0)
            .min_h_0()
            .gap(px(metrics::S8))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .children(rows);
        let show_output = (running || failed.is_some()) && !s.output.is_empty();
        if show_output {
            let lines: Vec<String> = if s.show_output || failed.is_some() {
                if failed.is_some() {
                    s.tail().to_vec()
                } else {
                    s.output.clone()
                }
            } else {
                s.tail().to_vec()
            };
            steps = steps.child(div().mt(px(metrics::S4)).child(code_block(
                "install.output".into(),
                &lines.join("\n"),
                true,
                theme,
            )));
        }

        // The foot.
        let mut foot = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(metrics::S12))
            .pt(px(metrics::S4));
        let mut left = div().flex().flex_row().items_center().gap(px(metrics::S8));
        let mut right = div().flex().flex_row().items_center().gap(px(metrics::S8));
        let small = ButtonSize::Small;
        let label_copied = |c: Copied, base: &str| -> String {
            if s.copied == Some(c) {
                "Copied".to_string()
            } else {
                base.to_string()
            }
        };
        if running {
            let more = if s.show_output {
                "Hide Output"
            } else {
                "Show Output"
            };
            left = left.child(button(
                "install.show-output",
                more,
                ButtonRole::Secondary,
                small,
                window,
                cx,
                send(this, A::ShowOutputToggled),
            ));
            right = right.child(button(
                "install.cancel",
                "Cancel",
                ButtonRole::Secondary,
                small,
                window,
                cx,
                send(this, A::CancelTapped),
            ));
        } else if let Some(step) = failed {
            left = left
                .child(button(
                    "install.copy-output",
                    &label_copied(Copied::Output, "Copy Output"),
                    ButtonRole::Secondary,
                    small,
                    window,
                    cx,
                    send(this, A::CopyOutputTapped),
                ))
                .child(button(
                    "install.copy-commands",
                    &label_copied(Copied::Commands, "Copy Commands"),
                    ButtonRole::Secondary,
                    small,
                    window,
                    cx,
                    send(this, A::CopyCommandsTapped),
                ));
            right = right
                .child(button(
                    "install.cancel",
                    "Cancel",
                    ButtonRole::Secondary,
                    small,
                    window,
                    cx,
                    send(this, A::CancelTapped),
                ))
                .child(button(
                    "install.retry",
                    &format!("Retry from Step {}", step + 1),
                    ButtonRole::Primary,
                    small,
                    window,
                    cx,
                    send(this, A::RetryTapped),
                ));
        } else {
            let blocked = plan.steps.iter().any(|p| {
                matches!(
                    &p.run,
                    StepRun::Admin {
                        route: desk_model::AdminRoute::Blocked,
                        ..
                    }
                )
            });
            let (copy_label, copy_action) = if blocked {
                let at = first_blocked(&plan);
                (
                    label_copied(Copied::Step(at), &format!("Copy Step {}", at + 1)),
                    A::CopyStepTapped(at),
                )
            } else {
                (
                    label_copied(
                        Copied::Commands,
                        if plan.steps.iter().filter(|p| !p.command.is_empty()).count() == 1 {
                            "Copy Command"
                        } else {
                            "Copy Commands"
                        },
                    ),
                    A::CopyCommandsTapped,
                )
            };
            left = left.child(button(
                "install.copy-commands",
                &copy_label,
                ButtonRole::Secondary,
                small,
                window,
                cx,
                send(this, copy_action),
            ));
            if let Some(h) = foot_hint(&plan) {
                left = left.child(
                    text_style(div(), TextStyle::Caption)
                        .max_w(px(210.0))
                        .text_color(theme.color(&color::TEXT3))
                        .child(h),
                );
            }
            let primary_is_check = plan.primary() == Primary::CheckAgain;
            if !primary_is_check {
                right = right.child(button(
                    "install.check-again",
                    "Check Again",
                    ButtonRole::Secondary,
                    small,
                    window,
                    cx,
                    send(this, A::CheckAgain),
                ));
            }
            if plan.primary() != Primary::None {
                let id = "install.primary";
                right = right.child(button(
                    id,
                    &plan.primary_label,
                    ButtonRole::Primary,
                    small,
                    window,
                    cx,
                    send(
                        this,
                        if primary_is_check {
                            A::CheckAgain
                        } else {
                            A::InstallTapped
                        },
                    ),
                ));
            }
        }
        foot = foot.child(left).child(right);
        card = card.child(steps).child(foot.flex_none());

        let mut col = div()
            .flex()
            .flex_col()
            .items_center()
            .max_h_full()
            .min_h_0()
            .gap(px(metrics::S16))
            .child(head.flex_none())
            .child(card);
        // Under the card.
        let under: Option<AnyElement> = if running || failed.is_some() {
            None
        } else {
            plan.foot.clone().map(|f| {
                text_style(div(), TextStyle::Caption)
                    .max_w(px(520.0))
                    .text_center()
                    .text_color(theme.color(&color::TEXT3))
                    .child(f)
                    .test_id("install.foot")
                    .into_any_element()
            })
        };
        col = col.children(under);
        if !running && failed.is_none() && plan.case != Some(desk_model::InstallCase::TooOld) {
            col = col.child(other_ways(theme));
        }
        col.into_any_element()
    }

    /// The line under the card of a plan: the Docker pages work without Colima, other ways to install it.
    #[allow(clippy::too_many_arguments)]
    fn step_row(
        &self,
        this: &Entity<Self>,
        theme: &castle_kit::Theme,
        i: usize,
        step: &InstallPlanStep,
        state: &StepState,
        divider: bool,
        s: &InstallState,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let _ = (window, cx);
        let (words, note) = match state {
            StepState::Done => (step.done_words.clone(), None),
            StepState::Running { .. } => (step.running_words.clone(), None),
            StepState::Failed(msg) => (step.failed_words.clone(), Some(msg.clone())),
            StepState::Todo => (step.words.clone(), None),
        };
        let marker: AnyElement = match state {
            StepState::Done => div()
                .size(px(22.0))
                .flex_none()
                .rounded_full()
                .bg(theme.color(&color::GREEN))
                .flex()
                .items_center()
                .justify_center()
                .child(icon("check", 13.0, theme.color(&color::CARD)))
                .into_any_element(),
            StepState::Failed(_) => div()
                .size(px(22.0))
                .flex_none()
                .rounded_full()
                .bg(theme.color(&color::RED))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    text_style(div(), TextStyle::Caption)
                        .text_color(theme.color(&color::CARD))
                        .child("!"),
                )
                .into_any_element(),
            other => {
                let active = matches!(other, StepState::Running { .. });
                div()
                    .size(px(22.0))
                    .flex_none()
                    .rounded_full()
                    .bg(if active {
                        theme.color(&color::ACCENT)
                    } else {
                        theme.color(&color::FILL)
                    })
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        text_style(div(), TextStyle::Caption)
                            .text_color(if active {
                                theme.color(&color::CARD)
                            } else {
                                theme.color(&color::TEXT2)
                            })
                            .child((i + 1).to_string()),
                    )
                    .into_any_element()
            }
        };
        let already = step.already_there();
        let mut head = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(metrics::S8))
            .child(
                text_style(div(), TextStyle::Body)
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme.color(&color::TEXT))
                    .child(words.clone()),
            );
        if let Some(tag) = step
            .tag
            .clone()
            .filter(|_| matches!(state, StepState::Todo) || already)
        {
            let tone = if step.needs_admin {
                Tone::Orange
            } else {
                Tone::Gray
            };
            head = head.child(pill(&tag, tone, None, theme));
        }
        let mut col = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(metrics::S4));
        col = col.child(head);
        if let StepState::Running { progress } = state {
            col = col.child(bar(*progress, theme));
        }
        if let Some(m) = note {
            col = col.child(
                text_style(div(), TextStyle::Caption)
                    .text_color(theme.color(&color::RED_INK))
                    .child(m),
            );
        }
        let show_command = matches!(state, StepState::Todo) && !already && !step.command.is_empty();
        if show_command {
            col = col.child(code_block(
                format!("install.step-{}-command", i + 1),
                &step.command,
                false,
                theme,
            ));
        }
        if matches!(state, StepState::Todo) {
            if let Some(d) = step.detail.clone() {
                col = col.child(detail_text(this, theme, &d));
            } else if step.id == "brew"
                && s.skip_krunkit
                && s.facts.as_ref().is_some_and(|f| f.krunkit_eligible)
            {
                col = col.child(krunkit_left_out(this, theme));
            }
        }
        let mut row = div()
            .id(gpui::SharedString::from(format!("install.step-{}", i + 1)))
            .flex()
            .flex_row()
            .items_start()
            .gap(px(metrics::S12))
            .py(px(metrics::S8))
            .child(marker)
            .child(col);
        if divider {
            row = row.border_b_1().border_color(theme.color(&color::SEP));
        }
        row.test_id(format!("install.step-{}", i + 1))
            .text(words)
            .into_any_element()
    }

    fn done_page(
        &mut self,
        this: &Entity<Self>,
        theme: &castle_kit::Theme,
        head: gpui::Div,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let s = &self.state;
        let host = s.host_label().map(String::from);
        let mut buttons = div().flex().flex_row().gap(px(metrics::S12));
        buttons = buttons.child(button(
            "install.show-output",
            if s.show_output {
                "Hide Output"
            } else {
                "Show Output"
            },
            ButtonRole::Secondary,
            ButtonSize::Large,
            window,
            cx,
            send(this, A::ShowOutputToggled),
        ));
        match &host {
            None => {
                buttons = buttons.child(button(
                    "install.create-machine",
                    "Create a Machine…",
                    ButtonRole::Primary,
                    ButtonSize::Large,
                    window,
                    cx,
                    send(this, A::CreateMachineTapped),
                ));
            }
            Some(_) => {
                buttons = buttons.child(button(
                    "install.check-again",
                    "Check Again",
                    ButtonRole::Primary,
                    ButtonSize::Large,
                    window,
                    cx,
                    send(this, A::CheckAgain),
                ));
            }
        }
        let mut col = div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(metrics::S16))
            .child(head)
            .child(buttons);
        if s.show_output && !s.output.is_empty() {
            col = col.child(div().w(px(560.0)).child(code_block(
                "install.output".into(),
                &s.output.join("\n"),
                true,
                theme,
            )));
        }
        if let Some(f) = &s.finished {
            if f.kvm_added {
                col = col.child(note_card(
                    theme,
                    "One more thing on Linux.",
                    " You were added to the kvm group so machines run fast. Log out and back in once; until then a machine starts slower.",
                    "install.note-kvm",
                ));
            }
            if let Some(line) = f.path_line.clone() {
                let copy_label = if s.copied == Some(Copied::PathLine) {
                    "Copied"
                } else {
                    "Copy"
                };
                col = col.child(
                    div()
                        .w(px(560.0))
                        .rounded(px(metrics::RADIUS_CARD))
                        .bg(theme.color(&color::CARD))
                        .p(px(metrics::S16))
                        .flex()
                        .flex_col()
                        .gap(px(metrics::S8))
                        .child(
                            text_style(div(), TextStyle::Body)
                                .text_color(theme.color(&color::TEXT))
                                .child("Add ~/.local/bin to your PATH to use colima in a terminal.")
                                .test_id("install.note-path")
                                .text("Add ~/.local/bin to your PATH to use colima in a terminal."),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(metrics::S8))
                                .child(div().flex_1().child(code_block(
                                    "install.path-line".into(),
                                    &line,
                                    false,
                                    theme,
                                )))
                                .child(button(
                                    "install.copy-path",
                                    copy_label,
                                    ButtonRole::Secondary,
                                    ButtonSize::Small,
                                    window,
                                    cx,
                                    send(this, A::CopyPathLineTapped),
                                )),
                        ),
                );
            }
        }
        col.into_any_element()
    }
}

/// The small words beside Copy Commands (`o2-install-plan-*`): what makes the commands safe.
fn foot_hint(plan: &desk_model::InstallPlan) -> Option<&'static str> {
    if plan.case == Some(desk_model::InstallCase::MacBrew) {
        return Some("Homebrew asks for nothing more.");
    }
    let checked = plan.steps.iter().any(|p| {
        matches!(&p.run, StepRun::Script { script }
            if script.contains("sha256sum") || script.contains("shasum"))
    });
    checked.then_some("Checksums are checked before anything is moved into place.")
}

fn first_blocked(plan: &desk_model::InstallPlan) -> usize {
    plan.steps
        .iter()
        .position(|p| {
            matches!(
                &p.run,
                StepRun::Admin {
                    route: desk_model::AdminRoute::Blocked,
                    ..
                }
            )
        })
        .unwrap_or(0)
}

fn note_card(theme: &castle_kit::Theme, lead: &str, rest: &str, id: &'static str) -> AnyElement {
    div()
        .w(px(520.0))
        .rounded(px(metrics::RADIUS_CARD))
        .bg(theme.color(&color::CARD))
        .p(px(metrics::S16))
        .child(
            text_style(div(), TextStyle::Body)
                .text_color(theme.color(&color::TEXT2))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(metrics::S4))
                        .child(
                            div()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.color(&color::TEXT))
                                .child(lead.to_string()),
                        )
                        .child(div().min_w_0().child(rest.to_string())),
                ),
        )
        .test_id(id)
        .text(format!("{lead}{rest}"))
        .into_any_element()
}

/// A step's note under its command. The words "Use Apple Virtualization instead" are the link that leaves Krunkit out.
fn detail_text(this: &Entity<InstallView>, theme: &castle_kit::Theme, d: &str) -> AnyElement {
    const LINK: &str = "Use Apple Virtualization instead";
    let base = |t: &castle_kit::Theme| {
        text_style(div(), TextStyle::Caption)
            .flex()
            .flex_row()
            .flex_wrap()
            .text_color(t.color(&color::TEXT2))
    };
    match d.split_once(LINK) {
        Some((before, after)) => base(theme)
            .child(before.to_string())
            .child(toggle_link(this, theme, LINK))
            .child(after.to_string())
            .into_any_element(),
        None => base(theme).child(d.to_string()).into_any_element(),
    }
}

fn krunkit_left_out(this: &Entity<InstallView>, theme: &castle_kit::Theme) -> AnyElement {
    text_style(div(), TextStyle::Caption)
        .flex()
        .flex_row()
        .gap(px(metrics::S4))
        .text_color(theme.color(&color::TEXT2))
        .child("Krunkit is left out.")
        .child(toggle_link(this, theme, "Use Krunkit"))
        .into_any_element()
}

fn toggle_link(
    this: &Entity<InstallView>,
    theme: &castle_kit::Theme,
    text: &'static str,
) -> AnyElement {
    let press = send(this, A::KrunkitToggled);
    div()
        .id("install.krunkit")
        .cursor_pointer()
        .underline()
        .text_color(theme.color(&color::TEXT2))
        .child(text)
        .on_click(move |e, w, cx| press(e, w, cx))
        .test_id("install.krunkit")
        .text(text)
        .into_any_element()
}

/// "The Docker pages work without Colima. Other ways: Homebrew · Nix · install yourself".
fn other_ways(theme: &castle_kit::Theme) -> AnyElement {
    let link = |id: &'static str, text: &'static str, url: &'static str| {
        div()
            .id(id)
            .cursor_pointer()
            .underline()
            .text_color(theme.color(&color::TEXT3))
            .child(text)
            .on_click(move |_, _, cx| crate::open_link(cx, url))
            .test_id(id)
            .text(text)
    };
    text_style(div(), TextStyle::Caption)
        .flex()
        .flex_row()
        .flex_wrap()
        .justify_center()
        .gap(px(metrics::S4))
        .text_color(theme.color(&color::TEXT3))
        .child("The Docker pages work without Colima. Other ways:")
        .child(link("install.way-homebrew", "Homebrew", "https://brew.sh"))
        .child("·")
        .child(link(
            "install.way-nix",
            "Nix",
            "https://nixos.org/download/",
        ))
        .child("·")
        .child(link(
            "install.way-yourself",
            "install yourself",
            desk_state::shell::COLIMA_INSTALL_URL,
        ))
        .into_any_element()
}
