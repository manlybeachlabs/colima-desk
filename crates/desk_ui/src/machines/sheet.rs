// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The New and Edit Machine sheet (twin of `MachineSheetView`, `MachineSheetSurfaces`, `CreateProgress`): the form, the steps of a
//! create, its failure, and the questions asked over it. On Linux the Engine group offers QEMU only (no vz or krunkit).

use super::detail::{dialog_frame, step_rows};
use super::page::{Dispatch, MachinesView};
use super::words;
use castle_kit::{
    charts::{format, indeterminate_meter},
    forms::{
        sheet_footer, FooterSpec, FormCard, LabelledField, Picker, PickerOption, SheetRow,
        SliderRow, StepList, ToggleRow,
    },
    sheet::SheetRole,
    test_id::TestIdExt as _,
    text_style, FieldEditor, Sheet, SheetButton, SheetWidth, ThemeExt as _,
};
use castle_tokens::{color, metrics, TextStyle};
use desk_model::*;
use desk_state::machines::*;
use desk_state::PresentationAction;
use gpui::{div, prelude::*, px, AnyElement, App, Context, IntoElement, Subscription, Window};

/// The text fields of the sheet (the form's one-line editors live here, between frames).
pub struct SheetForms {
    pub name: FieldEditor,
    pub mount: FieldEditor,
    pub kube_version: FieldEditor,
}

fn sa(a: SheetAction) -> Action {
    Action::Sheet(PresentationAction::Presented(a))
}

impl SheetForms {
    pub fn new(window: &mut Window, cx: &mut App) -> Self {
        Self {
            name: castle_kit::new_single_line("work", window, cx),
            mount: castle_kit::new_single_line("Folder on this computer", window, cx),
            kube_version: castle_kit::new_single_line("Colima's default", window, cx),
        }
    }

    /// The fields' typing goes to the page as actions.
    pub fn subscribe(
        &self,
        window: &mut Window,
        cx: &mut Context<MachinesView>,
    ) -> Vec<Subscription> {
        let mut subs = vec![];
        let (n, m, k) = (
            self.name.clone(),
            self.mount.clone(),
            self.kube_version.clone(),
        );
        subs.push(castle_kit::text_field::watch_composition(
            &self.name,
            window,
            cx,
            move |this: &mut MachinesView, _, _, _, cx| {
                let v = n.value(cx);
                if this
                    .state
                    .sheet
                    .as_ref()
                    .is_some_and(|s| s.config.name != v && s.is_new())
                {
                    this.dispatch(sa(SheetAction::NameChanged(v)), cx);
                }
            },
        ));
        subs.push(castle_kit::text_field::watch_composition(
            &self.mount,
            window,
            cx,
            move |this: &mut MachinesView, _, _, _, cx| {
                let v = m.value(cx);
                if this
                    .state
                    .sheet
                    .as_ref()
                    .is_some_and(|s| s.new_mount_path != v)
                {
                    this.dispatch(sa(SheetAction::NewMountPathChanged(v)), cx);
                }
            },
        ));
        subs.push(castle_kit::text_field::watch_composition(
            &self.kube_version,
            window,
            cx,
            move |this: &mut MachinesView, _, _, _, cx| {
                let v = k.value(cx);
                if this
                    .state
                    .sheet
                    .as_ref()
                    .is_some_and(|s| s.config.kubernetes_version.clone().unwrap_or_default() != v)
                {
                    this.dispatch(sa(SheetAction::KubernetesVersionChanged(v)), cx);
                }
            },
        ));
        subs
    }

    /// Nothing to do between actions: the editors are set from the state while the sheet draws (they need a window).
    pub fn sync(&self, _state: &MachinesState, _cx: &mut Context<MachinesView>) {}

    fn follow(&self, s: &SheetState, window: &mut Window, cx: &mut App) {
        if !self.name.is_focused(window, cx) && self.name.value(cx) != s.config.name {
            self.name.set_value(&s.config.name, window, cx);
        }
        if !self.mount.is_focused(window, cx) && self.mount.value(cx) != s.new_mount_path {
            self.mount.set_value(&s.new_mount_path, window, cx);
        }
        let v = s.config.kubernetes_version.clone().unwrap_or_default();
        if !self.kube_version.is_focused(window, cx) && self.kube_version.value(cx) != v {
            self.kube_version.set_value(&v, window, cx);
        }
    }
}

