// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! The kit's text field, one line or several, on the `gpui-base` input (the shared editing engine: caret, selection, undo, input
//! methods). This file adds our look (the field chrome of `edges.rs`), a leading icon, the focus rule and the input-method key rule.
//! Mac twin: `Components/TextField.swift` (`KitTextField`).
//!
//! **The input-method key rule (P6).** An input method (Japanese, Chinese, Korean, dead keys) takes Return, Esc, Tab and the arrows
//! while it composes: Return commits the candidate, Esc cancels it. But the commit happens *inside* the key press, so by the time
//! the app's key handler looks, the text is no longer marked and Return would send the message (WIN1B: Esc stopped a turn, Return
//! sent, a ghost underline stayed after a click). [`ImeKeyGuard`] remembers that a composition ended just now and lets those keys
//! *pass once*. The guard lives inside every [`FieldEditor`] and follows the input method by itself (it watches the editor, so a commit that
//! arrives *before* the key is seen too: the Windows Telex order, P-H1). A field also drops its marked text when it loses focus.

use crate::{
    edges::{animated_field_chrome, FieldLook},
    icon, text_style, PreviewState, Theme, ThemeExt,
};
use castle_tokens::{color, icon as icon_size, TextStyle};
use gpui::{
    div, prelude::*, px, AnyElement, App, Context, Entity, EntityInputHandler, Focusable as _,
    Subscription, Window,
};
use gpui_base::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use std::{
    cell::RefCell,
    rc::Rc,
    time::{Duration, Instant},
};

/// How long after a composition ended a key still counts as the one that ended it. The input method commits its text as its own
/// event, and the key that caused it (Return, Esc, an arrow) reaches the app as a separate key event a moment later, on Windows and
/// on Linux alike; so the key that finished a composition arrives after the composition has already ended. This window covers that
/// gap and a busy frame. On the Mac the key that commits goes to the input method only and never reaches the app.
pub const ENDED_WINDOW: Duration = Duration::from_millis(120);

thread_local! {
    /// Tests only: while set, the guard's clock is this instant, moved by [`advance_ime_clock`] and by nothing else. A wall clock
    /// made "the key that ended the composition" fail whenever a loaded machine took over 120 ms between two simulated events.
    static MANUAL_IME_CLOCK: std::cell::Cell<Option<Instant>> = const { std::cell::Cell::new(None) };
}

/// The guard's clock: the real one, or this thread's manual one (tests).
fn ime_now() -> Instant {
    MANUAL_IME_CLOCK
        .with(|c| c.get())
        .unwrap_or_else(Instant::now)
}

/// Tests only: this thread's guards read a clock that stands still until [`advance_ime_clock`] moves it.
pub fn use_manual_ime_clock() {
    MANUAL_IME_CLOCK.with(|c| c.set(Some(Instant::now())));
}

/// Tests only: moves this thread's manual clock on (no effect on the real one).
pub fn advance_ime_clock(by: Duration) {
    MANUAL_IME_CLOCK.with(|c| c.set(c.get().map(|t| t + by)));
}

/// Remembers that an input-method composition ended in this key event, so Return, Esc, Tab and the arrows pass once (P6).
#[derive(Clone, Copy, Debug, Default)]
pub struct ImeKeyGuard {
    composing: bool,
    ended_at: Option<Instant>,
}

impl ImeKeyGuard {
    /// Tell the guard whether text is marked now. Call it on every change of the field and before asking [`Self::passes`]; a step from
    /// marked to not marked is "a composition ended".
    pub fn sync(&mut self, composing_now: bool, now: Instant) {
        if self.composing && !composing_now {
            self.ended_at = Some(now);
        }
        self.composing = composing_now;
    }

    /// Whether the key about to be handled belongs to the input method: text is marked now, or a composition ended in this very key
    /// event. The "ended" half is used up by the answer, so the next key is the app's again.
    pub fn passes(&mut self, composing_now: bool, now: Instant) -> bool {
        self.sync(composing_now, now);
        if composing_now {
            return true;
        }
        match self.ended_at.take() {
            Some(at) => now.saturating_duration_since(at) <= ENDED_WINDOW,
            None => false,
        }
    }

