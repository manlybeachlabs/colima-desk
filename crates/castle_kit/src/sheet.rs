// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! The sheet: the one frame of every dialog that drops over the window. Mac twin: `Components/Sheet.swift` (`KitSheet`).
//! One frame (the floating surface at the paper radius, padding 24, 16 between parts), one of three fixed widths (form 384, read
//! 480, alert 288), a title (left, one line; an alert's centred, two lines), buttons at the foot (Cancel left, the action right; an
//! alert stacks them full width). The default button is filled and answers Return; a danger button is never the default. Esc answers
//! Cancel (a lone button answers both). First focus: the content's own field, Cancel for a choice, the default button for a result.

use crate::test_id::TestIdExt as _;
use crate::{
    focus_ring::keyed_focus_handle, text_style, Button, ButtonRole, ButtonSize, PreviewState,
    Theme, ThemeExt as _,
};
use castle_tokens::{color, TextStyle};
use gpui::{
    div, linear_color_stop, linear_gradient, prelude::*, px, AnyElement, App, ClickEvent,
    ElementId, Hsla, IntoElement, KeyDownEvent, ParentElement, ScrollHandle, SharedString, Window,
};
use std::rc::Rc;

/// The widths: a sheet is 470 wide, a sheet with a results list may be wider, an alert (the confirm dialog) is 380
/// (`docs/design-system.md`, Sheets; `ConfirmDialog.width`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SheetWidth {
    /// A title and fields: New section, Rename, Remove.
    Form,
    /// A title and lines: Bypass, Add account, Ready.
    Read,
    /// A question with a sentence and stacked full-width buttons.
    Alert,
}