/// The overlay: the sheet over a scrim (a sheet picture draws it the same way), or the question asked over it.
pub fn host(
    view: &mut MachinesView,
    d: &Dispatch,
    window: &mut Window,
    cx: &mut Context<MachinesView>,
) -> Option<AnyElement> {
    let s = view.state.sheet.as_ref()?.clone();
    view.forms.follow(&s, window, cx);
    let theme = cx.theme();
    let elapsed = format::clock(view.state.create_elapsed);
    let op = view
        .state
        .ops
        .iter()
        .rev()
        .find(|o| o.target == TargetId::colima(&s.config.name) && o.kind == OperationKind::Create)
        .cloned();
    let body = match &s.confirm {
        Some(c) => confirm(&s, c, d, window, cx),
        None => match &s.phase {
            Phase::Form => form(view, &s, d, window, cx),
            Phase::Creating | Phase::Failed(_) => {
                progress(&s, op.as_ref(), &elapsed, d, window, cx)
            }
        },
    };
    // A question sits over the form it asks about: the form stays under it (dimmed by its own scrim).
    let base = if s.confirm.is_some() && s.phase == Phase::Form {
        Some(form(view, &s, d, window, cx))
    } else {
        None
    };
    let el = match base {
        Some(base) => div()
            .relative()
            .child(div().opacity(0.0).child(base))
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(body),
            )
            .into_any_element(),
        None => body,
    };
    Some(dialog_frame("machines-sheet-frame", &theme, el, window, cx))
}

fn lead(text: &str, cx: &App) -> AnyElement {
    let theme = cx.theme();
    text_style(div(), TextStyle::Caption)
        .text_color(theme.color(&color::TEXT2))
        .child(text.to_string())
        .into_any_element()
}

fn group_title(text: &str, cx: &App) -> AnyElement {
    let theme = cx.theme();
    text_style(div(), TextStyle::CaptionSemibold)
        .pl(px(metrics::S4))
        .text_color(theme.color(&color::TEXT2))
        .child(text.to_string())
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn radio_row(
    id: String,
    title: &str,
    help: &str,
    on: bool,
    enabled: bool,
    last: bool,
    click: impl Fn(&mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let glyph = if on { "circle-check-fill" } else { "circle" };
    let ink = if on {
        theme.color(&color::ACCENT)
    } else {
        theme.color(&color::TEXT3)
    };
    div()
        .id(gpui::SharedString::from(id.clone()))
        .flex()
        .flex_col()
        .child(
            div()
                .id(gpui::SharedString::from(format!("{id}-press")))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(metrics::S12))
                .px(px(metrics::S16))
                .py(px(metrics::S8))
                .opacity(if enabled { 1.0 } else { 0.5 })
                .cursor_pointer()
                .on_click(move |_, _, cx| {
                    if enabled {
                        click(cx)
                    }
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            text_style(div(), TextStyle::Body)
                                .text_color(theme.color(&color::TEXT))
                                .child(title.to_string()),
                        )
                        .child(
                            text_style(div(), TextStyle::Caption)
                                .text_color(theme.color(&color::TEXT2))
                                .child(help.to_string()),
                        ),
                )
                .child(castle_kit::icon(glyph, 18.0, ink)),
        )
        .children((!last).then(|| {
            div()
                .h(px(0.5))
                .mx(px(metrics::S16))
                .bg(theme.color(&color::SEP))
        }))
        .test_id(id)
        .text(title.to_string())
        .enabled(enabled)
        .into_any_element()
}

fn engine_help(v: VmType) -> &'static str {
    match v {
        VmType::Krunkit => "Gives unused memory back to your Mac. Best for arm64 images.",
        VmType::Vz => "Runs Intel (amd64) images with Rosetta. Faster folder sharing.",
        VmType::Qemu => "Other architectures and older setups. Slower.",
    }
}