    /// A key that is not Return, Esc, Tab or an arrow arrived: a composition that ended earlier is not "this key event" any more, so a
    /// later Return is the app's (P-M1). On the Mac the key that commits goes to the input method and never reaches the app, so the
    /// "ended" mark would otherwise wait for the next real Return.
    pub fn other_key(&mut self) {
        self.ended_at = None;
    }

    /// Forget everything (the field lost focus or was cleared).
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[derive(Clone)]
enum EditorKind {
    Single(Entity<InputState>),
    Multi(Entity<TextareaState>),
}

/// One editing engine, single or several lines, behind one set of calls. Every editor carries its own [`ImeKeyGuard`], kept in step
/// with the input method by the editor itself (P-H1, P-M4): a change of the marked text, marked or committed, updates the guard, and
/// losing focus drops the marked text and forgets the guard.
#[derive(Clone)]
pub struct FieldEditor {
    kind: EditorKind,
    guard: Rc<RefCell<ImeKeyGuard>>,
}

/// The editors of the window, weakly, so one rule can find the focused one (IN-M1).
#[derive(Default)]
struct EditorRegistry(Vec<WeakEditor>);

impl gpui::Global for EditorRegistry {}

#[derive(Clone)]
enum WeakKind {
    Single(gpui::WeakEntity<InputState>),
    Multi(gpui::WeakEntity<TextareaState>),
}

#[derive(Clone)]
struct WeakEditor {
    kind: WeakKind,
    guard: std::rc::Weak<RefCell<ImeKeyGuard>>,
}

impl WeakEditor {
    fn upgrade(&self) -> Option<FieldEditor> {
        let guard = self.guard.upgrade()?;
        let kind = match &self.kind {
            WeakKind::Single(e) => EditorKind::Single(e.upgrade()?),
            WeakKind::Multi(e) => EditorKind::Multi(e.upgrade()?),
        };
        Some(FieldEditor { kind, guard })
    }
}

/// The keys an input method takes while it composes.
fn is_composition_key(key: &str) -> bool {
    matches!(
        key,
        "enter" | "escape" | "tab" | "up" | "down" | "left" | "right"
    )
}

/// Puts an editor on the window's list, so [`ime_guard_key`] can find the focused one (IN-M1).
fn register_editor(editor: &FieldEditor, cx: &mut App) {
    let weak = WeakEditor {
        kind: match &editor.kind {
            EditorKind::Single(e) => WeakKind::Single(e.downgrade()),
            EditorKind::Multi(e) => WeakKind::Multi(e.downgrade()),
        },
        guard: Rc::downgrade(&editor.guard),
    };
    if cx.try_global::<EditorRegistry>().is_none() {
        cx.set_global(EditorRegistry::default());
    }
    let registry = cx.global_mut::<EditorRegistry>();
    registry.0.retain(|w| w.guard.strong_count() > 0);
    registry.0.push(weak);
}

/// Every live kit field of the app, oldest first (tests: the field a screen made for itself).
pub fn editors(cx: &App) -> Vec<FieldEditor> {
    cx.try_global::<EditorRegistry>()
        .map(|r| r.0.iter().filter_map(WeakEditor::upgrade).collect())
        .unwrap_or_default()
}

/// The one call for a handler that sees keys *before* the field does (a capture handler on a screen's root: Mini Chat, the approval
/// card, the palette, the peek): `true` means the focused field's input method owns this key (Return, Esc, Tab or an arrow while text
/// is marked, or the key that ended a composition), so the handler must do nothing else. The key is stopped here, so the field's own
/// handler does not take it twice. Any other key is told to the guard. A handler that runs after the field (a bubble `on_key_down`)
/// needs no call: [`text_field`] already stops such a key before it climbs (IN-M1).
pub fn ime_guard_key(event: &gpui::KeyDownEvent, window: &mut Window, cx: &mut App) -> bool {
    let editors: Vec<FieldEditor> = match cx.try_global::<EditorRegistry>() {
        Some(registry) => registry.0.iter().filter_map(WeakEditor::upgrade).collect(),
        None => return false,
    };
    let Some(editor) = editors.into_iter().find(|e| e.is_focused(window, cx)) else {
        return false;
    };
    let owns = !crate::key_chord::command_like(&event.keystroke.modifiers)
        && editor.leaves_key_to_input_method(&event.keystroke.key, window, cx);
    if !owns && crate::key_chord::command_like(&event.keystroke.modifiers) {
        editor.other_key();
    }
    if owns {
        cx.stop_propagation();
    }
    owns
}

/// Keeps one editor's guard in step: observes its state (marked updates only notify, they send no `Change`) and its focus.
macro_rules! wire_editor {
    ($state:expr, $guard:expr, $window:expr, $cx:expr) => {{
        let state: &Entity<_> = $state;
        let guard = Rc::downgrade($guard);
        window_observe(state, guard.clone(), $window, $cx, |s, window, cx| {
            s.marked_text_range(window, cx).is_some()
        });
        let weak = state.downgrade();
        let handle = state.focus_handle($cx);
        $window
            .on_focus_out(&handle, $cx, move |_, window, cx| {
                if let Some(g) = guard.upgrade() {
                    g.borrow_mut().reset();
                }
                // Drop the underline and keep what was typed.
                if let Some(state) = weak.upgrade() {
                    state.update(cx, |s, cx| s.unmark_text(window, cx));
                }
            })
            .detach();
    }};
}

fn window_observe<T: 'static>(
    state: &Entity<T>,
    guard: std::rc::Weak<RefCell<ImeKeyGuard>>,
    window: &mut Window,
    cx: &mut App,
    marked: impl Fn(&mut T, &mut Window, &mut Context<T>) -> bool + 'static,
) {
    window
        .observe(state, cx, move |state, window, cx| {
            if let Some(guard) = guard.upgrade() {
                let composing = state.update(cx, |s, cx| marked(s, window, cx));
                guard.borrow_mut().sync(composing, ime_now());
            }
        })
        .detach();
}

