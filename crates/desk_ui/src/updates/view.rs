// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Software Update window's view.

use super::model::{self, Act, Screen, COLUMN_GAP, FOOT_GAP, ICON, ICON_GAP, PAD};
use super::notes::{self, Block, Span};
use super::{Problem, Release, Snapshot, Stage, UpdatesPort};
use castle_kit::status_mark::{status_shape, StatusShape};
use castle_kit::{
    checkbox, scroll_area, test_id::TestIdExt as _, text_style, Button, ButtonRole, ButtonSize,
    CheckState, Theme, ThemeExt as _,
};
use castle_tokens::{color, metrics, TextStyle};
use gpui::{
    div, prelude::*, px, AnyElement, App, ClickEvent, Context, FocusHandle, FontWeight,
    HighlightStyle, InteractiveText, IntoElement, KeyDownEvent, Render, ScrollHandle, SharedString,
    StyledText, UnderlineStyle, Window,
};
use std::rc::Rc;
use std::sync::Arc;

const NOTES_MIN_HEIGHT: f32 = 96.0;

pub struct UpdateView {
    port: Arc<dyn UpdatesPort>,
    quit: Rc<dyn Fn(&mut App)>,
    snap: Snapshot,
    /// A manual check this window started has not answered yet.
    checking: bool,
    /// What a call of this window failed with.
    problem: Option<Problem>,
    scroll: ScrollHandle,
    focus: FocusHandle,
    /// The window size last asked of the platform for the screen showing (updates-S17: the window sizes to its screen).
    asked_size: Option<(f32, f32)>,
}

