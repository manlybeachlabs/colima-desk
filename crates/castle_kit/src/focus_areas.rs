// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! The focus areas of the window and F6 / Shift+F6 to move between them: sidebar, message box, inspector
//! (`CoreCommandSpecs.swift:47-51`). The order is plain data; the handles are registered by the regions.

use gpui::{App, FocusHandle, Global, Window};
use std::collections::HashMap;

/// A part of the window that takes focus as a whole.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FocusArea {
    Sidebar,
    MessageBox,
    Inspector,
}

impl FocusArea {
    /// The F6 order.
    pub const ORDER: [FocusArea; 3] = [
        FocusArea::Sidebar,
        FocusArea::MessageBox,
        FocusArea::Inspector,
    ];

    pub const fn title(self) -> &'static str {
        match self {
            FocusArea::Sidebar => "Sidebar",
            FocusArea::MessageBox => "Message Box",
            FocusArea::Inspector => "Inspector",
        }
    }

    /// The command that jumps straight to the area.
    pub const fn command_id(self) -> &'static str {
        match self {
            FocusArea::Sidebar => "core.focusSidebar",
            FocusArea::MessageBox => "core.focusComposer",
            FocusArea::Inspector => "core.focusInspector",
        }
    }
}

/// The area after `current` among those `available` (a hidden inspector is not one), going back when `backwards`. With no current
/// area (focus is elsewhere) forwards gives the first and backwards the last. None when no area is available.
pub fn next_area(
    current: Option<FocusArea>,
    available: &[FocusArea],
    backwards: bool,
) -> Option<FocusArea> {
    let list: Vec<FocusArea> = FocusArea::ORDER
        .into_iter()
        .filter(|a| available.contains(a))
        .collect();
    if list.is_empty() {
        return None;
    }
    let at = current.and_then(|c| list.iter().position(|a| *a == c));
    let n = list.len();
    let next = match (at, backwards) {
        (Some(i), false) => (i + 1) % n,
        (Some(i), true) => (i + n - 1) % n,
        (None, false) => 0,
        (None, true) => n - 1,
    };
    Some(list[next])
}

/// The focus handles the regions registered (a region that is hidden removes its handle).
#[derive(Default)]
pub struct FocusAreas {
    handles: HashMap<FocusArea, FocusHandle>,
}

impl Global for FocusAreas {}

impl FocusAreas {
    pub fn register(cx: &mut App, area: FocusArea, handle: FocusHandle) {
        if !cx.has_global::<FocusAreas>() {
            cx.set_global(FocusAreas::default());
        }
        cx.global_mut::<FocusAreas>().handles.insert(area, handle);
    }

    pub fn unregister(cx: &mut App, area: FocusArea) {
        if cx.has_global::<FocusAreas>() {
            cx.global_mut::<FocusAreas>().handles.remove(&area);
        }
    }

    /// The area that holds focus now, if any.
    pub fn current(&self, window: &Window, cx: &App) -> Option<FocusArea> {
        FocusArea::ORDER.into_iter().find(|a| {
            self.handles
                .get(a)
                .is_some_and(|h| h.contains_focused(window, cx))
        })
    }

    /// Focuses one area; false when it has no handle.
    pub fn focus(cx: &mut App, window: &mut Window, area: FocusArea) -> bool {
        let Some(handle) = cx
            .try_global::<FocusAreas>()
            .and_then(|a| a.handles.get(&area).cloned())
        else {
            return false;
        };
        window.focus(&handle, cx);
        true
    }

    /// F6 (`backwards` false) or Shift+F6: the next area. False when there is none to go to.
    pub fn cycle(cx: &mut App, window: &mut Window, backwards: bool) -> bool {
        let Some((current, available)) = cx.try_global::<FocusAreas>().map(|a| {
            (
                a.current(window, cx),
                a.handles.keys().copied().collect::<Vec<_>>(),
            )
        }) else {
            return false;
        };
        match next_area(current, &available, backwards) {
            Some(area) => Self::focus(cx, window, area),
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use FocusArea::*;

    #[test]
    fn f6_walks_sidebar_message_box_inspector_and_wraps() {
        let all = [Sidebar, MessageBox, Inspector];
        assert_eq!(next_area(Some(Sidebar), &all, false), Some(MessageBox));
        assert_eq!(next_area(Some(MessageBox), &all, false), Some(Inspector));
        assert_eq!(next_area(Some(Inspector), &all, false), Some(Sidebar));
        assert_eq!(next_area(Some(Sidebar), &all, true), Some(Inspector));
        assert_eq!(next_area(Some(MessageBox), &all, true), Some(Sidebar));
    }

    #[test]
    fn a_hidden_area_is_skipped_and_no_current_starts_at_an_end() {
        let two = [Sidebar, MessageBox];
        assert_eq!(next_area(Some(MessageBox), &two, false), Some(Sidebar));
        assert_eq!(next_area(None, &two, false), Some(Sidebar));
        assert_eq!(next_area(None, &two, true), Some(MessageBox));
        assert_eq!(
            next_area(Some(Inspector), &two, false),
            Some(Sidebar),
            "focus was in a hidden area"
        );
        assert_eq!(next_area(Some(Sidebar), &[], false), None);
        assert_eq!(next_area(Some(Sidebar), &[Sidebar], false), Some(Sidebar));
    }
}
