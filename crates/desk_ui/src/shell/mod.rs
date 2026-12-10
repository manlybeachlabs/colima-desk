// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The window around the pages: a sidebar with the pages in their groups, a toolbar row and the current page. A minimal placeholder;
//! job U1 replaces everything in `src/shell/`. What must stay: `Shell::new(env, page, window, cx)` and `ShellEnv`, which the app and
//! the picture tool call, and the ids `sidebar.<page>` and `toolbar.target`.

mod sidebar;

use crate::{entry, runtime::EffectRunner, PageEnv, PageId, WorldInfo};
use castle_kit::{test_id::TestIdExt as _, text_style, ThemeExt as _};
use castle_tokens::{color, metrics, TextStyle};
use desk_model::{DeskClients, TargetId};
use desk_state::app::{reduce, AppAction, AppState};
use gpui::{div, prelude::*, px, AnyView, Context, IntoElement, Render, Window};

/// What the shell starts with.
#[derive(Clone)]
pub struct ShellEnv {
    pub clients: DeskClients,
    pub world: WorldInfo,
    /// `--target <id>`: chosen once the targets are loaded.
    pub target: Option<String>,
    /// `--state <name>`: handed to the page.
    pub state: Option<String>,
}

pub struct Shell {
    env: ShellEnv,
    app: AppState,
    page: PageId,
    page_view: AnyView,
    /// The target the page view was built for; the page is built again when the shell's target moves.
    built_for: Option<TargetId>,
    runner: EffectRunner<AppAction>,
    wanted_target: Option<TargetId>,
}

impl Shell {
    pub fn new(env: ShellEnv, page: PageId, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            runner: EffectRunner::new(env.clients.clone()),
            wanted_target: env.target.as_deref().map(TargetId::new),
            page_view: Self::build(&env, page, None, window, cx),
            app: AppState::default(),
            built_for: None,
            env,
            page,
        };
        this.dispatch(AppAction::Load, cx);
        this
    }

    fn build(
        env: &ShellEnv,
        page: PageId,
        target: Option<TargetId>,
        window: &mut Window,
        cx: &mut gpui::App,
    ) -> AnyView {
        let page_env = PageEnv {
            clients: env.clients.clone(),
            world: env.world.clone(),
            target,
            state: env.state.clone(),
        };
        (entry(page).view)(&page_env, window, cx)
    }

    pub fn page(&self) -> PageId {
        self.page
    }

    fn dispatch(&mut self, action: AppAction, cx: &mut Context<Self>) {
        let loaded = matches!(action, AppAction::Loaded(Ok(_)));
        let effects = reduce(&mut self.app, action);
        self.runner
            .run(effects, cx, |this, action, cx| this.dispatch(action, cx));
        if loaded {
            if let Some(id) = self.wanted_target.take() {
                self.dispatch(AppAction::SelectTarget(id), cx);
            }
        }
        cx.notify();
    }

    /// Shows a page (a sidebar press). The page is built again so it starts on the target the shell has chosen.
    pub fn show(&mut self, page: PageId, window: &mut Window, cx: &mut Context<Self>) {
        self.page = page;
        self.built_for = self.app.target.clone();
        self.page_view = Self::build(&self.env, page, self.built_for.clone(), window, cx);
        cx.notify();
    }

    fn target_name(&self) -> String {
        self.app
            .selected()
            .map(|t| t.connection.name.clone())
            .unwrap_or_else(|| "No target".to_string())
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.built_for != self.app.target {
            self.show(self.page, window, cx);
        }
        let theme = cx.theme();
        let sidebar = sidebar::render(self.page, window, cx);
        let target = self.target_name();
        let toolbar = div()
            .h(px(metrics::size::CONTROL_REGULAR + 2.0 * metrics::S12))
            .flex_none()
            .px(px(metrics::size::PAGE_MARGIN))
            .flex()
            .items_center()
            .justify_between()
            .border_b(px(metrics::size::HAIRLINE))
            .border_color(theme.color(&color::SEP))
            .child(
                text_style(div(), TextStyle::BodyMedium)
                    .text_color(theme.color(&color::TEXT))
                    .child(self.page.title()),
            )
            .child(
                text_style(div(), TextStyle::Body)
                    .px(px(metrics::S12))
                    .h(px(metrics::size::CONTROL_SMALL))
                    .flex()
                    .items_center()
                    .rounded(px(metrics::RADIUS_CONTROL))
                    .bg(theme.color(&color::CONTROL))
                    .text_color(theme.color(&color::TEXT))
                    .child(target.clone())
                    .test_id("toolbar.target")
                    .text(target),
            )
            .test_id("toolbar");
        div()
            .size_full()
            .flex()
            .bg(theme.color(&color::WIN))
            .child(sidebar)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(toolbar)
                    .child(div().flex_1().min_h_0().child(self.page_view.clone())),
            )
    }
}
