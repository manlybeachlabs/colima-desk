// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The states a Kubernetes page shows instead of its lists: Kubernetes off, turning on, the engine off, an expired token, no kubectl, an
//! unreachable cluster, no cluster, loading. Plain words and what to do (K8S-004); the words come from `desk_state::kube::words`.

use super::form::{CentredState, StateButton};
use super::page::KubePage;
use castle_kit::{test_id::TestIdExt as _, text_style, ButtonRole, ButtonSize, ThemeExt as _};
use castle_tokens::{color, TextStyle};
use desk_state::kube::{words, KubeAction, Problem, Section, TurnOn};
use gpui::{div, prelude::*, px, AnyElement, Context, SharedString, Window};

/// The engine-off states of the Docker pages' shared look (T12), drawn for Pods and Services.
#[derive(Clone, Debug, PartialEq)]
pub enum EngineOff {
    Stopped {
        machine: String,
        other_running: Option<String>,
    },
    Stopping {
        machine: String,
    },
    Starting {
        machine: String,
        step: String,
        elapsed: String,
    },
    Restarting {
        machine: String,
        step: String,
        elapsed: String,
    },
    NoMachine,
    NoColima,
    Failed {
        machine: String,
        message: String,
    },
}

fn send(
    page: &KubePage,
    cx: &mut Context<KubePage>,
    action: KubeAction,
) -> impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static {
    let _ = page;
    let this = cx.entity();
    move |_, _, cx| {
        let action = action.clone();
        this.update(cx, |p, cx| p.dispatch(action, cx));
    }
}