fn form(
    view: &mut MachinesView,
    s: &SheetState,
    d: &Dispatch,
    window: &mut Window,
    cx: &mut Context<MachinesView>,
) -> AnyElement {
    let theme = cx.theme();
    let is_new = s.is_new();
    let mut body = div().flex().flex_col().gap(px(metrics::S16));
    match &s.load {
        SheetLoad::Loading => {
            body = body.child(
                div()
                    .py(px(metrics::S24))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(metrics::S8))
                    .child(lead("Reading this Mac…", cx))
                    .child(div().w(px(140.0)).child(indeterminate_meter(
                        "machines-sheet-loading-bar",
                        4.0,
                        &theme,
                    )))
                    .test_id("machines-sheet-loading")
                    .text("Reading this Mac…"),
            );
            let d1 = d.clone();
            return Sheet::new("machines-sheet", s.title(), SheetWidth::Form)
                .buttons(vec![SheetButton::new(
                    "Cancel",
                    SheetRole::Cancel,
                    move |_, _, cx| d1(sa(SheetAction::CancelTapped), cx),
                )
                .test_id("machines-sheet-cancel")])
                .child(body.into_any_element())
                .into_any_element();
        }
        SheetLoad::Failed(msg) => {
            let (d1, d2) = (d.clone(), d.clone());
            let msg = msg.clone();
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(metrics::S4))
                    .child(
                        text_style(div(), TextStyle::BodyMedium)
                            .text_color(theme.color(&color::TEXT))
                            .child("Could not read this Mac"),
                    )
                    .child(
                        text_style(div(), TextStyle::Body)
                            .text_color(theme.color(&color::TEXT2))
                            .child(msg.clone()),
                    )
                    .test_id("machines-sheet-host-error")
                    .text(msg),
            );
            return Sheet::new("machines-sheet", s.title(), SheetWidth::Form)
                .buttons(vec![
                    SheetButton::new("Cancel", SheetRole::Cancel, move |_, _, cx| {
                        d1(sa(SheetAction::CancelTapped), cx)
                    })
                    .test_id("machines-sheet-cancel"),
                    SheetButton::new("Try again", SheetRole::Action, move |_, _, cx| {
                        d2(sa(SheetAction::RetryTapped), cx)
                    })
                    .default_button(true)
                    .test_id("machines-sheet-retry"),
                ])
                .child(body.into_any_element())
                .into_any_element();
        }
        SheetLoad::Ready => {
            castle_kit::sheet_host::focus_content_once("machines-sheet-frame", window, cx)
        }
    }
    let host = s.host.unwrap_or(HostResources {
        cpu_count: 1,
        memory_bytes: 1 << 30,
        disk_free_bytes: 0,
    });
    let (cpu_lo, cpu_hi) = s.cpu_range();
    let (mem_lo, mem_hi) = s.memory_range();
    let (disk_lo, disk_hi) = s.disk_range();

    // Name.
    let name_card = {
        let mut card = FormCard::new();
        if is_new {
            let field = LabelledField::new("machines-sheet-name", "Name", &view.forms.name)
                .help("Lower case letters, digits and dashes.")
                .problem(s.name_problem())
                .build(window, cx);
            card = card.child(
                div()
                    .px(px(metrics::S16))
                    .pt(px(metrics::S12))
                    .pb(px(metrics::S8))
                    .child(field),
            );
        } else {
            card = card.child(
                SheetRow::new("Name")
                    .help("Fixed when the machine was created.")
                    .control(
                        text_style(div(), TextStyle::Body)
                            .text_color(theme.color(&color::TEXT2))
                            .child(s.config.name.clone())
                            .test_id("machines-sheet-name-fixed")
                            .text(s.config.name.clone()),
                    )
                    .build(cx),
            );
        }
        let d1 = d.clone();
        let cpus = SliderRow::new(
            "machines-sheet-cpus",
            "CPUs",
            s.config.cpus as f64,
            cpu_lo as f64..=cpu_hi as f64,
        )
        .step(1.0)
        .format(|v| format!("{}", v as i64))
        .on_change(move |v, _, cx| d1(sa(SheetAction::CpusChanged(v as u32)), cx))
        .control(window, cx);
        let d2 = d.clone();
        let mem = SliderRow::new(
            "machines-sheet-memory",
            "Memory",
            s.config.memory_gib,
            mem_lo as f64..=mem_hi as f64,
        )
        .step(1.0)
        .format(|v| format!("{} GB", v as i64))
        .on_change(move |v, _, cx| d2(sa(SheetAction::MemoryChanged(v as u32)), cx))
        .control(window, cx);
        let d3 = d.clone();
        let disk = SliderRow::new(
            "machines-sheet-disk",
            "Disk",
            s.config.disk_gib as f64,
            disk_lo as f64..=disk_hi as f64,
        )
        .step(if is_new { 10.0 } else { 1.0 })
        .format(|v| format!("{} GB", v as i64))
        .on_change(move |v, _, cx| d3(sa(SheetAction::DiskChanged(v as u32)), cx))
        .control(window, cx);
        let host_word = if view.state.mac_engines {
            "Mac"
        } else {
            "computer"
        };
        card = card
            .child(
                SheetRow::new("CPUs")
                    .help(format!("This {host_word} has {}.", host.cpu_count))
                    .control(cpus)
                    .build(cx),
            )
            .child(
                SheetRow::new("Memory")
                    .help(format!(
                        "This {host_word} has {} GB.",
                        host.memory_bytes >> 30
                    ))
                    .control(mem)
                    .build(cx),
            )
            .child(
                SheetRow::new("Disk")
                    .help(if is_new {
                        "Space for images and volumes.".to_string()
                    } else {
                        "A disk can grow but not shrink.".to_string()
                    })
                    .divider(false)
                    .control(disk)
                    .build(cx),
            );
        card
    };
    body = body.child(name_card);
    if let Some(w) = s.disk_warning() {
        body = body.child(
            text_style(div(), TextStyle::Caption)
                .pl(px(metrics::S4))
                .text_color(theme.color(&color::ORANGE_INK))
                .child(w.clone())
                .test_id("machines-sheet-disk-warning")
                .text(w),
        );
    }

    // Engine.
    body = body.child(group_title("Engine", cx));
    let engines: Vec<VmType> = if s.mac_engines {
        vec![VmType::Krunkit, VmType::Vz, VmType::Qemu]
    } else {
        vec![VmType::Qemu]
    };
    let mut eng = FormCard::new();
    let n_eng = engines.len();
    for (i, v) in engines.into_iter().enumerate() {
        let d1 = d.clone();
        let title = if v == VmType::Qemu && !s.mac_engines {
            "Standard (QEMU)"
        } else {
            words::engine_name(v)
        };
        let help = if !s.mac_engines {
            "Colima on Linux runs machines with QEMU."
        } else {
            engine_help(v)
        };
        eng = eng.child(radio_row(
            format!(
                "machines-sheet-engine-{}",
                words::engine_badge(v).to_lowercase()
            ),
            title,
            help,
            s.config.vm_type == v,
            is_new && s.mac_engines,
            i + 1 == n_eng && !(v == VmType::Vz),
            move |cx| d1(sa(SheetAction::VmTypeChanged(v)), cx),
            cx,
        ));
        if v == VmType::Vz && s.config.vm_type == VmType::Vz {
            let d2 = d.clone();
            let rosetta = ToggleRow::new("machines-sheet-rosetta", "Rosetta", s.config.vz_rosetta)
                .help("Runs Intel (amd64) images faster.")
                .disabled(!s.rosetta_allowed())
                .on_change(move |on, _, cx| d2(sa(SheetAction::RosettaToggled(on)), cx))
                .build(window, cx);
            eng = eng.child(div().px(px(metrics::S16)).child(rosetta));
        }
    }
    body = body.child(eng);
    if !is_new {
        body = body.child(lead(
            "The engine is chosen when a machine is created. Make a new machine to use another.",
            cx,
        ));
    }

    // Docker commands.
    let d1 = d.clone();
    let help = if s.is_first_machine() {
        "On for your first machine.".to_string()
    } else {
        format!(
            "Off: Terminal keeps using {}.",
            s.docker_target
                .clone()
                .unwrap_or_else(|| "its current Docker".into())
        )
    };
    body = body.child(
        FormCard::new().child(
            div().px(px(metrics::S16)).child(
                ToggleRow::new(
                    "machines-sheet-activate",
                    "Use this machine for docker commands in Terminal",
                    s.config.activate,
                )
                .help(help)
                .divider(false)
                .on_change(move |on, _, cx| d1(sa(SheetAction::ActivateToggled(on)), cx))
                .build(window, cx),
            ),
        ),
    );
    if let Some(est) = s.estimate() {
        body = body.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(metrics::S8))
                .pl(px(metrics::S8))
                .child(castle_kit::icon("clock", 13.0, theme.color(&color::TEXT3)))
                .child(lead(est, cx))
                .test_id("machines-sheet-estimate")
                .text(est),
        );
    }
    if let Some(note) = s.start_note() {
        body = body.child(
            text_style(div(), TextStyle::Caption)
                .pl(px(metrics::S4))
                .text_color(theme.color(&color::TEXT2))
                .child(note.clone())
                .test_id("machines-sheet-start-note")
                .text(note),
        );
    }

    // Advanced.
    let d_adv = d.clone();
    body = body.child(
        div()
            .id("machines-sheet-advanced-toggle")
            .flex()
            .flex_row()
            .items_center()
            .gap(px(metrics::S4))
            .cursor_pointer()
            .on_click(move |_, _, cx| d_adv(sa(SheetAction::AdvancedToggled), cx))
            .child(castle_kit::icon(
                if s.advanced_open {
                    "chevron-down"
                } else {
                    "chevron-right"
                },
                12.0,
                theme.color(&color::TEXT),
            ))
            .child(
                text_style(div(), TextStyle::BodySemibold)
                    .text_color(theme.color(&color::TEXT))
                    .child("Advanced"),
            )
            .test_id("machines-sheet-advanced")
            .text("Advanced"),
    );
    if s.advanced_open {
        body = body.child(advanced(view, s, d, window, cx));
    }

    if let Some(e) = &s.save_error {
        body = body.child(
            text_style(div(), TextStyle::Body)
                .text_color(theme.color(&color::ORANGE_INK))
                .child(e.clone())
                .test_id("machines-sheet-error")
                .text(e.clone()),
        );
    }

    let (d_save, d_cancel) = (d.clone(), d.clone());
    let buttons = sheet_footer(
        FooterSpec::new(
            "machines-sheet",
            s.save_title(),
            move |_, _, cx| d_save(sa(SheetAction::SaveTapped), cx),
            move |_, _, cx| d_cancel(sa(SheetAction::CancelTapped), cx),
        )
        .enabled(s.can_save()),
    );
    Sheet::new("machines-sheet", s.title(), SheetWidth::Form)
        .buttons(buttons)
        .body_fade(16.0)
        .child(body.into_any_element())
        .test_id_sheet()
}

