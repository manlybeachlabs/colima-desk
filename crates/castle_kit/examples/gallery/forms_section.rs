// Colima Desk's own: written for castle_kit (MIT).
//! The gallery section of the form controls (KIT-007), every state: `gallery --section forms`.

use castle_kit::{
    forms::{
        sheet_footer, ChoiceRow, FooterSpec, FormCard, LabelledField, PathRow, Picker,
        PickerOption, SheetRow, SliderRow, StepList, StepRow, StepStatus, StepperRow, ToggleRow,
    },
    keyed_single_line,
    sheet::{Sheet, SheetWidth},
    text_style, PreviewState, Theme, ThemeExt as _,
};
use castle_tokens::{color, metrics, TextStyle};
use gpui::{div, prelude::*, px, AnyElement, Context, IntoElement, Render, SharedString, Window};

/// A section: a small label over a card.
pub fn section(title: &str, theme: &Theme, body: impl IntoElement) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap(px(metrics::S4))
        .w_full()
        .child(
            div().pl(px(metrics::S4)).child(
                text_style(div(), TextStyle::CaptionSemibold)
                    .text_color(theme.color(&color::TEXT2))
                    .child(title.to_string()),
            ),
        )
        .child(
            div()
                .w_full()
                .rounded(px(metrics::RADIUS_CARD))
                .bg(theme.color(&color::CARD))
                .border(px(0.5))
                .border_color(theme.color(&color::SEP))
                .child(body),
        )
}

/// A state's name over the thing.
pub fn labelled(label: &str, theme: &Theme, el: impl IntoElement) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap(px(metrics::S4))
        .w_full()
        .child(
            text_style(div(), TextStyle::Caption)
                .px(px(16.0))
                .pt(px(8.0))
                .text_color(theme.color(&color::TEXT3))
                .child(label.to_string()),
        )
        .child(el)
}

pub struct FormsGallery {
    cpus: i64,
    memory: f64,
    disk: f64,
    runtime: usize,
    arch: usize,
    kube: bool,
    path: SharedString,
    mount: SharedString,
}

impl FormsGallery {
    pub fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
        Self {
            cpus: 2,
            memory: 4.0,
            disk: 100.0,
            runtime: 0,
            arch: 0,
            kube: false,
            path: "/Users/someone/Documents/projects/colima/very/deep/folder/name".into(),
            mount: "".into(),
        }
    }
}

fn gb(v: f64) -> String {
    format!("{} GB", v.round() as i64)
}

impl Render for FormsGallery {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let this = cx.entity();

        // ----- the rows, in a card (the settings look) --------------------------------------------------------------------------
        let on_cpu = {
            let t = this.clone();
            move |v, _: &mut Window, cx: &mut gpui::App| {
                t.update(cx, |s, cx| {
                    s.cpus = v;
                    cx.notify()
                })
            }
        };
        let on_mem = {
            let t = this.clone();
            move |v, _: &mut Window, cx: &mut gpui::App| {
                t.update(cx, |s, cx| {
                    s.memory = v;
                    cx.notify()
                })
            }
        };
        let on_disk = {
            let t = this.clone();
            move |v, _: &mut Window, cx: &mut gpui::App| {
                t.update(cx, |s, cx| {
                    s.disk = v;
                    cx.notify()
                })
            }
        };
        let on_rt = {
            let t = this.clone();
            move |v, _: &mut Window, cx: &mut gpui::App| {
                t.update(cx, |s, cx| {
                    s.runtime = v;
                    cx.notify()
                })
            }
        };
        let on_arch = {
            let t = this.clone();
            move |v, _: &mut Window, cx: &mut gpui::App| {
                t.update(cx, |s, cx| {
                    s.arch = v;
                    cx.notify()
                })
            }
        };
        let on_kube = {
            let t = this.clone();
            move |v, _: &mut Window, cx: &mut gpui::App| {
                t.update(cx, |s, cx| {
                    s.kube = v;
                    cx.notify()
                })
            }
        };
        let on_choose = {
            let t = this.clone();
            move |_: &mut Window, cx: &mut gpui::App| {
                t.update(cx, |s, cx| {
                    s.mount = "/Users/someone/code".into();
                    cx.notify()
                })
            }
        };

