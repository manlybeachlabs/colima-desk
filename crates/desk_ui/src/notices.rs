// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The notices of pages a connection cannot show (design O4, `docs/spec-notices.md`): the Docker pages on a cluster, Pods and Services on
//! a host without Colima, Commands on an SSH host or a cluster. Owned by job J3; `shell::notice_view` asks [`draw_page_notice`] first and
//! `screens::for_no_target` asks [`docker_page_on_cluster`].
//!
//! The state and reducer are `desk_state::connections::notices`; [`NoticeView`] holds them with an `EffectRunner`, draws them and
//! sends every press as an action. What leaves the notice (the switcher, a change of target) is a delegate the view hands to the shell.

use crate::runtime::EffectRunner;
use crate::screens::Screen;
use crate::shell::Shell;
use castle_kit::symbols::Weight;
use castle_kit::{
    icon, test_id::TestIdExt as _, text_style, Button, ButtonRole, ButtonSize, ThemeExt as _,
};
use castle_tokens::{color, metrics, TextStyle};
use desk_model::TargetKind;
use desk_state::connections::notices::{
    reducer, Button as Pressed, Create, Delegate, NoticeAction, NoticeKind, NoticeState,
};
use desk_state::shell::{NoTarget, NoticeReason, PageNotice, ShellAction, ShellPage};
use desk_state::{Deps, Reducer};
use gpui::{
    div, prelude::*, px, AnyElement, AnyView, App, Context, Entity, EntityId, Global, IntoElement,
    Render, WeakEntity, Window,
};
use std::collections::HashMap;
use std::sync::Arc;

/// The notice of a Docker page (Containers, Images, Volumes, Networks, Monitor) when the chosen connection is a cluster ("eks-staging has
/// no Docker"). `page` is the page's id prefix. A cluster is never a "no target" reason, so `why` has nothing to say here: the shell
/// reaches the notice through [`draw_page_notice`], which keeps its state; `None` lets the screen for `why` stand.
pub fn docker_page_on_cluster(_why: &NoTarget, _page: &str) -> Option<Screen> {
    None
}

