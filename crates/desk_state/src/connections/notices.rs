// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The notices of pages a connection cannot show (design `ux1-design`, O4; `docs/spec-notices.md`): the Docker pages on a cluster,
//! Pods and Services on a host without Colima, Commands on an SSH host or a cluster. One state, one reducer; the view
//! (`desk_ui::notices`) draws it. A press that leaves the notice goes through the Navigator, or up to the shell as a delegate (the
//! switcher and a change of target are the shell's).

use crate::app::Page;
use crate::commands::quote;
use crate::compose::{Reduce, Reducer};
use crate::deps::NavigationRequest;
use crate::Effect;
use desk_model::{DeskContext, DeskError, TargetId};

/// What a notice is about, with the facts its words need.
#[derive(Clone, Debug, PartialEq)]
pub enum NoticeKind {
    /// Containers, Images, Volumes, Networks or Activity Monitor while a cluster is chosen (notices-S01).
    DockerOnCluster { name: String },
    /// Pods or Services on a host that is not a Colima machine (notices-S02, S03).
    NoKubernetes {
        host: String,
        host_id: TargetId,
        /// Some connection is a cluster, so "Switch to a Cluster…" has somewhere to go.
        any_cluster: bool,
    },
    /// Commands on an SSH host: `destination` is `deploy@10.0.1.10` (notices-S05, S06).
    CommandsHost { host: String, destination: String },
    /// Commands on a cluster (notices-S07).
    CommandsCluster { name: String },
}

/// A button of a notice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    ShowPods,
    /// "Switch Host…" and "Switch to a Cluster…": both open the switcher.
    SwitchHost,
    /// "Install Colima on nas…": the Machines page of that host.
    InstallColima,
    /// "Add a Cluster…": the Connections page on its Add connection sheet.
    AddCluster,
    CreateContext,
    /// "Copy Commands" and "Copy Command".
    Copy,
    SwitchToThisComputer,
}

impl Button {
    /// The part of the test id after `<page>.notice.`.
    pub fn slug(self) -> &'static str {
        match self {
            Button::ShowPods => "show-pods",
            Button::SwitchHost => "switch-host",
            Button::InstallColima => "install",
            Button::AddCluster => "add-cluster",
            Button::CreateContext => "create-context",
            Button::Copy => "copy",
            Button::SwitchToThisComputer => "switch-computer",
        }
    }
}

