// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! Notices: the banner, the inline row and the flow line. Mac twin: `Components/Notice.swift` (`Notice`, `EmptyState`) and
//! `NoticeSystem.swift` (`NoticeBanner`, `InlineNoticeRow`, `NoticeLine`). Info is one grey line with no icon; a warning has the
//! triangle in the attention colour; an error the octagon in red; "needs you" the accent bell. Every banner sits on `groundHover`,
//! radius 10, padding 12 x 8; only the icon carries colour. At most two actions show, the last one the filled (secondary) button.

use crate::{icon, text_style, text_width, Button, ButtonRole, ButtonSize, ThemeExt as _};
use castle_tokens::{color, Radius, TextStyle};
use gpui::{
    div, prelude::*, px, AnyElement, App, ClickEvent, ElementId, IntoElement, SharedString, Window,
};
use std::rc::Rc;

/// A click handler, shared (one is kept by the element and cloned into its buttons).
pub type ClickFn = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// The three kinds of the transcript notice and the inline row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeKind {
    Info,
    Warning,
    Error,
}

/// The banner's four looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BannerVariant {
    Info,
    Warning,
    Error,
    NeedsYou,
}

impl BannerVariant {
    pub const ALL: [BannerVariant; 4] = [
        BannerVariant::Info,
        BannerVariant::Warning,
        BannerVariant::Error,
        BannerVariant::NeedsYou,
    ];

    /// Pure information is one quiet grey line with no icon.
    pub fn is_quiet(self) -> bool {
        self == BannerVariant::Info
    }

    pub fn glyph(self) -> &'static str {
        match self {
            BannerVariant::Info => "info",
            BannerVariant::Warning => "triangle-alert-fill",
            BannerVariant::Error => "octagon-x-fill:xmark.circle.fill",
            // `person.crop.circle.badge.exclamationmark` (KIT-M5).
            BannerVariant::NeedsYou => "user-circle-badge-alert",
        }
    }

    /// The filled marks of the transcript notice (the banner uses the same ones: `NoticeSystem.swift:423-432`).
    pub fn filled_glyph(self) -> &'static str {
        self.glyph()
    }

    fn ink(self) -> &'static castle_tokens::ColorToken {
        match self {
            BannerVariant::Info => &color::TEXT3,
            BannerVariant::Warning => &color::ORANGE,
            BannerVariant::Error => &color::RED,
            BannerVariant::NeedsYou => &color::TEXT2,
        }
    }
}

/// The one quiet line of an info notice: the title, then the message, with a full stop added when the title has none (`infoLine`).
pub fn info_line(title: &str, message: Option<&str>) -> String {
    match message {
        None => title.to_string(),
        Some(m) if title.chars().last().is_none_or(|c| ".!?:".contains(c)) => {
            format!("{title} {m}")
        }
        Some(m) => format!("{title}. {m}"),
    }
}

/// One action of a banner.
#[derive(Clone)]
pub struct BannerAction {
    pub title: SharedString,
    /// The one filled button; Return answers it.
    pub is_default: bool,
    pub busy: bool,
    pub on_click: ClickFn,
    /// The element id of the button for scripted runs (none: the button is not named).
    pub test_id: Option<SharedString>,
}

impl BannerAction {
    /// Names the button for a scripted run.
    pub fn with_test_id(mut self, id: impl Into<SharedString>) -> Self {
        self.test_id = Some(id.into());
        self
    }
    pub fn new(
        title: impl Into<SharedString>,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            title: title.into(),
            is_default: false,
            busy: false,
            on_click: Rc::new(on_click),
            test_id: None,
        }
    }
    pub fn default_action(mut self, on: bool) -> Self {
        self.is_default = on;
        self
    }
}

/// The banner: stays until its cause ends or the person dismisses it.
#[derive(IntoElement)]
pub struct NoticeBanner {
    id: ElementId,
    variant: BannerVariant,
    title: SharedString,
    detail: Option<SharedString>,
    actions: Vec<BannerAction>,
    on_dismiss: Option<ClickFn>,
    notice: bool,
    available: Option<f32>,
}

