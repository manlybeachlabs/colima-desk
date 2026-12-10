// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The states a Kubernetes page shows instead of its lists: Kubernetes off, turning on, the engine off, an expired token, no kubectl, an
//! unreachable cluster, no cluster, loading. Plain words and what to do (K8S-004); the words come from `desk_state::kube::words`.

use super::form::{CentredState, StateButton};
use super::page::KubePage;
use castle_kit::{test_id::TestIdExt as _, text_style, ButtonRole, ButtonSize, ThemeExt as _};
use castle_tokens::{color, metrics, TextStyle};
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
    let machines = StateButton::new(
        if section == Section::Pods {
            "pods.engine-off-machines"
        } else {
            "services.engine-off-machines"
        },
        "Open Machines",
        ButtonRole::Plain,
        ButtonSize::Regular,
        send(page, cx, KubeAction::OpenMachinesTapped),
    );
    let _ = prefix;
    let state = match kind {
        EngineOff::Stopped { machine, other_running } => {
            let mut s = CentredState::new(id, "server", format!("{machine} is stopped")).line(format!(
                "Kubernetes runs inside this machine and is turned on for each machine. Start it to see your {noun}."
            ));
            if let Some(other) = other_running {
                s = s.caption(format!("{other} is running."));
            }
            s.button(StateButton::new(
                if section == Section::Pods { "pods.engine-off-start" } else { "services.engine-off-start" },
                format!("Start {machine}"),
                ButtonRole::Primary,
                ButtonSize::Large,
                send(page, cx, KubeAction::StartMachineTapped),
            ))
            .button(machines)
        }
        EngineOff::Stopping { machine } => CentredState::new(id, "server", "Stopping…").line(format!(
            "{machine} is shutting down. Its pods and services show again when it is started."
        )),
        EngineOff::Starting { machine, step, elapsed } => {
            CentredState::new(id, "server", format!("Starting {machine}…")).line(format!("{step} {elapsed}"))
        }
        EngineOff::Restarting { machine, step, elapsed } => {
            CentredState::new(id, "server", format!("{machine} is restarting to turn on Kubernetes"))
                .line(format!("{step} {elapsed}"))
                .caption(words::WHO_DOWNLOADS)
        }
        EngineOff::NoMachine => CentredState::new(id, "server", "No Colima machine yet")
            .line("Docker runs inside a Colima machine. Create the default one to start using docker.")
            .button(machines),
        EngineOff::NoColima => CentredState::new(id, "server", "Colima is not installed")
            .line("Install it with Homebrew:")
            .caption("brew install colima")
            .button(StateButton::new(
                if section == Section::Pods { "pods.engine-off-check" } else { "services.engine-off-check" },
                "Check Again",
                ButtonRole::Primary,
                ButtonSize::Large,
                send(page, cx, KubeAction::Reload),
            )),
        EngineOff::Failed { machine, message } => {
            CentredState::new(id, "server", format!("{machine} didn't start"))
                .line(format!("{message}."))
                .button(StateButton::new(
                    if section == Section::Pods { "pods.engine-off-start" } else { "services.engine-off-start" },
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
    let mut s = CentredState::new("pods.off", "compass", words::off_title(&name))
        .line(words::off_line(&name));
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
    let theme = cx.theme();
    let name = page
        .state
        .cluster()
        .map(|c| c.name.clone())
        .unwrap_or_else(|| "this machine".into());
    let off = page.state.turning_off;
    let steps: [(&str, &str); 4] = [
        ("Restart the machine", "done"),
        ("Start Docker", "done"),
        ("Download Kubernetes", "running"),
        ("Start Kubernetes", "waiting"),
    ];
    let mut list = div().w(px(380.0)).flex().flex_col().gap(px(6.0));
    if !off {
        for (title, status) in steps {
            let ink = match status {
                "waiting" => &color::TEXT3,
                "running" => &color::TEXT,
                _ => &color::TEXT2,
            };
            let mark = match status {
                "done" => "check",
                "running" => "loader",
                _ => "circle",
            };
            list = list.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .child(castle_kit::icon(mark, 14.0, theme.color(ink)))
                    .child(
                        text_style(div(), TextStyle::Body)
                            .text_color(theme.color(ink))
                            .child(if status == "running" && title.starts_with("Download") {
                                "Downloading Kubernetes · 42 of about 240 MB".to_string()
                            } else {
                                title.to_string()
                            }),
                    ),
            );
        }
    } else {
        list = list.child(
            text_style(div(), TextStyle::Body)
                .text_color(theme.color(&color::TEXT2))
                .text_center()
                .child("Restarting the machine…"),
        );
    }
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
    let _ = window;
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(metrics::S12))
        .p(px(metrics::size::PAGE_MARGIN))
        .child(castle_kit::icon(
            "compass",
            40.0,
            theme.color(&color::TEXT3),
        ))
        .child(
            text_style(div(), TextStyle::Title)
                .text_color(theme.color(&color::TEXT))
                .child(title.clone())
                .test_id("pods.turn-on-title")
                .text(title),
        )
        .child(list)
        .child(
            text_style(div(), TextStyle::Caption)
                .max_w(px(440.0))
                .text_center()
                .text_color(theme.color(&color::TEXT3))
                .child(note)
                .test_id("pods.turn-on-note"),
        )
        .test_id("pods.turn-on-progress")
        .into_any_element()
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
            let mut s = CentredState::new(
                "pods.error",
                "triangle-alert",
                "Kubernetes could not be read",
            )
            .line(sentence);
            if let Some(d) = details {
                s = s.caption(d);
            }
            s.button(retry)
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