impl FieldEditor {
    /// Wraps a single-line input state that something else made, wiring its guard.
    pub fn adopt_single(state: Entity<InputState>, window: &mut Window, cx: &mut App) -> Self {
        let guard = Rc::new(RefCell::new(ImeKeyGuard::default()));
        wire_editor!(&state, &guard, window, cx);
        let editor = Self {
            kind: EditorKind::Single(state),
            guard,
        };
        register_editor(&editor, cx);
        editor
    }

    /// The several-line twin of [`Self::adopt_single`] (the composer's box).
    pub fn adopt_multi(state: Entity<TextareaState>, window: &mut Window, cx: &mut App) -> Self {
        let guard = Rc::new(RefCell::new(ImeKeyGuard::default()));
        wire_editor!(&state, &guard, window, cx);
        let editor = Self {
            kind: EditorKind::Multi(state),
            guard,
        };
        register_editor(&editor, cx);
        editor
    }

    /// The one-line state under this editor, if it is one-line (tests and callers that talk to the engine directly).
    pub fn single_state(&self) -> Option<&Entity<InputState>> {
        match &self.kind {
            EditorKind::Single(e) => Some(e),
            EditorKind::Multi(_) => None,
        }
    }

    /// The several-line state under this editor, if it is several-line (tests).
    pub fn multi_state(&self) -> Option<&Entity<TextareaState>> {
        match &self.kind {
            EditorKind::Multi(e) => Some(e),
            EditorKind::Single(_) => None,
        }
    }

    /// Whether the key about to be handled belongs to the input method: text is marked, or a composition ended in this very key
    /// event ([`ImeKeyGuard::passes`]). Call it for Return, Esc, Tab and the arrows.
    pub fn passes_key(&self, window: &mut Window, cx: &mut App) -> bool {
        let composing = self.composing(window, cx);
        self.guard.borrow_mut().passes(composing, ime_now())
    }

