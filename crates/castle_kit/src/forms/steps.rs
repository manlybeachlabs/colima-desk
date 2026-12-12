// Colima Desk's own: written for castle_kit (MIT).
//! The steps of a long operation (creating or starting a machine): a mark per step (waiting circle, turning arc, green check, red cross), the
//! current one in semibold, each step's time, an optional bar, Colima's latest line and the total ("step 2 of 4 · 0:50").
//! Swift twin: `StepProgressView` (`Sources/CastleDesign/Feedback/StepProgressView.swift`). Ids: `<prefix>-step-<n>` (1-based) and
//! `<prefix>-step-<n>-<status>`, `<prefix>-line`, `<prefix>-elapsed`, `<prefix>-fraction`.

use crate::{
    charts::meter::meter, icon, status_shape, test_id::TestIdExt as _, text_style, StatusShape,
    ThemeExt as _,
};
use castle_tokens::{color, TextStyle};
use gpui::{div, prelude::*, px, AnyElement, App, FontWeight, SharedString, Window};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepStatus {
    Waiting,
    Running,
    Done,
    Failed,
}

impl StepStatus {
    pub const ALL: [StepStatus; 4] = [Self::Waiting, Self::Running, Self::Done, Self::Failed];
    pub fn name(self) -> &'static str {
        match self {
            Self::Waiting => "waiting",
            Self::Running => "running",
            Self::Done => "done",
            Self::Failed => "failed",
        }
    }
}

#[derive(Clone, Debug)]
pub struct StepRow {
    pub title: SharedString,
    pub status: StepStatus,
    /// "0:42" for a running or finished step.
    pub elapsed: Option<SharedString>,
}

impl StepRow {
    pub fn new(title: impl Into<SharedString>, status: StepStatus) -> Self {
        Self {
            title: title.into(),
            status,
            elapsed: None,
        }
    }
    pub fn elapsed(mut self, e: impl Into<SharedString>) -> Self {
        self.elapsed = Some(e.into());
        self
    }
}

pub const ROW_HEIGHT: f32 = 28.0;

/// "step 2 of 4 · 0:50": the words for the total line.
pub fn total_words(rows: &[StepRow], elapsed: &str) -> String {
    let n = rows
        .iter()
        .position(|r| matches!(r.status, StepStatus::Running | StepStatus::Failed))
        .map(|i| i + 1)
        .unwrap_or_else(|| {
            rows.iter()
                .filter(|r| r.status == StepStatus::Done)
                .count()
                .max(1)
        });
    format!("step {n} of {} · {elapsed}", rows.len())
}

pub struct StepList {
    prefix: SharedString,
    rows: Vec<StepRow>,
    line: Option<SharedString>,
    fraction: Option<f32>,
    total: SharedString,
}

impl StepList {
    pub fn new(prefix: impl Into<SharedString>, rows: Vec<StepRow>) -> Self {
        Self {
            prefix: prefix.into(),
            rows,
            line: None,
            fraction: None,
            total: SharedString::default(),
        }
    }
    /// Colima's latest line, shown as "Colima: <line>" in mono.
    pub fn line(mut self, line: impl Into<SharedString>) -> Self {
        self.line = Some(line.into());
        self
    }
    /// A bar (the download), 0 to 1.
    pub fn fraction(mut self, f: f32) -> Self {
        self.fraction = Some(f.clamp(0.0, 1.0));
        self
    }
    /// The total, at the right of the line ("step 2 of 4 · 0:50").
    pub fn total(mut self, t: impl Into<SharedString>) -> Self {
        self.total = t.into();
        self
    }

    pub fn build(self, _window: &mut Window, cx: &mut App) -> AnyElement {
        let theme = cx.theme();
        let p = self.prefix.clone();
        let mut list = div().flex().flex_col().w_full();
        for (i, row) in self.rows.iter().enumerate() {
            let n = i + 1;
            let mark: AnyElement = match row.status {
                StepStatus::Waiting => div()
                    .size(px(14.0))
                    .rounded_full()
                    .border(px(1.5))
                    .border_color(theme.color(&color::TEXT3))
                    .into_any_element(),
                StepStatus::Running => status_shape(
                    StatusShape::Arc,
                    16.0,
                    false,
                    crate::motion(cx).speed,
                    SharedString::from(format!("{p}-spin-{n}")),
                    &theme,
                ),
                StepStatus::Done => icon("circle-check-fill", 16.0, theme.color(&color::GREEN))
                    .point(15.0)
                    .into_any_element(),
                StepStatus::Failed => icon("circle-x", 16.0, theme.color(&color::RED))
                    .point(15.0)
                    .into_any_element(),
            };
            let ink = match row.status {
                StepStatus::Waiting => &color::TEXT3,
                StepStatus::Failed => &color::RED_INK,
                _ => &color::TEXT,
            };
            let mut line = div()
                .id(SharedString::from(format!("{p}-step-{n}")))
                .h(px(ROW_HEIGHT))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(
                    div()
                        .size(px(16.0))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(mark)
                        .test_id(format!("{p}-step-{n}-{}", row.status.name())),
                )
                .child(
                    text_style(div(), TextStyle::Body)
                        .text_color(theme.color(ink))
                        .when(row.status == StepStatus::Running, |d| {
                            d.font_weight(FontWeight::SEMIBOLD)
                        })
                        .whitespace_nowrap()
                        .child(row.title.clone()),
                )
                .child(div().flex_1());
            if let Some(e) = &row.elapsed {
                line = line.child(
                    text_style(div(), TextStyle::Caption)
                        .text_color(theme.color(&color::TEXT2))
                        .font_features(gpui::FontFeatures(std::sync::Arc::new(vec![(
                            "tnum".to_string(),
                            1,
                        )])))
                        .child(e.clone()),
                );
            }
            list = list.child(line);
        }
        let mut col = div().flex().flex_col().gap(px(8.0)).w_full().child(list);
        if let Some(f) = self.fraction {
            col = col.child(meter(f, 6.0, &theme).test_id(format!("{p}-fraction")));
        }
        let live = self
            .line
            .as_ref()
            .map(|l| format!("Colima: {l}"))
            .unwrap_or_else(|| " ".to_string());
        col = col.child(
            div()
                .flex()
                .flex_row()
                .items_baseline()
                .gap(px(8.0))
                .child(
                    text_style(div(), TextStyle::Mono)
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_size(px(11.0))
                        .text_color(theme.color(&color::TEXT2))
                        .child(live)
                        .test_id(if self.line.is_some() {
                            format!("{p}-line")
                        } else {
                            format!("{p}-line-none")
                        }),
                )
                .child(
                    text_style(div(), TextStyle::Caption)
                        .flex_none()
                        .whitespace_nowrap()
                        .text_color(theme.color(&color::TEXT2))
                        .font_features(gpui::FontFeatures(std::sync::Arc::new(vec![(
                            "tnum".to_string(),
                            1,
                        )])))
                        .child(self.total)
                        .test_id(format!("{p}-elapsed")),
                ),
        );
        col.into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_total_names_the_running_step() {
        let rows = vec![
            StepRow::new("Download", StepStatus::Done),
            StepRow::new("Machine", StepStatus::Running),
            StepRow::new("Docker", StepStatus::Waiting),
            StepRow::new("Commands", StepStatus::Waiting),
        ];
        assert_eq!(total_words(&rows, "0:50"), "step 2 of 4 · 0:50");
    }
}