/// The engine-off state of a page: an icon, a title, one line, one main button and a link.
pub fn engine_off(
    kind: &EngineOff,
    section: Section,
    page: &KubePage,
    window: &mut Window,
    cx: &mut Context<KubePage>,
) -> AnyElement {
    let noun = section.noun();
    let prefix = section.noun();
    let id: &'static str = if section == Section::Pods {
        "pods.engine-off"
    } else {
        "services.engine-off"
    };
    let pods = section == Section::Pods;
    let machines = StateButton::new(
        if pods {
            "pods.engine-off-machines"
        } else {
            "services.engine-off-machines"
        },
        "Machines…",
        ButtonRole::Plain,
        ButtonSize::Regular,
        send(page, cx, KubeAction::OpenMachinesTapped),
    );
    let _ = prefix;
    let state = match kind {
        EngineOff::Stopped { machine, other_running } => {
            let mut s = CentredState::new(id, "power", format!("{machine} is stopped")).line(format!(
                "Kubernetes runs inside this machine and is turned on for each machine. Start it to see your {noun}."
            ));
            if let Some(other) = other_running {
                let theme = cx.theme();
                let this = cx.entity();
                let show = castle_kit::Button::new(
                    if pods { "pods.engine-off-show" } else { "services.engine-off-show" },
                    ButtonRole::Plain,
                )
                .size(ButtonSize::Small)
                .label(format!("Show {other}"))
                .on_click(move |_, _, cx| {
                    this.update(cx, |p, cx| p.dispatch(KubeAction::OpenMachinesTapped, cx))
                })
                .build(window, cx)
                .test_id(if pods { "pods.engine-off-show" } else { "services.engine-off-show" })
                .text(format!("Show {other}"));
                s = s.body(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            text_style(div(), TextStyle::Body)
                                .text_color(theme.color(&color::TEXT2))
                                .child(format!("{other} is running.")),
                        )
                        .child(show)
                        .into_any_element(),
                );
            }
            s.row(true)
                .button(StateButton::new(
                    if pods { "pods.engine-off-start" } else { "services.engine-off-start" },
                    format!("Start {machine}"),
                    ButtonRole::Primary,
                    ButtonSize::Large,
                    send(page, cx, KubeAction::StartMachineTapped),
                ))
                .button(machines)
        }
        EngineOff::Stopping { machine } => CentredState::new(id, "power", "Stopping…")
            .working(true)
            .line(format!(
                "{machine} is shutting down. Its {noun} show again when it is started."
            )),
        EngineOff::Starting { machine, step, elapsed } => {
            CentredState::new(id, "power", format!("Starting {machine}…"))
                .tinted(true)
                .working(true)
                .line(format!("{step} {elapsed}"))
        }
        EngineOff::Restarting { machine, step, elapsed } => {
            CentredState::new(id, "power", format!("{machine} is restarting to turn on Kubernetes"))
                .tinted(true)
                .working(true)
                .line(format!("{step} {elapsed}"))
                .caption(words::WHO_DOWNLOADS)
        }
        EngineOff::NoMachine => CentredState::new(id, "power", "No Colima machine yet")
            .line("Docker runs inside a Colima machine. Create the default one to start using docker.")
            .row(true)
            .button(StateButton::new(
                if pods { "pods.engine-off-customize" } else { "services.engine-off-customize" },
                "Customize…",
                ButtonRole::Secondary,
                ButtonSize::Regular,
                send(page, cx, KubeAction::OpenMachinesTapped),
            ))
            .button(StateButton::new(
                if pods { "pods.engine-off-create" } else { "services.engine-off-create" },
                "Create Default Machine",
                ButtonRole::Primary,
                ButtonSize::Large,
                send(page, cx, KubeAction::OpenMachinesTapped),
            ))
            .caption("2 CPUs · 4 GB memory limit · 100 GB disk limit\nabout 300 MB to download, 1 to 5 minutes"),
        EngineOff::NoColima => {
            let check = StateButton::new(
                if pods { "pods.engine-off-check" } else { "services.engine-off-check" },
                "Check Again",
                ButtonRole::Primary,
                ButtonSize::Large,
                send(page, cx, KubeAction::Reload),
            );
            match install_how(desk_model::install_colima_words()) {
                // No Homebrew on this computer: the one sentence, no command to copy.
                InstallHow::Sentence(words) => {
                    CentredState::new(id, "package", "Colima is not installed").line(words).button(check)
                }
                InstallHow::Homebrew(command) => {
                    let theme = cx.theme();
                    let copy = castle_kit::Button::new(
                        if pods { "pods.engine-off-copy" } else { "services.engine-off-copy" },
                        ButtonRole::Secondary,
                    )
                    .size(ButtonSize::Small)
                    .label("Copy")
                    .on_click(send(page, cx, KubeAction::CopyTapped(command.into())))
                    .build(window, cx)
                    .test_id(if pods { "pods.engine-off-copy" } else { "services.engine-off-copy" })
                    .text("Copy");
                    CentredState::new(id, "package", "Colima is not installed")
                        .line("Install it with Homebrew:")
                        .body(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(8.0))
                                .px(px(10.0))
                                .py(px(4.0))
                                .rounded(px(8.0))
                                .bg(theme.color(&color::CARD))
                                .child(
                                    text_style(div(), TextStyle::Mono)
                                        .text_color(theme.color(&color::TEXT))
                                        .child(command),
                                )
                                .child(copy)
                                .into_any_element(),
                        )
                        .button(check)
                }
            }
        }
        EngineOff::Failed { machine, message } => {
            CentredState::new(id, "power", format!("{machine} didn't start"))
                .line(format!("{message}."))
                .row(true)
                .button(StateButton::new(
                    if pods { "pods.engine-off-start" } else { "services.engine-off-start" },
                    "Try Again",
                    ButtonRole::Primary,
                    ButtonSize::Large,
                    send(page, cx, KubeAction::StartMachineTapped),
                ))
                .button(machines)
        }
    };
    state.build(window, cx)
}