        let settings = div()
            .flex()
            .flex_col()
            .child(
                StepperRow::new("form-cpus", "CPUs", self.cpus, 1..=8)
                    .help("How many processor cores the machine may use")
                    .divider(false)
                    .on_change(on_cpu)
                    .build(window, cx),
            )
            .child(
                SliderRow::new("form-memory", "Memory", self.memory, 1.0..=16.0)
                    .format(gb)
                    .on_change(on_mem)
                    .build(window, cx),
            )
            .child(
                SliderRow::new("form-disk", "Disk", self.disk, 20.0..=500.0)
                    .step(10.0)
                    .format(gb)
                    .help("The disk only grows; it never shrinks")
                    .on_change(on_disk)
                    .build(window, cx),
            )
            .child(
                ChoiceRow::new(
                    "form-runtime",
                    "Runtime",
                    ["Docker", "Containerd"],
                    self.runtime,
                )
                .on_change(on_rt)
                .build(window, cx),
            )
            .child(
                Picker::new(
                    "form-arch",
                    "Architecture",
                    [
                        PickerOption::new("aarch64").detail("this Mac"),
                        PickerOption::new("x86_64"),
                    ],
                    self.arch,
                )
                .on_change(on_arch)
                .build(window, cx),
            )
            .child(
                ToggleRow::new("form-kube", "Kubernetes", self.kube)
                    .help("Runs a one-node cluster inside the machine")
                    .on_change(on_kube)
                    .build(window, cx),
            )
            .child(
                PathRow::new("form-mount", "Mount", self.mount.clone())
                    .on_choose(on_choose)
                    .build(window, cx),
            );
        let settings = section("Form rows (Settings look)", &theme, settings);

        // ----- every state ------------------------------------------------------------------------------------------------------
        let stepper_states = div()
            .flex()
            .flex_col()
            .child(labelled(
                "in the middle",
                &theme,
                StepperRow::new("st-mid", "CPUs", 4, 1..=8)
                    .divider(false)
                    .build(window, cx),
            ))
            .child(labelled(
                "at the minimum: minus dimmed",
                &theme,
                StepperRow::new("st-min", "CPUs", 1, 1..=8)
                    .divider(false)
                    .build(window, cx),
            ))
            .child(labelled(
                "at the maximum: plus dimmed",
                &theme,
                StepperRow::new("st-max", "CPUs", 8, 1..=8)
                    .divider(false)
                    .build(window, cx),
            ))
            .child(labelled(
                "with a unit and a step of 4",
                &theme,
                StepperRow::new("st-unit", "Memory", 8, 4..=64)
                    .step(4)
                    .unit("GB")
                    .divider(false)
                    .build(window, cx),
            ))
            .child(labelled(
                "disabled",
                &theme,
                StepperRow::new("st-off", "CPUs", 2, 1..=8)
                    .disabled(true)
                    .divider(false)
                    .build(window, cx),
            ));
        let stepper_states = section("Stepper", &theme, stepper_states);

        let held = div()
            .flex()
            .flex_col()
            .child(labelled(
                "plus hovered",
                &theme,
                StepperRow::new("hs-hover", "CPUs", 4, 1..=8)
                    .forced(PreviewState::HOVERED)
                    .divider(false)
                    .build(window, cx),
            ))
            .child(labelled(
                "plus with the keyboard focus ring",
                &theme,
                StepperRow::new("hs-focus", "CPUs", 4, 1..=8)
                    .forced(PreviewState::FOCUSED)
                    .divider(false)
                    .build(window, cx),
            ))
            .child(labelled(
                "slider with the keyboard focus ring",
                &theme,
                SliderRow::new("hs-slider", "Memory", 6.0, 1.0..=16.0)
                    .format(gb)
                    .forced_focus(true)
                    .divider(false)
                    .build(window, cx),
            ))
            .child(labelled(
                "picker hovered",
                &theme,
                Picker::new("hs-pk-hover", "Architecture", ["aarch64", "x86_64"], 0)
                    .forced(PreviewState::HOVERED)
                    .divider(false)
                    .build(window, cx),
            ))
            .child(labelled(
                "picker with the keyboard focus ring",
                &theme,
                Picker::new("hs-pk-focus", "Architecture", ["aarch64", "x86_64"], 0)
                    .forced(PreviewState::FOCUSED)
                    .divider(false)
                    .build(window, cx),
            ));
        let held = section("Hover and keyboard focus", &theme, held);

        let slider_states = div()
            .flex()
            .flex_col()
            .child(labelled(
                "at the start, at the middle, at the end",
                &theme,
                div()
                    .flex()
                    .flex_col()
                    .child(
                        SliderRow::new("sl-lo", "Memory", 1.0, 1.0..=16.0)
                            .format(gb)
                            .divider(false)
                            .build(window, cx),
                    )
                    .child(
                        SliderRow::new("sl-mid", "Memory", 8.0, 1.0..=16.0)
                            .format(gb)
                            .build(window, cx),
                    )
                    .child(
                        SliderRow::new("sl-hi", "Memory", 16.0, 1.0..=16.0)
                            .format(gb)
                            .build(window, cx),
                    ),
            ))
            .child(labelled(
                "disabled",
                &theme,
                SliderRow::new("sl-off", "Memory", 4.0, 1.0..=16.0)
                    .format(gb)
                    .disabled(true)
                    .divider(false)
                    .build(window, cx),
            ));
        let slider_states = section("Slider", &theme, slider_states);

