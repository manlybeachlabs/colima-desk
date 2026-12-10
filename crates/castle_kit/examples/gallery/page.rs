// Colima Desk's own: written for castle_kit (MIT).
//! The gallery page: one view that draws every component in every state with the kit and the tokens.

use castle_kit::{
    badge::{count_badge, text_badge},
    checkbox::{checkbox, CheckState},
    choice_menu, disclosure_chevron,
    empty_state::EmptyState,
    icon, keyed_single_line, kit_switch,
    notice::{BannerAction, BannerVariant, NoticeBanner},
    pill::{pill, Tone},
    popover_surface, scroll_area, section_label,
    sheet::{Sheet, SheetButton, SheetRole, SheetWidth},
    status_dot, status_view, text_field, text_segmented, text_style, toast, validation, Button,
    ButtonRole, ButtonSize, MenuRow, MenuSpec, MenuView, PreviewState, StatusShape, StatusSize,
    SwitchState, TextSegment, Theme, ThemeExt as _,
};
use castle_tokens::{color, metrics, Appearance, ColorToken, TextStyle};
use gpui::{
    div, prelude::*, px, AnyElement, App, Context, FontWeight, Hsla, IntoElement, ScrollHandle,
    SharedString, Window,
};
use std::rc::Rc;

pub struct Gallery {
    scroll: ScrollHandle,
    inner: ScrollHandle,
    switch_on: bool,
    check_on: bool,
    segment: usize,
}

impl Gallery {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let _ = cx;
        Self {
            scroll: ScrollHandle::new(),
            inner: ScrollHandle::new(),
            switch_on: true,
            check_on: true,
            segment: 0,
        }
    }
}

/// A section: a small label over a card (`FormGroup`: caption semibold in `text2`, a card of radius 14 with a hairline).
fn section(title: &str, theme: &Theme, body: impl IntoElement) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap(px(metrics::S4))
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
                .p(px(metrics::S16))
                .rounded(px(metrics::RADIUS_CARD))
                .bg(theme.color(&color::CARD))
                .border(px(0.5))
                .border_color(theme.color(&color::SEP))
                .flex()
                .flex_col()
                .gap(px(metrics::S16))
                .child(body),
        )
}

/// A thing with its state under it.
fn cell(label: &str, theme: &Theme, el: impl IntoElement) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .items_start()
        .gap(px(metrics::S4))
        .child(el)
        .child(
            text_style(div(), TextStyle::Caption)
                .text_color(theme.color(&color::TEXT3))
                .whitespace_nowrap()
                .child(label.to_string()),
        )
}

fn wrap_row(gap: f32) -> gpui::Div {
    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_start()
        .gap(px(gap))
}

fn swatch(token: &ColorToken, theme: &Theme) -> gpui::Div {
    let c = theme.color(token);
    div()
        .w(px(104.0))
        .flex()
        .flex_col()
        .gap(px(metrics::S4))
        .child(
            div()
                .h(px(36.0))
                .rounded(px(metrics::RADIUS_CONTROL))
                .bg(theme.color(&color::CARD))
                .border(px(0.5))
                .border_color(theme.color(&color::SEP))
                .child(div().size_full().rounded(px(metrics::RADIUS_CONTROL)).bg(c)),
        )
        .child(
            text_style(div(), TextStyle::Caption)
                .text_color(theme.color(&color::TEXT2))
                .whitespace_nowrap()
                .child(token.swift.to_string()),
        )
}

impl Render for Gallery {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme: Theme = cx.theme();
        let dark = theme.is_dark();
        let scale = window.scale_factor();
        let this = cx.entity();