impl SheetWidth {
    pub const ALL: [SheetWidth; 3] = [SheetWidth::Form, SheetWidth::Read, SheetWidth::Alert];
    pub fn points(self) -> f32 {
        match self {
            SheetWidth::Form => castle_tokens::size::SHEET_WIDTH,
            SheetWidth::Read => 560.0,
            SheetWidth::Alert => 380.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SheetButtonLayout {
    /// One row, Cancel left and the action right.
    Row,
    /// Full width, top to bottom in the order given.
    Stacked,
}

/// Where the keyboard focus starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SheetFocus {
    /// The content's own field.
    Content,
    /// The Cancel button (a choice).
    Cancel,
    /// The default button (a result).
    DefaultButton,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SheetRole {
    /// Closes without doing anything; answers Esc.
    Cancel,
    /// A plain extra choice.
    Secondary,
    /// The action the sheet is for.
    Action,
    /// A red action. Never the default.
    Danger,
}

#[derive(Clone)]
pub struct SheetButton {
    pub title: SharedString,
    pub role: SheetRole,
    pub is_default: bool,
    pub enabled: bool,
    /// A lone button (Done, OK) answers Return and Esc.
    pub answers_escape: bool,
    pub on_click: crate::notice::ClickFn,
    /// The id a scenario presses the button by (`TestIdExt::test_id`); none by default.
    pub test_id: Option<SharedString>,
}

impl SheetButton {
    pub fn new(
        title: impl Into<SharedString>,
        role: SheetRole,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            title: title.into(),
            role,
            is_default: false,
            enabled: true,
            answers_escape: role == SheetRole::Cancel,
            on_click: Rc::new(on_click),
            test_id: None,
        }
    }
    /// Names the button for a scenario (`sheet.button.install`): the id carries the title and whether it is enabled.
    pub fn test_id(mut self, id: impl Into<SharedString>) -> Self {
        self.test_id = Some(id.into());
        self
    }
    /// The red button is never the default.
    pub fn default_button(mut self, on: bool) -> Self {
        self.is_default = on && self.role != SheetRole::Danger;
        self
    }
    pub fn enabled(mut self, on: bool) -> Self {
        self.enabled = on;
        self
    }
    pub fn answers_escape(mut self, on: bool) -> Self {
        self.answers_escape = on || self.role == SheetRole::Cancel;
        self
    }
}

/// The button that answers Esc: the Cancel, or the one that says so (`answers_escape`: "Keep working", OK, Done), else a lone button.
pub fn escape_button(buttons: &[SheetButton]) -> Option<usize> {
    buttons
        .iter()
        .position(|b| b.role == SheetRole::Cancel)
        .or_else(|| buttons.iter().position(|b| b.answers_escape))
        .or_else(|| (buttons.len() == 1).then_some(0))
}

/// The button that answers Return: the default one, if it can be pressed.
pub fn return_button(buttons: &[SheetButton]) -> Option<usize> {
    buttons.iter().position(|b| b.is_default && b.enabled)
}

/// Where the keyboard starts when the owner did not say: a question with a red button asks you to look before you press, so it starts
/// on Cancel; an alert with a default button starts on it; a form starts on its own first field.
pub fn default_focus(
    width: SheetWidth,
    focus: SheetFocus,
    has_content: bool,
    buttons: &[SheetButton],
) -> SheetFocus {
    if focus != SheetFocus::Content {
        return focus;
    }
    let danger = buttons.iter().any(|b| b.role == SheetRole::Danger);
    let cancel = buttons.iter().any(|b| b.role == SheetRole::Cancel);
    if danger && cancel {
        SheetFocus::Cancel
    } else if width == SheetWidth::Alert && !has_content && buttons.iter().any(|b| b.is_default) {
        SheetFocus::DefaultButton
    } else {
        SheetFocus::Content
    }
}

/// The button the keyboard focus starts on, for the sheet's first-focus rule.
pub fn initial_focus(focus: SheetFocus, buttons: &[SheetButton]) -> Option<usize> {
    match focus {
        SheetFocus::Content => None,
        SheetFocus::Cancel => buttons.iter().position(|b| b.role == SheetRole::Cancel),
        SheetFocus::DefaultButton => buttons.iter().position(|b| b.is_default),
    }
}

/// What a key does inside the sheet: the index of the button it presses, if any. A key with ⌘, ⌃ or ⌥ does nothing.
pub fn key_answer(buttons: &[SheetButton], key: &str, command_like: bool) -> Option<usize> {
    if command_like {
        return None;
    }
    match key {
        "enter" => return_button(buttons),
        "escape" => escape_button(buttons).filter(|&i| buttons[i].enabled),
        _ => None,
    }
}

/// The element id of button `i` of the sheet `id`.
pub fn button_id(id: &ElementId, i: usize) -> ElementId {
    ElementId::NamedInteger(format!("{id}-btn").into(), i as u64)
}

/// One sheet.
#[derive(IntoElement)]
pub struct Sheet {
    id: ElementId,
    title: SharedString,
    message: Option<SharedString>,
    width: SheetWidth,
    focus: SheetFocus,
    layout: SheetButtonLayout,
    /// An alert whose title and message start at the left (the Swift delete question), not centred.
    left_aligned: bool,
    /// A control at the left of the foot (the round ? of a form sheet).
    foot_leading: Option<AnyElement>,
    buttons: Vec<SheetButton>,
    content: Vec<AnyElement>,
    /// One line between the body and the buttons (the host's inline question, `KitSheetInline`).
    foot_line: Option<AnyElement>,
    /// A soft end of the body: the last `fade` points fade into the sheet (a tall body that scrolls, Mac `kitBottomEdgeFade`).
    body_fade: f32,
    /// The body's scroll position, when the owner wants to move it (scroll a part of the content into view).
    scroll: Option<ScrollHandle>,
    /// Pictures: draw the focus ring on this button.
    show_focus_on: Option<usize>,
    /// The tallest the body grows, when the sheet is taller than the 448 of the rule (the New Container sheet's own 520).
    body_cap: f32,
}

impl Sheet {
    pub fn new(
        id: impl Into<ElementId>,
        title: impl Into<SharedString>,
        width: SheetWidth,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            message: None,
            width,
            focus: SheetFocus::Content,
            layout: if width == SheetWidth::Alert {
                SheetButtonLayout::Stacked
            } else {
                SheetButtonLayout::Row
            },
            left_aligned: false,
            foot_leading: None,
            buttons: Vec::new(),
            content: Vec::new(),
            foot_line: None,
            body_fade: 0.0,
            scroll: None,
            show_focus_on: None,
            body_cap: BODY_CAP,
        }
    }

    /// A sheet whose body may grow taller than the usual 448 (still within what the window leaves).
    pub fn body_cap(mut self, points: f32) -> Self {
        self.body_cap = points;
        self
    }
    pub fn message(mut self, message: impl Into<SharedString>) -> Self {
        self.message = Some(message.into());
        self
    }
    pub fn focus(mut self, focus: SheetFocus) -> Self {
        self.focus = focus;
        self
    }
    pub fn layout(mut self, layout: SheetButtonLayout) -> Self {
        self.layout = layout;
        self
    }
    /// Starts an alert's title and message at the left instead of centring them, with the message in body size (the Swift
    /// confirmation sheet).
    pub fn left_aligned(mut self, on: bool) -> Self {
        self.left_aligned = on;
        self
    }
    /// Puts a control at the left of the foot, before the buttons (the help button).
    pub fn foot_leading(mut self, el: AnyElement) -> Self {
        self.foot_leading = Some(el);
        self
    }
    pub fn buttons(mut self, buttons: Vec<SheetButton>) -> Self {
        self.buttons = buttons;
        self
    }
    /// A line above the buttons (a second question that waits, with its own dismiss).
    pub fn foot_line(mut self, line: AnyElement) -> Self {
        self.foot_line = Some(line);
        self
    }
    /// Fades the last `points` of the body into the sheet (and leaves that room under it).
    pub fn body_fade(mut self, points: f32) -> Self {
        self.body_fade = points;
        self
    }
    /// Lets the owner read and set the body's scroll offset (a section that opens below the fold is scrolled into view).
    pub fn scroll_handle(mut self, handle: ScrollHandle) -> Self {
        self.scroll = Some(handle);
        self
    }
    /// For pictures: forces the focus ring on one button.
    pub fn show_focus_on(mut self, i: Option<usize>) -> Self {
        self.show_focus_on = i;
        self
    }
    pub fn buttons_ref(&self) -> &[SheetButton] {
        &self.buttons
    }
}

impl ParentElement for Sheet {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.content.extend(elements);
    }
}