impl UpdateView {
    pub fn new(
        port: Arc<dyn UpdatesPort>,
        quit: Rc<dyn Fn(&mut App)>,
        check: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        // The port's status never waits (it reads what the updater told last), so this returns at once.
        let snap = futures_lite::future::block_on(port.status());
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        // The window's own close button answers as Esc does: Remind Me Later on a found or ready update (updates-S18).
        {
            let this = cx.entity().downgrade();
            window.on_window_should_close(cx, move |_, cx| {
                let _ = this.update(cx, |view, cx| view.closed_by_the_title_bar(cx));
                true
            });
        }
        let rx = port.changes();
        cx.spawn(async move |this, cx| {
            while let Ok(next) = rx.recv().await {
                if this
                    .update(cx, |view, cx| {
                        view.snap = next;
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        let mut view = Self {
            port,
            quit,
            snap,
            checking: false,
            problem: None,
            scroll: ScrollHandle::new(),
            focus,
            asked_size: None,
        };
        if check {
            view.start_check(cx);
        }
        view
    }

    fn closed_by_the_title_bar(&mut self, cx: &mut Context<Self>) {
        if matches!(self.screen(), Screen::Found { .. } | Screen::Ready { .. }) {
            let port = self.port.clone();
            cx.spawn(async move |_, _| {
                let _ = port.remind_later().await;
            })
            .detach();
        }
    }

    pub fn screen(&self) -> Screen {
        Screen::of(&self.snap, self.checking, self.problem.as_ref())
    }

    /// The window this screen needs, measured with the window's own text (updates-S17).
    pub fn wanted_size(&self, window: &Window) -> (f32, f32) {
        self.screen().window_size(&|text, style, width| {
            castle_kit::text_fit::text_lines(window, text, style, width)
        })
    }

    /// Makes the window the size of the screen it shows. The platform keeps the window's top-left corner when it changes size.
    fn fit_window(&mut self, window: &mut Window) {
        let want = self.wanted_size(window);
        if self.asked_size == Some(want) {
            return;
        }
        self.asked_size = Some(want);
        let now = window.viewport_size();
        if (f32::from(now.width) - want.0).abs() > 0.5
            || (f32::from(now.height) - want.1).abs() > 0.5
        {
            window.resize(gpui::size(px(want.0), px(want.1)));
        }
    }

    /// Check for Updates…: asks the updater unless an update is already found or on its way (then that is what the window shows).
    pub fn start_check(&mut self, cx: &mut Context<Self>) {
        self.problem = None;
        let settled = matches!(
            self.snap.stage,
            Stage::Idle | Stage::UpToDate | Stage::Failed(_)
        );
        if !self.snap.can_update || !settled || self.checking {
            cx.notify();
            return;
        }
        self.checking = true;
        let port = self.port.clone();
        cx.spawn(async move |this, cx| {
            let result = port.check().await;
            let _ = this.update(cx, |view, cx| {
                view.checking = false;
                match result {
                    Ok(snap) => view.snap = snap,
                    Err(p) => view.problem = Some(p),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Does what a button (or Return, or Esc) asks.
    pub fn act(&mut self, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        let port = self.port.clone();
        let release = self.snap.release().map(|r| r.version.clone());
        match act {
            Act::Skip => {
                cx.spawn(async move |_, _| {
                    if let Some(version) = release {
                        let _ = port.skip_version(&version).await;
                    }
                })
                .detach();
                window.remove_window();
            }
            Act::Remind | Act::Later => {
                cx.spawn(async move |_, _| {
                    let _ = port.remind_later().await;
                })
                .detach();
                window.remove_window();
            }
            Act::Install => self.call(
                cx,
                move |port| async move { port.download().await.map(drop) },
            ),
            Act::Cancel => {
                if matches!(self.snap.stage, Stage::Downloading { .. }) {
                    self.call(cx, move |port| async move {
                        port.cancel_download().await.map(drop)
                    });
                } else {
                    window.remove_window();
                }
            }
            Act::InstallAndRelaunch => {
                let quit = self.quit.clone();
                cx.spawn(
                    async move |this, cx| match port.install_and_restart().await {
                        Ok(()) => {
                            cx.update(|cx| quit(cx));
                        }
                        Err(p) => {
                            let _ = this.update(cx, |view, cx| {
                                view.problem = Some(p);
                                cx.notify();
                            });
                        }
                    },
                )
                .detach();
            }
            Act::Ok => {
                self.problem = None;
                window.remove_window();
            }
        }
    }

    /// A call whose failure is shown as the Error screen.
    fn call<F, Fut>(&mut self, cx: &mut Context<Self>, make: F)
    where
        F: FnOnce(Arc<dyn UpdatesPort>) -> Fut + 'static,
        Fut: std::future::Future<Output = Result<(), Problem>> + 'static,
    {
        let fut = make(self.port.clone());
        cx.spawn(async move |this, cx| {
            if let Err(p) = fut.await {
                let _ = this.update(cx, |view, cx| {
                    view.problem = Some(p);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// The checkbox pressed, for a test (the press itself needs a mouse).
    pub fn set_auto_download_for_test(&mut self, on: bool, cx: &mut Context<Self>) {
        self.set_auto_download(on, cx);
    }

    fn set_auto_download(&mut self, on: bool, cx: &mut Context<Self>) {
        // The box answers at once; the updater's own answer follows on the status stream.
        self.snap.automatic_downloads = on;
        let port = self.port.clone();
        cx.spawn(async move |_, _| {
            let _ = port.set_automatic_downloads(on).await;
        })
        .detach();
        cx.notify();
    }
}

fn press(
    this: &gpui::WeakEntity<UpdateView>,
    act: Act,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let this = this.clone();
    move |_, window, cx| {
        let _ = this.update(cx, |view, cx| view.act(act, window, cx));
    }
}

/// One line of the notes as styled text with its links.
fn styled_line(
    id: String,
    spans: &[Span],
    base_weight: Option<FontWeight>,
    theme: &Theme,
) -> AnyElement {
    let mut text = String::new();
    let mut highlights = vec![];
    let mut links: Vec<(std::ops::Range<usize>, String)> = vec![];
    for span in spans {
        let start = text.len();
        text.push_str(span.text());
        let range = start..text.len();
        match span {
            Span::Text(_) => {}
            Span::Bold(_) => highlights.push((
                range,
                HighlightStyle {
                    font_weight: Some(FontWeight::SEMIBOLD),
                    ..Default::default()
                },
            )),
            Span::Code(_) => highlights.push((
                range,
                HighlightStyle {
                    color: Some(theme.color(&color::TEXT2)),
                    background_color: Some(theme.color(&color::FILL)),
                    ..Default::default()
                },
            )),
            Span::Link { url, .. } => {
                highlights.push((
                    range.clone(),
                    HighlightStyle {
                        color: Some(theme.color(&color::LINK)),
                        underline: Some(UnderlineStyle {
                            thickness: px(1.0),
                            color: Some(theme.color(&color::LINK)),
                            wavy: false,
                        }),
                        ..Default::default()
                    },
                ));
                links.push((range, url.clone()));
            }
        }
    }
    let _ = base_weight;
    let styled = StyledText::new(SharedString::from(text)).with_highlights(highlights);
    if links.is_empty() {
        return styled.into_any_element();
    }
    let ranges = links.iter().map(|(r, _)| r.clone()).collect();
    let urls: Vec<String> = links.into_iter().map(|(_, u)| u).collect();
    InteractiveText::new(SharedString::from(id), styled)
        .on_click(ranges, move |i, _window, cx| {
            if let Some(url) = urls.get(i) {
                crate::open_link(cx, url);
            }
        })
        .into_any_element()
}

fn notes_box(release: &Release, scroll: &ScrollHandle, theme: &Theme) -> AnyElement {
    let blocks = notes::parse_notes(&release.notes_markdown, &release.notes_html);
    let plain: String = blocks
        .iter()
        .map(|b| b.spans().iter().map(Span::text).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n");
    let mut rows: Vec<AnyElement> = vec![];
    for (i, block) in blocks.iter().enumerate() {
        let id = format!("update.notes.line.{i}");
        let line = styled_line(id, block.spans(), None, theme);
        rows.push(match block {
            Block::Heading(..) => text_style(div(), TextStyle::BodySemibold)
                .text_color(theme.color(&color::TEXT))
                .mt(px(if i == 0 { 0.0 } else { 6.0 }))
                .child(line)
                .into_any_element(),
            Block::Bullet(_) => div()
                .flex()
                .flex_row()
                .gap(px(8.0))
                .pl(px(4.0))
                .child(
                    text_style(div(), TextStyle::Body)
                        .flex_none()
                        .text_color(theme.color(&color::TEXT3))
                        .child("•"),
                )
                .child(
                    text_style(div(), TextStyle::Body)
                        .flex_1()
                        .min_w_0()
                        .text_color(theme.color(&color::TEXT))
                        .child(line),
                )
                .into_any_element(),
            Block::Paragraph(_) => text_style(div(), TextStyle::Body)
                .text_color(theme.color(&color::TEXT))
                .child(line)
                .into_any_element(),
        });
    }
    if rows.is_empty() {
        rows.push(
            text_style(div(), TextStyle::Body)
                .text_color(theme.color(&color::TEXT3))
                .child(model::NO_NOTES)
                .into_any_element(),
        );
    }
    let fill = theme.color(&color::CARD);
    div()
        .w_full()
        .flex_1()
        .min_h(px(NOTES_MIN_HEIGHT))
        .rounded(px(metrics::RADIUS_CONTROL))
        .border(px(castle_tokens::metrics::size::HAIRLINE))
        .border_color(theme.color(&color::SEP))
        .bg(fill)
        .overflow_hidden()
        .child(scroll_area(
            "update.notes-scroll",
            scroll,
            Some(fill),
            [div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .px(px(12.0))
                .py(px(10.0))
                .children(rows)
                .into_any_element()],
        ))
        .test_id("update.notes")
        .text(plain)
        .into_any_element()
}

fn bar(percent: u8, theme: &Theme) -> gpui::Div {
    let f = (f32::from(percent) / 100.0).clamp(0.0, 1.0);
    div()
        .h(px(6.0))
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

impl Render for UpdateView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.fit_window(window);
        let theme = cx.theme();
        let me = cx.entity().downgrade();
        let screen = self.screen();
        let title = text_style(div(), TextStyle::CalloutSemibold)
            .text_color(theme.color(&color::TEXT))
            .child(screen.title())
            .test_id("update.title")
            .text(screen.title());
        let mut column = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(px(COLUMN_GAP))
            .child(title);
        if let Some(message) = screen.message() {
            column = column.child(
                text_style(div(), TextStyle::Body)
                    .text_color(theme.color(&color::TEXT2))
                    .child(message.clone())
                    .test_id("update.message")
                    .text(message),
            );
        }
        match &screen {
            Screen::Checking | Screen::Installing { .. } => {
                column = column.child(div().pt(px(6.0)).child(status_shape(
                    StatusShape::Arc,
                    18.0,
                    false,
                    1.0,
                    "update.spinner",
                    &theme,
                )));
            }
            Screen::Downloading { release, percent } => {
                column = column.child(
                    div()
                        .pt(px(8.0))
                        .child(bar(*percent, &theme))
                        .test_id("update.progress")
                        .text(format!("{percent}% of {}", model::megabytes(release.size))),
                );
            }
            Screen::Found {
                release,
                auto_download,
                ..
            } => {
                column = column
                    .child(
                        text_style(div(), TextStyle::BodySemibold)
                            .pt(px(4.0))
                            .text_color(theme.color(&color::TEXT))
                            .child(model::NOTES_HEADING),
                    )
                    .child(notes_box(release, &self.scroll, &theme));
                let on = *auto_download;
                let toggle_me = me.clone();
                let toggle: castle_kit::interaction::Toggle = Rc::new(move |value, _, cx| {
                    let _ = toggle_me.update(cx, |view, cx| view.set_auto_download(value, cx));
                });
                column = column.child(
                    div().pt(px(4.0)).child(
                        checkbox(
                            "update-auto-download",
                            model::AUTO_DOWNLOAD,
                            on,
                            CheckState::default(),
                            &theme,
                            window,
                            cx,
                            toggle,
                        )
                        .test_id("update.auto-download")
                        .focus_of("update-auto-download")
                        .text(if on { "on" } else { "off" }),
                    ),
                );
            }
            _ => {}
        }
        // The foot: Skip stands apart at the left, the rest at the right, the default filled.
        let mut foot = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .flex_none();
        let buttons = screen.buttons();
        for (i, b) in buttons.iter().enumerate() {
            let role = if b.default {
                ButtonRole::Primary
            } else {
                ButtonRole::Secondary
            };
            let button = Button::new(SharedString::from(b.id), role)
                .size(ButtonSize::Small)
                .label(b.label)
                .on_click(press(&me, b.act))
                .build(window, cx);
            if b.act == Act::Skip {
                foot = foot.child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_row()
                        .child(div().child(button.test_id(b.id).text(b.label))),
                );
            } else {
                if i == 0 {
                    foot = foot.child(div().flex_1());
                }
                foot = foot.child(div().child(button.test_id(b.id).text(b.label)));
            }
        }
        let icon = crate::settings::ui::app_icon(ICON);
        // The icon stands at the left, at the top, with the words beside it (Sparkle's layout); the notes of the found screen grow.
        let body = div()
            .flex()
            .flex_row()
            .flex_1()
            .min_h_0()
            .gap(px(ICON_GAP))
            .child(div().flex_none().self_start().child(icon))
            .child(column);
        let focus = self.focus.clone();
        let screen_id = screen.id();
        let me_keys = me.clone();
        let screen_for_keys = screen.clone();
        div()
            .id("update.window")
            .track_focus(&focus)
            .size_full()
            .flex()
            .flex_col()
            .gap(px(FOOT_GAP))
            .p(px(PAD))
            .bg(theme.color(&color::PAGE))
            .text_color(theme.color(&color::TEXT))
            .child(body)
            .child(foot)
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                let k = &event.keystroke;
                if castle_kit::key_chord::command_like(&k.modifiers) {
                    return;
                }
                let act = match k.key.as_str() {
                    "enter" => screen_for_keys.default_act(),
                    "escape" => screen_for_keys.dismiss_act(),
                    _ => None,
                };
                if let Some(act) = act {
                    cx.stop_propagation();
                    let _ = me_keys.update(cx, |view, cx| view.act(act, window, cx));
                }
            })
            .test_id(screen_id)
    }
}