/// Kubernetes is off for the machine (S16, S38): Turn On in place, or the link to the machine's settings.
pub fn off(page: &KubePage, window: &mut Window, cx: &mut Context<KubePage>) -> AnyElement {
    let name = page
        .state
        .cluster()
        .map(|c| c.name.clone())
        .unwrap_or_else(|| "this machine".into());
    let failed = match &page.state.turn_on {
        Some(TurnOn::Failed(message)) => Some(message.clone()),
        _ => None,
    };
    let mut s = CentredState::new("pods.off", "compass:helm", words::off_title(&name))
        .line(words::off_line(&name))
        .row(true);
    if let Some(message) = &failed {
        s = s.error(format!("Couldn't turn on Kubernetes: {message}."));
    }
    s.button(StateButton::new(
        "pods.turn-on",
        if failed.is_some() {
            "Try Again"
        } else {
            "Turn On Kubernetes"
        },
        ButtonRole::Primary,
        ButtonSize::Large,
        send(page, cx, KubeAction::TurnOnTapped),
    ))
    .button(StateButton::new(
        "pods.switch-cluster",
        "Switch to a Cluster…",
        ButtonRole::Secondary,
        ButtonSize::Large,
        send(page, cx, KubeAction::SwitchToClusterTapped),
    ))
    .button(StateButton::new(
        "pods.enable",
        "Machine Settings…",
        ButtonRole::Plain,
        ButtonSize::Regular,
        send(page, cx, KubeAction::EnableTapped),
    ))
    .build(window, cx)
}

/// Turn On or Off runs: the machine restarts; its steps and the time so far, in place of the off state (S38, S43).
pub fn turn_progress(
    page: &KubePage,
    window: &mut Window,
    cx: &mut Context<KubePage>,
) -> AnyElement {
    use castle_kit::forms::{StepList, StepRow, StepStatus};
    let name = page
        .state
        .cluster()
        .map(|c| c.name.clone())
        .unwrap_or_else(|| "this machine".into());
    let off = page.state.turning_off;
    let note = format!(
        "{name}'s containers come back when it is running again.{}",
        if off {
            String::new()
        } else {
            format!(" {}", words::WHO_DOWNLOADS)
        }
    );
    let title = if off {
        words::turning_off(&name)
    } else {
        words::turning_on(&name)
    };
    // KIT-SWAP: the steps are fixed here until the operation's own progress reaches the page (contract request).
    let body = if off {
        let theme = cx.theme();
        text_style(div(), TextStyle::Body)
            .text_color(theme.color(&color::TEXT2))
            .child("Restarting the machine…")
            .into_any_element()
    } else if page.starting_only {
        div()
            .w(px(360.0))
            .child(
                StepList::new(
                    "pods-turn-on",
                    vec![
                        StepRow::new("Machine started", StepStatus::Done),
                        StepRow::new("Docker running", StepStatus::Done),
                        StepRow::new("Starting Kubernetes…", StepStatus::Running),
                    ],
                )
                .line("starting ...")
                .total("step 3 of 3 · 0:41")
                .build(window, cx),
            )
            .into_any_element()
    } else {
        div()
            .w(px(360.0))
            .child(
                StepList::new(
                    "pods-turn-on",
                    vec![
                        StepRow::new("Machine started", StepStatus::Done),
                        StepRow::new("Docker running", StepStatus::Done),
                        StepRow::new(
                            "Downloading Kubernetes · 42 of about 240 MB",
                            StepStatus::Running,
                        ),
                        StepRow::new("Start Kubernetes", StepStatus::Waiting),
                    ],
                )
                .line("Downloading and installing Kubernetes…")
                .fraction(0.18)
                .total("step 3 of 4 · 0:35")
                .build(window, cx),
            )
            .into_any_element()
    };
    CentredState::new("pods.turn-on-progress", "compass:helm", title)
        .body(body)
        .caption(note)
        .build(window, cx)
}

