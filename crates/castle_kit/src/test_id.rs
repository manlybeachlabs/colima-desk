// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! Element ids for real-input tests (P0-XRUN, `docs/parity/MECHANISM.md` §2).
//!
//! The Mac app gives its controls accessibility ids (`sidebar.newSession`, `composer.send`) and its smoke scenarios find controls by
//! them. The same ids go on the Rust elements: `.test_id("sidebar.newSession")` on any element records the element's window bounds
//! every frame into a per-window table, but only after [`enable`] ran (the app calls it when `CASTLE_TEST_IDS=<socket path>` is set).
//! Without it the wrapper draws its child and does nothing else: one boolean read per element per frame.
//!
//! The table is read by the ids socket of the app (`apps/blitz_demo/src/app.rs`) and by the runner `xrun` through it. An element that
//! is not drawn in a frame is not in the table of that frame: the app clears the window's table and asks for a new frame before it
//! answers (see `clear_window`), so `expectAbsent` is true when the element is really gone.

use gpui::{
    AnyElement, App, Bounds, Element, ElementId, FocusHandle, GlobalElementId, InspectorElementId,
    IntoElement, LayoutId, Pixels, SharedString, Window,
};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    sync::atomic::{AtomicBool, Ordering},
};

static ENABLED: AtomicBool = AtomicBool::new(false);

thread_local! {
    /// One table per thread. The app draws and reads it on its one UI thread (the ids socket asks that thread and gets the answer
    /// back over a channel). Each `#[gpui::test]` runs its windows on its own thread, and window ids start over in every test, so a
    /// process-wide table let parallel tests clear and overwrite each other's frames (`tooltip::the_bubble_is_in_the_ids_table` failed
    /// once that way).
    static TABLE: RefCell<BTreeMap<u64, Vec<Entry>>> = const { RefCell::new(BTreeMap::new()) };
}

thread_local! {
    /// The focus handles of the kit's controls by their key (`<control id>-focus`), filled by [`register_focus`] while the recording is
    /// on. An element whose test id is the control's own id reports `focused` through it, without each caller passing the handle.
    static FOCUS: RefCell<BTreeMap<String, FocusHandle>> = const { RefCell::new(BTreeMap::new()) };
}

/// A control tells the table which focus handle it keeps under `key` (a no-op unless the recording is on).
pub(crate) fn register_focus(key: &ElementId, handle: &FocusHandle) {
    if is_enabled() {
        FOCUS.with_borrow_mut(|m| m.insert(key.to_string().replace('.', "-"), handle.clone()));
    }
}

pub(crate) fn registered_focus(id: &str) -> Option<FocusHandle> {
    // `toolbar.target` (the test id) and `toolbar-target` (the control's own id) are the same control.
    FOCUS.with_borrow(|m| m.get(&format!("{}-focus", id.replace('.', "-"))).cloned())
}

thread_local! {
    /// The ids drawn twice in one frame at different places, per window: two controls with one id (the driver would press the later one,
    /// fr2 F2). Filled by [`record`], emptied with the window's table by [`clear_window`].
    static DUPLICATES: RefCell<BTreeMap<u64, Vec<String>>> = const { RefCell::new(BTreeMap::new()) };
}

/// What the table knows of one element in the last frame, in window points (logical pixels, origin at the window's top left).
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub id: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub enabled: bool,
    pub focused: bool,
    /// The words the element shows (or its value): what `expectText` and `expectValue` read.
    pub text: String,
}

/// The id of a row of a menu: `linux.menu.<title as a slug>` ("Until I turn it on" is `linux.menu.until-i-turn-it-on`). The Mac's menus
/// have no ids of their own; a port-only id starts with `linux.`.
pub fn menu_id(title: &str) -> String {
    let mut slug = String::new();
    for c in title.chars() {
        if c.is_alphanumeric() {
            slug.extend(c.to_lowercase());
        } else if !slug.ends_with('-') {
            slug.push('-');
        }
    }
    format!("linux.menu.{}", slug.trim_matches('-'))
}

/// Turns the recording on for the whole process. Called once at start, before the first frame.
pub fn enable() {
    ENABLED.store(true, Ordering::Relaxed);
}

pub fn is_enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// Forgets what one window's last frame recorded (the next frame fills it again).
pub fn clear_window(window: u64) {
    TABLE.with_borrow_mut(|t| t.remove(&window));
    DUPLICATES.with_borrow_mut(|d| d.remove(&window));
}

/// The ids two elements of one window drew in the same frame, at different places (empty when every id is unique). Call it after
/// [`clear_window`] and one frame: an element drawn again in the same place by a second frame is not a duplicate.
pub fn duplicate_ids(window: u64) -> Vec<String> {
    DUPLICATES.with_borrow(|d| d.get(&window).cloned().unwrap_or_default())
}

/// Every entry of every window, in the order the elements were drawn (window by window).
pub fn snapshot() -> Vec<Entry> {
    TABLE.with_borrow(|t| t.values().flatten().cloned().collect())
}

/// The entries of one window.
pub fn snapshot_window(window: u64) -> Vec<Entry> {
    TABLE.with_borrow(|t| t.get(&window).cloned().unwrap_or_default())
}

fn record(window: u64, entry: Entry) {
    TABLE.with_borrow_mut(|t| {
        let list = t.entry(window).or_default();
        // The same id drawn twice in a frame (a row in two lists): the later one wins, like a second element of the same id on the Mac.
        match list.iter_mut().find(|e| e.id == entry.id) {
            Some(old) => {
                if (old.x, old.y, old.w, old.h) != (entry.x, entry.y, entry.w, entry.h) {
                    DUPLICATES.with_borrow_mut(|d| {
                        let ids = d.entry(window).or_default();
                        if !ids.contains(&entry.id) {
                            ids.push(entry.id.clone());
                        }
                    });
                }
                *old = entry
            }
            None => list.push(entry),
        }
    });
}

