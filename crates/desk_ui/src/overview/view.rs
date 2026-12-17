// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Overview view: state and reducer in `desk_state::overview`.

use crate::runtime::EffectRunner;
use crate::settings::ui;
use crate::PageEnv;
use castle_kit::TipExt as _;
use castle_kit::{
    icon, scroll_area, status_dot, test_id::TestIdExt as _, text_style, with_focus_ring, Button,
    ButtonRole, ButtonSize, Theme, ThemeExt as _, Tone,
};
use castle_tokens::{color, metrics, TextStyle};
use desk_model::MachineStatus;
use desk_state::overview::{
    self, OverviewAction as A, OverviewKind, OverviewState, NO_RUNNING, REVIEW_AND_COPY,
    RUNNING_TITLE, USE_FOR_DOCKER,
};
use desk_state::shell::NoTarget;
use desk_state::sign_in::{self, SignInAction, SignInPhase};
use desk_state::{PresentationAction, Reducer};
use gpui::{
    div, prelude::*, px, AnyElement, Context, ElementId, FontWeight, IntoElement, Render,
    ScrollHandle, SharedString, Window,
};

const COLUMN: f32 = 760.0;

pub struct OverviewView {
    state: OverviewState,
    reducer: Box<dyn Reducer<State = OverviewState, Action = A>>,
    runner: EffectRunner<A>,
    scroll: ScrollHandle,
    toolbar: crate::shell::ToolbarSlots,
}

impl OverviewView {
    pub fn new(env: &PageEnv, _window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            state: OverviewState::new(env.target.clone(), env.no_target.clone())
                .with_jobs(env.jobs.clone()),
            reducer: Box::new(overview::reducer()),
            runner: EffectRunner::for_page(env),
            scroll: ScrollHandle::new(),
            toolbar: env.toolbar.clone(),
        };
        this.dispatch(A::OnAppear, cx);
        this
    }

    fn dispatch(&mut self, action: A, cx: &mut Context<Self>) {
        let effect = self.reducer.reduce(&mut self.state, action);
        self.runner
            .run_effect(effect, cx, |this, action, cx| this.dispatch(action, cx));
        let subtitle = self.subtitle();
        self.toolbar.set_subtitle(subtitle, cx);
        // A cluster, or a machine with Kubernetes running: its health is read once the page knows it can (R07, kube-remote-S25/S26).
        if self.state.health.is_none()
            && !self.state.health_reading
            && self.state.health_target().is_some()
        {
            let entity = cx.entity();
            cx.defer(move |cx| entity.update(cx, |v, cx| v.dispatch(A::HealthWanted, cx)));
        }
        cx.notify();
    }

    /// The page's count line in the toolbar: "14 running", "Sign in needed".
    fn subtitle(&self) -> Option<String> {
        let s = &self.state;
        if s.needs_sign_in() {
            return Some(desk_state::shell::SIGN_IN_NEEDED.into());
        }
        if let Some(list) = &s.containers {
            let n = list.iter().filter(|c| c.state.is_running()).count();
            return Some(format!("{n} running"));
        }
        s.pods.as_ref().map(|p| format!("{} pods", p.len()))
    }

    fn press(
        &self,
        action: A,
        cx: &mut Context<Self>,
    ) -> impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static {
        let this = cx.entity().downgrade();
        move |_, _, cx| {
            this.update(cx, |v, cx| v.dispatch(action.clone(), cx)).ok();
        }
    }
}

fn button(
    id: &str,
    label: &str,
    role: ButtonRole,
    disabled: bool,
    on: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
    window: &mut Window,
    cx: &mut gpui::App,
) -> AnyElement {
    Button::new(SharedString::from(id.to_string()), role)
        .size(ButtonSize::Small)
        .label(label.to_string())
        .disabled(disabled)
        .on_click(on)
        .build(window, cx)
        .test_id(id.to_string())
        .text(label.to_string())
        .into_any_element()
}

fn card(theme: &Theme) -> gpui::Div {
    div()
        .w_full()
        .flex()
        .flex_col()
        .p(px(16.0))
        .gap(px(10.0))
        .rounded(px(metrics::RADIUS_CARD))
        .bg(theme.color(&color::CARD))
        .border(px(metrics::size::HAIRLINE))
        .border_color(theme.color(&color::SEP))
}

