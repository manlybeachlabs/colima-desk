// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The install flow's state (design `ux1-design`, O2; spec `docs/spec-install-colima.md`): probe a host, show the plan, run the steps one
//! by one, stream their output, fail and retry from the failed step, end at Create a Machine. The root holds one [`InstallState`]
//! (`RootState::install`, routed to [`reduce`]); the install view of a page holds its own with the same reducer.
//!
//! The reducer is pure: probing, planning and running a step are effects that go through `deps.clients.install`; the clipboard goes through
//! `deps.host`; a jump goes through `deps.navigator`.

use crate::compose::{AlertState, ButtonRole, PresentationAction, Presents};
use crate::deps::NavigationRequest;
use crate::Effect;
use desk_model::{
    plan, AdminRoute, DeskError, DockerEndpoint, InstallEvent, InstallPlan, PlanContext, Primary,
    ProbeFacts, ReleaseVersions, RemoteHost, StepRun, TargetId, TargetKind,
};

/// Where the flow is.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Stage {
    /// Nothing asked yet.
    #[default]
    Idle,
    /// The host is being looked at.
    Probing,
    /// The host could not be looked at (the cause in words, Try Again).
    ProbeFailed(DeskError),
    /// The plan is shown and nothing has run.
    Plan,
    /// A step runs.
    Running,
    /// A step failed or was stopped; the ones before it stay done.
    Failed { step: usize },
    /// Every step is done.
    Done,
}

/// One step as the page shows it.
#[derive(Debug, Clone, PartialEq)]
pub enum StepState {
    Todo,
    Running { progress: Option<f32> },
    Done,
    Failed(String),
}

/// What the page says after a successful install.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Finished {
    /// `0.10.3`.
    pub version: String,
    /// The person was added to the kvm group: log out and back in once.
    pub kvm_added: bool,
    /// `~/.local/bin` is not on the PATH: the line to copy for the person's shell.
    pub path_line: Option<String>,
}

/// What a "Copied" label refers to (it clears after two seconds).
#[derive(Debug, Clone, PartialEq)]
pub enum Copied {
    Commands,
    Output,
    Step(usize),
    PathLine,
}

/// The install flow of a page or window.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct InstallState {
    /// The host's name when the page is about an SSH host (a notice names it); `None`: this computer.
    pub host_name: Option<String>,
    pub target: Option<TargetId>,
    pub remote: Option<RemoteHost>,
    pub stage: Stage,
    pub facts: Option<ProbeFacts>,
    pub versions: ReleaseVersions,
    pub plan: Option<InstallPlan>,
    pub steps: Vec<StepState>,
    /// "Use Apple Virtualization instead": Krunkit is left out of the Homebrew line (D-039).
    pub skip_krunkit: bool,
    /// Every line the steps printed.
    pub output: Vec<String>,
    pub show_output: bool,
    pub alert: Presents<AlertState<AlertAction>>,
    /// An administrator step on a host was confirmed once; a prod host asks again.
    pub confirmed_once: bool,
    pub cancelling: bool,
    pub copied: Option<Copied>,
    pub finished: Option<Finished>,
}

impl InstallState {
    /// The flow for this computer (`None`) or for the SSH host with this name.
    pub fn new(host_name: Option<String>) -> Self {
        Self {
            host_name,
            ..Self::default()
        }
    }

    pub fn host_label(&self) -> Option<&str> {
        self.remote
            .as_ref()
            .map(|r| r.name.as_str())
            .or(self.host_name.as_deref())
    }

    /// The step that failed.
    pub fn failed_step(&self) -> Option<usize> {
        match self.stage {
            Stage::Failed { step } => Some(step),
            _ => None,
        }
    }

    /// The step the page shows as running.
    pub fn running_step(&self) -> Option<usize> {
        self.steps
            .iter()
            .position(|s| matches!(s, StepState::Running { .. }))
    }

    /// The last six lines of output (the page's code area).
    pub fn tail(&self) -> &[String] {
        let n = self.output.len();
        &self.output[n.saturating_sub(6)..]
    }