trait SheetId {
    fn test_id_sheet(self) -> AnyElement;
}
impl SheetId for Sheet {
    fn test_id_sheet(self) -> AnyElement {
        div()
            .child(self)
            .test_id("machines-sheet")
            .into_any_element()
    }
}

fn advanced(
    view: &mut MachinesView,
    s: &SheetState,
    d: &Dispatch,
    window: &mut Window,
    cx: &mut Context<MachinesView>,
) -> AnyElement {
    let theme = cx.theme();
    let is_new = s.is_new();
    let mut col = div().flex().flex_col().gap(px(metrics::S12));
    let mut card = FormCard::new();
    // Runtime and architecture are fixed once the machine exists.
    let fixed = |label: &str, value: String, last: bool, cx: &App| -> AnyElement {
        SheetRow::new(label.to_string())
            .help("Fixed when the machine was created.")
            .divider(!last)
            .control(
                text_style(div(), TextStyle::Body)
                    .text_color(cx.theme().color(&color::TEXT2))
                    .child(value),
            )
            .build(cx)
    };
    let runtimes = [
        ContainerRuntime::Docker,
        ContainerRuntime::Containerd,
        ContainerRuntime::Incus,
    ];
    if is_new {
        let d1 = d.clone();
        let sel = runtimes
            .iter()
            .position(|r| *r == s.config.runtime)
            .unwrap_or(0);
        let pick = Picker::new(
            "machines-sheet-runtime",
            "Runtime",
            runtimes.map(|r| PickerOption::new(words::runtime(r))),
            sel,
        )
        .on_change(move |i, _, cx| d1(sa(SheetAction::RuntimeChanged(runtimes[i])), cx))
        .control(window, cx);
        card = card.child(SheetRow::new("Runtime").control(pick).build(cx));
        let archs = [MachineArch::Host, MachineArch::Aarch64, MachineArch::X86_64];
        let d2 = d.clone();
        let sel = archs.iter().position(|a| *a == s.config.arch).unwrap_or(0);
        let pick = Picker::new(
            "machines-sheet-arch",
            "Architecture",
            [
                PickerOption::new("This computer's own").detail("default"),
                PickerOption::new("aarch64"),
                PickerOption::new("x86_64"),
            ],
            sel,
        )
        .on_change(move |i, _, cx| d2(sa(SheetAction::ArchChanged(archs[i])), cx))
        .control(window, cx);
        card = card.child(SheetRow::new("Architecture").control(pick).build(cx));
    } else {
        card = card
            .child(fixed(
                "Runtime",
                words::runtime(s.config.runtime).into(),
                false,
                cx,
            ))
            .child(fixed(
                "Architecture",
                format!("{:?}", s.config.arch).to_lowercase(),
                false,
                cx,
            ));
    }
    // Kubernetes.
    let d3 = d.clone();
    let kube = ToggleRow::new(
        "machines-sheet-kubernetes",
        "Kubernetes",
        s.config.kubernetes,
    )
    .on_change(move |on, _, cx| d3(sa(SheetAction::KubernetesToggled(on)), cx))
    .control(window, cx);
    card = card.child(
        SheetRow::new("Kubernetes")
            .switch_height()
            .divider(s.config.kubernetes)
            .control(kube)
            .build(cx),
    );
    if s.config.kubernetes {
        let field = castle_kit::text_field(&view.forms.kube_version).build(window, cx);
        card = card.child(
            SheetRow::new("Version")
                .divider(false)
                .control(
                    div()
                        .w(px(200.0))
                        .child(field)
                        .test_id("machines-sheet-kubernetes-version"),
                )
                .build(cx),
        );
    }
    col = col.child(card);

    // Mounts.
    col = col.child(group_title("Mounts", cx));
    let mut mounts = FormCard::new();
    for (i, m) in s.config.mounts.iter().enumerate() {
        let (d1, d2) = (d.clone(), d.clone());
        let w = m.writable;
        mounts = mounts.child(
            SheetRow::new(m.location.clone())
                .control(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(metrics::S8))
                        .child(
                            text_style(div(), TextStyle::Caption)
                                .text_color(theme.color(&color::TEXT2))
                                .child("Writable"),
                        )
                        .child(
                            ToggleRow::new(
                                format!("machines-sheet-mount-{i}-writable"),
                                "Writable",
                                w,
                            )
                            .on_change(move |_, _, cx| {
                                d1(sa(SheetAction::MountWritableToggled(i)), cx)
                            })
                            .control(window, cx),
                        )
                        .child(
                            div()
                                .id(gpui::SharedString::from(format!(
                                    "machines-sheet-mount-{i}-remove"
                                )))
                                .size(px(26.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .on_click(move |_, _, cx| {
                                    d2(sa(SheetAction::RemoveMountTapped(i)), cx)
                                })
                                .child(castle_kit::icon("x", 12.0, theme.color(&color::TEXT2)))
                                .test_id(format!("machines-sheet-mount-{i}-remove")),
                        ),
                )
                .build(cx),
        );
    }
    let d4 = d.clone();
    let add = castle_kit::Button::new(
        "machines-sheet-mount-add",
        castle_kit::ButtonRole::Secondary,
    )
    .size(castle_kit::ButtonSize::Small)
    .label("Add")
    .disabled(s.new_mount_path.trim().is_empty())
    .on_click(move |_, _, cx| d4(sa(SheetAction::AddMountTapped), cx))
    .build(window, cx)
    .test_id("machines-sheet-mount-add")
    .text("Add");
    let field = castle_kit::text_field(&view.forms.mount).build(window, cx);
    mounts = mounts.child(
        SheetRow::new("Folder")
            .divider(false)
            .control(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(metrics::S8))
                    .child(div().w(px(180.0)).child(field))
                    .child(add),
            )
            .build(cx),
    );
    col = col.child(mounts);

    // Mount type.
    let types = s.mount_types();
    let sel = types
        .iter()
        .position(|t| *t == s.config.mount_type)
        .unwrap_or(0);
    let d5 = d.clone();
    let tys = types.clone();
    let mount_pick = if is_new {
        Picker::new(
            "machines-sheet-mount-type",
            "Mount type",
            types
                .iter()
                .map(|t| PickerOption::new(words::mount_type(*t)))
                .collect::<Vec<_>>(),
            sel,
        )
        .on_change(move |i, _, cx| d5(sa(SheetAction::MountTypeChanged(tys[i])), cx))
        .control(window, cx)
    } else {
        text_style(div(), TextStyle::Body)
            .text_color(theme.color(&color::TEXT2))
            .child(words::mount_type(s.config.mount_type))
            .into_any_element()
    };
    col = col.child(
        FormCard::new().child(
            SheetRow::new("Mount type")
                .help(if is_new {
                    "Which way folders are shared."
                } else {
                    "Fixed when the machine was created."
                })
                .divider(false)
                .control(mount_pick)
                .build(cx),
        ),
    );

    // The command.
    let summary = s.summary();
    let copy_text = summary.clone();
    col = col.child(group_title(
        if is_new { "Command" } else { "What changes" },
        cx,
    ));
    col = col.child(
        div()
            .rounded(px(metrics::RADIUS_CARD))
            .bg(theme.color(&color::FILL))
            .p(px(metrics::S12))
            .flex()
            .flex_row()
            .justify_between()
            .items_start()
            .child(
                text_style(div(), TextStyle::Mono)
                    .text_color(theme.color(&color::TEXT2))
                    .child(if s.has_changes() {
                        summary.clone()
                    } else {
                        "No changes yet.".to_string()
                    })
                    .test_id("machines-sheet-summary")
                    .text(summary),
            )
            .child(
                div()
                    .id("machines-sheet-copy-summary")
                    .cursor_pointer()
                    .on_click({
                        let d = d.clone();
                        move |_, _, cx| d(Action::CopyTapped(copy_text.clone()), cx)
                    })
                    .child(castle_kit::icon("copy", 14.0, theme.color(&color::TEXT2)))
                    .test_id("machines-sheet-copy-summary"),
            ),
    );
    col.into_any_element()
}

