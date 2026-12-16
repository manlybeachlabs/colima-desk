// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! A banner that is one sentence (Mac `SentenceBanner` in `BlitzTermPrevFeature/SentenceBanner.swift`): the small mark in the tone, the
//! sentence in regular body ink, one quiet action inline. The notice banner sets its title semibold, which shouts over a whole sentence.
//! 12 around, 8 between, radius card; the fill is `raised` for info, `attentionSoft` for a warning and `dangerSoft` for an error.

use crate::{icon, text_style, Button, ButtonRole, ButtonSize, Theme};
use castle_tokens::{color, metrics::RADIUS_CARD, TextStyle};
use gpui::{div, prelude::*, px, App, ClickEvent, ElementId, SharedString, Stateful, Window};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SentenceTone {
    Info,
    Warning,
    Error,
}

impl SentenceTone {
    pub const fn glyph(self) -> &'static str {
        match self {
            SentenceTone::Info => "info",
            SentenceTone::Warning => "triangle-alert",
            SentenceTone::Error => "octagon-x",
        }
    }
}

/// What the banner's action does.
pub type SentenceClick = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// The banner. `action` is the label and what it does.
pub fn sentence_banner(
    id: impl Into<ElementId>,
    tone: SentenceTone,
    sentence: impl Into<SharedString>,
    action: Option<(SharedString, SentenceClick)>,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<gpui::Div> {
    let id: ElementId = id.into();
    let (ink, fill) = match tone {
        SentenceTone::Info => (&color::TEXT3, &color::CARD),
        SentenceTone::Warning => (&color::ORANGE, &color::ORANGE_BG),
        SentenceTone::Error => (&color::RED, &color::RED_BG),
    };
    let mut row =
        div()
            .id(id.clone())
            .w_full()
            .flex()
            .flex_row()
            // A narrow pane (the 900 pt window) puts the button under the sentence instead of squeezing the sentence to a letter a line.
            .flex_wrap()
            .items_start()
            .gap(px(8.0))
            .p(px(12.0))
            .rounded(px(RADIUS_CARD))
            .bg(theme.color(fill))
            .child(div().h(px(18.0)).flex_none().flex().items_center().child(
                icon(tone.glyph(), castle_tokens::icon::SMALL, theme.color(ink)).point(11.0),
            ))
            .child(
                text_style(div(), TextStyle::Body)
                    .flex_1()
                    .min_w(px(140.0))
                    .text_color(theme.color(&color::TEXT))
                    .child(sentence.into()),
            );
    if let Some((label, on_click)) = action {
        let button = Button::new(
            ElementId::NamedInteger(format!("{id:?}-action").into(), 0),
            ButtonRole::Plain,
        )
        .size(ButtonSize::Small)
        .label(label)
        .on_click(on_click)
        .build(window, cx);
        row = row.child(div().flex_none().child(button));
    }
    row
}