impl NoticeBanner {
    pub fn new(
        id: impl Into<ElementId>,
        variant: BannerVariant,
        title: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            variant,
            title: title.into(),
            detail: None,
            actions: Vec::new(),
            on_dismiss: None,
            notice: false,
            available: None,
        }
    }
    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }
    /// At most two actions show (the first quiet, the last the filled one).
    pub fn actions(mut self, actions: Vec<BannerAction>) -> Self {
        self.actions = actions.into_iter().take(2).collect();
        self
    }
    pub fn on_dismiss(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_dismiss = Some(Rc::new(f));
        self
    }
    /// The look of the transcript's `Notice` (the line above the message box): a filled mark and a title in body weight (emphasis when it has
    /// a message under it), not the banner's emphasis.
    pub fn as_notice(mut self) -> Self {
        self.notice = true;
        self
    }
    /// The width the banner has. Given, a banner whose words and buttons do not fit on one line puts the buttons under the words.
    pub fn available_width(mut self, width: f32) -> Self {
        self.available = Some(width);
        self
    }
    /// Same as `available_width` (the name KIT-C4 used).
    pub fn fit_width(self, width: f32) -> Self {
        self.available_width(width)
    }
    /// The number of actions drawn.
    pub fn action_count(&self) -> usize {
        self.actions.len()
    }
}

impl RenderOnce for NoticeBanner {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let quiet = self.variant.is_quiet();
        let words = if quiet {
            text_style(div(), TextStyle::Caption)
                .text_color(theme.color(&color::TEXT2))
                .child(SharedString::from(info_line(
                    &self.title,
                    self.detail.as_deref(),
                )))
        } else {
            let title_style = if self.notice && self.detail.is_none() {
                TextStyle::Body
            } else {
                TextStyle::BodyMedium
            };
            let mut col = div().flex().flex_col().gap(px(2.0)).child(
                text_style(div(), title_style)
                    .text_color(theme.color(&color::TEXT))
                    .child(self.title.clone()),
            );
            if let Some(detail) = &self.detail {
                col = col.child(
                    text_style(div(), TextStyle::Caption)
                        .text_color(theme.color(&color::TEXT2))
                        .child(detail.clone()),
                );
            }
            col
        };
        // Two or one lines: when `available_width` is given and the words and buttons do not fit on one line, the buttons go under the
        // words (the Mac's `ViewThatFits`: row first, else a column with the dismiss mark at the top right).
        let stacked = self.available.is_some_and(|avail| {
            let words_w = text_width(
                window,
                &if quiet {
                    info_line(&self.title, self.detail.as_deref())
                } else {
                    self.title.to_string()
                },
                if quiet {
                    TextStyle::Caption
                } else if self.notice && self.detail.is_none() {
                    TextStyle::Body
                } else {
                    TextStyle::BodyMedium
                },
            );
            let buttons_w: f32 = self
                .actions
                .iter()
                .map(|a| text_width(window, &a.title, TextStyle::Caption) + 16.0)
                .sum::<f32>()
                + 12.0 * self.actions.len().saturating_sub(1) as f32;
            let icon_w = if quiet { 0.0 } else { 24.0 };
            let dismiss_w = if self.on_dismiss.is_some() {
                8.0 + 24.0
            } else {
                0.0
            };
            let gaps = if self.actions.is_empty() { 0.0 } else { 8.0 };
            24.0 + icon_w + words_w + gaps + buttons_w + dismiss_w > avail
        }) && !self.actions.is_empty();
        let mut row = div()
            .id(self.id.clone())
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .px(px(12.0))
            .py(px(8.0))
            .rounded(crate::surface::radius_px(Radius::Card))
            .bg(theme.color(&color::HOVER));
        let mark = (!quiet).then(|| {
            div().w(px(16.0)).flex_none().flex().justify_center().child(
                icon(
                    if self.notice {
                        self.variant.filled_glyph()
                    } else {
                        self.variant.glyph()
                    },
                    14.0,
                    theme.color(self.variant.ink()),
                )
                .point(13.0),
            )
        });
        let last = self.actions.len().saturating_sub(1);
        let mut buttons = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(12.0))
            .flex_none();
        for (i, action) in self.actions.iter().enumerate() {
            let handler = action.on_click.clone();
            let role = if i == last {
                ButtonRole::Secondary
            } else {
                ButtonRole::Plain
            };
            let button = Button::new(
                ElementId::NamedInteger(format!("{}-action", self.id).into(), i as u64),
                role,
            )
            .size(ButtonSize::Small)
            .label(action.title.clone())
            .quiet_ink(quiet)
            .quiet_on_text_edge(true)
            .loading(action.busy)
            .on_click(move |e, w, c| handler(e, w, c));
            buttons = match &action.test_id {
                Some(id) => buttons.child(
                    crate::test_id::TestIdExt::test_id(div().child(button), id.clone())
                        .text(action.title.clone()),
                ),
                None => buttons.child(button),
            };
        }
        let dismiss = self.on_dismiss.map(|dismiss| {
            Button::new(
                ElementId::NamedInteger(format!("{}-dismiss", self.id).into(), 0),
                ButtonRole::Icon,
            )
            .size(ButtonSize::Small)
            .glyph("x")
            .tip("Dismiss")
            .on_click(move |e, w, c| dismiss(e, w, c))
            .build(window, cx)
        });
        if stacked {
            let mut top = div().w_full().flex().flex_row().items_start().gap(px(8.0));
            if let Some(m) = mark {
                top = top.child(m);
            }
            top = top.child(div().flex_1().min_w(px(0.0)).child(words));
            if let Some(d) = dismiss {
                top = top.child(d);
            }
            let pad = if quiet { 0.0 } else { 24.0 };
            return row
                .flex_col()
                .items_start()
                .child(top)
                .child(div().pl(px(pad)).child(buttons));
        }
        if let Some(m) = mark {
            row = row.child(m);
        }
        row = row
            .child(div().flex_1().min_w(px(0.0)).child(words))
            .child(buttons);
        if let Some(d) = dismiss {
            row = row.child(d);
        }
        row
    }
}

