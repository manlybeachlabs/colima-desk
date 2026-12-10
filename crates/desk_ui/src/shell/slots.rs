// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The toolbar slots a page fills (`PageEnv::toolbar`). The shell draws the row (title, subtitle, round buttons, search, the target
//! chip, Open in New Window) and the page tells it what goes in its places, as the Swift pages do with `pageToolbar`:
//!
//! ```ignore
//! env.toolbar.set_subtitle(Some("4 rows"), cx);          // "default ▾ · 4 rows": the shell puts the chip before it
//! env.toolbar.set_actions(Some(my_round_buttons), cx);    // the page's round buttons, in the Swift place (x 376 in the content)
//! env.toolbar.set_search(Some(my_search_field), cx);      // the search field, before the trailing button
//! ```
//!
//! A handle is cheap to clone and belongs to one page view: the shell makes a new one each time it builds a page, so the previous
//! page's buttons go with it. The setters tell the shell to draw again; calling them with the value already set costs nothing.

use gpui::{AnyView, App, EntityId, SharedString};
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Default)]
struct Inner {
    actions: Option<AnyView>,
    search: Option<AnyView>,
    subtitle: Option<SharedString>,
    /// The shell view that draws these slots; `None` for a handle nobody draws (a page built on its own).
    owner: Option<EntityId>,
}

/// What a page may put in the toolbar row.
#[derive(Clone, Default)]
pub struct ToolbarSlots {
    inner: Rc<RefCell<Inner>>,
}

impl ToolbarSlots {
    pub fn new() -> Self {
        Self::default()
    }

    /// The shell calls this once for the handle it hands to a page.
    pub(crate) fn attach(&self, owner: EntityId) {
        self.inner.borrow_mut().owner = Some(owner);
    }

    fn changed(&self, cx: &mut App) {
        if let Some(owner) = self.inner.borrow().owner {
            cx.notify(owner);
        }
    }

    /// The page's round buttons (a `+`, a refresh), drawn in the Swift place after the title.
    pub fn set_actions(&self, view: Option<AnyView>, cx: &mut App) {
        let same = match (&self.inner.borrow().actions, &view) {
            (None, None) => true,
            (Some(a), Some(b)) => a.entity_id() == b.entity_id(),
            _ => false,
        };
        if !same {
            self.inner.borrow_mut().actions = view;
            self.changed(cx);
        }
    }

    /// The page's search field, drawn before the trailing button.
    pub fn set_search(&self, view: Option<AnyView>, cx: &mut App) {
        let same = match (&self.inner.borrow().search, &view) {
            (None, None) => true,
            (Some(a), Some(b)) => a.entity_id() == b.entity_id(),
            _ => false,
        };
        if !same {
            self.inner.borrow_mut().search = view;
            self.changed(cx);
        }
    }

    /// The words after the target chip under the title, like "4 rows" or "2 of 20 shown".
    pub fn set_subtitle(&self, text: Option<impl Into<SharedString>>, cx: &mut App) {
        let text = text.map(Into::into);
        if self.inner.borrow().subtitle != text {
            self.inner.borrow_mut().subtitle = text;
            self.changed(cx);
        }
    }

    pub fn actions(&self) -> Option<AnyView> {
        self.inner.borrow().actions.clone()
    }

    pub fn search(&self) -> Option<AnyView> {
        self.inner.borrow().search.clone()
    }

    pub fn subtitle(&self) -> Option<SharedString> {
        self.inner.borrow().subtitle.clone()
    }
}
