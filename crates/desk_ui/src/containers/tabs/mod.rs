// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The four tabs of the detail pane that job u7-containers-tabs fills: Logs, Terminal, Stats and Files. Each is a module with the same
//! fixed constructor:
//!
//! ```ignore
//! pub fn view(ctx: TabContext, window: &mut Window, cx: &mut App) -> AnyView
//! ```
//!
//! The page builds the view once for a container and tab and keeps it while both stay the same (so a log stream lives as long as the
//! tab shows), and builds a new one when the person chooses another container or tab (the old view is dropped, which stops its streams).
//! The view fills the whole body of the pane under the tab bar; its root should be `size_full()`.

use desk_model::{Container, DeskClients, TargetId};

pub mod files;
pub mod logs;
pub mod stats;
pub mod terminal;

/// What a tab needs to know.
#[derive(Clone)]
pub struct TabContext {
    pub clients: DeskClients,
    pub target: TargetId,
    /// The host name when the target is an SSH host.
    pub host: Option<String>,
    pub container: Container,
}

/// A plain placeholder line shared by the four modules until their job fills them.
pub(crate) fn placeholder(
    title: &'static str,
    id: &'static str,
    ctx: &TabContext,
    cx: &mut gpui::App,
) -> gpui::AnyView {
    use castle_kit::{test_id::TestIdExt as _, text_style, ThemeExt as _};
    use castle_tokens::{color, TextStyle};
    use gpui::{div, prelude::*, px, Context, IntoElement, Render, SharedString, Window};
    struct P {
        text: SharedString,
        id: &'static str,
    }
    impl Render for P {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let theme = cx.theme();
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .p(px(16.0))
                .child(
                    text_style(div(), TextStyle::Body)
                        .text_color(theme.color(&color::TEXT3))
                        .child(self.text.clone()),
                )
                .test_id(self.id)
                .text(self.text.clone())
        }
    }
    let text: SharedString = format!(
        "{title} of {} comes with the next build.",
        ctx.container.name
    )
    .into();
    cx.new(|_| P { text, id }).into()
}