/// The notice row of the transcript (Mac `Notice.swift`): every kind sits on `groundHover`; info is one grey secondary line with no
/// icon; a warning has the triangle in the attention colour and an error the octagon mark in red, each with a title in body ink.
pub fn notice_row(kind: NoticeKind, text: impl Into<SharedString>, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let base = div()
        .w_full()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .px(px(12.0))
        .py(px(8.0))
        .rounded(crate::surface::radius_px(Radius::Card))
        .bg(theme.color(&color::HOVER));
    match kind {
        NoticeKind::Info => base
            .child(
                text_style(div(), TextStyle::Caption)
                    .flex_1()
                    .min_w(px(0.0))
                    .text_color(theme.color(&color::TEXT2))
                    .child(text.into()),
            )
            .into_any_element(),
        NoticeKind::Warning | NoticeKind::Error => {
            let (mark, tone) = if kind == NoticeKind::Warning {
                ("triangle-alert-fill", &color::ORANGE)
            } else {
                ("octagon-x-fill:xmark.circle.fill", &color::RED)
            };
            base.child(icon(mark, 14.0, theme.color(tone)).point(13.0))
                .child(
                    text_style(div(), TextStyle::Body)
                        .flex_1()
                        .min_w(px(0.0))
                        .text_color(theme.color(&color::TEXT))
                        .child(text.into()),
                )
                .into_any_element()
        }
    }
}

/// An inline warning or error under the thing it is about (a form field, a row): small mark and secondary text, both in the tone.
pub fn inline_notice_row(kind: NoticeKind, text: impl Into<SharedString>, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let (mark, tone) = match kind {
        NoticeKind::Error => ("octagon-x-fill:xmark.circle.fill", &color::RED),
        NoticeKind::Warning => ("triangle-alert-fill", &color::ORANGE),
        NoticeKind::Info => ("info", &color::TEXT3),
    };
    let ink = theme.color(tone);
    div()
        .flex()
        .flex_row()
        .items_start()
        .gap(px(4.0))
        .child(div().pt(px(1.0)).child(icon(mark, 12.0, ink).point(11.0)))
        .child(
            text_style(div(), TextStyle::Caption)
                .min_w(px(0.0))
                .text_color(ink)
                .child(text.into()),
        )
        .into_any_element()
}

