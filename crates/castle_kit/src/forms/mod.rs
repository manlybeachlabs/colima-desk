// Colima Desk's own: written for castle_kit (MIT).
//! The form controls of the sheets and settings pages (KIT-007). Swift twin: `Sources/CastleDesign/Forms/FormRows.swift`, spec
//! `docs/spec-design-forms.md` (`design-forms-S01` to `S08`).
//!
//! Every control is **controlled**: the page owns the value, passes it in each frame and gets the new one in `on_change`. Every row takes an
//! `id` (`<page>-<control>`) and its parts add a suffix (`-minus`, `-plus`, `-value`, `-slider`, `-path`, `-choose`, `-field`, `-problem`).
//! Rows draw through `.build(window, cx) -> AnyElement`; `.control(window, cx)` gives the bare control (no term, no help) for a place that
//! has its own row (a sheet's card row, a table cell).

pub mod card;
pub mod field;
pub mod footer;
pub mod math;
pub mod path;
pub mod picker;
pub mod row;
pub mod slider;
pub mod stepper;
pub mod steps;
#[cfg(test)]
mod tests;

pub use card::{FormCard, SheetRow};
pub use field::LabelledField;
pub use footer::{sheet_footer, FooterSpec};
pub use path::PathRow;
pub use picker::{Picker, PickerOption};
pub use row::{ChoiceRow, FormRow, ToggleRow};
pub use slider::SliderRow;
pub use stepper::StepperRow;
pub use steps::{StepList, StepRow, StepStatus};

use gpui::{App, Window};
use std::rc::Rc;

/// A control's answer: the new value.
pub type OnChange<T> = Rc<dyn Fn(T, &mut Window, &mut App)>;
/// A press with nothing to report (Choose…).
pub type OnPress = Rc<dyn Fn(&mut Window, &mut App)>;

/// The id of a part of a control: `<id>-<part>`.
pub(crate) fn sub(id: &gpui::SharedString, part: &str) -> gpui::ElementId {
    gpui::ElementId::Name(format!("{id}-{part}").into())
}