        // ----- colours, type, spacing, radii (KIT-002) --------------------------------------------------------------------------
        let tokens: [&ColorToken; 22] = [
            &color::PAGE,
            &color::CARD,
            &color::CARD2,
            &color::WIN,
            &color::SHEET,
            &color::POPOVER,
            &color::TEXT,
            &color::TEXT2,
            &color::TEXT3,
            &color::SEP,
            &color::FILL,
            &color::HOVER,
            &color::ACCENT,
            &color::ACCENT_FILL,
            &color::LINK,
            &color::ACCENT_SOFT,
            &color::GREEN,
            &color::ORANGE,
            &color::RED,
            &color::GREEN_BG,
            &color::ORANGE_BG,
            &color::RED_BG,
        ];
        let colours = section(
            "Colours",
            &theme,
            wrap_row(metrics::S12).children(tokens.iter().map(|t| swatch(t, &theme))),
        );
        let type_rows =
            div()
                .flex()
                .flex_col()
                .gap(px(metrics::S8))
                .children(TextStyle::ALL.iter().map(|s| {
                    div()
                        .flex()
                        .flex_row()
                        .items_baseline()
                        .gap(px(metrics::S12))
                        .child(
                            div().w(px(170.0)).flex_none().child(
                                text_style(div(), TextStyle::Caption)
                                    .text_color(theme.color(&color::TEXT3))
                                    .child(format!(
                                        "{} · {} pt · {}",
                                        s.swift_name(),
                                        s.size(),
                                        s.weight()
                                    )),
                            ),
                        )
                        .child(
                            text_style(div(), *s)
                                .text_color(theme.color(&color::TEXT))
                                .whitespace_nowrap()
                                .child("Containers · 5 running"),
                        )
                }));
        let type_section = section("Type", &theme, type_rows);
        let spaces = wrap_row(metrics::S16).children(metrics::Space::ALL.iter().map(|s| {
            cell(
                &format!("{} · {}", s.swift_name(), s.points()),
                &theme,
                div()
                    .w(px(s.points()))
                    .h(px(s.points()))
                    .bg(theme.color(&color::ACCENT))
                    .rounded(px(1.0)),
            )
        }));
        let radii = wrap_row(metrics::S16).children(metrics::Radius::ALL.iter().skip(1).map(|r| {
            let p = r.points().unwrap_or(0.0);
            cell(
                &format!("{} · {}", r.swift_name(), p),
                &theme,
                div()
                    .w(px(64.0))
                    .h(px(48.0))
                    .rounded(px(p))
                    .bg(theme.color(&color::FILL))
                    .border(px(0.5))
                    .border_color(theme.color(&color::SEP)),
            )
        }));
        let scale_section = section(
            "Spacing and radii",
            &theme,
            div()
                .flex()
                .flex_col()
                .gap(px(metrics::S16))
                .child(spaces)
                .child(radii),
        );