    fn context(&self) -> PlanContext {
        PlanContext {
            remote: self.remote.clone(),
            versions: self.versions.clone(),
            skip_krunkit: self.skip_krunkit,
        }
    }

    fn make_plan(&mut self) {
        if let Some(facts) = &self.facts {
            let p = plan(facts, &self.context());
            self.steps = p
                .steps
                .iter()
                .map(|s| {
                    if s.already_there() {
                        StepState::Done
                    } else {
                        StepState::Todo
                    }
                })
                .collect();
            self.plan = Some(p);
        }
    }

    /// The index of the first step at or after `from` that the button runs and that is not done.
    fn next_to_run(&self, from: usize) -> Option<usize> {
        let plan = self.plan.as_ref()?;
        (from..plan.steps.len())
            .find(|&i| plan.steps[i].runnable() && self.steps.get(i) != Some(&StepState::Done))
    }
}

/// The buttons of the question before a step as root on a host.
#[derive(Debug, Clone, PartialEq)]
pub enum AlertAction {
    /// "Install" in the question.
    Confirm,
}

/// What the flow tells its parent.
#[derive(Debug, Clone, PartialEq)]
pub enum Delegate {
    /// Every step is done and the host was read again: Colima is there.
    Installed,
    /// Create a Machine… was pressed: open the New Machine sheet.
    CreateMachine,
}

/// What a probe found, with the host it was for.
#[derive(Debug, Clone, PartialEq)]
pub struct Probed {
    pub target: Option<TargetId>,
    pub remote: Option<RemoteHost>,
    pub facts: ProbeFacts,
    pub versions: ReleaseVersions,
}

/// What happens in the install flow.
#[derive(Debug, Clone, PartialEq)]
pub enum InstallAction {
    OnAppear,
    /// Look at the host again and make the plan again.
    CheckAgain,
    /// Boxed: the facts make this the largest action.
    Probed(Result<Box<Probed>, DeskError>),
    /// The primary button.
    InstallTapped,
    Alert(PresentationAction<AlertAction>),
    /// Step `i` prints a line.
    StepOutput(usize, String),
    /// Step `i`'s download is at this fraction.
    StepProgress(usize, f32),
    StepFinished(usize, Result<(), DeskError>),
    CancelTapped,
    /// "Retry from Step N".
    RetryTapped,
    ShowOutputToggled,
    CopyCommandsTapped,
    CopyOutputTapped,
    CopyStepTapped(usize),
    CopyPathLineTapped,
    CopiedCleared,
    KrunkitToggled,
    /// After the last step: the host was read again.
    Verified(Result<Box<ProbeFacts>, DeskError>),
    CreateMachineTapped,
    Delegate(Delegate),
}

#[derive(Hash, PartialEq, Eq, Debug)]
enum CancelID {
    Probe,
    Run,
    Copied,
}

const COPIED_FOR: std::time::Duration = std::time::Duration::from_secs(2);

/// What an install step asks of the desktop through `deps.host` (`HostRequest::Install`): carried out on the window's thread by
/// `desk_ui::install::run_effect`. The live installer opens its terminals itself (`desk_core::install`), so nothing sends this yet; the
/// name stays because the host request and the runtime route are part of the shared scaffold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallHostRequest {
    /// A step that needs a password runs in a terminal window (`ssh -t …` or `sudo …`), and the page waits for its result.
    OpenTerminal { command: String },
}

/// The ssh target of a connection and what the plan needs of it.
pub fn remote_of(name: &str, kind: &TargetKind, tags: &[String]) -> Option<(TargetId, RemoteHost)> {
    let TargetKind::Docker {
        endpoint: DockerEndpoint::Ssh { destination, .. },
    } = kind
    else {
        return None;
    };
    let target = TargetId::for_kind(kind);
    let host = RemoteHost {
        name: name.to_string(),
        destination: match &destination.user {
            Some(u) => format!("{u}@{}", destination.host),
            None => destination.host.clone(),
        },
        port: destination.port,
        prod: tags.iter().any(|t| t.eq_ignore_ascii_case("prod")),
    };
    Some((target, host))
}

