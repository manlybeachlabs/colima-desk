// Colima Desk's own: written for castle_kit (MIT).
//! A text field with its label above, a help line and a validation message under it (`LabelledField`, `design-forms-S01`, `S02`). A problem
//! is one sentence in plain words, orange with a triangle, and the field's edge turns orange; a hint is grey. Ids: `<id>` for the block,
//! `<id>-field`, `<id>-problem`, `<id>-help`.

use crate::{
    test_id::TestIdExt as _,
    text_field,
    validation::{field_label, hint, problem},
    FieldEditor, ThemeExt as _,
};
use castle_tokens::metrics::S4;
use gpui::{div, prelude::*, px, AnyElement, App, SharedString, Window};

pub struct LabelledField<'a> {
    id: SharedString,
    label: SharedString,
    editor: &'a FieldEditor,
    help: Option<SharedString>,
    problem: Option<SharedString>,
    disabled: bool,
    mono: bool,
    icon: Option<&'static str>,
}

impl<'a> LabelledField<'a> {
    pub fn new(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        editor: &'a FieldEditor,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            editor,
            help: None,
            problem: None,
            disabled: false,
            mono: false,
            icon: None,
        }
    }
    pub fn help(mut self, help: impl Into<SharedString>) -> Self {
        self.help = Some(help.into());
        self
    }
    /// A problem with the value: a sentence in plain words (`None`: none).
    pub fn problem(mut self, problem: Option<impl Into<SharedString>>) -> Self {
        self.problem = problem.map(Into::into);
        self
    }
    pub fn disabled(mut self, on: bool) -> Self {
        self.disabled = on;
        self
    }
    pub fn mono(mut self, on: bool) -> Self {
        self.mono = on;
        self
    }
    pub fn icon(mut self, name: &'static str) -> Self {
        self.icon = Some(name);
        self
    }
    pub fn build(self, window: &mut Window, cx: &mut App) -> AnyElement {
        let theme = cx.theme();
        let mut field = text_field(self.editor)
            .error(self.problem.is_some())
            .disabled(self.disabled)
            .mono(self.mono);
        if let Some(i) = self.icon {
            field = field.icon(i);
        }
        let field = field
            .build(window, cx)
            .test_id(format!("{}-field", self.id));
        let mut col = div()
            .flex()
            .flex_col()
            .gap(px(S4))
            .w_full()
            .child(field_label(self.label, &theme))
            .child(field);
        if let Some(p) = self.problem {
            col = col.child(problem(p, &theme).test_id(format!("{}-problem", self.id)));
        } else if let Some(h) = self.help {
            col = col.child(hint(h, &theme).test_id(format!("{}-help", self.id)));
        }
        col.into_any_element()
    }
}