fn line(
    theme: &Theme,
    style: TextStyle,
    ink: &'static castle_tokens::ColorToken,
    t: impl Into<SharedString>,
) -> gpui::Div {
    text_style(div(), style)
        .text_color(theme.color(ink))
        .child(t.into())
}

fn slug(name: &str) -> String {
    desk_state::manager::slug(name)
}

impl OverviewView {
    fn head(&self, theme: &Theme, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let s = &self.state;
        let headline = s.headline();
        let facts = s.facts().join(" · ");
        let cluster_failed = s.kind() == Some(OverviewKind::Cluster) && s.kube_failed;
        let tone = if s.needs_sign_in() || s.engine_down.is_some() || cluster_failed {
            Tone::Orange
        } else if s.reachable() {
            Tone::Green
        } else {
            Tone::Gray
        };
        let mut buttons = div().flex().items_center().gap(px(8.0)).flex_none();
        // Docker in the running machine does not answer (containers-list-S64, S66): the same way out as the Docker pages, Try Again
        // and a green Restart <machine>; no Stop and no Refresh beside them.
        let not_answering = s.kind() == Some(OverviewKind::Colima)
            && s.engine_down.is_some()
            && s.busy.is_none()
            && s.machine
                .as_ref()
                .is_some_and(|m| m.status == MachineStatus::Running);
        if not_answering {
            let name = s.machine_name().unwrap_or_default();
            buttons = buttons
                .child(button(
                    "overview.try-again",
                    "Try Again",
                    ButtonRole::Secondary,
                    false,
                    self.press(A::RefreshTapped, cx),
                    window,
                    cx,
                ))
                .child(button(
                    "overview.restart",
                    &format!("Restart {name}"),
                    ButtonRole::Primary,
                    false,
                    self.press(A::RestartTapped, cx),
                    window,
                    cx,
                ));
        } else if s.kind() == Some(OverviewKind::Colima) && s.machine.is_some() {
            let running = s
                .machine
                .as_ref()
                .is_some_and(|m| m.status == MachineStatus::Running);
            let busy = s.busy;
            let (id, label, action) = match (busy, running) {
                (Some(overview::MachineBusy::Starting), _) => {
                    ("overview.start", "Starting…", A::StartTapped)
                }
                (Some(overview::MachineBusy::Stopping), _) => {
                    ("overview.stop", "Stopping…", A::StopTapped)
                }
                (Some(overview::MachineBusy::Restarting), _) => {
                    ("overview.stop", "Stop", A::StopTapped)
                }
                (None, true) => ("overview.stop", "Stop", A::StopTapped),
                (None, false) => ("overview.start", "Start", A::StartTapped),
            };
            // Docker in the running machine does not answer: Restart is the way out, before Stop (containers-list-S64).
            if running
                && (s.engine_down.is_some() || busy == Some(overview::MachineBusy::Restarting))
            {
                let restarting = busy == Some(overview::MachineBusy::Restarting);
                buttons = buttons.child(button(
                    "overview.restart",
                    if restarting {
                        "Restarting…"
                    } else {
                        "Restart"
                    },
                    ButtonRole::Primary,
                    busy.is_some(),
                    self.press(A::RestartTapped, cx),
                    window,
                    cx,
                ));
            }
            let role = if running {
                ButtonRole::Secondary
            } else {
                ButtonRole::Primary
            };
            buttons = buttons.child(button(
                id,
                label,
                role,
                busy.is_some(),
                self.press(action, cx),
                window,
                cx,
            ));
        }
        if !not_answering {
            buttons = buttons.child(button(
                "overview.refresh",
                "Refresh",
                ButtonRole::Secondary,
                false,
                self.press(A::RefreshTapped, cx),
                window,
                cx,
            ));
        }
        card(theme)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(status_dot(tone, 10.0, theme))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                line(theme, TextStyle::Title, &color::TEXT, headline.clone())
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .truncate()
                                    .test_id("overview.headline")
                                    .text(headline),
                            )
                            .when(!facts.is_empty(), |d| {
                                d.child(
                                    line(theme, TextStyle::Caption, &color::TEXT2, facts.clone())
                                        .test_id("overview.facts")
                                        .text(facts),
                                )
                            }),
                    )
                    .child(buttons),
            )
            .test_id(if s.kind() == Some(OverviewKind::Colima) {
                "overview.machine"
            } else {
                "overview.connection"
            })
            .into_any_element()
    }

    fn sign_in_card(
        &self,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let si = self.state.sign_in.as_ref()?;
        if si.phase == SignInPhase::Done {
            return None;
        }
        let send = |a: SignInAction| A::SignIn(PresentationAction::Presented(a));
        let waiting = si.waiting();
        let mut row = div().flex().items_center().gap(px(8.0));
        if waiting {
            row = row.child(button(
                "overview.sign-in.cancel",
                sign_in::CANCEL,
                ButtonRole::Secondary,
                false,
                self.press(send(SignInAction::CancelTapped), cx),
                window,
                cx,
            ));
        } else {
            let label = if matches!(si.phase, SignInPhase::Failed(_)) {
                sign_in::SIGN_IN_AGAIN
            } else {
                sign_in::SIGN_IN
            };
            row = row.child(button(
                "overview.sign-in.start",
                label,
                ButtonRole::Primary,
                false,
                self.press(send(SignInAction::StartTapped), cx),
                window,
                cx,
            ));
        }
        let ink = if matches!(si.phase, SignInPhase::Failed(_)) {
            &color::ORANGE_INK
        } else {
            &color::TEXT2
        };
        Some(
            card(theme)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            div()
                                .size(px(32.0))
                                .rounded(px(8.0))
                                .bg(theme.color(&color::ORANGE_BG))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(icon("lock", 16.0, theme.color(&color::ORANGE_INK))),
                        )
                        .child(
                            line(theme, TextStyle::BodyMedium, &color::TEXT, si.title())
                                .font_weight(FontWeight::SEMIBOLD),
                        ),
                )
                .child(
                    line(theme, TextStyle::Body, ink, si.line())
                        .test_id("overview.sign-in.line")
                        .text(si.line()),
                )
                .child(row)
                .test_id("overview.sign-in")
                .text(si.title())
                .into_any_element(),
        )
    }

    fn migrate_card(
        &self,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.state.shows_migrate() {
            return None;
        }
        let found = self.state.migrate.as_ref()?;
        let close = {
            let press = self.press(A::MigrateDismissTapped, cx);
            let el = div()
                .id("overview-migrate-dismiss")
                .size(px(24.0))
                .flex_none()
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|d| d.bg(theme.color(&color::HOVER)))
                .child(icon("x", 14.0, theme.color(&color::TEXT2)))
                .on_click(press);
            with_focus_ring(
                el,
                "overview-migrate-dismiss",
                12.0,
                false,
                false,
                theme,
                window,
                cx,
            )
            .tip("Close")
            .test_id("overview.migrate.dismiss")
            .text("Close")
        };
        Some(
            div()
                .w_full()
                .flex()
                .items_start()
                .gap(px(12.0))
                .p(px(16.0))
                .rounded(px(metrics::RADIUS_CARD))
                .bg(theme.color(&color::ACCENT_SOFT))
                .child(
                    div()
                        .size(px(32.0))
                        .flex_none()
                        .rounded(px(8.0))
                        .bg(theme.color(&color::CARD))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon("download", 16.0, theme.color(&color::ACCENT))),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            line(theme, TextStyle::BodyMedium, &color::TEXT, found.title())
                                .font_weight(FontWeight::SEMIBOLD),
                        )
                        .child(line(theme, TextStyle::Caption, &color::TEXT2, found.line()))
                        .child(div().pt(px(4.0)).flex().child(button(
                            "overview.migrate.open",
                            REVIEW_AND_COPY,
                            ButtonRole::Primary,
                            false,
                            self.press(A::MigrateOpenTapped, cx),
                            window,
                            cx,
                        ))),
                )
                .child(close)
                .test_id("overview.migrate")
                .text(found.title())
                .into_any_element(),
        )
    }

    fn docker_line(
        &self,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (sentence, offer) = self.state.docker_line()?;
        Some(
            div()
                .w_full()
                .flex()
                .items_center()
                .gap(px(8.0))
                .px(px(4.0))
                .child(
                    text_style(div(), TextStyle::Caption)
                        .flex_none()
                        .h(px(18.0))
                        .px(px(6.0))
                        .flex()
                        .items_center()
                        .rounded_full()
                        .bg(theme.color(&color::FILL))
                        .font_family("JetBrains Mono")
                        .text_color(theme.color(&color::TEXT2))
                        .child(">_ docker CLI"),
                )
                .child(
                    line(theme, TextStyle::Body, &color::TEXT2, sentence.clone())
                        .flex_1()
                        .min_w_0(),
                )
                .when(offer, |d| {
                    d.child(button(
                        "overview.use-docker",
                        USE_FOR_DOCKER,
                        ButtonRole::Secondary,
                        false,
                        self.press(A::UseForDockerTapped, cx),
                        window,
                        cx,
                    ))
                })
                .test_id("overview.docker")
                .text(sentence)
                .into_any_element(),
        )
    }

    fn counts(
        &self,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let counts = self.state.counts();
        if counts.is_empty() {
            return None;
        }
        let mut row = div().w_full().flex().gap(px(12.0));
        for c in counts {
            let id = format!("overview.count.{}", c.kind.slug());
            let key = format!("overview-count-{}", c.kind.slug());
            let press = self.press(A::CountTapped(c.kind), cx);
            let tile = div()
                .id(ElementId::from(SharedString::from(key.clone())))
                .flex_1()
                .min_w_0()
                .p(px(14.0))
                .flex()
                .flex_col()
                .gap(px(2.0))
                .rounded(px(metrics::RADIUS_CARD))
                .bg(theme.color(&color::CARD))
                .border(px(metrics::size::HAIRLINE))
                .border_color(theme.color(&color::SEP))
                .cursor_pointer()
                .hover(|d| d.bg(theme.color(&color::ROW_HOVER)))
                .child(
                    line(theme, TextStyle::Title, &color::TEXT, c.value.clone())
                        .font_weight(FontWeight::SEMIBOLD),
                )
                .child(line(
                    theme,
                    TextStyle::Caption,
                    &color::TEXT2,
                    c.label.clone(),
                ))
                .on_click(press);
            let tile = with_focus_ring(
                tile,
                key,
                metrics::RADIUS_CARD,
                false,
                false,
                theme,
                window,
                cx,
            );
            let open = self.press(A::CountTapped(c.kind), cx);
            let tile = crate::shell::act_on_enter(tile, move |_, w, cx| {
                open(&gpui::ClickEvent::default(), w, cx)
            });
            row = row.child(tile.test_id(id).text(format!("{} {}", c.value, c.label)));
        }
        Some(row.test_id("overview.counts").into_any_element())
    }

    fn running(
        &self,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let s = &self.state;
        if !s.kind().is_some_and(|k| k.has_docker()) || s.containers.is_none() || !s.reachable() {
            return None;
        }
        let rows = s.running();
        let mut list = card(theme).gap(px(2.0)).p(px(8.0)).child(
            line(
                theme,
                TextStyle::CaptionSemibold,
                &color::TEXT3,
                RUNNING_TITLE,
            )
            .px(px(8.0))
            .pt(px(4.0))
            .pb(px(4.0)),
        );
        if rows.is_empty() {
            list = list.child(
                line(theme, TextStyle::Body, &color::TEXT2, NO_RUNNING)
                    .px(px(8.0))
                    .pb(px(6.0)),
            );
        }
        for r in rows {
            let key = format!("overview-running-{}", slug(&r.name));
            let id = format!("overview.running.{}", slug(&r.name));
            let second = match &r.port {
                Some(p) => format!("{} · {p}", r.image),
                None => r.image.clone(),
            };
            let press = self.press(A::ContainerTapped(r.id.clone()), cx);
            let row = div()
                .id(ElementId::from(SharedString::from(key.clone())))
                .h(px(40.0))
                .px(px(8.0))
                .flex()
                .items_center()
                .gap(px(10.0))
                .rounded(px(metrics::RADIUS_CONTROL))
                .cursor_pointer()
                .hover(|d| d.bg(theme.color(&color::ROW_HOVER)))
                .child(status_dot(Tone::Green, 8.0, theme))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            line(theme, TextStyle::Body, &color::TEXT, r.name.clone()).truncate(),
                        )
                        .child(line(theme, TextStyle::Caption, &color::TEXT3, second).truncate()),
                )
                .child(icon("chevron-right", 12.0, theme.color(&color::TEXT3)))
                .on_click(press);
            let row = with_focus_ring(
                row,
                key,
                metrics::RADIUS_CONTROL,
                false,
                false,
                theme,
                window,
                cx,
            );
            let open = self.press(A::ContainerTapped(r.id.clone()), cx);
            let row = crate::shell::act_on_enter(row, move |_, w, cx| {
                open(&gpui::ClickEvent::default(), w, cx)
            });
            list = list.child(row.test_id(id).text(r.name.clone()));
        }
        Some(list.test_id("overview.running").into_any_element())
    }

    fn empty(
        &self,
        why: &NoTarget,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (title, text) = match why {
            NoTarget::Loading => ("Looking at this connection…", String::new()),
            NoTarget::NoMachine => (
                "No Colima machine yet",
                "Colima is installed. Make a machine to run containers.".to_string(),
            ),
            NoTarget::NoColima => (
                "Colima is not installed",
                "Install Colima to run containers on this computer.".to_string(),
            ),
            NoTarget::MachinesFailed(e) => ("Could not read the machines", e.plain_text()),
        };
        let mut col = div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(10.0))
            .child(
                line(theme, TextStyle::Title, &color::TEXT, title)
                    .font_weight(FontWeight::SEMIBOLD),
            )
            .when(!text.is_empty(), |d| {
                d.child(line(theme, TextStyle::Body, &color::TEXT2, text.clone()).text_center())
            });
        if matches!(why, NoTarget::NoMachine | NoTarget::NoColima) {
            col = col.child(button(
                "overview.new-machine",
                if matches!(why, NoTarget::NoColima) {
                    "Machines…"
                } else {
                    "New Machine…"
                },
                ButtonRole::Primary,
                false,
                self.press(A::NewMachineTapped, cx),
                window,
                cx,
            ));
        }
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(col)
            .test_id("overview.empty")
            .text(title)
            .into_any_element()
    }
}