    /// The one call a key handler makes for a key typed while this field has the keyboard (P-M4): `true` means the input method owns
    /// the key (Return, Esc, Tab or an arrow while text is marked, or the key that ended a composition) and the app must leave it
    /// alone; any other key tells the guard that an earlier composition no longer covers a later Return.
    pub fn leaves_key_to_input_method(&self, key: &str, window: &mut Window, cx: &mut App) -> bool {
        if is_composition_key(key) {
            self.passes_key(window, cx)
        } else {
            self.other_key();
            false
        }
    }

    /// Any other key: a composition that ended earlier no longer covers a later Return (P-M1).
    pub fn other_key(&self) {
        self.guard.borrow_mut().other_key();
    }

    pub fn focus_handle(&self, cx: &App) -> gpui::FocusHandle {
        match &self.kind {
            EditorKind::Single(e) => e.focus_handle(cx),
            EditorKind::Multi(e) => e.focus_handle(cx),
        }
    }

    pub fn value(&self, cx: &App) -> String {
        match &self.kind {
            EditorKind::Single(e) => e.read(cx).value().to_string(),
            EditorKind::Multi(e) => e.read(cx).value().to_string(),
        }
    }

    /// A number that tells this editor from another (for element ids).
    pub fn key(&self) -> u64 {
        match &self.kind {
            EditorKind::Single(e) => e.entity_id().as_u64(),
            EditorKind::Multi(e) => e.entity_id().as_u64(),
        }
    }

    pub fn is_focused(&self, window: &Window, cx: &App) -> bool {
        self.focus_handle(cx).is_focused(window)
    }

    /// Whether an input method holds marked text in the field.
    pub fn composing(&self, window: &mut Window, cx: &mut App) -> bool {
        match &self.kind {
            EditorKind::Single(e) => {
                e.update(cx, |s, cx| s.marked_text_range(window, cx).is_some())
            }
            EditorKind::Multi(e) => e.update(cx, |s, cx| s.marked_text_range(window, cx).is_some()),
        }
    }

    /// Drops the marked text (the underline of an unfinished composition) and keeps what was typed.
    pub fn unmark(&self, window: &mut Window, cx: &mut App) {
        match &self.kind {
            EditorKind::Single(e) => e.update(cx, |s, cx| s.unmark_text(window, cx)),
            EditorKind::Multi(e) => e.update(cx, |s, cx| s.unmark_text(window, cx)),
        }
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        match &self.kind {
            EditorKind::Single(e) => e.update(cx, |s, cx| s.focus(window, cx)),
            EditorKind::Multi(e) => e.update(cx, |s, cx| s.focus(window, cx)),
        }
    }

    pub fn set_value(&self, value: &str, window: &mut Window, cx: &mut App) {
        match &self.kind {
            EditorKind::Single(e) => {
                e.update(cx, |s, cx| s.set_value(value.to_string(), window, cx))
            }
            EditorKind::Multi(e) => {
                e.update(cx, |s, cx| s.set_value(value.to_string(), window, cx))
            }
        }
    }

    /// Puts the caret at the start of a line (1-based) and scrolls it into view (Mac `FileViewModel.openAt`: the editor opens with the caret
    /// on a line, here the line of the hook a row names). A line past the end puts the caret at the end. Does nothing for a single line.
    pub fn set_cursor_line(&self, line: u32, window: &mut Window, cx: &mut App) {
        if let EditorKind::Multi(e) = &self.kind {
            e.update(cx, |s, cx| {
                s.set_cursor_position(
                    gpui_base::input::Position::new(line.saturating_sub(1), 0),
                    window,
                    cx,
                )
            });
        }
    }

    /// The caret's line (1-based) of a several-line editor; 1 for a single line.
    pub fn cursor_line(&self, cx: &App) -> u32 {
        match &self.kind {
            EditorKind::Multi(e) => e.read(cx).cursor_position().line + 1,
            EditorKind::Single(_) => 1,
        }
    }

    pub fn set_disabled(&self, disabled: bool, cx: &mut App) {
        match &self.kind {
            EditorKind::Single(e) => e.update(cx, |s, cx| s.set_disabled(disabled, cx)),
            EditorKind::Multi(e) => e.update(cx, |s, cx| s.set_disabled(disabled, cx)),
        }
    }
}