fn probe_effect(host_name: Option<String>) -> Effect<InstallAction> {
    Effect::run_with("probe the host", move |deps, send| async move {
        let c = &deps.clients;
        let (target, remote) = match &host_name {
            None => (None, None),
            Some(name) => {
                let list = match c.connections.list().await {
                    Ok(l) => l,
                    Err(e) => {
                        send.send(InstallAction::Probed(Err(e)));
                        return;
                    }
                };
                let found = list.iter().find_map(|s| {
                    if &s.connection.name == name {
                        remote_of(name, &s.connection.kind, &s.connection.tags)
                    } else {
                        None
                    }
                });
                match found {
                    Some((t, r)) => (Some(t), Some(r)),
                    None => {
                        send.send(InstallAction::Probed(Err(DeskError::new(
                            desk_model::ErrorCode::InvalidInput,
                            format!("{name} is not an SSH host Colima Desk knows"),
                        )
                        .with_recovery("Choose an SSH host on the Connections page"))));
                        return;
                    }
                }
            }
        };
        let versions = c.install.latest_versions().await.unwrap_or_default();
        let result = c.install.probe(target.as_ref()).await.map(|facts| {
            Box::new(Probed {
                target,
                remote,
                facts,
                versions,
            })
        });
        send.send(InstallAction::Probed(result));
    })
    .cancellable(CancelID::Probe, true)
}

fn run_step_effect(
    index: usize,
    target: Option<TargetId>,
    step: desk_model::InstallPlanStep,
) -> Effect<InstallAction> {
    Effect::run_with("run an install step", move |deps, send| async move {
        let stream = match deps.clients.install.run_step(target.as_ref(), &step).await {
            Ok(s) => s,
            Err(e) => {
                send.send(InstallAction::StepFinished(index, Err(e)));
                return;
            }
        };
        let mut result = Ok(());
        while let Ok(item) = stream.recv().await {
            match item {
                Ok(InstallEvent::Output(line)) => send.send(InstallAction::StepOutput(index, line)),
                Ok(InstallEvent::Progress(p)) => send.send(InstallAction::StepProgress(index, p)),
                Err(e) => {
                    result = Err(e);
                    break;
                }
            }
        }
        send.send(InstallAction::StepFinished(index, result));
    })
    .cancellable(CancelID::Run, true)
}

fn verify_effect(target: Option<TargetId>) -> Effect<InstallAction> {
    Effect::run_with("read the host again", move |deps, send| async move {
        let r = deps
            .clients
            .install
            .probe(target.as_ref())
            .await
            .map(Box::new);
        send.send(InstallAction::Verified(r));
    })
}

fn copied(state: &mut InstallState, what: Copied) -> Effect<InstallAction> {
    state.copied = Some(what);
    Effect::run_with("clear copied", |deps, send| async move {
        deps.clock.sleep(COPIED_FOR).await;
        send.send(InstallAction::CopiedCleared);
    })
    .cancellable(CancelID::Copied, true)
}

/// Starts the step at `index` (the next one the button runs at or after it), or finishes when there is none.
fn run_from(state: &mut InstallState, from: usize) -> Vec<Effect<InstallAction>> {
    match state.next_to_run(from) {
        Some(i) => {
            let step = state.plan.as_ref().expect("a plan").steps[i].clone();
            state.stage = Stage::Running;
            state.cancelling = false;
            state.steps[i] = StepState::Running { progress: None };
            vec![run_step_effect(i, state.target.clone(), step)]
        }
        None => {
            // Every step the button runs is done. A step that is only to copy (a command for an administrator) keeps Colima from being
            // there; the host is read again and says.
            state.stage = Stage::Running;
            vec![verify_effect(state.target.clone())]
        }
    }
}