fn progress(
    s: &SheetState,
    op: Option<&DeskOperation>,
    elapsed: &str,
    d: &Dispatch,
    window: &mut Window,
    cx: &mut Context<MachinesView>,
) -> AnyElement {
    let theme = cx.theme();
    let failed = matches!(s.phase, Phase::Failed(_));
    let (mut rows, line, fraction) = step_rows(op, &s.config.name, elapsed);
    if failed {
        // The failed step is red: the running one (or the first not done) failed.
        if let Some(i) = rows
            .iter()
            .position(|r| r.status == castle_kit::forms::StepStatus::Running)
            .or_else(|| {
                rows.iter()
                    .position(|r| r.status != castle_kit::forms::StepStatus::Done)
            })
        {
            rows[i].status = castle_kit::forms::StepStatus::Failed;
        }
    }
    let total = castle_kit::forms::steps::total_words(&rows, elapsed);
    let mut list = StepList::new("machines-sheet-create", rows).total(total);
    if let (Some(l), false) = (&line, failed) {
        list = list.line(format!("Colima: {l}"));
    }
    if let (Some(f), false) = (fraction, failed) {
        list = list.fraction(f);
    }
    let mut body = div().flex().flex_col().gap(px(metrics::S12)).child(
        text_style(div(), TextStyle::Body)
            .text_color(theme.color(&color::TEXT2))
            .child(super::detail::config_line(&s.config)),
    );
    body = body.child(list.build(window, cx));
    let buttons = if let Phase::Failed(e) = &s.phase {
        let step_hint = match op
            .and_then(|o| o.steps.iter().find(|st| st.status == StepStatus::Failed))
            .map(|st| st.step)
        {
            Some(MachineStep::Download) => "Check your internet connection and try again.",
            Some(MachineStep::Vm) => "Check free disk space and try again.",
            _ => "Open the log for details.",
        };
        let msg = e.message.clone();
        body = body
            .child(
                text_style(div(), TextStyle::Body)
                    .text_color(theme.color(&color::RED_INK))
                    .child(msg.clone())
                    .test_id("machines-sheet-failure")
                    .text(msg.clone()),
            )
            .child(lead(step_hint, cx));
        let (d1, d2, d3, d4) = (d.clone(), d.clone(), d.clone(), d.clone());
        let copy = msg.clone();
        vec![
            SheetButton::new("Copy Log", SheetRole::Secondary, move |_, _, cx| {
                d4(Action::CopyTapped(copy.clone()), cx)
            })
            .test_id("machines-sheet-copy-log"),
            SheetButton::new("Close", SheetRole::Cancel, move |_, _, cx| {
                d1(sa(SheetAction::CloseTapped), cx)
            })
            .test_id("machines-sheet-close"),
            SheetButton::new("Try Again", SheetRole::Action, move |_, _, cx| {
                d2(sa(SheetAction::TryAgainTapped), cx);
                let _ = &d3;
            })
            .default_button(true)
            .test_id("machines-sheet-try-again"),
        ]
    } else {
        let (d1, d2) = (d.clone(), d.clone());
        body = body.child(lead(
            if s.is_first_machine() {
                "The first machine takes 1 to 5 minutes. Progress also shows in the menu bar."
            } else {
                "Colima is making the machine. You can hide this; it goes on in the list."
            },
            cx,
        ));
        vec![
            SheetButton::new("Cancel…", SheetRole::Cancel, move |_, _, cx| {
                d1(sa(SheetAction::StopCreatingTapped), cx)
            })
            .test_id("machines-sheet-cancel"),
            SheetButton::new("Hide", SheetRole::Action, move |_, _, cx| {
                d2(sa(SheetAction::HideTapped), cx)
            })
            .default_button(true)
            .test_id("machines-sheet-hide"),
        ]
    };
    div()
        .child(
            Sheet::new("machines-sheet", s.title(), SheetWidth::Form)
                .buttons(buttons)
                .child(body.into_any_element()),
        )
        .test_id("machines-sheet")
        .text(s.title())
        .into_any_element()
}