/// What the Docker contexts on this computer say about the name the notice would create.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContextRule {
    /// Nothing is called that.
    Free,
    /// A context of that name points at this host already.
    SameEndpoint,
    /// A context of that name points somewhere else.
    Elsewhere,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub enum Contexts {
    #[default]
    Loading,
    Ready(Vec<DeskContext>),
    /// The list could not be read: the notice offers the plain commands and the effect checks again before it creates anything.
    Failed,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub enum Create {
    #[default]
    Idle,
    Creating,
    Created(String),
    Failed(DeskError),
}

#[derive(Clone, Debug, PartialEq)]
pub struct NoticeState {
    pub kind: NoticeKind,
    /// The first Colima machine: where "Switch to This Computer" goes.
    pub local: Option<TargetId>,
    pub contexts: Contexts,
    pub create: Create,
}

/// What a notice asks of the shell above it.
#[derive(Clone, Debug, PartialEq)]
pub enum Delegate {
    /// Open the switcher with the keyboard in its filter.
    OpenSwitcher,
    /// Choose this target; the page stays.
    SelectTarget(TargetId),
}

#[derive(Clone, Debug, PartialEq)]
pub enum NoticeAction {
    /// The notice is on show: Commands on a host reads the Docker contexts.
    OnAppear,
    ContextsRead(Result<Vec<DeskContext>, DeskError>),
    Pressed(Button),
    Created(Result<String, DeskError>),
    Delegate(Delegate),
}

impl NoticeState {
    pub fn new(kind: NoticeKind, local: Option<TargetId>) -> Self {
        Self {
            kind,
            local,
            contexts: Contexts::Loading,
            create: Create::Idle,
        }
    }

    /// The host's `ssh://` endpoint, for the commands and for comparing with a context.
    fn endpoint(&self) -> Option<String> {
        match &self.kind {
            NoticeKind::CommandsHost { destination, .. } => Some(format!("ssh://{destination}")),
            _ => None,
        }
    }

    fn host(&self) -> Option<&str> {
        match &self.kind {
            NoticeKind::CommandsHost { host, .. } => Some(host),
            _ => None,
        }
    }

    /// What the context named like the host says (notices-S06).
    pub fn rule(&self) -> ContextRule {
        let (Some(host), Some(endpoint), Contexts::Ready(list)) =
            (self.host(), self.endpoint(), &self.contexts)
        else {
            return ContextRule::Free;
        };
        match list.iter().find(|c| c.name == host) {
            None => ContextRule::Free,
            Some(c) if same_endpoint(&c.endpoint, &endpoint) => ContextRule::SameEndpoint,
            Some(_) => ContextRule::Elsewhere,
        }
    }

    /// The name the context would get: the host's, or `<host>-desk` when another endpoint has the host's name already.
    pub fn context_name(&self) -> Option<String> {
        let host = self.host()?;
        Some(match self.rule() {
            ContextRule::Elsewhere => format!("{host}-desk"),
            _ => host.to_string(),
        })
    }

    /// The two lines of the card with their captions: "Once, to make a Docker context" and "Then". With the context there already the
    /// first one is left out.
    pub fn commands(&self) -> Vec<(&'static str, String)> {
        match &self.kind {
            NoticeKind::CommandsHost { .. } => {
                let name = quote(&self.context_name().unwrap_or_default());
                let endpoint = self.endpoint().unwrap_or_default();
                let mut out = vec![];
                if self.rule() != ContextRule::SameEndpoint {
                    out.push((
                        "Once, to make a Docker context",
                        format!("docker context create {name} --docker host={endpoint}"),
                    ));
                }
                out.push(("Then", format!("docker --context {name} ps")));
                out
            }
            NoticeKind::CommandsCluster { name } => vec![(
                "To list its pods",
                format!("kubectl --context {} get pods", quote(name)),
            )],
            _ => vec![],
        }
    }

    /// What Copy Commands copies: the lines of the card, one per line.
    pub fn copy_text(&self) -> String {
        self.commands()
            .into_iter()
            .map(|(_, c)| c)
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The label of the Create button; `None` when there is nothing to create (the context is there already, or this is not a host).
    pub fn create_label(&self) -> Option<String> {
        if !matches!(self.kind, NoticeKind::CommandsHost { .. }) {
            return None;
        }
        match self.rule() {
            ContextRule::SameEndpoint => None,
            ContextRule::Free => Some("Create the Context".into()),
            ContextRule::Elsewhere => Some(format!("Create {}", self.context_name()?)),
        }
    }

    /// The sentence under the card for the rule, or the result of Create.
    pub fn context_line(&self) -> Option<String> {
        let host = self.host()?;
        if let Create::Created(name) = &self.create {
            return Some(format!("Created the Docker context {name}."));
        }
        match self.rule() {
            ContextRule::Free => None,
            ContextRule::SameEndpoint => {
                Some(format!("Your Docker context {host} already points here."))
            }
            ContextRule::Elsewhere => Some(format!("A context named {host} points elsewhere.")),
        }
    }
}

impl NoticeState {
    /// The title of the notice.
    pub fn title(&self) -> String {
        match &self.kind {
            NoticeKind::DockerOnCluster { name } => format!("{name} has no Docker"),
            NoticeKind::NoKubernetes { host, .. } => format!("{host} has no Kubernetes"),
            NoticeKind::CommandsHost { host, .. } => format!("Use {host} from your terminal"),
            NoticeKind::CommandsCluster { name } => format!("{name} is a cluster"),
        }
    }

    /// The line under the title.
    pub fn line(&self) -> String {
        match &self.kind {
            NoticeKind::DockerOnCluster { .. } => {
                "A cluster runs pods, not Docker containers. Its workloads are in Pods.".into()
            }
            NoticeKind::NoKubernetes { .. } => "Pods and Services show a Kubernetes cluster. Turn Kubernetes on in a Colima machine, or open a cluster.".into(),
            NoticeKind::CommandsHost { host, .. } => format!(
                "Commands points your terminal at a Colima machine. {host} is an SSH host: these reach it the same way Colima Desk does."
            ),
            NoticeKind::CommandsCluster { name } => format!(
                "Commands points your terminal at a Colima machine. {name} is a Kubernetes cluster: kubectl reaches it."
            ),
        }
    }

    /// The small grey line under the buttons.
    pub fn foot(&self) -> Option<String> {
        match &self.kind {
            NoticeKind::NoKubernetes { host, .. } => Some(format!(
                "{host} runs Docker without Colima. With Colima installed, a machine can run Kubernetes (k3s)."
            )),
            _ => None,
        }
    }

    /// The buttons in reading order; the first is the default one.
    pub fn buttons(&self) -> Vec<(Button, String)> {
        match &self.kind {
            NoticeKind::DockerOnCluster { .. } => vec![
                (Button::ShowPods, "Show Pods".into()),
                (Button::SwitchHost, "Switch Host…".into()),
            ],
            NoticeKind::NoKubernetes {
                host, any_cluster, ..
            } => {
                let install = if host == crate::shell::THIS_COMPUTER {
                    (Button::InstallColima, "Install Colima…".to_string())
                } else {
                    (Button::InstallColima, format!("Install Colima on {host}…"))
                };
                let add = (Button::AddCluster, "Add a Cluster…".to_string());
                if *any_cluster {
                    vec![
                        install,
                        (Button::SwitchHost, "Switch to a Cluster…".into()),
                        add,
                    ]
                } else {
                    vec![add, install]
                }
            }
            NoticeKind::CommandsHost { .. } => {
                let mut out = vec![];
                if let Some(label) = self.create_label() {
                    out.push((Button::CreateContext, label));
                }
                out.push((Button::Copy, "Copy Commands".into()));
                out
            }
            NoticeKind::CommandsCluster { .. } => vec![
                (Button::Copy, "Copy Command".into()),
                (Button::SwitchHost, "Switch Host…".into()),
            ],
        }
    }
}

fn same_endpoint(a: &str, b: &str) -> bool {
    a.trim_end_matches('/') == b.trim_end_matches('/')
}

pub fn reducer() -> impl Reducer<State = NoticeState, Action = NoticeAction> {
    Reduce::new(reduce)
}

/// Every Docker context this computer has that the clients can tell: the local ones (`System`) and the `ssh://` and `tcp://` ones
/// (`Connections::importable_docker_contexts`, which leaves out those that point at a connection already stored).
pub async fn all_contexts(
    clients: &desk_model::DeskClients,
) -> Result<Vec<DeskContext>, DeskError> {
    let local = clients.system.docker_contexts().await;
    let remote = clients.connections.importable_docker_contexts().await;
    match (local, remote) {
        (Err(e), Err(_)) => Err(e),
        (local, remote) => {
            let mut out = local.unwrap_or_default();
            for c in remote.unwrap_or_default() {
                if !out.iter().any(|o| o.name == c.name) {
                    out.push(c);
                }
            }
            Ok(out)
        }
    }
}

fn contexts_effect() -> Effect<NoticeAction> {
    Effect::run_with("read docker contexts", |deps, send| async move {
        let result = all_contexts(&deps.clients).await;
        send.send(NoticeAction::ContextsRead(result));
    })
}

pub fn reduce(state: &mut NoticeState, action: NoticeAction) -> Effect<NoticeAction> {
    use NoticeAction as A;
    match action {
        A::OnAppear => match state.kind {
            NoticeKind::CommandsHost { .. } => {
                state.contexts = Contexts::Loading;
                contexts_effect()
            }
            _ => Effect::none(),
        },
        A::ContextsRead(result) => {
            state.contexts = match result {
                Ok(list) => Contexts::Ready(list),
                Err(_) => Contexts::Failed,
            };
            Effect::none()
        }
        A::Pressed(button) => pressed(state, button),
        A::Created(Ok(name)) => {
            // The context is there now: the next read says so; this one is remembered at once.
            let endpoint = state.endpoint();
            if let (Contexts::Ready(list), Some(endpoint)) = (&mut state.contexts, endpoint) {
                list.push(DeskContext {
                    name: name.clone(),
                    endpoint,
                    is_current: false,
                });
            }
            state.create = Create::Created(name);
            Effect::none()
        }
        A::Created(Err(e)) => {
            state.create = Create::Failed(e);
            Effect::none()
        }
        A::Delegate(_) => Effect::none(),
    }
}

fn open(request: NavigationRequest) -> Effect<NoticeAction> {
    Effect::fire_and_forget("open a page", move |deps| async move {
        deps.navigator.open(request);
    })
}

fn pressed(state: &mut NoticeState, button: Button) -> Effect<NoticeAction> {
    match button {
        Button::ShowPods => open(NavigationRequest::page(Page::Kubernetes)),
        Button::SwitchHost => Effect::send(NoticeAction::Delegate(Delegate::OpenSwitcher)),
        Button::InstallColima => match &state.kind {
            NoticeKind::NoKubernetes { host_id, .. } => {
                open(NavigationRequest::page(Page::Machines).with_target(host_id.clone()))
            }
            _ => Effect::none(),
        },
        Button::AddCluster => {
            open(NavigationRequest::page(Page::Connections).with_selection("add"))
        }
        Button::SwitchToThisComputer => match state.local.clone() {
            Some(id) => Effect::send(NoticeAction::Delegate(Delegate::SelectTarget(id))),
            None => Effect::none(),
        },
        Button::Copy => Effect::copy(state.copy_text()),
        Button::CreateContext => {
            let (Some(name), Some(endpoint)) = (state.context_name(), state.endpoint()) else {
                return Effect::none();
            };
            if state.create == Create::Creating {
                return Effect::none();
            }
            state.create = Create::Creating;
            Effect::run_with("create docker context", move |deps, send| async move {
                // Never overwrite: the list is read again right before, whatever the notice knew.
                let result = match all_contexts(&deps.clients).await {
                    Ok(list) if list.iter().any(|c| c.name == name) => {
                        Err(DeskError::invalid_input(format!(
                            "A Docker context named {name} exists already"
                        )))
                    }
                    _ => {
                        // The demo adds nothing to the machine: it logs what the real app would run.
                        eprintln!(
                            "colima-desk demo: would run `docker context create {} --docker host={endpoint}`",
                            quote(&name)
                        );
                        Ok(name)
                    }
                };
                send.send(NoticeAction::Created(result));
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TcaStore;
    use crate::{Deps, Navigator, RecordingHost};
    use desk_fakes::World;
    use futures_lite::future::block_on;
    use std::sync::Arc;
    use std::time::Duration;

    type Store = TcaStore<NoticeState, NoticeAction>;

    fn clients() -> desk_model::DeskClients {
        World::load("remote")
            .unwrap()
            .with_delay(Duration::ZERO)
            .clients()
    }

    fn host_kind(host: &str, destination: &str) -> NoticeKind {
        NoticeKind::CommandsHost {
            host: host.into(),
            destination: destination.into(),
        }
    }

    fn store(kind: NoticeKind, deps: Deps) -> Store {
        TcaStore::with_reducer(
            NoticeState::new(kind, Some(TargetId::colima("default"))),
            reducer(),
            deps,
        )
    }

    fn ctx(name: &str, endpoint: &str) -> DeskContext {
        DeskContext {
            name: name.into(),
            endpoint: endpoint.into(),
            is_current: false,
        }
    }

    fn labels(s: &NoticeState) -> Vec<String> {
        s.buttons().into_iter().map(|(_, l)| l).collect()
    }

    #[test]
    fn notices_s01_a_docker_page_on_a_cluster_says_it_has_no_docker() {
        let navigator = Navigator::new();
        let mut s = store(
            NoticeKind::DockerOnCluster {
                name: "eks-staging".into(),
            },
            Deps::test().with_navigator(navigator.clone()),
        );
        assert_eq!(s.state().title(), "eks-staging has no Docker");
        assert_eq!(
            s.state().line(),
            "A cluster runs pods, not Docker containers. Its workloads are in Pods."
        );
        assert_eq!(labels(s.state()), ["Show Pods", "Switch Host…"]);
        // Show Pods opens the Pods page; the target stays.
        s.send(NoticeAction::Pressed(Button::ShowPods), |_| {});
        s.finish();
        assert_eq!(
            navigator.opened(),
            vec![NavigationRequest::page(Page::Kubernetes)]
        );
        // Switch Host… asks the shell for the switcher.
        s.send(NoticeAction::Pressed(Button::SwitchHost), |_| {});
        s.receive(NoticeAction::Delegate(Delegate::OpenSwitcher), |_| {});
        s.finish();
    }

    #[test]
    fn notices_s02_pods_on_a_host_without_colima_offers_install_switch_and_add() {
        let navigator = Navigator::new();
        let host_id = TargetId::new("docker/ssh://deploy@nas");
        let mut s = store(
            NoticeKind::NoKubernetes {
                host: "nas".into(),
                host_id: host_id.clone(),
                any_cluster: true,
            },
            Deps::test().with_navigator(navigator.clone()),
        );
        assert_eq!(s.state().title(), "nas has no Kubernetes");
        assert_eq!(
            labels(s.state()),
            [
                "Install Colima on nas…",
                "Switch to a Cluster…",
                "Add a Cluster…"
            ]
        );
        assert_eq!(
            s.state().foot().as_deref(),
            Some("nas runs Docker without Colima. With Colima installed, a machine can run Kubernetes (k3s).")
        );
        s.send(NoticeAction::Pressed(Button::InstallColima), |_| {});
        s.send(NoticeAction::Pressed(Button::AddCluster), |_| {});
        s.finish();
        assert_eq!(
            navigator.opened(),
            vec![
                NavigationRequest::page(Page::Machines).with_target(host_id),
                NavigationRequest::page(Page::Connections).with_selection("add"),
            ]
        );
    }

    #[test]
    fn notices_s03_no_cluster_known_puts_add_a_cluster_first() {
        let s = NoticeState::new(
            NoticeKind::NoKubernetes {
                host: "nas".into(),
                host_id: TargetId::new("docker/ssh://nas"),
                any_cluster: false,
            },
            None,
        );
        assert_eq!(labels(&s), ["Add a Cluster…", "Install Colima on nas…"]);
    }

    #[test]
    fn notices_s05_commands_on_an_ssh_host_shows_the_context_commands() {
        let host = Arc::new(RecordingHost::new());
        let mut s = store(
            host_kind("prod-1", "deploy@10.0.1.10"),
            Deps::test().with_clients(clients()).with_host(host.clone()),
        );
        assert_eq!(s.state().title(), "Use prod-1 from your terminal");
        let list = block_on(all_contexts(&clients())).unwrap();
        s.send(NoticeAction::OnAppear, |_| {});
        s.receive(NoticeAction::ContextsRead(Ok(list.clone())), |st| {
            st.contexts = Contexts::Ready(list)
        });
        // The remote world's contexts are default, ci-ssh and lab-tcp: none is called prod-1.
        let want = vec![
            (
                "Once, to make a Docker context",
                "docker context create prod-1 --docker host=ssh://deploy@10.0.1.10".to_string(),
            ),
            ("Then", "docker --context prod-1 ps".to_string()),
        ];
        assert_eq!(s.state().commands(), want);
        assert_eq!(labels(s.state()), ["Create the Context", "Copy Commands"]);
        assert_eq!(s.state().context_line(), None);
        s.send(NoticeAction::Pressed(Button::Copy), |_| {});
        s.finish();
        assert_eq!(
            host.copied(),
            vec![
                "docker context create prod-1 --docker host=ssh://deploy@10.0.1.10\ndocker --context prod-1 ps"
            ]
        );
    }

    #[test]
    fn notices_s05_switch_to_this_computer_chooses_the_local_machine() {
        let mut s = store(host_kind("prod-1", "deploy@10.0.1.10"), Deps::test());
        s.send(NoticeAction::Pressed(Button::SwitchToThisComputer), |_| {});
        s.receive(
            NoticeAction::Delegate(Delegate::SelectTarget(TargetId::colima("default"))),
            |_| {},
        );
        s.finish();
    }

    #[test]
    fn notices_s06_an_existing_context_is_never_overwritten() {
        // The same endpoint: the line says so, there is nothing to create and the first command is left out.
        let mut st = NoticeState::new(host_kind("prod-1", "deploy@10.0.1.10"), None);
        st.contexts = Contexts::Ready(vec![ctx("prod-1", "ssh://deploy@10.0.1.10")]);
        assert_eq!(st.rule(), ContextRule::SameEndpoint);
        assert_eq!(
            st.context_line().as_deref(),
            Some("Your Docker context prod-1 already points here.")
        );
        assert_eq!(labels(&st), ["Copy Commands"]);
        assert_eq!(st.copy_text(), "docker --context prod-1 ps");
        // Another endpoint: Create prod-1-desk, and the commands use that name.
        st.contexts = Contexts::Ready(vec![ctx("prod-1", "ssh://root@elsewhere")]);
        assert_eq!(st.rule(), ContextRule::Elsewhere);
        assert_eq!(
            st.context_line().as_deref(),
            Some("A context named prod-1 points elsewhere.")
        );
        assert_eq!(labels(&st), ["Create prod-1-desk", "Copy Commands"]);
        assert_eq!(
            st.copy_text(),
            "docker context create prod-1-desk --docker host=ssh://deploy@10.0.1.10\ndocker --context prod-1-desk ps"
        );
        let mut s = TcaStore::with_reducer(st, reducer(), Deps::test().with_clients(clients()));
        s.send(NoticeAction::Pressed(Button::CreateContext), |st| {
            st.create = Create::Creating
        });
        s.receive(NoticeAction::Created(Ok("prod-1-desk".into())), |st| {
            st.create = Create::Created("prod-1-desk".into());
            if let Contexts::Ready(list) = &mut st.contexts {
                list.push(ctx("prod-1-desk", "ssh://deploy@10.0.1.10"));
            }
        });
        assert_eq!(
            s.state().context_line().as_deref(),
            Some("Created the Docker context prod-1-desk.")
        );
        s.finish();
    }

    #[test]
    fn notices_s06_the_effect_reads_the_contexts_again_before_it_creates() {
        // The notice could not read the list, so it believes the name is free; the world has a context called ci-ssh.
        let mut st = NoticeState::new(host_kind("ci-ssh", "ci@ci-runner-1"), None);
        st.contexts = Contexts::Failed;
        assert_eq!(st.rule(), ContextRule::Free);
        let mut s = TcaStore::with_reducer(st, reducer(), Deps::test().with_clients(clients()));
        s.send(NoticeAction::Pressed(Button::CreateContext), |st| {
            st.create = Create::Creating
        });
        s.receive_where(
            |a| matches!(a, NoticeAction::Created(Err(_))),
            |st| {
                st.create = Create::Failed(DeskError::invalid_input(
                    "A Docker context named ci-ssh exists already",
                ))
            },
        );
        s.finish();
    }

    #[test]
    fn notices_s07_commands_on_a_cluster_copies_the_kubectl_line() {
        let host = Arc::new(RecordingHost::new());
        let mut s = store(
            NoticeKind::CommandsCluster {
                name: "eks-staging".into(),
            },
            Deps::test().with_host(host.clone()),
        );
        assert_eq!(s.state().title(), "eks-staging is a cluster");
        assert_eq!(labels(s.state()), ["Copy Command", "Switch Host…"]);
        s.send(NoticeAction::Pressed(Button::Copy), |_| {});
        s.finish();
        assert_eq!(
            host.copied(),
            vec!["kubectl --context eks-staging get pods"]
        );
    }
}
