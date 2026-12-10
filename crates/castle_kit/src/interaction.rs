// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! The interaction states of a kit control and the rules that make them. Mac twin: `Components/InteractionState.swift`
//! (`KitPreviewState`, `kitLoading`, focus within) and the fills of `Buttons.swift`.
//!
//! Hover fills in at once and out on `snappy` (see `hover_fade.rs`); pressed lays the pressed fill; selected ("on") keeps the selected
//! fill; disabled is the one [`castle_tokens::DISABLED_OPACITY`]; loading shows a calm ring with a breathing core in the same size and is
//! disabled. Hover never shows on a disabled or loading control.

use castle_tokens::DISABLED_OPACITY;
use gpui::{App, Window};
use std::rc::Rc;

/// What a control does when pressed: called with the window and the app.
pub type Press = Rc<dyn Fn(&mut Window, &mut App)>;

/// What a toggle does: called with the value it wants to change to.
pub type Toggle = Rc<dyn Fn(bool, &mut Window, &mut App)>;

/// What a picker does: called with the index chosen.
pub type PickIndex = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// States forced on a control, for the gallery and the pictures (`KitPreviewState`). Live UI never sets this.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PreviewState {
    pub hovered: bool,
    pub pressed: bool,
    pub focused: bool,
}

impl PreviewState {
    pub const NONE: PreviewState = PreviewState {
        hovered: false,
        pressed: false,
        focused: false,
    };
    pub const HOVERED: PreviewState = PreviewState {
        hovered: true,
        ..PreviewState::NONE
    };
    pub const PRESSED: PreviewState = PreviewState {
        pressed: true,
        ..PreviewState::NONE
    };
    pub const FOCUSED: PreviewState = PreviewState {
        focused: true,
        ..PreviewState::NONE
    };
}

/// What a control is in, before the pointer is asked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Interaction {
    /// A toggle that is on, or the button of a panel that is open.
    pub on: bool,
    pub disabled: bool,
    pub loading: bool,
    pub forced: PreviewState,
}

impl Interaction {
    /// The pointer is on it (or forced), and it can react.
    pub fn hovered(&self, pointer_over: bool) -> bool {
        (pointer_over || self.forced.hovered) && !self.disabled && !self.loading
    }

    /// The press is down (or forced), and it can react.
    pub fn pressed(&self, mouse_down: bool) -> bool {
        (mouse_down || self.forced.pressed) && !self.disabled
    }

    /// A loading control is disabled: no click, key or shortcut can fire it twice.
    pub fn is_disabled(&self) -> bool {
        self.disabled || self.loading
    }

    /// The opacity of the whole control: dimmed when disabled (a loading one stays full, it shows its ring).
    pub fn opacity(&self) -> f32 {
        if self.disabled && !self.loading {
            DISABLED_OPACITY
        } else {
            1.0
        }
    }
}

/// The inherited-focus rule (`KitInheritedFocusRule`): a button inside a focusable container (a keyboard-driven list) does not draw
/// the container's focus as its own ring. Suppressed when the keyboard is not navigating, or when the container has focus.
pub fn ring_suppressed(keyboard_navigating: bool, container_focused: bool) -> bool {
    !keyboard_navigating || container_focused
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_and_loading_controls_do_not_hover() {
        let live = Interaction::default();
        assert!(live.hovered(true) && !live.hovered(false));
        assert!(Interaction {
            forced: PreviewState::HOVERED,
            ..live
        }
        .hovered(false));
        assert!(!Interaction {
            disabled: true,
            ..live
        }
        .hovered(true));
        assert!(!Interaction {
            loading: true,
            ..live
        }
        .hovered(true));
        assert!(!Interaction {
            disabled: true,
            ..live
        }
        .pressed(true));
    }

    #[test]
    fn disabled_is_one_opacity_and_loading_stays_full() {
        assert_eq!(
            Interaction {
                disabled: true,
                ..Interaction::default()
            }
            .opacity(),
            0.45
        );
        assert_eq!(
            Interaction {
                disabled: true,
                loading: true,
                ..Interaction::default()
            }
            .opacity(),
            1.0
        );
        assert!(Interaction {
            loading: true,
            ..Interaction::default()
        }
        .is_disabled());
    }

    #[test]
    fn a_container_with_focus_keeps_the_rings_off_its_buttons() {
        assert!(ring_suppressed(false, false), "mouse use: no ring");
        assert!(ring_suppressed(true, true), "the container draws its own");
        assert!(!ring_suppressed(true, false));
    }
}