impl RenderOnce for Sheet {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme: Theme = cx.theme();
        let stacked = self.layout == SheetButtonLayout::Stacked;
        let centred = self.width == SheetWidth::Alert && !self.left_aligned;
        // Fields in the body keep the first focus (a delete question with a check box still starts on Cancel: it has a red button).
        let focus = default_focus(
            self.width,
            self.focus,
            !self.content.is_empty(),
            &self.buttons,
        );
        let first = initial_focus(focus, &self.buttons);
        // First focus: a button takes the keyboard when it first appears (`Button::autofocus`); the content's own field takes it
        // itself; a sheet with neither keeps it on its own frame so Return and Esc reach it.
        let root_handle =
            keyed_focus_handle(ElementId::from((self.id.clone(), "root-focus")), window, cx);
        if first.is_none() && focus != SheetFocus::Content {
            let opened =
                window.use_keyed_state(ElementId::from((self.id.clone(), "opened")), cx, |_, _| {
                    false
                });
            if !*opened.read(cx) {
                opened.update(cx, |o, _| *o = true);
                root_handle.focus(window, cx);
            }
        }
        let title = text_style(div(), TextStyle::CalloutSemibold)
            .w_full()
            .text_color(theme.color(&color::TEXT))
            .when(centred, |d| d.text_center())
            .child(self.title.clone());
        let mut col = crate::floating::sheet_panel(&theme, window.scale_factor())
            .id(self.id.clone())
            .track_focus(&root_handle)
            .w(px(self.width.points()))
            .p(px(20.0))
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(title);
        if let Some(message) = self.message.clone() {
            col = col.child(
                div().w_full().mt(px(-8.0)).child(
                    // The left-aligned alert is the Swift confirmation sheet: its message is the size of body text.
                    text_style(
                        div(),
                        if self.left_aligned {
                            TextStyle::Body
                        } else {
                            TextStyle::Caption
                        },
                    )
                    .text_color(theme.color(&color::TEXT2))
                    .when(centred, |d| d.text_center())
                    .child(message),
                ),
            );
        }
        if !self.content.is_empty() {
            // The body is capped to what the window leaves (Mac `sheetBodyLimit`) and scrolls past it (K-M8).
            let limit = body_limit_with(f32::from(window.viewport_size().height), self.body_cap);
            let scroll = self.scroll.clone();
            let body = text_style(div(), TextStyle::Body)
                .id(ElementId::from((self.id.clone(), "body")))
                .w_full()
                .max_h(px(limit))
                .overflow_y_scroll()
                .when_some(scroll.as_ref(), |d, h| d.track_scroll(h))
                .text_color(theme.color(&color::TEXT))
                .when(self.body_fade > 0.0, |d| d.pb(px(self.body_fade)))
                .children(self.content);
            col = col.child(if self.body_fade > 0.0 {
                let fill = crate::floating::floating_fill(&theme);
                let clear = Hsla { a: 0.0, ..fill };
                div()
                    .relative()
                    .w_full()
                    .child(body)
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .bottom_0()
                            .h(px(self.body_fade))
                            .bg(linear_gradient(
                                180.0,
                                linear_color_stop(clear, 0.0),
                                linear_color_stop(fill, 1.0),
                            )),
                    )
                    .into_any_element()
            } else {
                body.into_any_element()
            });
        }
        if let Some(line) = self.foot_line {
            col = col.child(line);
        }
        let mut foot = div().w_full().flex().gap(px(8.0));
        foot = if stacked {
            foot.flex_col()
        } else {
            foot.flex_row().justify_end().items_center()
        };
        if let Some(lead) = self.foot_leading {
            foot = foot.child(div().flex_1().child(lead));
        }
        let answers = Rc::new(self.buttons.clone());
        for (i, b) in self.buttons.iter().enumerate() {
            let role = match b.role {
                SheetRole::Danger => ButtonRole::DestructiveSolid,
                SheetRole::Cancel => ButtonRole::Secondary,
                SheetRole::Action | SheetRole::Secondary if b.is_default => ButtonRole::Primary,
                _ => ButtonRole::Secondary,
            };
            let f = b.on_click.clone();
            let mut button = Button::new(button_id(&self.id, i), role)
                .size(ButtonSize::Small)
                .label(b.title.clone())
                .disabled(!b.enabled)
                .fill_row(stacked)
                .centre_label(stacked)
                .autofocus(first == Some(i))
                .on_click(move |e, w, c| f(e, w, c));
            if self.show_focus_on == Some(i) {
                button = button.forced(PreviewState::FOCUSED);
            }
            // Built here, in the sheet's own element scope, so the handle read below is the one the button keeps.
            let button = button.build(window, cx);
            let cell = if stacked {
                div().w_full().child(button)
            } else {
                div().child(button)
            };
            foot = match &b.test_id {
                Some(id) => foot.child(
                    cell.test_id(id.clone())
                        .text(b.title.clone())
                        .enabled(b.enabled)
                        // The same handle the button keeps, so the ids table says which button has the keyboard.
                        .focus(&keyed_focus_handle(
                            ElementId::from((button_id(&self.id, i), "focus")),
                            window,
                            cx,
                        )),
                ),
                None => foot.child(cell),
            };
        }
        col = col.child(foot);
        // Return and Esc anywhere in the sheet press the default and the Cancel; a key a field uses itself never gets here.
        col.on_key_down(move |event: &KeyDownEvent, window, cx| {
            let k = &event.keystroke;
            let command_like = crate::key_chord::command_like(&k.modifiers);
            if let Some(i) = key_answer(&answers, &k.key, command_like) {
                cx.stop_propagation();
                (answers[i].on_click)(&ClickEvent::default(), window, cx);
            }
        })
    }
}