impl Render for OverviewView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let page_bg = ui::page_bg(&theme);
        if self.state.target.is_none() {
            let why = self.state.no_target.clone().unwrap_or(NoTarget::Loading);
            return div()
                .size_full()
                .bg(page_bg)
                .child(self.empty(&why, &theme, window, cx))
                .test_id("page.overview")
                .text("Overview")
                .into_any_element();
        }
        let mut column = div()
            .w_full()
            .max_w(px(COLUMN))
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(self.head(&theme, window, cx));
        if let Some(c) = self.sign_in_card(&theme, window, cx) {
            column = column.child(c);
        } else {
            if let Some(c) = self.migrate_card(&theme, window, cx) {
                column = column.child(c);
            }
            if let Some(c) = self.docker_line(&theme, window, cx) {
                column = column.child(c);
            }
            if let Some(c) = self.counts(&theme, window, cx) {
                column = column.child(c);
            }
            if let Some(c) = self.running(&theme, window, cx) {
                column = column.child(c);
            }
            let press = |id: String, cx: &mut Context<Self>| -> super::health::Press {
                Box::new(self.press(A::HealthLinkTapped(id), cx))
            };
            if let Some(c) = super::health::card(&self.state, &theme, cx, &press) {
                column = column.child(c);
            }
            if let Some(e) = &self.state.error {
                column = column.child(line(
                    &theme,
                    TextStyle::Caption,
                    &color::ORANGE_INK,
                    e.clone(),
                ));
            }
        }
        let body = div()
            .w_full()
            .flex()
            .justify_center()
            .px(px(metrics::size::PAGE_MARGIN))
            .pt(px(metrics::S16))
            .pb(px(metrics::S24))
            .child(column);
        let mut root = div().relative().size_full().bg(page_bg).child(scroll_area(
            "overview.scroll",
            &self.scroll,
            Some(page_bg),
            [body.into_any_element()],
        ));
        if let Some(t) = &self.state.toast {
            root = root.child(ui::toast_overlay(t, &theme));
        }
        root.test_id("page.overview")
            .text("Overview")
            .into_any_element()
    }
}