/// A one-line editor with a placeholder. Needs `gpui_base::init(cx)` to have run once.
pub fn new_single_line(placeholder: &str, window: &mut Window, cx: &mut App) -> FieldEditor {
    let state = cx.new(|cx| InputState::new(window, cx));
    state.update(cx, |s, cx| {
        s.set_placeholder(placeholder.to_string(), window, cx)
    });
    FieldEditor::adopt_single(state, window, cx)
}

/// A several-line editor that grows from `min_lines` to `max_lines`, then scrolls.
pub fn new_multi_line(
    placeholder: &str,
    min_lines: usize,
    max_lines: usize,
    window: &mut Window,
    cx: &mut App,
) -> FieldEditor {
    let state = cx.new(|cx| {
        let mut s = TextareaState::new(window, cx);
        s.set_auto_grow(min_lines, max_lines, cx);
        s.set_editor_paddings(gpui::Edges::all(px(0.0)));
        s
    });
    state.update(cx, |s, cx| {
        s.set_placeholder(placeholder.to_string(), window, cx)
    });
    FieldEditor::adopt_multi(state, window, cx)
}

/// A one-line editor kept under `key` in the window (made on first use), whose changes redraw the window, so a page that is only a
/// function of the text (a search over a list) follows the typing.
pub fn keyed_single_line(
    key: impl Into<gpui::ElementId>,
    placeholder: &str,
    window: &mut Window,
    cx: &mut App,
) -> FieldEditor {
    let placeholder = placeholder.to_string();
    window
        .use_keyed_state(key, cx, move |window, cx| {
            let editor = new_single_line(&placeholder, window, cx);
            if let EditorKind::Single(e) = &editor.kind {
                cx.subscribe(e, |_, _, _: &InputEvent, cx| cx.refresh_windows())
                    .detach();
            }
            editor
        })
        .read(cx)
        .clone()
}

/// The several-line twin of [`keyed_single_line`].
pub fn keyed_multi_line(
    key: impl Into<gpui::ElementId>,
    placeholder: &str,
    min_lines: usize,
    max_lines: usize,
    window: &mut Window,
    cx: &mut App,
) -> FieldEditor {
    let placeholder = placeholder.to_string();
    window
        .use_keyed_state(key, cx, move |window, cx| {
            let editor = new_multi_line(&placeholder, min_lines, max_lines, window, cx);
            if let EditorKind::Multi(e) = &editor.kind {
                cx.subscribe(e, |_, _, _: &InputEvent, cx| cx.refresh_windows())
                    .detach();
            }
            editor
        })
        .read(cx)
        .clone()
}

/// Subscribes a [`ImeKeyGuard`] owner to the field's changes, so a composition that ends is seen. `on_change` runs after the sync.
pub fn watch_composition<T: 'static>(
    editor: &FieldEditor,
    window: &mut Window,
    cx: &mut Context<T>,
    mut on_event: impl FnMut(&mut T, &InputEvent, bool, &mut Window, &mut Context<T>) + 'static,
) -> Subscription {
    let watched = editor.clone();
    let mut sink =
        move |this: &mut T, event: &InputEvent, window: &mut Window, cx: &mut Context<T>| {
            let composing = watched.composing(window, cx);
            on_event(this, event, composing, window, cx);
        };
    match &editor.kind {
        EditorKind::Single(e) => {
            cx.subscribe_in(e, window, move |this, _, event: &InputEvent, window, cx| {
                sink(this, event, window, cx)
            })
        }
        EditorKind::Multi(e) => {
            cx.subscribe_in(e, window, move |this, _, event: &InputEvent, window, cx| {
                sink(this, event, window, cx)
            })
        }
    }
}

/// The placeholder grey of the *composer's* message box, measured from the Mac's AppKit text view (light about #808080, dark about
/// #A4A5A7; COMPOSER.md D-6): AppKit draws it near full ink and ignores the prompt's style. The kit's own field is different on the
/// Mac too: `KitTextField` draws its placeholder itself in `inkTertiary` (`TextField.swift:66`). These are the two named placeholder
/// greys; nothing else picks one by eye.
pub fn composer_placeholder(theme: &Theme) -> gpui::Hsla {
    if theme.is_dark() {
        gpui::rgb(0xA4A5A7).into()
    } else {
        gpui::rgb(0x808080).into()
    }
}