/// An expired token, no kubectl, an unreachable cluster or another error (S47 to S49, S18).
pub fn problem(
    page: &KubePage,
    problem: Problem,
    window: &mut Window,
    cx: &mut Context<KubePage>,
) -> AnyElement {
    let cluster = page
        .state
        .cluster()
        .map(|c| c.name.clone())
        .unwrap_or_else(|| "the cluster".into());
    let error = match &page.state.load {
        desk_state::kube::Load::Failed(e) => Some(e.clone()),
        _ => None,
    };
    let retry = StateButton::new(
        "pods.retry",
        "Try Again",
        ButtonRole::Primary,
        ButtonSize::Large,
        send(page, cx, KubeAction::Reload),
    );
    let state = match problem {
        Problem::ExpiredToken => {
            CentredState::new("pods.error", "key", words::expired_title(&cluster))
                .line(words::expired_line(&cluster))
                .button(retry)
        }
        Problem::NoKubectl => CentredState::new("pods.error", "terminal", words::NO_KUBECTL_TITLE)
            .line(words::NO_KUBECTL_LINE)
            .button(retry),
        Problem::Unreachable => {
            let mut s = CentredState::new(
                "pods.error",
                "wifi-alert",
                words::unreachable_title(&cluster),
            )
            .line(words::UNREACHABLE_LINE);
            if let Some(e) = &error {
                s = s.caption(format!("Details: {}", e.message));
            }
            s.button(retry)
        }
        _ => {
            let (sentence, details) = error
                .map(|e| (e.message.clone(), e.recovery.clone()))
                .unwrap_or_else(|| ("Kubernetes could not be read".into(), None));
            let open = page.details_open;
            let mut s = CentredState::new(
                "pods.error",
                "triangle-alert",
                "Kubernetes could not be read",
            )
            .line(sentence)
            .row(true);
            if open {
                if let Some(d) = details {
                    s = s.caption(d);
                }
            }
            let this = cx.entity();
            s = s.button(retry).button(StateButton::new(
                "pods.error-details",
                "Details",
                ButtonRole::Secondary,
                ButtonSize::Regular,
                move |_, _, cx| {
                    this.update(cx, |p, cx| {
                        p.details_open = !p.details_open;
                        cx.notify();
                    })
                },
            ));
            s
        }
    };
    state.build(window, cx)
}

/// A target without a cluster (S51): one plain line, nothing to press.
pub fn no_cluster(
    target_name: &str,
    window: &mut Window,
    cx: &mut Context<KubePage>,
) -> AnyElement {
    CentredState::new(
        "pods.no-cluster",
        "compass",
        words::no_cluster_title(target_name),
    )
    .line(words::NO_CLUSTER_LINE)
    .build(window, cx)
}

/// "Loading pods…" (S18).
pub fn loading(section: Section, cx: &mut Context<KubePage>) -> AnyElement {
    let theme = cx.theme();
    let text: SharedString = format!("Loading {}…", section.noun()).into();
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .child(
            text_style(div(), TextStyle::Body)
                .text_color(theme.color(&color::TEXT2))
                .child(text.clone())
                .test_id("pods.loading")
                .text(text),
        )
        .into_any_element()
}

/// How the page says to install Colima: the Homebrew command in a chip with a Copy button, or the Linux sentence on its own.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum InstallHow {
    Homebrew(&'static str),
    Sentence(&'static str),
}

/// `words` is `desk_model::install_colima_words()`; only the Mac words name Homebrew and a command worth copying.
pub(super) fn install_how(words: &'static str) -> InstallHow {
    match words.strip_prefix("Install it with Homebrew: ") {
        Some(command) => InstallHow::Homebrew(command),
        None => InstallHow::Sentence(words),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// pods-S92 (case_pods_92): the Linux words are a sentence with no Homebrew chip; the Mac words keep the command to copy.
    #[test]
    fn pods_s92_no_homebrew_chip_off_the_mac() {
        assert_eq!(
            install_how(desk_model::INSTALL_COLIMA_MAC),
            InstallHow::Homebrew("brew install colima")
        );
        assert_eq!(
            install_how(desk_model::INSTALL_COLIMA_LINUX),
            InstallHow::Sentence(desk_model::INSTALL_COLIMA_LINUX)
        );
    }
}
