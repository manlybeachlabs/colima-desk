// Colima Desk's own: written for castle_kit (MIT).
//! The footer buttons of a form sheet: Cancel, and the primary action (default for Return, dimmed until the form is valid).
//! `Sheet::new(..).buttons(sheet_footer(FooterSpec::new("Create", ..)))`.

use crate::sheet::{SheetButton, SheetRole};
use gpui::{App, ClickEvent, SharedString, Window};
use std::rc::Rc;

type Click = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

pub struct FooterSpec {
    primary: SharedString,
    cancel: SharedString,
    enabled: bool,
    danger: bool,
    on_primary: Click,
    on_cancel: Click,
    id: SharedString,
}

impl FooterSpec {
    /// `FooterSpec::new("new-machine", "Create", on_create, on_cancel)`: buttons get the test ids `<id>-cancel` and `<id>-primary`.
    pub fn new(
        id: impl Into<SharedString>,
        primary: impl Into<SharedString>,
        on_primary: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        on_cancel: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            primary: primary.into(),
            cancel: "Cancel".into(),
            enabled: true,
            danger: false,
            on_primary: Rc::new(on_primary),
            on_cancel: Rc::new(on_cancel),
            id: id.into(),
        }
    }
    /// The primary action waits for a valid form.
    pub fn enabled(mut self, on: bool) -> Self {
        self.enabled = on;
        self
    }
    /// A red primary action (Delete): never the default, Cancel is.
    pub fn danger(mut self, on: bool) -> Self {
        self.danger = on;
        self
    }
    pub fn cancel_label(mut self, l: impl Into<SharedString>) -> Self {
        self.cancel = l.into();
        self
    }
}

/// Cancel and the primary action, in sheet order.
pub fn sheet_footer(spec: FooterSpec) -> Vec<SheetButton> {
    let (c, p) = (spec.on_cancel, spec.on_primary);
    vec![
        SheetButton::new(spec.cancel, SheetRole::Cancel, move |e, w, cx| c(e, w, cx))
            .test_id(format!("{}-cancel", spec.id)),
        SheetButton::new(
            spec.primary,
            if spec.danger {
                SheetRole::Danger
            } else {
                SheetRole::Action
            },
            move |e, w, cx| p(e, w, cx),
        )
        .default_button(!spec.danger)
        .enabled(spec.enabled)
        .test_id(format!("{}-primary", spec.id)),
    ]
}
