// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! Whether the person is moving with the keyboard right now. Mac twin: `Components/KeyboardNavigation.swift`.
//! Tab (with or without Shift) turns it on, any mouse down turns it off, other keys leave it as it is. The focus ring shows only
//! while it is on, so a click never draws a ring but a Tab always does.

use gpui::{actions, div, App, Div, Global, KeyBinding, Keystroke};

actions!(blitz_kit, [FocusNextStop, FocusPrevStop]);

/// The rule, apart from GPUI so a test can drive it without events.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeyboardNavigationRule {
    pub is_navigating: bool,
}

impl KeyboardNavigationRule {
    /// A key down: Tab (with or without Shift) turns it on; other keys leave it as it is.
    pub fn key_down(&mut self, key: &str) {
        if key == "tab" {
            self.is_navigating = true;
        }
    }

    /// Any mouse down turns it off.
    pub fn mouse_down(&mut self) {
        self.is_navigating = false;
    }
}

/// The rule as a GPUI global.
#[derive(Clone, Copy, Debug, Default)]
pub struct KeyboardNavigating(pub KeyboardNavigationRule);

impl Global for KeyboardNavigating {}

/// Starts watching Tab: call once at start. The window's root element wires the rest with [`KeyboardNavigationRoot::keyboard_navigation`].
pub fn install(cx: &mut App) {
    if cx.has_global::<KeyboardNavigating>() {
        // Once per app: a second call would bind the keys and watch them twice.
        return;
    }
    cx.set_global(KeyboardNavigating::default());
    // GPUI moves focus along its tab stops only when told to: Tab and Shift+Tab ask the active window to do it. A text field that
    // binds Tab itself (a context more specific than this one) keeps it.
    cx.bind_keys([
        KeyBinding::new("tab", FocusNextStop, None),
        KeyBinding::new("shift-tab", FocusPrevStop, None),
    ]);
    // Every key, before anything else: Tab turns the rule on. A plain Tab with nothing focused starts at the first tab stop (key
    // bindings dispatch from the focused element, so with no focus no action would run).
    cx.intercept_keystrokes(|event, window, cx| {
        note_key(&event.keystroke, cx);
        let k = &event.keystroke;
        let m = k.modifiers;
        let plain = crate::key_chord::is_plain(&m);
        if k.key == "tab" && plain && window.focused(cx).is_none() {
            if m.shift {
                window.focus_prev(cx)
            } else {
                window.focus_next(cx)
            }
            cx.stop_propagation();
        }
    })
    .detach();
}

/// Feeds one keystroke to the rule (also used by tests and by hosts that see keys themselves).
pub fn note_key(keystroke: &Keystroke, cx: &mut App) {
    let mut rule = cx
        .try_global::<KeyboardNavigating>()
        .map(|g| g.0)
        .unwrap_or_default();
    let before = rule;
    rule.key_down(&keystroke.key);
    if rule != before {
        cx.set_global(KeyboardNavigating(rule));
        cx.refresh_windows();
    }
}

/// A mouse down anywhere in the window: the ring goes away.
pub fn note_mouse_down(cx: &mut App) {
    let mut rule = cx
        .try_global::<KeyboardNavigating>()
        .map(|g| g.0)
        .unwrap_or_default();
    if rule.is_navigating {
        rule.mouse_down();
        cx.set_global(KeyboardNavigating(rule));
        cx.refresh_windows();
    }
}

/// Whether the keyboard moves focus now.
pub fn is_navigating(cx: &App) -> bool {
    cx.try_global::<KeyboardNavigating>()
        .is_some_and(|g| g.0.is_navigating)
}

/// Put this on the root element of a window: every mouse down (seen first, before any child) turns the rule off, and Tab and
/// Shift+Tab move focus along the tab stops (GPUI only does it when asked).
pub trait KeyboardNavigationRoot: gpui::InteractiveElement + Sized {
    fn keyboard_navigation(self) -> Self {
        self.capture_any_mouse_down(|_, _, cx| note_mouse_down(cx))
            .on_action(|_: &FocusNextStop, window, cx| window.focus_next(cx))
            .on_action(|_: &FocusPrevStop, window, cx| window.focus_prev(cx))
    }
}

impl KeyboardNavigationRoot for Div {}
impl KeyboardNavigationRoot for gpui::Stateful<Div> {}

/// A root with the navigation wired (for tests and small windows).
pub fn navigation_root() -> Div {
    div().keyboard_navigation()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_turns_it_on_and_a_mouse_down_off_and_other_keys_leave_it() {
        let mut r = KeyboardNavigationRule::default();
        assert!(!r.is_navigating);
        r.key_down("a");
        assert!(!r.is_navigating, "a letter does not turn it on");
        r.key_down("tab");
        assert!(r.is_navigating);
        r.key_down("a");
        assert!(r.is_navigating, "other keys leave it as it is");
        r.mouse_down();
        assert!(!r.is_navigating);
        r.key_down("down");
        assert!(!r.is_navigating, "arrows do not turn it on");
    }
}