        let toggles = div()
            .flex()
            .flex_col()
            .child(
                ToggleRow::new("tg-off", "Kubernetes", false)
                    .help("Runs a one-node cluster")
                    .divider(false)
                    .build(window, cx),
            )
            .child(ToggleRow::new("tg-on", "Start at login", true).build(window, cx))
            .child(
                ToggleRow::new("tg-dis", "Locked", true)
                    .disabled(true)
                    .build(window, cx),
            )
            .child(
                ChoiceRow::new("ch-two", "Runtime", ["Docker", "Containerd"], 1).build(window, cx),
            )
            .child(
                ChoiceRow::new("ch-three", "Appearance", ["System", "Light", "Dark"], 0)
                    .segment_ids(["a-system", "a-light", "a-dark"])
                    .build(window, cx),
            )
            .child(
                ChoiceRow::new("ch-off", "Runtime", ["Docker", "Containerd"], 0)
                    .disabled(true)
                    .build(window, cx),
            );
        let toggles = section("Toggle row and choice row", &theme, toggles);

        let paths = div()
            .flex()
            .flex_col()
            .child(labelled(
                "empty: the placeholder",
                &theme,
                PathRow::new("pa-empty", "Folder", "")
                    .divider(false)
                    .build(window, cx),
            ))
            .child(labelled(
                "a short folder",
                &theme,
                PathRow::new("pa-short", "Folder", "/Users/someone/code")
                    .divider(false)
                    .build(window, cx),
            ))
            .child(labelled(
                "a very long folder: the middle is cut",
                &theme,
                PathRow::new("pa-long", "Folder", self.path.clone())
                    .divider(false)
                    .build(window, cx),
            ))
            .child(labelled(
                "disabled",
                &theme,
                PathRow::new("pa-off", "Folder", "/Users/someone/code")
                    .disabled(true)
                    .divider(false)
                    .build(window, cx),
            ));
        let paths = section("Path row", &theme, paths);

        let picker_states = div()
            .flex()
            .flex_col()
            .child(labelled(
                "closed",
                &theme,
                Picker::new(
                    "pk-closed",
                    "Architecture",
                    [
                        PickerOption::new("aarch64").detail("this Mac"),
                        PickerOption::new("x86_64"),
                    ],
                    0,
                )
                .divider(false)
                .build(window, cx),
            ))
            .child(
                div().h(px(112.0)).child(labelled(
                    "open (the chosen row has a check)",
                    &theme,
                    Picker::new(
                        "pk-open",
                        "Architecture",
                        [
                            PickerOption::new("aarch64").detail("this Mac"),
                            PickerOption::new("x86_64"),
                        ],
                        0,
                    )
                    .divider(false)
                    .forced_open(true)
                    .build(window, cx),
                )),
            )
            .child(labelled(
                "disabled",
                &theme,
                Picker::new("pk-off", "Architecture", ["aarch64", "x86_64"], 0)
                    .disabled(true)
                    .divider(false)
                    .build(window, cx),
            ));
        let picker_states = section("Picker (pop-up)", &theme, picker_states);

        // ----- fields with a message ----------------------------------------------------------------------------------------------
        let f_ok = keyed_single_line("ff-ok", "Name", window, cx);
        if f_ok.value(cx).is_empty() {
            f_ok.set_value("dev", window, cx);
        }
        let f_bad = keyed_single_line("ff-bad", "Name", window, cx);
        if f_bad.value(cx).is_empty() {
            f_bad.set_value("my machine", window, cx);
        }
        let f_off = keyed_single_line("ff-off", "Name", window, cx);
        if f_off.value(cx).is_empty() {
            f_off.set_value("default", window, cx);
        }
        let fields = div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .p(px(16.0))
            .child(
                LabelledField::new("fl-ok", "Name", &f_ok)
                    .help("Letters, digits and dashes")
                    .build(window, cx),
            )
            .child(
                LabelledField::new("fl-bad", "Name", &f_bad)
                    .problem(Some("A name has no spaces. Try my-machine."))
                    .build(window, cx),
            )
            .child(
                LabelledField::new("fl-off", "Name", &f_off)
                    .disabled(true)
                    .build(window, cx),
            );
        let fields = section("Labelled field: hint, problem, disabled", &theme, fields);