fn confirm(
    s: &SheetState,
    c: &Confirm,
    d: &Dispatch,
    _window: &mut Window,
    _cx: &mut Context<MachinesView>,
) -> AnyElement {
    let name = s.config.name.clone();
    let (d1, d2) = (d.clone(), d.clone());
    let (title, message, keep, go, keep_id, go_id, a_keep, a_go): (String, String, &str, &str, &str, &str, SheetAction, SheetAction) = match c {
        Confirm::StopCreating => (
            format!("Stop creating {name}?"),
            "The partly made machine is deleted.".into(),
            "Keep Creating",
            "Stop and Delete",
            "machines-sheet-keep-creating",
            "machines-sheet-stop-delete",
            SheetAction::KeepCreatingTapped,
            SheetAction::StopCreatingConfirmed,
        ),
        Confirm::DeleteAndTryAgain => (
            format!("Delete the partly made {name} and try again?"),
            "Colima left a partly made machine. It is deleted with its data, then the create starts again.".into(),
            "Cancel",
            "Delete and Try Again",
            "machines-sheet-retry-cancel",
            "machines-sheet-retry-delete",
            SheetAction::KeepCreatingTapped,
            SheetAction::DeleteAndTryAgainConfirmed,
        ),
        Confirm::Kubernetes { turning_on } => (
            if *turning_on { format!("Turn on Kubernetes for {name}?") } else { format!("Turn off Kubernetes for {name}?") },
            format!("{name} restarts to apply it. Containers in it stop and start again."),
            "Cancel",
            if *turning_on { "Turn On" } else { "Turn Off" },
            "machines-sheet-kubernetes-cancel",
            "machines-sheet-kubernetes-confirm",
            SheetAction::KeepCreatingTapped,
            SheetAction::KubernetesConfirmed,
        ),
    };
    let role = if matches!(c, Confirm::Kubernetes { .. }) {
        SheetRole::Action
    } else {
        SheetRole::Danger
    };
    div()
        .child(
            Sheet::new("machines-sheet-confirm", title.clone(), SheetWidth::Alert)
                .message(message)
                .buttons(vec![
                    SheetButton::new(go, role, move |_, _, cx| d1(sa(a_go.clone()), cx))
                        .test_id(go_id),
                    SheetButton::new(keep, SheetRole::Cancel, move |_, _, cx| {
                        d2(sa(a_keep.clone()), cx)
                    })
                    .test_id(keep_id),
                ]),
        )
        .test_id("machines-sheet-confirm")
        .text(title)
        .into_any_element()
}