/// The look of one field. Build with [`text_field`].
pub struct TextField<'a> {
    editor: &'a FieldEditor,
    icon: Option<&'static str>,
    borderless: bool,
    disabled: bool,
    forced: PreviewState,
    /// The words in the monospaced style (the Project sheet's setup steps, hex, env name and command).
    mono: bool,
    /// A fixed height (the Project sheet's 72 pt setup box).
    height: Option<f32>,
    /// The field has a problem: an orange edge.
    error: bool,
    /// The id a scenario finds the field by: the ids table then says what it holds (`expectText`) and whether it has the keyboard
    /// (`expectFocused`).
    test_id: Option<gpui::SharedString>,
}

/// A field: the chrome, the leading icon if any, and the editor.
pub fn text_field(editor: &FieldEditor) -> TextField<'_> {
    TextField {
        editor,
        icon: None,
        borderless: false,
        disabled: false,
        forced: PreviewState::NONE,
        mono: false,
        height: None,
        error: false,
        test_id: None,
    }
}

impl<'a> TextField<'a> {
    /// A small icon in front (a search field's magnifier).
    pub fn icon(mut self, name: &'static str) -> Self {
        self.icon = Some(name);
        self
    }

    /// No edge and no fill; focus is shown by the caret alone (the quick-action panel's field).
    pub fn borderless(mut self, on: bool) -> Self {
        self.borderless = on;
        self
    }

    pub fn disabled(mut self, on: bool) -> Self {
        self.disabled = on;
        self
    }

    /// The words in the monospaced style.
    pub fn mono(mut self, on: bool) -> Self {
        self.mono = on;
        self
    }

    /// A fixed height for the field's box.
    pub fn height(mut self, points: f32) -> Self {
        self.height = Some(points);
        self
    }

    /// The field has a problem (draw a `validation_message` under it).
    pub fn error(mut self, on: bool) -> Self {
        self.error = on;
        self
    }

    /// Names the field for the ids table (`expectText`, `expectFocused`).
    pub fn test_id(mut self, id: impl Into<gpui::SharedString>) -> Self {
        self.test_id = Some(id.into());
        self
    }

    /// Holds a state on for a picture.
    pub fn forced(mut self, forced: PreviewState) -> Self {
        self.forced = forced;
        self
    }