        // ----- step list ----------------------------------------------------------------------------------------------------------
        let running = StepList::new(
            "sp-run",
            vec![
                StepRow::new("Downloading the disk image", StepStatus::Done).elapsed("0:21"),
                StepRow::new("Starting the machine", StepStatus::Running).elapsed("0:19"),
                StepRow::new("Starting Docker", StepStatus::Waiting),
                StepRow::new("Setting up docker commands", StepStatus::Waiting),
            ],
        )
        .line("waiting for ssh to be ready")
        .total("step 2 of 4 · 0:40")
        .build(window, cx);
        let download = StepList::new(
            "sp-dl",
            vec![
                StepRow::new("Downloading the disk image", StepStatus::Running).elapsed("0:42"),
                StepRow::new("Starting the machine", StepStatus::Waiting),
            ],
        )
        .fraction(0.38)
        .line("downloading 412 MB of 1.1 GB")
        .total("step 1 of 2 · 0:42")
        .build(window, cx);
        let failed = StepList::new(
            "sp-fail",
            vec![
                StepRow::new("Downloading the disk image", StepStatus::Done).elapsed("0:21"),
                StepRow::new("Starting the machine", StepStatus::Failed).elapsed("0:07"),
                StepRow::new("Starting Docker", StepStatus::Waiting),
            ],
        )
        .total("step 2 of 3 · 0:28")
        .build(window, cx);
        let steps = div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .p(px(16.0))
            .child(labelled_plain(
                "running, with Colima's latest line",
                &theme,
                running,
            ))
            .child(labelled_plain("a download with its bar", &theme, download))
            .child(labelled_plain("failed", &theme, failed));
        let steps = section("Step list", &theme, steps);

        // ----- the two sheets, as the app draws them --------------------------------------------------------------------------------
        let f_name = keyed_single_line("sh-name", "Name", window, cx);
        if f_name.value(cx).is_empty() {
            f_name.set_value("work", window, cx);
        }
        let new_machine = Sheet::new("sh-1", "New Machine", SheetWidth::Form)
            .message("Colima runs one Docker engine in each machine.")
            .buttons(sheet_footer(FooterSpec::new(
                "sh-1",
                "Create",
                |_, _, _| {},
                |_, _, _| {},
            )))
            .child(
                LabelledField::new("sh-name", "Name", &f_name)
                    .help("Letters, digits and dashes")
                    .build(window, cx),
            )
            .child(
                FormCard::new()
                    .title("Resources")
                    .child(
                        SheetRow::new("CPUs")
                            .divider(false)
                            .control(
                                StepperRow::new("sh-cpus", "CPUs", 2, 1..=8).control(window, cx),
                            )
                            .build(cx),
                    )
                    .child(
                        SheetRow::new("Memory")
                            .control(
                                SliderRow::new("sh-mem", "Memory", 4.0, 1.0..=16.0)
                                    .format(gb)
                                    .control(window, cx),
                            )
                            .build(cx),
                    )
                    .child(
                        SheetRow::new("Kubernetes")
                            .switch_height()
                            .control(
                                ToggleRow::new("sh-kube", "Kubernetes", false).control(window, cx),
                            )
                            .build(cx),
                    ),
            );
        let waiting = Sheet::new("sh-2", "New Machine", SheetWidth::Form)
            .buttons(sheet_footer(
                FooterSpec::new("sh-2", "Create", |_, _, _| {}, |_, _, _| {}).enabled(false),
            ))
            .child(SheetRow::new("Name").divider(false).build(cx));
        let sheets = div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(16.0))
            .p(px(16.0))
            .child(labelled_plain(
                "form sheet: Cancel and the default action",
                &theme,
                new_machine,
            ))
            .child(labelled_plain(
                "the action waits for a valid form (dimmed)",
                &theme,
                waiting,
            ));
        let sheets = section("Sheet with form controls", &theme, sheets);

        div()
            .size_full()
            .bg(theme.color(&color::PAGE))
            .p(px(metrics::S24))
            .flex()
            .flex_row()
            .items_start()
            .gap(px(metrics::S16))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(metrics::S16))
                    .w(px(600.0))
                    .flex_none()
                    .child(settings)
                    .child(stepper_states)
                    .child(held)
                    .child(slider_states)
                    .child(toggles),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(metrics::S16))
                    .w(px(600.0))
                    .flex_none()
                    .child(paths)
                    .child(picker_states)
                    .child(fields)
                    .child(steps)
                    .child(sheets),
            )
    }
}

fn labelled_plain(label: &str, theme: &Theme, el: impl IntoElement) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(metrics::S4))
        .w_full()
        .child(
            text_style(div(), TextStyle::Caption)
                .text_color(theme.color(&color::TEXT3))
                .child(label.to_string()),
        )
        .child(el)
        .into_any_element()
}

/// A state's name over the thing, as wide as the thing (for a wrapping row).
pub fn cell(label: &str, theme: &Theme, el: impl IntoElement) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .items_start()
        .gap(px(metrics::S4))
        .child(el)
        .child(
            text_style(div(), TextStyle::Caption)
                .text_color(theme.color(&color::TEXT3))
                .whitespace_nowrap()
                .child(label.to_string()),
        )
}