        // ----- buttons ----------------------------------------------------------------------------------------------------------
        let states: [(&str, PreviewState, bool); 5] = [
            ("normal", PreviewState::NONE, false),
            ("hover", PreviewState::HOVERED, false),
            ("pressed", PreviewState::PRESSED, false),
            ("focused", PreviewState::FOCUSED, false),
            ("disabled", PreviewState::NONE, true),
        ];
        let mut button_rows = div().flex().flex_col().gap(px(metrics::S12));
        for role in ButtonRole::ALL {
            let mut row = div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(metrics::S8))
                .child(
                    div().w(px(84.0)).flex_none().child(
                        text_style(div(), TextStyle::Caption)
                            .text_color(theme.color(&color::TEXT3))
                            .child(role.name()),
                    ),
                );
            for (i, (label, forced, disabled)) in states.iter().enumerate() {
                let mut b = Button::new(SharedString::from(format!("b-{}-{i}", role.name())), role)
                    .size(if role == ButtonRole::Primary {
                        ButtonSize::Large
                    } else {
                        ButtonSize::Regular
                    })
                    .forced(*forced)
                    .disabled(*disabled);
                b = match role {
                    ButtonRole::Icon | ButtonRole::RoundIcon | ButtonRole::Toolbar => {
                        b.glyph(match role {
                            ButtonRole::Toolbar => "refresh-cw",
                            ButtonRole::RoundIcon => "plus",
                            _ => "ellipsis",
                        })
                    }
                    ButtonRole::Destructive | ButtonRole::DestructiveSolid => b.label("Remove"),
                    ButtonRole::Plain => b.label("Learn more"),
                    ButtonRole::Primary => b.label("Start"),
                    _ => b.label("Open"),
                };
                row = row.child(
                    div()
                        .w(px(88.0))
                        .flex_none()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(b)
                        .child(
                            text_style(div(), TextStyle::Caption)
                                .text_color(theme.color(&color::TEXT3))
                                .child(*label),
                        ),
                );
            }
            button_rows = button_rows.child(row);
        }
        // The sheet footer's own size, and a button with an icon in front.
        let extra = wrap_row(metrics::S12)
            .child(cell(
                "sheet footer · 24 pt",
                &theme,
                Button::new("b-footer", ButtonRole::Secondary)
                    .size(ButtonSize::Small)
                    .label("Cancel"),
            ))
            .child(cell(
                "with a symbol",
                &theme,
                Button::new("b-glyph", ButtonRole::Secondary)
                    .glyph("terminal")
                    .label("Terminal"),
            ))
            .child(cell(
                "with a menu",
                &theme,
                Button::new("b-menu", ButtonRole::Secondary)
                    .label("More")
                    .trailing_glyph("chevron-down"),
            ))
            .child(cell(
                "loading",
                &theme,
                Button::new("b-loading", ButtonRole::Secondary)
                    .label("Starting…")
                    .loading(true),
            ));
        let buttons = section(
            "Buttons",
            &theme,
            div()
                .flex()
                .flex_col()
                .gap(px(metrics::S16))
                .child(button_rows)
                .child(extra),
        );

        // ----- text fields ------------------------------------------------------------------------------------------------------
        let f_empty = keyed_single_line("f-empty", "Name", window, cx);
        let f_filled = keyed_single_line("f-filled", "Name", window, cx);
        if f_filled.value(cx).is_empty() {
            f_filled.set_value("blog-db", window, cx);
        }
        let f_focus = keyed_single_line("f-focus", "Name", window, cx);
        if f_focus.value(cx).is_empty() {
            f_focus.set_value("shop", window, cx);
        }
        let f_off = keyed_single_line("f-off", "Name", window, cx);
        if f_off.value(cx).is_empty() {
            f_off.set_value("metrics", window, cx);
        }
        let f_err = keyed_single_line("f-err", "Name", window, cx);
        if f_err.value(cx).is_empty() {
            f_err.set_value("blog db", window, cx);
        }
        let f_search = keyed_single_line("f-search", "Search containers", window, cx);
        let col = |label: &str, el: AnyElement| {
            div()
                .w(px(250.0))
                .flex_none()
                .flex()
                .flex_col()
                .gap(px(metrics::S4))
                .child(validation::field_label(label, &theme))
                .child(el)
        };
        let fields = div()
            .flex()
            .flex_col()
            .gap(px(metrics::S16))
            .child(
                wrap_row(metrics::S16)
                    .child(col(
                        "Empty (placeholder)",
                        text_field(&f_empty).build(window, cx),
                    ))
                    .child(col("Filled", text_field(&f_filled).build(window, cx)))
                    .child(col(
                        "Focused",
                        text_field(&f_focus)
                            .forced(PreviewState::FOCUSED)
                            .build(window, cx),
                    )),
            )
            .child(
                wrap_row(metrics::S16)
                    .child(col(
                        "Disabled",
                        text_field(&f_off).disabled(true).build(window, cx),
                    ))
                    .child(col(
                        "Search",
                        text_field(&f_search).icon("search").build(window, cx),
                    ))
                    .child(
                        div()
                            .w(px(250.0))
                            .flex_none()
                            .flex()
                            .flex_col()
                            .gap(px(metrics::S4))
                            .child(validation::field_label("Error", &theme))
                            .child(text_field(&f_err).error(true).build(window, cx))
                            .child(validation::problem(
                                "A name has no spaces. Try blog-db.",
                                &theme,
                            )),
                    ),
            )
            .child(
                div()
                    .w(px(250.0))
                    .child(validation::hint("Used as the name of the machine.", &theme)),
            );
        let fields = section("Text fields", &theme, fields);

        // ----- switch, checkbox, segmented ---------------------------------------------------------------------------------------
        let sw = |id: &str, on: bool, st: SwitchState, window: &mut Window, cx: &mut App| {
            kit_switch(
                SharedString::from(id.to_string()),
                on,
                st,
                &theme,
                window,
                cx,
                Rc::new(|_, _, _| {}),
            )
        };
        let switches = wrap_row(metrics::S24)
            .child(cell(
                "off",
                &theme,
                sw("sw-off", false, SwitchState::default(), window, cx),
            ))
            .child(cell(
                "on",
                &theme,
                sw("sw-on", true, SwitchState::default(), window, cx),
            ))
            .child(cell(
                "hover",
                &theme,
                sw(
                    "sw-hover",
                    false,
                    SwitchState {
                        forced_hover: true,
                        ..Default::default()
                    },
                    window,
                    cx,
                ),
            ))
            .child(cell(
                "focused",
                &theme,
                sw(
                    "sw-focus",
                    true,
                    SwitchState {
                        forced_focus: true,
                        ..Default::default()
                    },
                    window,
                    cx,
                ),
            ))
            .child(cell(
                "disabled off",
                &theme,
                sw(
                    "sw-d0",
                    false,
                    SwitchState {
                        disabled: true,
                        ..Default::default()
                    },
                    window,
                    cx,
                ),
            ))
            .child(cell(
                "disabled on",
                &theme,
                sw(
                    "sw-d1",
                    true,
                    SwitchState {
                        disabled: true,
                        ..Default::default()
                    },
                    window,
                    cx,
                ),
            ));
        let live_switch = {
            let g = this.clone();
            kit_switch(
                "sw-live",
                self.switch_on,
                SwitchState::default(),
                &theme,
                window,
                cx,
                Rc::new(move |v, _, cx| {
                    g.update(cx, |s, cx| {
                        s.switch_on = v;
                        cx.notify();
                    })
                }),
            )
        };
        let ck =
            |id: &str, label: &str, on: bool, st: CheckState, window: &mut Window, cx: &mut App| {
                checkbox(
                    SharedString::from(id.to_string()),
                    label.to_string(),
                    on,
                    st,
                    &theme,
                    window,
                    cx,
                    Rc::new(|_, _, _| {}),
                )
            };
        let checks = wrap_row(metrics::S24)
            .child(cell(
                "off",
                &theme,
                ck(
                    "ck-off",
                    "Also remove volumes",
                    false,
                    CheckState::default(),
                    window,
                    cx,
                ),
            ))
            .child(cell(
                "on",
                &theme,
                ck(
                    "ck-on",
                    "Also remove volumes",
                    true,
                    CheckState::default(),
                    window,
                    cx,
                ),
            ))
            .child(cell(
                "hover",
                &theme,
                ck(
                    "ck-h",
                    "Also remove volumes",
                    false,
                    CheckState {
                        forced_hover: true,
                        ..Default::default()
                    },
                    window,
                    cx,
                ),
            ))
            .child(cell(
                "focused",
                &theme,
                ck(
                    "ck-f",
                    "Also remove volumes",
                    true,
                    CheckState {
                        forced_focus: true,
                        ..Default::default()
                    },
                    window,
                    cx,
                ),
            ))
            .child(cell(
                "disabled",
                &theme,
                ck(
                    "ck-d",
                    "Also remove volumes",
                    false,
                    CheckState {
                        disabled: true,
                        ..Default::default()
                    },
                    window,
                    cx,
                ),
            ));
        let items = [TextSegment::new("Cable"), TextSegment::new("Wi-Fi")];
        let three = [
            TextSegment::new("Info"),
            TextSegment::new("Logs"),
            TextSegment::new("Terminal"),
            TextSegment::new("Files"),
        ];
        let live_seg = {
            let g = this.clone();
            text_segmented(
                "seg-live",
                &three,
                self.segment,
                false,
                &theme,
                window,
                cx,
                Rc::new(move |i, _, cx| {
                    g.update(cx, |s, cx| {
                        s.segment = i;
                        cx.notify();
                    })
                }),
            )
        };
        let segs = wrap_row(metrics::S24)
            .child(cell(
                "two choices",
                &theme,
                text_segmented(
                    "seg-a",
                    &items,
                    0,
                    false,
                    &theme,
                    window,
                    cx,
                    Rc::new(|_, _, _| {}),
                ),
            ))
            .child(cell("tab bar (click to move)", &theme, live_seg))
            .child(cell(
                "disabled",
                &theme,
                text_segmented(
                    "seg-d",
                    &items,
                    1,
                    true,
                    &theme,
                    window,
                    cx,
                    Rc::new(|_, _, _| {}),
                ),
            ));
        let _ = (self.check_on, dark);
        let controls = section(
            "Switch, checkbox, segmented control",
            &theme,
            div()
                .flex()
                .flex_col()
                .gap(px(metrics::S16))
                .child(switches)
                .child(cell("live (click)", &theme, live_switch))
                .child(checks)
                .child(segs),
        );

        // ----- marks: badges, counts, status ------------------------------------------------------------------------------------
        let badges = wrap_row(metrics::S8)
            .children(Tone::ALL.iter().map(|t| {
                cell(
                    &format!("{t:?}").to_lowercase(),
                    &theme,
                    pill(&format!("{t:?}"), *t, None, &theme),
                )
            }))
            .child(cell(
                "with a symbol",
                &theme,
                pill(
                    "Needs a look",
                    Tone::Orange,
                    Some("triangle-alert-fill"),
                    &theme,
                ),
            ));
        let counts = wrap_row(metrics::S16)
            .child(cell(
                "sidebar count",
                &theme,
                count_badge("cnt-1", 3, Tone::Red, true, &theme, window, cx),
            ))
            .child(cell(
                "count 12",
                &theme,
                count_badge("cnt-2", 12, Tone::Gray, false, &theme, window, cx),
            ))
            .child(cell(
                "accent",
                &theme,
                count_badge("cnt-3", 7, Tone::Accent, false, &theme, window, cx),
            ))
            .child(cell(
                "text",
                &theme,
                text_badge("new", Tone::Green, false, &theme),
            ));
        let dots = wrap_row(metrics::S16).children(Tone::ALL.iter().map(|t| {
            cell(
                &format!("{t:?}").to_lowercase(),
                &theme,
                status_dot(*t, 8.0, &theme),
            )
        }));
        let shapes =
            wrap_row(metrics::S24).children(StatusShape::ALL.iter().enumerate().map(|(i, s)| {
                let word = match s {
                    StatusShape::Dot => "Running",
                    StatusShape::Bars => "Paused",
                    StatusShape::Ring => "Stopped",
                    StatusShape::Arc => "Starting…",
                    StatusShape::Diamond => "Needs a look",
                    StatusShape::Triangle => "Failed",
                };
                cell(
                    s.name(),
                    &theme,
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(metrics::S8))
                        .child(status_view(
                            *s,
                            word,
                            StatusSize::Head,
                            true,
                            true,
                            1.0,
                            SharedString::from(format!("sh-h{i}")),
                            &theme,
                        ))
                        .child(status_view(
                            *s,
                            word,
                            StatusSize::Row,
                            true,
                            true,
                            1.0,
                            SharedString::from(format!("sh-r{i}")),
                            &theme,
                        )),
                )
            }));
        let marks = section(
            "Badges, counts, status",
            &theme,
            div()
                .flex()
                .flex_col()
                .gap(px(metrics::S16))
                .child(badges)
                .child(counts)
                .child(cell("status dot", &theme, dots))
                .child(shapes),
        );

        // ----- notices, empty state, toast, section label, disclosure, tooltip ------------------------------------------------------
        let banner = |id: &str,
                      v: BannerVariant,
                      title: &str,
                      detail: Option<&str>,
                      acts: Vec<BannerAction>| {
            let mut b = NoticeBanner::new(SharedString::from(id.to_string()), v, title.to_string())
                .as_notice()
                .actions(acts);
            if let Some(d) = detail {
                b = b.detail(d.to_string());
            }
            div().w_full().child(b.available_width(540.0))
        };
        let noop = || BannerAction::new("Try Again", |_, _, _| {});
        let notices = div()
            .flex()
            .flex_col()
            .gap(px(metrics::S8))
            .child(banner(
                "n-info",
                BannerVariant::Info,
                "Colima is up to date",
                Some("Version 0.30.1"),
                vec![],
            ))
            .child(banner(
                "n-warn",
                BannerVariant::Warning,
                "Docker is slow to answer",
                Some("The machine default has had no free memory for a minute."),
                vec![BannerAction::new("Open Machines", |_, _, _| {})],
            ))
            .child(banner(
                "n-err",
                BannerVariant::Error,
                "default didn't start",
                Some("Colima: could not connect to the VM. Try again."),
                vec![noop()],
            ))
            .child(banner(
                "n-need",
                BannerVariant::NeedsYou,
                "The SSH host needs a key",
                None,
                vec![BannerAction::new("Choose Key…", |_, _, _| {})],
            ));
        let notices = section("Notice and banner", &theme, notices);
        let empty = section(
            "Empty state",
            &theme,
            div().w_full().flex().justify_center().child(
                EmptyState::new("empty-1", "No containers yet")
                    .message("Start one with docker run and it shows up here.")
                    .glyph("box")
                    .action("Create Container", |_, _, _| {}),
            ),
        );
        let chevrons = wrap_row(metrics::S24)
            .child(cell(
                "closed",
                &theme,
                disclosure_chevron(false, "dc-0", 1.0, &theme, window, cx),
            ))
            .child(cell(
                "open",
                &theme,
                disclosure_chevron(true, "dc-1", 1.0, &theme, window, cx),
            ))
            .child(cell(
                "section label",
                &theme,
                section_label("Compose projects", Some(3), &theme),
            ))
            .child(cell("toast", &theme, toast("Copied", &theme)))
            .child(cell(
                "tooltip",
                &theme,
                castle_kit::tooltip::bubble(
                    &SharedString::from("Open Terminal"),
                    Some(&SharedString::from("⌘T")),
                    &theme,
                    scale,
                ),
            ));
        let small = section(
            "Disclosure, section label, toast, tooltip",
            &theme,
            chevrons,
        );

        // ----- menu, context menu, popover, sheets --------------------------------------------------------------------------------
        let noop_event: castle_kit::MenuHandler = Rc::new(|_, _, _| {});
        let spec = MenuSpec {
            rows: vec![
                MenuRow::new("Open in Browser").icon("globe"),
                MenuRow::new("Copy ID").icon("copy").checked(true),
                MenuRow::new("Restart").icon("rotate-cw").group(None),
                MenuRow::new("Stop").icon("stop-fill").disabled(true),
                MenuRow::new("Remove…")
                    .icon("trash")
                    .danger(true)
                    .group(None),
            ],
            ..Default::default()
        };
        let view = MenuView {
            cursor: Some(castle_kit::MenuCursor::Row(0)),
            ..Default::default()
        };
        let menu = choice_menu("menu-1", &spec, &view, &theme, noop_event.clone());
        let context = choice_menu(
            "menu-2",
            &spec,
            &MenuView {
                cursor: Some(castle_kit::MenuCursor::Row(2)),
                ..Default::default()
            },
            &theme,
            noop_event,
        );
        let pop = popover_surface(&theme, 260.0, 12.0, scale)
            .gap(px(metrics::S8))
            .child(
                text_style(div(), TextStyle::BodyMedium)
                    .text_color(theme.color(&color::TEXT))
                    .child("Docker target"),
            )
            .child(
                text_style(div(), TextStyle::Caption)
                    .text_color(theme.color(&color::TEXT2))
                    .child("Commands in Terminal go to the default machine."),
            )
            .child(
                Button::new("pop-b", ButtonRole::Secondary)
                    .size(ButtonSize::Small)
                    .label("Switch…"),
            );
        let floaters = section(
            "Menu, context menu, popover",
            &theme,
            wrap_row(metrics::S24)
                .child(cell(
                    "menu (row 1 lit)",
                    &theme,
                    div().w(px(190.0)).child(menu),
                ))
                .child(cell(
                    "context menu at the pointer",
                    &theme,
                    div()
                        .relative()
                        .w(px(190.0))
                        .child(context)
                        .child(div().absolute().left(px(-10.0)).top(px(-8.0)).child(icon(
                            "mouse-pointer-2",
                            14.0,
                            theme.color(&color::TEXT),
                        )))
                        .into_any_element(),
                ))
                .child(cell("popover", &theme, pop)),
        );
        let f_sheet = keyed_single_line("f-sheet", "Name", window, cx);
        if f_sheet.value(cx).is_empty() {
            f_sheet.set_value("work", window, cx);
        }
        let sheet = Sheet::new("sheet-1", "New Machine", SheetWidth::Form)
            .message("Colima runs one Docker engine in each machine.")
            .buttons(vec![
                SheetButton::new("Cancel", SheetRole::Cancel, |_, _, _| {}),
                SheetButton::new("Create", SheetRole::Action, |_, _, _| {}).default_button(true),
            ])
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(metrics::S4))
                    .child(validation::field_label("Name", &theme))
                    .child(text_field(&f_sheet).build(window, cx))
                    .into_any_element(),
            );
        let alert = Sheet::new("sheet-2", "Remove container blog-web?", SheetWidth::Alert)
            .message("Its data is deleted. This can't be undone.")
            .buttons(vec![
                SheetButton::new("Cancel", SheetRole::Cancel, |_, _, _| {}),
                SheetButton::new("Remove", SheetRole::Danger, |_, _, _| {}),
            ]);
        let sheets = section(
            "Sheet and alert",
            &theme,
            wrap_row(metrics::S24).child(sheet).child(alert),
        );

        // ----- scroll area ------------------------------------------------------------------------------------------------------
        let rows: Vec<AnyElement> = (1..=14)
            .map(|i| {
                div()
                    .h(px(metrics::S32))
                    .flex_none()
                    .flex()
                    .items_center()
                    .px(px(metrics::S12))
                    .child(
                        text_style(div(), TextStyle::Body)
                            .text_color(theme.color(&color::TEXT))
                            .child(format!("blog-web-{i}")),
                    )
                    .into_any_element()
            })
            .collect();
        let scroller = section(
            "Scroll area (no bar; scrolls with the wheel)",
            &theme,
            div().w(px(280.0)).h(px(128.0)).child(scroll_area(
                "scroll-1",
                &self.inner,
                Some(theme.color(&color::CARD)),
                rows,
            )),
        );

        // ----- the page ---------------------------------------------------------------------------------------------------------
        let column = |c: Vec<gpui::Div>| {
            div()
                .w(px(610.0))
                .flex_none()
                .flex()
                .flex_col()
                .gap(px(metrics::S16))
                .children(c)
        };
        let title = div()
            .flex()
            .flex_row()
            .items_baseline()
            .gap(px(metrics::S12))
            .child(
                text_style(div(), TextStyle::Title)
                    .text_color(theme.color(&color::TEXT))
                    .child("Design kit"),
            )
            .child(
                text_style(div(), TextStyle::Body)
                    .text_color(theme.color(&color::TEXT2))
                    .child(format!(
                        "{} · every component, every state · press D to flip light and dark",
                        if dark { "Dark" } else { "Light" }
                    )),
            );
        div()
            .id("gallery-root")
            .size_full()
            .bg(theme.color(&color::PAGE))
            .text_color(theme.color(&color::TEXT))
            .on_key_down(cx.listener(|_, e: &gpui::KeyDownEvent, _, cx| {
                if e.keystroke.key == "d" && !e.keystroke.modifiers.platform {
                    let next = if cx.theme().is_dark() {
                        Appearance::Light
                    } else {
                        Appearance::Dark
                    };
                    cx.set_global(Theme::system(next));
                    cx.refresh_windows();
                }
            }))
            .child(
                div()
                    .id("gallery-scroll")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .p(px(metrics::S24))
                    .flex()
                    .flex_col()
                    .gap(px(metrics::S16))
                    .child(title)
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_start()
                            .gap(px(metrics::S16))
                            .child(column(vec![buttons, fields, controls, marks, scroller]))
                            .child(column(vec![
                                colours,
                                type_section,
                                scale_section,
                                notices,
                                empty,
                                small,
                                floaters,
                                sheets,
                            ])),
                    ),
            )
    }
}

#[allow(dead_code)]
fn unused(_: Hsla, _: FontWeight) {}