    pub fn build(self, window: &mut Window, cx: &mut App) -> AnyElement {
        let theme = cx.theme();
        let focused = (self.editor.is_focused(window, cx) || self.forced.focused) && !self.disabled;
        self.editor.set_disabled(self.disabled, cx);
        style_editor(self.editor, &theme, cx);
        let multiline = matches!(self.editor.kind, EditorKind::Multi(_));
        let mut row = animated_field_chrome(
            gpui::ElementId::from(("text-field-edge", self.editor.key())),
            FieldLook {
                focused,
                multiline,
                disabled: self.disabled,
                borderless: self.borderless,
                error: self.error,
            },
            window,
            cx,
        );
        if let Some(h) = self.height {
            row = row.h(px(h));
        }
        if let Some(name) = self.icon {
            // The icon sits on the first line's centre.
            let slot = div()
                .h(px(16.0))
                .flex_none()
                .flex()
                .items_center()
                // `Image(systemName: "magnifyingglass").font(.castle(.body))`: 13 pt regular.
                .child(icon(name, icon_size::SMALL, theme.color(&color::TEXT3)).point(13.0));
            row = row.child(if multiline { slot.mt(px(0.0)) } else { slot });
        }
        let body = text_style(
            div(),
            if self.mono {
                TextStyle::Mono
            } else {
                TextStyle::Body
            },
        )
        .flex_1()
        .min_w(px(0.0))
        .text_color(theme.color(&color::TEXT));
        let body = match &self.editor.kind {
            EditorKind::Single(e) => body.child(Input::new(e)),
            EditorKind::Multi(e) => body.child(Textarea::new(e)),
        };
        let handle = self.editor.focus_handle(cx);
        let named = self
            .test_id
            .clone()
            .map(|id| (id, handle.clone(), self.editor.value(cx)));
        // WIN-M4: Select all while an input method (Windows Telex) holds marked text must end that composition first, or the
        // method keeps the word and the next Backspace edits it instead of the selection.
        let editor = self.editor.clone();
        let ime_editor = self.editor.clone();
        let field = crate::typing_pointer::hide_while_typing(
            row.child(body)
                .id(gpui::ElementId::from(("text-field", self.editor.key()))),
        )
        .capture_action(move |_: &gpui_base::input::SelectAll, window, cx| {
            if editor.composing(window, cx) {
                editor.unmark(window, cx);
            }
        })
        .cursor_text()
        // The input method's keys stop here, before any screen above the field sees them (IN-M1).
        .on_key_down(move |e, window, cx| {
            if !crate::key_chord::command_like(&e.keystroke.modifiers)
                && ime_editor.leaves_key_to_input_method(&e.keystroke.key, window, cx)
            {
                cx.stop_propagation();
            }
        })
        // A click anywhere on the field's chrome (its padding, the icon) focuses the editor.
        .on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
            window.focus(&handle, cx)
        });
        match named {
            Some((id, handle, value)) => crate::test_id::TestIdExt::test_id(field, id)
                .focus(&handle)
                .text(value)
                .into_any_element(),
            None => field.into_any_element(),
        }
    }
}

/// The bare input of a one-line field, no chrome: the editor with its colours at `style` in the regular weight (the palette's field is
/// the Title size, `PaletteTextField.swift:83`). The caller draws the icon, the padding and the clear button around it.
pub fn bare_input(editor: &FieldEditor, style: TextStyle, cx: &mut App) -> AnyElement {
    let theme = cx.theme();
    style_editor(editor, &theme, cx);
    let body = text_style(div(), style)
        .font_weight(gpui::FontWeight::NORMAL)
        .flex_1()
        .min_w(px(0.0))
        .text_color(theme.color(&color::TEXT));
    let body = crate::typing_pointer::hide_while_typing(
        body.id(gpui::ElementId::from(("bare-input", editor.key()))),
    );
    let guard = editor.clone();
    let body = body.on_key_down(move |e, window, cx| {
        if !crate::key_chord::command_like(&e.keystroke.modifiers)
            && guard.leaves_key_to_input_method(&e.keystroke.key, window, cx)
        {
            cx.stop_propagation();
        }
    });
    match &editor.kind {
        EditorKind::Single(e) => body.child(Input::new(e)).into_any_element(),
        EditorKind::Multi(e) => body.child(Textarea::new(e)).into_any_element(),
    }
}