fn confirm_alert(state: &mut InstallState, index: usize, prod_again: bool) {
    let Some(plan) = &state.plan else { return };
    let step = &plan.steps[index];
    let host = state.host_label().unwrap_or("this computer").to_string();
    let alert = if prod_again {
        AlertState::new(format!("{host} is tagged prod. {}", step.ask))
            .message(step.command.clone())
            .button("Cancel", ButtonRole::Cancel, None)
            .button("Install", ButtonRole::Default, Some(AlertAction::Confirm))
    } else {
        AlertState::new(step.ask.clone())
            .message(step.command.clone())
            .button("Cancel", ButtonRole::Cancel, None)
            .button("Install", ButtonRole::Default, Some(AlertAction::Confirm))
    };
    state.alert.present(alert);
}

/// The install reducer.
pub fn reduce(state: &mut InstallState, action: InstallAction) -> Vec<Effect<InstallAction>> {
    use InstallAction as A;
    match action {
        A::OnAppear | A::CheckAgain => {
            state.stage = Stage::Probing;
            state.finished = None;
            state.output.clear();
            state.show_output = false;
            state.cancelling = false;
            state.alert.dismiss();
            state.confirmed_once = false;
            vec![probe_effect(state.host_name.clone())]
        }
        A::Probed(Ok(p)) => {
            let p = *p;
            state.target = p.target;
            state.remote = p.remote;
            state.facts = Some(p.facts);
            state.versions = p.versions;
            state.stage = Stage::Plan;
            state.make_plan();
            vec![]
        }
        A::Probed(Err(e)) => {
            state.stage = Stage::ProbeFailed(e);
            vec![]
        }
        A::KrunkitToggled => {
            state.skip_krunkit = !state.skip_krunkit;
            state.make_plan();
            vec![]
        }
        A::InstallTapped => {
            let Some(plan) = state.plan.clone() else {
                return vec![];
            };
            match plan.primary() {
                Primary::None => vec![],
                Primary::CheckAgain => reduce(state, A::CheckAgain),
                Primary::Install | Primary::InstallInTerminal | Primary::UpdateInTerminal => {
                    state.output.clear();
                    state.confirmed_once = false;
                    // On a host, an administrator step is asked about first (its question names the host and the command).
                    let ask = state.remote.is_some()
                        && state.stage == Stage::Plan
                        && plan.first_admin().is_some_and(|(_, s)| {
                            matches!(
                                s.run,
                                StepRun::Admin {
                                    route: AdminRoute::SudoNoPassword,
                                    ..
                                }
                            )
                        });
                    if ask {
                        let (i, _) = plan.first_admin().expect("an administrator step");
                        confirm_alert(state, i, false);
                        return vec![];
                    }
                    run_from(state, 0)
                }
            }
        }
        A::Alert(PresentationAction::Presented(AlertAction::Confirm)) => {
            state.alert.dismiss();
            let prod = state.remote.as_ref().is_some_and(|r| r.prod);
            if prod && !state.confirmed_once {
                state.confirmed_once = true;
                if let Some((i, _)) = state.plan.as_ref().and_then(|p| p.first_admin()) {
                    confirm_alert(state, i, true);
                    return vec![];
                }
            }
            run_from(state, 0)
        }
        A::Alert(PresentationAction::Dismiss) => {
            state.alert.dismiss();
            state.confirmed_once = false;
            vec![]
        }
        A::StepOutput(_, line) => {
            state.output.push(line);
            vec![]
        }
        A::StepProgress(i, p) => {
            if let Some(StepState::Running { progress }) = state.steps.get_mut(i) {
                *progress = Some(p.clamp(0.0, 1.0));
            }
            vec![]
        }
        A::StepFinished(i, Ok(())) => {
            if let Some(s) = state.steps.get_mut(i) {
                *s = StepState::Done;
            }
            run_from(state, i + 1)
        }
        A::StepFinished(i, Err(e)) => {
            let words = if state.cancelling {
                "Stopped. Nothing was moved into ~/.local.".to_string()
            } else {
                match &e.recovery {
                    Some(r) => format!("{} {r}", e.message),
                    None => e.message.clone(),
                }
            };
            if let Some(s) = state.steps.get_mut(i) {
                *s = StepState::Failed(words);
            }
            state.stage = Stage::Failed { step: i };
            state.cancelling = false;
            vec![]
        }
        A::CancelTapped => {
            // Cancel on a failed page goes back to the plan.
            if matches!(state.stage, Stage::Failed { .. }) {
                return reduce(state, A::CheckAgain);
            }
            if state.stage != Stage::Running {
                return vec![];
            }
            state.cancelling = true;
            vec![Effect::run_with("cancel the install", {
                let target = state.target.clone();
                move |deps, _send| async move {
                    let _ = deps.clients.install.cancel(target.as_ref()).await;
                }
            })]
        }
        A::RetryTapped => {
            let Some(step) = state.failed_step() else {
                return vec![];
            };
            state.steps[step] = StepState::Todo;
            run_from(state, step)
        }
        A::ShowOutputToggled => {
            state.show_output = !state.show_output;
            vec![]
        }
        A::CopyCommandsTapped => {
            let Some(plan) = &state.plan else {
                return vec![];
            };
            let text = plan.commands_text();
            vec![Effect::copy(text), copied(state, Copied::Commands)]
        }
        A::CopyOutputTapped => {
            let text = state.output.join("\n");
            vec![Effect::copy(text), copied(state, Copied::Output)]
        }
        A::CopyStepTapped(i) => {
            let Some(step) = state.plan.as_ref().and_then(|p| p.steps.get(i)) else {
                return vec![];
            };
            let text = step.command.clone();
            vec![Effect::copy(text), copied(state, Copied::Step(i))]
        }
        A::CopyPathLineTapped => {
            let Some(line) = state.finished.as_ref().and_then(|f| f.path_line.clone()) else {
                return vec![];
            };
            vec![Effect::copy(line), copied(state, Copied::PathLine)]
        }
        A::CopiedCleared => {
            state.copied = None;
            vec![]
        }
        A::Verified(result) => {
            let facts = match result {
                Ok(f) => *f,
                Err(e) => {
                    // The steps ran; the host could not be read again. Say so and let the person check again.
                    state.stage = Stage::ProbeFailed(e);
                    return vec![];
                }
            };
            match &facts.colima_version {
                Some(version) => {
                    let kvm_added = state.plan.as_ref().is_some_and(|p| {
                        p.steps.iter().any(|s| s.id == "kvm") && state.failed_step().is_none()
                    });
                    let path_line = (!facts.local_bin_on_path
                        && state.plan.as_ref().is_some_and(|p| {
                            p.steps.iter().any(|s| s.command.contains("~/.local"))
                        }))
                    .then(|| path_line(&facts.shell));
                    state.finished = Some(Finished {
                        version: version.clone(),
                        kvm_added,
                        path_line,
                    });
                    state.facts = Some(facts);
                    state.stage = Stage::Done;
                    vec![Effect::send(A::Delegate(Delegate::Installed))]
                }
                None => {
                    // Everything the button runs is done, and Colima is still not there (a step for an administrator was left):
                    // the plan is made again over what the host has now.
                    state.facts = Some(facts);
                    state.stage = Stage::Plan;
                    state.make_plan();
                    vec![]
                }
            }
        }
        A::CreateMachineTapped => vec![
            Effect::fire_and_forget("read the targets again", |deps| async move {
                deps.navigator.open(NavigationRequest::reload_targets());
            }),
            Effect::send(A::Delegate(Delegate::CreateMachine)),
        ],
        A::Delegate(_) => vec![],
    }
}

/// The line that puts `~/.local/bin` on the PATH for the person's shell.
pub fn path_line(shell: &str) -> String {
    if shell.ends_with("fish") {
        "fish_add_path ~/.local/bin".into()
    } else {
        "export PATH=\"$HOME/.local/bin:$PATH\"".into()
    }
}