/// The ids element: wraps a child, lays out and paints it unchanged, and records its bounds.
pub struct TestId {
    id: SharedString,
    child: AnyElement,
    text: Option<SharedString>,
    enabled: bool,
    focus: Option<FocusHandle>,
}

impl TestId {
    /// The words the element shows, for `expectText` and `expectValue`.
    pub fn text(mut self, text: impl Into<SharedString>) -> Self {
        self.text = Some(text.into());
        self
    }

    /// The element is drawn but cannot be pressed (the table says `enabled: false`; the Mac's AXEnabled).
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// The element is the control built under `control_id` (a kit control keeps its focus under `<control id>-focus`): the table says
    /// `focused: true` while it has the keyboard, though its test id is another name.
    pub fn focus_of(mut self, control_id: &str) -> Self {
        if let Some(h) = registered_focus(control_id) {
            self.focus = Some(h);
        }
        self
    }

    /// The element owns this focus handle: the table says `focused: true` while it has the keyboard (`expectFocused`).
    pub fn focus(mut self, handle: &FocusHandle) -> Self {
        self.focus = Some(handle.clone());
        self
    }
}

/// `.test_id("sidebar.newSession")` on anything that draws. Put it last in the chain: it returns a [`TestId`], which is an element but
/// has no styling methods of its own.
pub trait TestIdExt: IntoElement + Sized {
    fn test_id(self, id: impl Into<SharedString>) -> TestId {
        TestId {
            id: id.into(),
            child: self.into_any_element(),
            text: None,
            enabled: true,
            focus: None,
        }
    }
}

impl<T: IntoElement> TestIdExt for T {}

impl Element for TestId {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.prepaint(window, cx);
        if is_enabled() {
            let focused = match &self.focus {
                Some(f) => f.is_focused(window),
                None => registered_focus(&self.id).is_some_and(|f| f.is_focused(window)),
            };
            record(
                window.window_handle().window_id().as_u64(),
                Entry {
                    id: self.id.to_string(),
                    x: f32::from(bounds.origin.x),
                    y: f32::from(bounds.origin.y),
                    w: f32::from(bounds.size.width),
                    h: f32::from(bounds.size.height),
                    enabled: self.enabled,
                    focused,
                    text: self
                        .text
                        .as_ref()
                        .map(|t| t.to_string())
                        .unwrap_or_default(),
                },
            );
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{
        div, px, size, Context, ParentElement, Render, Styled, TestAppContext, VisualTestContext,
    };

    struct Probe;
    impl Render for Probe {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .size_full()
                .child(
                    div()
                        .w(px(100.0))
                        .h(px(30.0))
                        .child("hello")
                        .test_id("probe.button")
                        .text("hello")
                        .enabled(false),
                )
                .child(div().w(px(50.0)).h(px(20.0)).test_id("probe.other"))
        }
    }

    #[gpui::test]
    fn an_element_with_an_id_is_recorded_with_its_bounds_once_enabled(cx: &mut TestAppContext) {
        enable();
        let (_, cx) = cx.add_window_view(|_, _| Probe);
        let cx: &mut VisualTestContext = cx;
        cx.simulate_resize(size(px(400.0), px(300.0)));
        cx.run_until_parked();
        let all = snapshot();
        let button = all
            .iter()
            .find(|e| e.id == "probe.button")
            .expect("probe.button is in the table");
        assert_eq!((button.w, button.h), (100.0, 30.0));
        assert_eq!(button.text, "hello");
        assert!(!button.enabled);
        assert!(all
            .iter()
            .find(|e| e.id == "probe.other")
            .is_some_and(|e| e.enabled && e.y >= 30.0));
    }

    #[gpui::test]
    fn case_xrun_dup_01_two_controls_with_one_id_are_reported(cx: &mut TestAppContext) {
        struct Twice;
        impl Render for Twice {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div()
                    .size_full()
                    .child(div().w(px(60.0)).h(px(20.0)).test_id("row.start"))
                    .child(div().w(px(60.0)).h(px(20.0)).test_id("row.start"))
                    .child(div().w(px(60.0)).h(px(20.0)).test_id("row.stop"))
            }
        }
        enable();
        let (_, cx) = cx.add_window_view(|_, _| Twice);
        let cx: &mut VisualTestContext = cx;
        let window = cx.windows()[0].window_id().as_u64();
        clear_window(window);
        cx.simulate_resize(size(px(400.0), px(300.0)));
        cx.run_until_parked();
        assert_eq!(duplicate_ids(window), ["row.start"]);
    }

    /// Two tests drawing at once, each with its window 1: neither clears nor sees the other's entries (the parallel failure of
    /// `tooltip::the_bubble_is_in_the_ids_table`).
    #[test]
    fn a_thread_sees_only_the_windows_it_drew() {
        let entry = |id: &str| Entry {
            id: id.into(),
            x: 0.0,
            y: 0.0,
            w: 1.0,
            h: 1.0,
            enabled: true,
            focused: false,
            text: String::new(),
        };
        record(1, entry("mine"));
        std::thread::spawn(move || {
            assert!(
                snapshot_window(1).is_empty(),
                "another thread's window 1 is not this one's"
            );
            record(1, entry("theirs"));
            clear_window(1);
            record(1, entry("theirs-again"));
        })
        .join()
        .unwrap();
        let ids: Vec<String> = snapshot_window(1).into_iter().map(|e| e.id).collect();
        assert_eq!(ids, ["mine"]);
        clear_window(1);
    }
}