/// The editor's own colours: ink for the text, tertiary ink for the placeholder, the accent selection, the ink caret.
fn style_editor(editor: &FieldEditor, theme: &Theme, cx: &mut App) {
    use gpui::transparent_black;
    use gpui_base::input::InputEditorStyle;
    let style = InputEditorStyle {
        foreground: theme.color(&color::TEXT),
        muted_foreground: theme.color(&color::TEXT3),
        background: transparent_black(),
        border: transparent_black(),
        selection: theme.color(&color::TEXT_SELECTION),
        caret: theme.color(&color::TEXT),
        ..InputEditorStyle::default()
    };
    match &editor.kind {
        EditorKind::Single(e) => e.update(cx, |s, _| s.set_editor_style(style)),
        EditorKind::Multi(e) => e.update(cx, |s, _| s.set_editor_style(style)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(ms: u64, base: Instant) -> Instant {
        base + Duration::from_millis(ms)
    }

    #[test]
    fn while_text_is_marked_every_key_passes() {
        let (mut g, now) = (ImeKeyGuard::default(), Instant::now());
        assert!(g.passes(true, now));
        assert!(g.passes(true, t(10, now)));
    }

    #[test]
    fn the_key_that_committed_passes_once_and_the_next_one_is_the_apps() {
        let (mut g, now) = (ImeKeyGuard::default(), Instant::now());
        g.sync(true, now); // a candidate is marked
        g.sync(false, t(500, now)); // Return committed it (a Change event)
        assert!(
            g.passes(false, t(501, now)),
            "the Return that committed must not send"
        );
        assert!(
            !g.passes(false, t(502, now)),
            "the next Return is the app's"
        );
    }

    #[test]
    fn a_commit_long_ago_does_not_swallow_a_later_key() {
        let (mut g, now) = (ImeKeyGuard::default(), Instant::now());
        g.sync(true, now);
        g.sync(false, t(10, now)); // committed with the mouse, a candidate click
        assert!(
            !g.passes(false, t(5_000, now)),
            "seconds later it is only a key"
        );
    }

    #[test]
    fn a_commit_before_the_key_still_covers_that_key() {
        // Windows Telex: the input method commits (marked -> not marked, no key yet), then Return arrives. Nothing asked `passes`
        // in between; only `sync` ran, from the editor's own observer.
        let (mut g, now) = (ImeKeyGuard::default(), Instant::now());
        g.sync(true, now);
        g.sync(false, t(3, now));
        assert!(
            g.passes(false, t(4, now)),
            "this Return belongs to the input method"
        );
        assert!(!g.passes(false, t(5, now)), "and the next one is the app's");
    }

    #[test]
    fn another_key_in_between_ends_the_cover() {
        // Mac: the committing Return went to the input method and never reached the app. A letter, then Return, must send.
        let (mut g, now) = (ImeKeyGuard::default(), Instant::now());
        g.sync(true, now);
        g.sync(false, t(1, now));
        g.other_key();
        assert!(!g.passes(false, t(2, now)));
    }

    #[test]
    fn a_field_that_never_composed_never_passes() {
        let (mut g, now) = (ImeKeyGuard::default(), Instant::now());
        assert!(!g.passes(false, now));
        g.reset();
        assert!(!g.passes(false, t(1, now)));
    }

    /// A window holding one kit text field, for the key tests below.
    struct Holder(FieldEditor);

    impl gpui::Render for Holder {
        fn render(
            &mut self,
            window: &mut Window,
            cx: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            gpui::div()
                .size_full()
                .child(text_field(&self.0).build(window, cx))
        }
    }

    #[gpui::test]
    fn select_all_then_backspace_clears_the_field_off_the_mac(cx: &mut gpui::TestAppContext) {
        // WIN-M4: on Windows, Ctrl+A then Backspace in the sidebar search removed only the last letter.
        cx.update(|cx| {
            cx.set_global(crate::Theme::new(castle_tokens::Appearance::Light));
            gpui_base::init(cx);
        });
        let (holder, vcx) =
            cx.add_window_view(|window, cx| Holder(new_single_line("Search", window, cx)));
        let editor = holder.read_with(vcx, |h, _| h.0.clone());
        vcx.update(|window, cx| {
            editor.set_value("tiếng việt", window, cx);
            editor.focus(window, cx);
        });
        vcx.run_until_parked();
        // Telex has an unfinished word marked when the chord arrives.
        let marked = vcx.update(|window, cx| {
            editor.set_value("", window, cx);
            let EditorKind::Single(state) = &editor.kind else {
                unreachable!()
            };
            state.update(cx, |s, cx| {
                gpui::EntityInputHandler::replace_and_mark_text_in_range(
                    s, None, "tiêng", None, window, cx,
                )
            });
            editor.composing(window, cx)
        });
        assert!(marked, "the test must start with marked text");
        let select_all = if std::env::consts::OS == "macos" {
            "cmd-a"
        } else {
            "ctrl-a"
        };
        vcx.simulate_keystrokes(select_all);
        vcx.simulate_keystrokes("backspace");
        assert!(
            !vcx.update(|window, cx| editor.composing(window, cx)),
            "Select all ends the composition"
        );
        assert_eq!(vcx.update(|_, cx| editor.value(cx)), "");
    }
}
