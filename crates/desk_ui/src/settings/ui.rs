// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! Small pieces the pages of this job share (Settings, First run, About, Monitor, Commands): a titled group card, the loading line, the
//! error screen, the toast and a copy to the clipboard. Kept in one place so the five pages look alike.

use castle_kit::{
    charts::indeterminate_meter, text_style, Button, ButtonRole, ButtonSize, EmptyState, Theme,
};
use castle_tokens::{color, metrics, TextStyle};
use gpui::{
    div, img, prelude::*, px, AnyElement, App, ClickEvent, ClipboardItem, Div, Image, ImageFormat,
    ObjectFit, SharedString, Window,
};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

/// The Colima Desk app icon: the Swift app's AppIcon (`assets/colima-desk.png`, 512 px; the same picture is shipped as
/// `colima-desk.svg` and in the hicolor sizes). GPUI's `svg()` paints one colour, so the app draws the picture itself.
static APP_ICON: &[u8] = include_bytes!("../../../../assets/colima-desk.png");

/// The app icon at `size` points (About and First run).
pub fn app_icon(size: f32) -> impl IntoElement {
    static IMAGE: OnceLock<Arc<Image>> = OnceLock::new();
    let image = IMAGE
        .get_or_init(|| Arc::new(Image::from_bytes(ImageFormat::Png, APP_ICON.to_vec())))
        .clone();
    img(image)
        .size(px(size))
        .flex_none()
        .object_fit(ObjectFit::Contain)
}

/// The page's clock sleeps on GPUI's executor, so a test that parks the app sees the poll and the chart tick as its own tasks
/// (the system clock's timer thread would make a headless test non-deterministic).
pub struct GpuiClock {
    executor: gpui::BackgroundExecutor,
    start: std::time::Instant,
}

impl GpuiClock {
    pub fn new(cx: &App) -> Self {
        Self {
            executor: cx.background_executor().clone(),
            start: std::time::Instant::now(),
        }
    }
}

impl desk_state::deps::Clock for GpuiClock {
    fn now(&self) -> Duration {
        self.start.elapsed()
    }
    fn sleep(&self, duration: Duration) -> desk_state::effect::BoxFuture<()> {
        let timer = self.executor.timer(duration);
        Box::pin(timer)
    }
}

/// A section: a small title over a card (the Settings look of the Swift `FormGroup`).
pub fn group(title: &str, theme: &Theme, rows: Vec<AnyElement>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(metrics::S4))
        .w_full()
        .child(
            div().pl(px(metrics::S4)).child(
                text_style(div(), TextStyle::CaptionSemibold)
                    .text_color(theme.color(&color::TEXT2))
                    .child(title.to_string()),
            ),
        )
        .child(
            div()
                .w_full()
                .flex()
                .flex_col()
                .overflow_hidden()
                .rounded(px(metrics::RADIUS_CARD))
                .bg(theme.color(&color::CARD))
                .border(px(0.5))
                .border_color(theme.color(&color::SEP))
                .children(rows),
        )
}

/// The page's loading line: the indeterminate bar over the words, centred.
pub fn loading(id: &'static str, words: &str, theme: &Theme) -> AnyElement {
    use castle_kit::test_id::TestIdExt as _;
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(metrics::S12))
        .child(
            div()
                .w(px(160.0))
                .child(indeterminate_meter(id, 6.0, theme)),
        )
        .child(
            text_style(div(), TextStyle::Body)
                .text_color(theme.color(&color::TEXT2))
                .child(words.to_string()),
        )
        .test_id(id)
        .text(words.to_string())
        .into_any_element()
}

/// The error screen: a title, the sentence, the recovery line and Try Again.
pub fn error_screen(
    id: &'static str,
    title: &str,
    sentence: &str,
    recovery: Option<&str>,
    on_retry: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    use castle_kit::test_id::TestIdExt as _;
    let message = match recovery {
        Some(r) => format!("{sentence}. {r}."),
        None => format!("{sentence}."),
    };
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .child(
            EmptyState::new(id, title.to_string())
                .glyph("octagon-x")
                .message(message)
                .action("Try Again", on_retry),
        )
        .test_id(id)
        .text(title.to_string())
        .into_any_element()
}

/// The toast at the foot of the page, over the content.
pub fn toast_overlay(text: &str, theme: &Theme) -> AnyElement {
    use castle_kit::test_id::TestIdExt as _;
    div()
        .absolute()
        .left_0()
        .right_0()
        .bottom(px(metrics::S24))
        .flex()
        .justify_center()
        .child(
            div()
                .child(castle_kit::toast(text.to_string(), theme))
                .test_id("page.toast")
                .text(text.to_string()),
        )
        .into_any_element()
}

/// A small secondary button with a test id.
pub fn small_button(
    id: impl Into<SharedString>,
    label: &str,
    role: ButtonRole,
    window: &mut Window,
    cx: &mut App,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    use castle_kit::test_id::TestIdExt as _;
    let id: SharedString = id.into();
    Button::new(id.clone(), role)
        .size(ButtonSize::Small)
        .label(label.to_string())
        .on_click(on_click)
        .build(window, cx)
        .test_id(id)
        .text(label.to_string())
        .into_any_element()
}

/// A small button with a glyph before its label (Copy shows the copy glyph, Copied a check).
pub fn small_button_glyph(
    id: impl Into<SharedString>,
    label: &str,
    glyph: &'static str,
    role: ButtonRole,
    window: &mut Window,
    cx: &mut App,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    use castle_kit::test_id::TestIdExt as _;
    let id: SharedString = id.into();
    Button::new(id.clone(), role)
        .size(ButtonSize::Small)
        .glyph(glyph)
        .label(label.to_string())
        .on_click(on_click)
        .build(window, cx)
        .test_id(id)
        .text(label.to_string())
        .into_any_element()
}

/// Puts text on the clipboard (the shell's clipboard on every platform: GPUI's).
pub fn copy_to_clipboard(cx: &mut App, text: &str) {
    cx.write_to_clipboard(ClipboardItem::new_string(text.to_string()));
}

/// A quiet grey note.
pub fn quiet_note(text: impl Into<SharedString>, theme: &Theme) -> Div {
    div().w_full().child(
        text_style(div(), TextStyle::Body)
            .text_color(theme.color(&color::TEXT2))
            .child(text.into()),
    )
}

/// The page's own colour behind everything.
pub fn page_bg(theme: &Theme) -> gpui::Hsla {
    theme.color(&color::PAGE)
}