/// Whether Return would press something now (used by the host to decide if Return is eaten).
pub fn handles_return(buttons: &[SheetButton]) -> bool {
    return_button(buttons).is_some()
}

/// The tallest a sheet's body grows: `max(160, min(448, room - 220))` where `room` is the window's height (`Sheet.swift:419-426`).
pub fn body_limit(window_height: f32) -> f32 {
    body_limit_with(window_height, BODY_CAP)
}

/// The usual cap of a sheet's body.
pub const BODY_CAP: f32 = 448.0;

/// [`body_limit`] for a sheet with its own cap (`max(160, min(cap, room - 220))`).
pub fn body_limit_with(window_height: f32, cap: f32) -> f32 {
    160.0_f32.max(cap.min(window_height - 220.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b(title: &str, role: SheetRole) -> SheetButton {
        SheetButton::new(title, role, |_, _, _| {})
    }

    #[test]
    fn a_question_with_a_red_button_starts_on_cancel() {
        let red = vec![
            b("Cancel", SheetRole::Cancel),
            b("Delete", SheetRole::Danger),
        ];
        assert_eq!(
            default_focus(SheetWidth::Alert, SheetFocus::Content, true, &red),
            SheetFocus::Cancel
        );
        let form = vec![b("Cancel", SheetRole::Cancel), b("Save", SheetRole::Action)];
        assert_eq!(
            default_focus(SheetWidth::Form, SheetFocus::Content, true, &form),
            SheetFocus::Content
        );
        let ask = vec![
            b("Cancel", SheetRole::Cancel),
            b("Turn On", SheetRole::Action).default_button(true),
        ];
        assert_eq!(
            default_focus(SheetWidth::Alert, SheetFocus::Content, false, &ask),
            SheetFocus::DefaultButton
        );
        assert_eq!(
            default_focus(SheetWidth::Alert, SheetFocus::DefaultButton, false, &red),
            SheetFocus::DefaultButton,
            "an owner's choice stands"
        );
    }

    #[test]
    fn a_button_has_no_test_id_until_named() {
        assert!(b("Install", SheetRole::Action).test_id.is_none());
        assert_eq!(
            b("Install", SheetRole::Action)
                .test_id("sheet.button.install")
                .test_id
                .as_deref(),
            Some("sheet.button.install")
        );
    }

    struct Probe;
    impl gpui::Render for Probe {
        fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            Sheet::new("probe-sheet", "Remove worktree", SheetWidth::Alert).buttons(vec![
                b("Cancel", SheetRole::Cancel).test_id("probe.sheet.cancel"),
                b("Remove", SheetRole::Danger)
                    .test_id("probe.sheet.remove")
                    .enabled(false),
                b("Other", SheetRole::Secondary),
            ])
        }
    }

    /// GLUE-3: a named button is in the ids table with its title and enabled state (WT-13 presses the red button by its id).
    #[gpui::test]
    fn a_named_sheet_button_is_in_the_ids_table(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| cx.set_global(Theme::new(castle_tokens::Appearance::Light)));
        crate::test_id::enable();
        let (_, cx) = cx.add_window_view(|_, _| Probe);
        cx.simulate_resize(gpui::size(px(600.0), px(500.0)));
        cx.run_until_parked();
        let all = crate::test_id::snapshot();
        let cancel = all
            .iter()
            .find(|e| e.id == "probe.sheet.cancel")
            .expect("Cancel is named");
        let remove = all
            .iter()
            .find(|e| e.id == "probe.sheet.remove")
            .expect("Remove is named");
        assert_eq!(
            (
                cancel.text.as_str(),
                cancel.enabled,
                remove.text.as_str(),
                remove.enabled
            ),
            ("Cancel", true, "Remove", false)
        );
        assert!(
            remove.w > 0.0 && remove.y > cancel.y,
            "a stacked alert puts the second button under the first"
        );
        assert_eq!(
            all.iter()
                .filter(|e| e.id.starts_with("probe.sheet"))
                .count(),
            2
        );
    }

    #[test]
    fn the_three_widths_are_form_read_alert() {
        assert_eq!(SheetWidth::ALL.map(|w| w.points()), [470.0, 560.0, 380.0]);
    }

    #[test]
    fn the_body_cap_follows_the_window() {
        assert_eq!(body_limit(2000.0), 448.0);
        assert_eq!(body_limit(500.0), 280.0);
        assert_eq!(body_limit(300.0), 160.0);
        assert_eq!(body_limit_with(800.0, 520.0), 520.0);
        assert_eq!(body_limit_with(600.0, 520.0), 380.0);
    }

    #[test]
    fn return_presses_the_default_and_esc_the_cancel() {
        let buttons = vec![
            b("Cancel", SheetRole::Cancel),
            b("Rename", SheetRole::Action).default_button(true),
        ];
        assert_eq!(key_answer(&buttons, "enter", false), Some(1));
        assert_eq!(key_answer(&buttons, "escape", false), Some(0));
        assert_eq!(key_answer(&buttons, "a", false), None);
        assert_eq!(
            key_answer(&buttons, "enter", true),
            None,
            "⌘, ⌃ and ⌥ are not the sheet's"
        );
    }

    #[test]
    fn a_danger_button_is_never_the_default_and_cancel_keeps_return() {
        let delete = b("Delete", SheetRole::Danger).default_button(true);
        assert!(!delete.is_default);
        let buttons = vec![b("Cancel", SheetRole::Cancel).default_button(true), delete];
        assert_eq!(
            key_answer(&buttons, "enter", false),
            Some(0),
            "Cancel answers Return in a danger sheet"
        );
        assert_eq!(key_answer(&buttons, "escape", false), Some(0));
    }

    #[test]
    fn a_lone_button_answers_return_and_esc() {
        let buttons = vec![b("Done", SheetRole::Action).default_button(true)];
        assert_eq!(key_answer(&buttons, "enter", false), Some(0));
        assert_eq!(key_answer(&buttons, "escape", false), Some(0));
        let none = vec![b("A", SheetRole::Action), b("B", SheetRole::Action)];
        assert_eq!(
            key_answer(&none, "escape", false),
            None,
            "two plain buttons: no Esc answer"
        );
    }

    #[test]
    fn a_button_that_says_so_answers_esc_without_a_cancel() {
        // The quit question: Quit anyway (red), Keep working (the default, answers Esc).
        let buttons = vec![
            b("Quit anyway", SheetRole::Danger),
            b("Keep working", SheetRole::Action)
                .default_button(true)
                .answers_escape(true),
        ];
        assert_eq!(key_answer(&buttons, "escape", false), Some(1));
        assert_eq!(key_answer(&buttons, "enter", false), Some(1));
    }

    #[test]
    fn a_disabled_default_does_not_answer_return() {
        let buttons = vec![
            b("Cancel", SheetRole::Cancel),
            b("Save", SheetRole::Action)
                .default_button(true)
                .enabled(false),
        ];
        assert_eq!(key_answer(&buttons, "enter", false), None);
        assert!(!handles_return(&buttons));
    }

    #[test]
    fn first_focus_follows_the_rule() {
        let buttons = vec![
            b("Cancel", SheetRole::Cancel),
            b("OK", SheetRole::Action).default_button(true),
        ];
        assert_eq!(initial_focus(SheetFocus::Content, &buttons), None);
        assert_eq!(initial_focus(SheetFocus::Cancel, &buttons), Some(0));
        assert_eq!(initial_focus(SheetFocus::DefaultButton, &buttons), Some(1));
    }
}