/// The notices alive in the app, by window, page and what they say (a notice keeps what the person did on it, such as Create the Context).
#[derive(Default)]
struct Notices(HashMap<(EntityId, &'static str, String), Entity<NoticeView>>);

impl Global for Notices {}

/// What the notice says for `n` on the chosen connection; `None` when this module has no words for it (Machines is the install page's).
fn kind_of(n: &PageNotice, shell: &Shell) -> Option<NoticeKind> {
    let state = shell.state();
    let target = state.selected()?;
    match (n.page, n.reason) {
        (
            ShellPage::Containers
            | ShellPage::Images
            | ShellPage::Volumes
            | ShellPage::Networks
            | ShellPage::Monitor,
            NoticeReason::NoDockerEngine,
        ) => Some(NoticeKind::DockerOnCluster {
            name: n.target.clone(),
        }),
        (ShellPage::Pods | ShellPage::Services, NoticeReason::NoKubernetes) => {
            Some(NoticeKind::NoKubernetes {
                host: n.target.clone(),
                host_id: target.connection.id(),
                any_cluster: state
                    .targets
                    .iter()
                    .any(|t| matches!(t.connection.kind, TargetKind::Kube { .. })),
            })
        }
        (ShellPage::Commands, NoticeReason::NoColima) => match &target.connection.kind {
            TargetKind::Docker {
                endpoint: desk_model::DockerEndpoint::Ssh { destination, .. },
            } => Some(NoticeKind::CommandsHost {
                host: n.target.clone(),
                destination: destination.to_string(),
            }),
            TargetKind::Kube { .. } => Some(NoticeKind::CommandsCluster {
                name: n.target.clone(),
            }),
            _ => None,
        },
        _ => None,
    }
}

/// A page's own notice with working buttons, drawn in place of the shell's generic one (`shell::notice_view` calls this first). `None`
/// keeps the generic notice (Machines, and a connection this module has no words for).
pub fn draw_page_notice(
    n: &PageNotice,
    shell: &Shell,
    me: &Entity<Shell>,
    window: &mut Window,
    cx: &mut Context<Shell>,
) -> Option<AnyElement> {
    let _ = window;
    let kind = kind_of(n, shell)?;
    let key = (me.entity_id(), n.page.id(), format!("{kind:?}"));
    let existing = cx.default_global::<Notices>().0.get(&key).cloned();
    let view = match existing {
        Some(v) => v,
        None => {
            let local = shell
                .state()
                .targets
                .iter()
                .map(|t| t.connection.id())
                .find(|id| id.as_str().starts_with("colima/"));
            let clients = shell.clients().clone();
            let navigator = shell.navigator();
            let owner = me.downgrade();
            let (page, reason) = (n.page.id(), n.reason.slug());
            let v = cx.new(|cx| {
                NoticeView::new(page, reason, kind, local, clients, navigator, owner, cx)
            });
            cx.default_global::<Notices>().0.insert(key, v.clone());
            v
        }
    };
    // The page's own id stays (`page.pods`, text: the page title), so a flow that opens a page finds it whether the page or its notice
    // is on show (as `shell::notice_view` does for the generic notice).
    Some(
        div()
            .size_full()
            .child(AnyView::from(view))
            .test_id(format!("page.{}", n.page.id()))
            .text(n.page.title())
            .into_any_element(),
    )
}

/// One notice on show: its state, the runner of its effects and the shell it answers to.
pub struct NoticeView {
    page: &'static str,
    reason: &'static str,
    state: NoticeState,
    runner: EffectRunner<NoticeAction>,
    reducer: Arc<dyn Reducer<State = NoticeState, Action = NoticeAction>>,
    shell: WeakEntity<Shell>,
}

impl NoticeView {
    #[allow(clippy::too_many_arguments)]
    fn new(
        page: &'static str,
        reason: &'static str,
        kind: NoticeKind,
        local: Option<desk_model::TargetId>,
        clients: desk_model::DeskClients,
        navigator: desk_state::Navigator,
        shell: WeakEntity<Shell>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut view = Self {
            page,
            reason: match &kind {
                NoticeKind::CommandsHost { .. } => "ssh-host",
                NoticeKind::CommandsCluster { .. } => "cluster",
                _ => reason,
            },
            state: NoticeState::new(kind, local),
            runner: EffectRunner::with_deps(Deps::live(clients).with_navigator(navigator)),
            reducer: Arc::new(reducer()),
            shell,
        };
        view.dispatch(NoticeAction::OnAppear, cx);
        view
    }

    fn dispatch(&mut self, action: NoticeAction, cx: &mut Context<Self>) {
        if let NoticeAction::Delegate(d) = &action {
            let shell_action = match d {
                Delegate::OpenSwitcher => ShellAction::OpenSwitcher,
                Delegate::SelectTarget(id) => ShellAction::SelectTarget(id.clone()),
            };
            let shell = self.shell.clone();
            // After this update: the shell is drawing its window while it asks for this notice, and a press comes later.
            cx.defer(move |cx| {
                shell.update(cx, |s, cx| s.act(shell_action, cx)).ok();
            });
        }
        let effect = self.reducer.reduce(&mut self.state, action);
        self.runner
            .run_effect(effect, cx, |this, action, cx| this.dispatch(action, cx));
        cx.notify();
    }

    fn press(
        &self,
        button: Pressed,
        cx: &mut Context<Self>,
    ) -> impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static {
        let view = cx.entity().downgrade();
        move |_, _, cx| {
            view.update(cx, |this, cx| {
                this.dispatch(NoticeAction::Pressed(button), cx)
            })
            .ok();
        }
    }
}

fn glyph_of(kind: &NoticeKind) -> &'static str {
    match kind {
        NoticeKind::DockerOnCluster { .. } => "box",
        // Kubernetes is `circle.hexagongrid` in the Swift sidebar (`Sidebar.swift:50`); Docker is `shippingbox`; Commands is `terminal`.
        NoticeKind::NoKubernetes { .. } => "compass:circle.hexagongrid",
        NoticeKind::CommandsHost { .. } | NoticeKind::CommandsCluster { .. } => "terminal",
    }
}

impl Render for NoticeView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let prefix = format!("{}.notice", self.page);
        let buttons = self.state.buttons();
        let commands = self.state.commands();
        let is_commands = matches!(
            self.state.kind,
            NoticeKind::CommandsHost { .. } | NoticeKind::CommandsCluster { .. }
        );

        let mut row = div().flex().items_center().gap(px(metrics::S12));
        let mut card_foot = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(metrics::S12));
        let slots = ["primary", "secondary", "tertiary"];
        // The first button is the default one; the Commands card puts its buttons at its foot, the copy on the left, the default on the right.
        let mut built: Vec<(Pressed, AnyElement)> = vec![];
        for (i, (button, label)) in buttons.iter().enumerate() {
            let id = format!("{prefix}.{}", slots[i.min(2)]);
            let creating =
                *button == Pressed::CreateContext && self.state.create == Create::Creating;
            let el = Button::new(
                id.clone(),
                if i == 0 {
                    ButtonRole::Primary
                } else {
                    ButtonRole::Secondary
                },
            )
            .size(ButtonSize::Large)
            .label(label.clone())
            .disabled(creating)
            .on_click(self.press(*button, cx))
            .build(window, cx)
            .test_id(id)
            .text(label.clone())
            .into_any_element();
            built.push((*button, el));
        }
        if is_commands {
            // Copy on the left, the default on the right.
            built.reverse();
            let mut it = built.into_iter();
            let last = it.next_back();
            let mut left = div().flex().items_center().gap(px(metrics::S8));
            for (_, el) in it {
                left = left.child(el);
            }
            card_foot = card_foot.child(left).children(last.map(|(_, e)| e));
        } else {
            for (_, el) in built {
                row = row.child(el);
            }
        }

        let mut col = div()
            .max_w(px(600.0))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(metrics::S12))
            .child(
                div()
                    .size(px(36.0))
                    .rounded(px(10.0))
                    .bg(theme.color(&color::FILL))
                    .flex()
                    .items_center()
                    .justify_center()
                    // The empty-page tile of Swift (`Page.swift:130`: system 20 medium in a 44 tile); this one is 36, so 20 * 36/44.
                    .child(
                        icon(glyph_of(&self.state.kind), 18.0, theme.color(&color::TEXT2))
                            .point(16.4)
                            .weight(Weight::Medium),
                    ),
            )
            .child(
                text_style(div(), TextStyle::Title)
                    .text_color(theme.color(&color::TEXT))
                    .text_center()
                    .child(self.state.title()),
            )
            .child(
                text_style(div(), TextStyle::Body)
                    .text_color(theme.color(&color::TEXT2))
                    .text_center()
                    .child(self.state.line()),
            );

        if is_commands {
            let mut card = div()
                .w(px(560.0))
                .p(px(metrics::S16))
                .rounded(px(metrics::RADIUS_CARD))
                .bg(theme.color(&color::CARD))
                .flex()
                .flex_col()
                .gap(px(metrics::S8));
            if let Some(line) = self.state.context_line() {
                let created = matches!(self.state.create, Create::Created(_));
                card = card.child(
                    text_style(div(), TextStyle::Body)
                        .text_color(theme.color(if created {
                            &color::GREEN_INK
                        } else {
                            &color::TEXT
                        }))
                        .child(line.clone())
                        .test_id(format!("{prefix}.context-line"))
                        .text(line),
                );
            }
            if let Create::Failed(e) = &self.state.create {
                let text = e.plain_text();
                card = card.child(
                    text_style(div(), TextStyle::Body)
                        .text_color(theme.color(&color::RED_INK))
                        .child(text.clone())
                        .test_id(format!("{prefix}.error"))
                        .text(text),
                );
            }
            for (i, (caption, command)) in commands.iter().enumerate() {
                card = card
                    .child(
                        text_style(div(), TextStyle::Caption)
                            .text_color(theme.color(&color::TEXT2))
                            .child(*caption),
                    )
                    .child(
                        div()
                            .px(px(metrics::S12))
                            .py(px(metrics::S8))
                            .rounded(px(8.0))
                            .bg(theme.color(&color::FILL))
                            .child(
                                text_style(div(), TextStyle::Mono)
                                    .text_color(theme.color(&color::TEXT))
                                    .child(command.clone()),
                            )
                            .test_id(format!("{prefix}.command.{}", i + 1))
                            .text(command.clone()),
                    );
            }
            col = col.child(card.child(card_foot));
            if matches!(self.state.kind, NoticeKind::CommandsHost { .. }) {
                let link = Button::new(format!("{prefix}.link"), ButtonRole::Plain)
                    .label("Switch to This Computer")
                    .on_click(self.press(Pressed::SwitchToThisComputer, cx))
                    .build(window, cx)
                    .test_id(format!("{prefix}.link"))
                    .text("Switch to This Computer");
                col = col.child(
                    div()
                        .flex()
                        .items_center()
                        .child(
                            text_style(div(), TextStyle::Caption)
                                .text_color(theme.color(&color::TEXT3))
                                .child("Colima's own commands need a Colima host:"),
                        )
                        .child(link),
                );
            }
        } else {
            col = col.child(row);
        }
        if let Some(foot) = self.state.foot() {
            col = col.child(
                text_style(div(), TextStyle::Caption)
                    .text_color(theme.color(&color::TEXT3))
                    .text_center()
                    .child(foot.clone())
                    .test_id(format!("{prefix}.foot"))
                    .text(foot),
            );
        }
        let title = self.state.title();
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(col)
            .test_id(format!("{prefix}.{}", self.reason))
            .text(title)
    }
}
