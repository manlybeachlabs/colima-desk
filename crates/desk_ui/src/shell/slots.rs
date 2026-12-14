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

use castle_kit::toolbar::ToolbarSpec;
use desk_state::Navigator;
use gpui::{AnyView, App, EntityId, SharedString};
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Default)]
struct Inner {
    actions: Option<AnyView>,
    search: Option<AnyView>,
    subtitle: Option<SharedString>,
    /// The page's buttons and tabs (what `PageToolbar` drew in the page's own row before): the id prefix of its test ids, what it
    /// shows and a number that changes when what it shows changes.
    toolbar: Option<(SharedString, ToolbarSpec, u64)>,
    /// The shell view that draws these slots; `None` for a handle nobody draws (a page built on its own).
    owner: Option<EntityId>,
    /// The navigator the shell listens on; a page's effects open other pages through it.
    navigator: Navigator,
    /// The page was built for an ask to open its Add connection sheet (first run's "Add a Remote Host…").
    open_add: bool,
    /// The address typed in the switcher's field for that ask ("Add deploy@203.0.113.7 as an SSH host…"): the sheet starts with it.
    add_address: Option<String>,
    /// The Connection Manager draws only the page's Add connection sheet over itself (ia-S35); the page sets `sheet_closed` when the
    /// sheet goes.
    sheet_only: bool,
    sheet_closed: bool,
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
    pub(crate) fn attach(&self, owner: EntityId, navigator: Navigator) {
        let mut inner = self.inner.borrow_mut();
        inner.owner = Some(owner);
        inner.navigator = navigator;
    }

    pub(crate) fn set_open_add(&self, open_add: bool) {
        self.inner.borrow_mut().open_add = open_add;
    }

    pub(crate) fn set_add_address(&self, address: Option<String>) {
        self.inner.borrow_mut().add_address = address;
    }

    /// Only the page's sheet is drawn (the Connection Manager's Add connection sheet, ia-S35).
    pub(crate) fn set_sheet_only(&self, on: bool) {
        let mut inner = self.inner.borrow_mut();
        inner.sheet_only = on;
        inner.sheet_closed = false;
    }

    pub fn sheet_only(&self) -> bool {
        self.inner.borrow().sheet_only
    }

    /// The page's sheet went (saved or cancelled): the owner draws again and lets go of the page.
    pub fn close_sheet(&self, cx: &mut App) {
        let was = std::mem::replace(&mut self.inner.borrow_mut().sheet_closed, true);
        if !was {
            self.changed(cx);
        }
    }

    pub(crate) fn sheet_closed(&self) -> bool {
        self.inner.borrow().sheet_closed
    }

    /// The address to start the Add connection sheet with (shell-S77): set only with [`ToolbarSlots::open_add_asked`].
    pub fn add_address(&self) -> Option<String> {
        self.inner.borrow().add_address.clone()
    }

    /// Whether the shell built this page because something asked for its Add connection sheet (shell-S69): the Connections page opens
    /// it when it starts.
    pub fn open_add_asked(&self) -> bool {
        self.inner.borrow().open_add
    }

    /// The page that filled these slots is gone: let go of what it put in them. Its buttons hold click handlers that own the page's
    /// view, and the view holds these slots, so without this the pair would keep each other (and the page's streams) alive.
    pub(crate) fn release(&self) {
        let mut inner = self.inner.borrow_mut();
        inner.actions = None;
        inner.search = None;
        inner.toolbar = None;
    }

    /// The shell's navigator: a page builds its effects' dependencies with it
    /// (`EffectRunner::with_deps(Deps::live(clients).with_navigator(env.toolbar.navigator()))`) so that
    /// `deps.navigator.open(NavigationRequest::page(Page::Machines))` in one of its effects shows that page. A handle that no shell
    /// draws has a navigator nobody listens on.
    pub fn navigator(&self) -> Navigator {
        self.inner.borrow().navigator.clone()
    }

    /// Tell the shell to draw again. A page calls the setters while it is drawn, and the window ignores a request to draw again that
    /// comes in the middle of a draw (`WindowInvalidator::invalidate_view` answers false), so the shell would keep the old words until
    /// something else made it draw (the subtitle said "Loading" under rows that had arrived). The request is made once the draw is over.
    fn changed(&self, cx: &mut App) {
        if let Some(owner) = self.inner.borrow().owner {
            cx.defer(move |cx| cx.notify(owner));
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

    /// The page's buttons and tabs as a [`ToolbarSpec`]; `prefix` starts their test ids (`containers` gives `containers-refresh`). Safe to call
    /// in every render: the window is told to draw again only when what the toolbar shows has changed (the click handlers are replaced
    /// at once, with no redraw, and the window uses the latest).
    pub fn set_toolbar(&self, prefix: impl Into<SharedString>, spec: ToolbarSpec, cx: &mut App) {
        let prefix = prefix.into();
        let sig = spec.signature();
        let same =
            matches!(&self.inner.borrow().toolbar, Some((p, _, s)) if *p == prefix && *s == sig);
        self.inner.borrow_mut().toolbar = Some((prefix, spec, sig));
        if !same {
            self.changed(cx);
        }
    }

    /// The page's buttons and tabs, with their id prefix.
    pub fn toolbar(&self) -> Option<(SharedString, ToolbarSpec)> {
        self.inner
            .borrow()
            .toolbar
            .as_ref()
            .map(|(p, s, _)| (p.clone(), s.clone()))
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

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{div, prelude::*, Context, Entity, IntoElement, Render, TestAppContext, Window};

    /// What the shell does: draws the slots' subtitle, with a page below it that fills the slots while it is drawn.
    struct Owner {
        slots: ToolbarSlots,
        page: Entity<Page>,
        drawn_subtitle: Option<SharedString>,
    }

    struct Page {
        slots: ToolbarSlots,
        loaded: bool,
    }

    impl Render for Page {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let words = if self.loaded { "3 images" } else { "Loading" };
            self.slots.set_subtitle(Some(words), cx);
            div()
        }
    }

    impl Render for Owner {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.drawn_subtitle = self.slots.subtitle();
            div().child(self.page.clone())
        }
    }

    /// E3: the page's words change while the page is drawn (its rows arrived); the shell draws them in the next frame, with nothing
    /// else asking it to.
    #[gpui::test]
    fn case_tbr_08_the_shell_draws_the_subtitle_a_page_sets_while_it_is_drawn(
        cx: &mut TestAppContext,
    ) {
        let slots = ToolbarSlots::new();
        let page_slots = slots.clone();
        let (owner, cx) = cx.add_window_view(move |window, cx| {
            let page = cx.new(|_| Page {
                slots: page_slots,
                loaded: false,
            });
            let _ = window;
            slots.attach(cx.entity_id(), Navigator::default());
            Owner {
                slots,
                page,
                drawn_subtitle: None,
            }
        });
        cx.run_until_parked();
        owner.read_with(cx, |o, _| {
            assert_eq!(o.drawn_subtitle.as_deref(), Some("Loading"));
        });
        owner.update(cx, |o, cx| {
            o.page.update(cx, |p, cx| {
                p.loaded = true;
                cx.notify();
            });
        });
        cx.run_until_parked();
        owner.read_with(cx, |o, _| {
            assert_eq!(o.drawn_subtitle.as_deref(), Some("3 images"));
        });
    }
}