/// One piece of a flow line.
#[derive(Clone)]
pub enum LinePart {
    Text(SharedString),
    /// A count that filters ("2 finished"): link style, ink colour.
    Count(SharedString, ClickFn),
    /// A small action inside the sentence.
    Action(BannerAction),
}

/// A calm line that is a sentence with buttons in it ("While you were away"): text and small buttons flow and wrap together.
#[derive(IntoElement)]
pub struct NoticeLine {
    id: ElementId,
    parts: Vec<LinePart>,
    on_dismiss: Option<ClickFn>,
}

impl NoticeLine {
    pub fn new(id: impl Into<ElementId>, parts: Vec<LinePart>) -> Self {
        Self {
            id: id.into(),
            parts,
            on_dismiss: None,
        }
    }
    pub fn on_dismiss(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_dismiss = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for NoticeLine {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let mut flow = div()
            .flex_1()
            .min_w(px(0.0))
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_x(px(4.0))
            .gap_y(px(2.0));
        for (i, part) in self.parts.into_iter().enumerate() {
            let key = ElementId::NamedInteger(format!("{}-part", self.id).into(), i as u64);
            flow = match part {
                LinePart::Text(t) => flow.child(
                    text_style(div(), TextStyle::Caption)
                        .text_color(theme.color(&color::TEXT2))
                        .child(t),
                ),
                LinePart::Count(t, f) => flow.child(
                    text_style(div().id(key), TextStyle::Caption)
                        .text_color(theme.color(&color::TEXT))
                        .cursor_pointer()
                        .on_click(move |e, w, c| f(e, w, c))
                        .child(t),
                ),
                LinePart::Action(a) => {
                    let f = a.on_click.clone();
                    flow.child(
                        Button::new(key, ButtonRole::Secondary)
                            .size(ButtonSize::Small)
                            .label(a.title)
                            .on_click(move |e, w, c| f(e, w, c)),
                    )
                }
            };
        }
        let mut row = div()
            .id(self.id.clone())
            .w_full()
            .flex()
            .flex_row()
            .items_start()
            .gap(px(8.0))
            .px(px(12.0))
            .py(px(8.0))
            .rounded(crate::surface::radius_px(Radius::Card))
            .bg(theme.color(&color::HOVER))
            .child(flow);
        if let Some(dismiss) = self.on_dismiss {
            row = row.child(
                Button::new(
                    ElementId::NamedInteger(format!("{}-dismiss", self.id).into(), 0),
                    ButtonRole::Icon,
                )
                .size(ButtonSize::Small)
                .glyph("x")
                .tip("Dismiss")
                .on_click(move |e, w, c| dismiss(e, w, c))
                .build(window, cx),
            );
        }
        row
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_info_line_adds_a_full_stop_only_when_the_title_has_none() {
        assert_eq!(
            info_line("Update ready", Some("Restart to use it")),
            "Update ready. Restart to use it"
        );
        assert_eq!(info_line("Done!", Some("All saved")), "Done! All saved");
        assert_eq!(
            info_line("Heads up:", Some("one more")),
            "Heads up: one more"
        );
        assert_eq!(info_line("Only a title", None), "Only a title");
    }

    #[test]
    fn only_info_is_quiet_and_each_loud_variant_has_its_own_mark() {
        assert!(BannerVariant::Info.is_quiet());
        let marks: Vec<_> = BannerVariant::ALL[1..].iter().map(|v| v.glyph()).collect();
        assert_eq!(
            marks,
            [
                "triangle-alert-fill",
                "octagon-x-fill:xmark.circle.fill",
                "user-circle-badge-alert"
            ]
        );
        assert!(BannerVariant::ALL[1..].iter().all(|v| !v.is_quiet()));
    }

    #[test]
    fn a_banner_shows_two_actions_at_most() {
        let a = || BannerAction::new("x", |_, _, _| {});
        let banner =
            NoticeBanner::new("b", BannerVariant::Warning, "t").actions(vec![a(), a(), a()]);
        assert_eq!(banner.action_count(), 2);
    }
}
