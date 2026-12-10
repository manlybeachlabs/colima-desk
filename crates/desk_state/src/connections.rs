// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Connections page and the Add connection sheet: state, actions and the pure reducer (`docs/spec-connections.md`, CON-T1).
//!
//! The page lists SSH hosts, TLS hosts and Kubernetes clusters (never Colima machines). The sheet has three tabs: SSH, Kubernetes
//! and Import; each tab has its own form and a Test. Every call goes through the `Connections` client, so the fakes answer today.

use crate::Effect;
use desk_model::{
    Connection, ConnectionStatus, DeskContext, DeskError, DockerEndpoint, ErrorCode, Kubeconfig,
    Reachability, SshDestination, SshHostEntry, TargetId, TargetKind, TestReport, Timestamp,
    DEFAULT_KUBECONFIG,
};
use std::collections::{BTreeMap, BTreeSet};

/// The key of the one Test of the SSH tab (the Kubernetes tab keys its tests by context name).
pub const SSH_TEST: &str = "ssh";

#[derive(Clone, Debug, PartialEq, Default)]
pub enum Load {
    #[default]
    Loading,
    Loaded,
    Failed(DeskError),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SheetTab {
    #[default]
    Ssh,
    Kubernetes,
    Import,
}

impl SheetTab {
    pub const ALL: [SheetTab; 3] = [SheetTab::Ssh, SheetTab::Kubernetes, SheetTab::Import];
    pub fn title(self) -> &'static str {
        match self {
            SheetTab::Ssh => "SSH",
            SheetTab::Kubernetes => "Kubernetes",
            SheetTab::Import => "Import",
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            SheetTab::Ssh => "ssh",
            SheetTab::Kubernetes => "kubernetes",
            SheetTab::Import => "import",
        }
    }
}

/// Where one Test stands.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum TestState {
    #[default]
    Idle,
    Testing,
    Done(TestReport),
    Failed(DeskError),
}

/// What a list of something on a tab is doing.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum Fetch<T> {
    #[default]
    Loading,
    Ready(T),
    Failed(DeskError),
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct SshForm {
    pub hosts: Fetch<Vec<SshHostEntry>>,
    /// The alias picked from `~/.ssh/config`.
    pub picked: Option<String>,
    /// The typed `user@host:port`; used while no host is picked.
    pub typed: String,
    /// The Docker socket on the host; empty for the default.
    pub socket: String,
    pub test: TestState,
}

#[derive(Clone, Debug, PartialEq)]
pub struct KubeForm {
    pub path: String,
    pub config: Fetch<Kubeconfig>,
    pub ticked: BTreeSet<String>,
    pub tests: BTreeMap<String, TestState>,
}

impl Default for KubeForm {
    fn default() -> Self {
        Self {
            path: DEFAULT_KUBECONFIG.to_string(),
            config: Fetch::Loading,
            ticked: BTreeSet::new(),
            tests: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct ImportForm {
    pub contexts: Fetch<Vec<DeskContext>>,
    pub ticked: BTreeSet<String>,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct AddSheet {
    pub tab: SheetTab,
    pub ssh: SshForm,
    pub kube: KubeForm,
    pub import: ImportForm,
    pub adding: bool,
    /// The client refused the add.
    pub error: Option<DeskError>,
    /// What the demo would have run (the terminal that accepts a host key).
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EditSheet {
    pub id: TargetId,
    pub name: String,
    /// Tags separated by commas.
    pub tags: String,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct ConnectionsState {
    pub load: Load,
    /// Every stored connection (Colima machines left out), as the client listed them.
    pub rows: Vec<ConnectionStatus>,
    pub selected: Option<TargetId>,
    pub filter: String,
    pub tag: Option<String>,
    pub confirm_remove: Option<TargetId>,
    pub edit: Option<EditSheet>,
    pub sheet: Option<AddSheet>,
    /// A failed Remove, Edit or Favourite.
    pub banner: Option<DeskError>,
    /// A Test of a stored connection is running.
    pub testing: Option<TargetId>,
    /// A fresher answer of Test for a stored connection.
    pub last_test: Option<(TargetId, TestState)>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ConnectionsAction {
    Load,
    Loaded(Result<Vec<ConnectionStatus>, DeskError>),
    Select(TargetId),
    /// The arrow keys: -1 up, 1 down, through the visible rows.
    MoveSelection(i32),
    FilterChanged(String),
    TagChosen(Option<String>),
    ClearFilter,
    ToggleFavourite(TargetId),
    /// The result of an update (favourite, edit); reloads the list.
    Updated(Result<(), DeskError>),
    DismissBanner,
    // Test a stored connection (the detail's Test button).
    RetestPressed(TargetId),
    Retested(TargetId, Result<TestReport, DeskError>),
    // Remove
    RemovePressed(TargetId),
    RemoveConfirmed,
    RemoveCancelled,
    Removed(Result<(), DeskError>),
    // Edit
    EditPressed(TargetId),
    EditNameChanged(String),
    EditTagsChanged(String),
    EditSaved,
    EditCancelled,
    // Sheet
    AddPressed,
    SheetCancelled,
    TabChosen(SheetTab),
    SshHostsLoaded(Result<Vec<SshHostEntry>, DeskError>),
    SshPicked(Option<String>),
    SshTypedChanged(String),
    SshSocketChanged(String),
    KubePathChanged(String),
    KubeReadPressed,
    KubeconfigLoaded(Result<Kubeconfig, DeskError>),
    KubeTicked(String),
    ImportLoaded(Result<Vec<DeskContext>, DeskError>),
    ImportTicked(String),
    TestPressed,
    Tested(String, Result<TestReport, DeskError>),
    OpenTerminalPressed,
    /// The sheet's Add (or Import) button.
    AddConfirmed,
    Added(Result<Vec<TargetId>, DeskError>),
    /// Nothing to do (an effect that only logs).
    Logged,
}

type Fx = Effect<ConnectionsAction>;

fn load_effect() -> Fx {
    Effect::run_one("list connections", |c| async move {
        ConnectionsAction::Loaded(c.connections.list().await.map(remote_only))
    })
}

/// The Connections page shows SSH hosts, TLS hosts and clusters, not the Colima machines.
fn remote_only(all: Vec<ConnectionStatus>) -> Vec<ConnectionStatus> {
    all.into_iter()
        .filter(|s| !matches!(s.connection.kind, TargetKind::Colima { .. }))
        .collect()
}

fn update_effect(connection: Connection) -> Fx {
    Effect::run_one("update connection", |c| async move {
        ConnectionsAction::Updated(c.connections.update(connection).await)
    })
}

fn test_effect(key: String, connection: Connection) -> Fx {
    Effect::run_one("test connection", |c| async move {
        let result = c.connections.test(&connection).await;
        ConnectionsAction::Tested(key, result)
    })
}

/// The tags of a text typed with commas.
pub fn parse_tags(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for t in text.split(',').map(|t| t.trim().to_lowercase()) {
        if !t.is_empty() && !out.contains(&t) {
            out.push(t);
        }
    }
    out
}

pub const NO_TAG: &str = "No tag";

impl ConnectionsState {
    pub fn loaded() -> Self {
        Self {
            load: Load::Loaded,
            ..Self::default()
        }
    }

    /// "now" for words like "3 h ago": the newest time any row reports (the fakes carry the world's clock this way).
    pub fn reference_time(&self) -> Option<Timestamp> {
        self.rows
            .iter()
            .flat_map(|r| {
                let since = match &r.reachability {
                    Reachability::Unreachable { since, .. } => Some(*since),
                    _ => None,
                };
                [r.last_seen, since]
            })
            .flatten()
            .max()
    }

    /// Every tag in use, `prod` first, then by name.
    pub fn tags(&self) -> Vec<String> {
        let mut tags: Vec<String> = self
            .rows
            .iter()
            .flat_map(|r| r.connection.tags.iter().cloned())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        tags.sort_by_key(|t| (t != "prod", t.clone()));
        tags
    }

    fn matches(&self, row: &ConnectionStatus) -> bool {
        if let Some(tag) = &self.tag {
            if !row.connection.tags.contains(tag) {
                return false;
            }
        }
        let needle = self.filter.trim().to_lowercase();
        if needle.is_empty() {
            return true;
        }
        address_of(&row.connection).to_lowercase().contains(&needle)
            || row.connection.name.to_lowercase().contains(&needle)
            || row
                .connection
                .tags
                .iter()
                .any(|t| t.to_lowercase().contains(&needle))
    }

    /// The rows that pass the filter, in sections by first tag (prod first, "No tag" last); favourites first within a section.
    pub fn sections(&self) -> Vec<(String, Vec<&ConnectionStatus>)> {
        let mut map: BTreeMap<String, Vec<&ConnectionStatus>> = BTreeMap::new();
        for row in self.rows.iter().filter(|r| self.matches(r)) {
            let tag = row
                .connection
                .tags
                .first()
                .cloned()
                .unwrap_or_else(|| NO_TAG.to_string());
            map.entry(tag).or_default().push(row);
        }
        let mut out: Vec<_> = map.into_iter().collect();
        out.sort_by_key(|(t, _)| (t == NO_TAG, t != "prod", t.clone()));
        for (_, rows) in out.iter_mut() {
            rows.sort_by_key(|r| !r.connection.favourite);
        }
        out
    }

    /// The visible rows in the order they are drawn.
    pub fn visible(&self) -> Vec<&ConnectionStatus> {
        self.sections().into_iter().flat_map(|(_, r)| r).collect()
    }

    pub fn selected_row(&self) -> Option<&ConnectionStatus> {
        let id = self.selected.as_ref()?;
        self.rows.iter().find(|r| &r.connection.id() == id)
    }

    pub fn unreachable_count(&self) -> usize {
        self.rows
            .iter()
            .filter(|r| matches!(r.reachability, Reachability::Unreachable { .. }))
            .count()
    }

    /// "7 connections · 2 unreachable".
    pub fn subtitle(&self) -> String {
        let n = self.rows.len();
        let mut s = format!("{n} connection{}", if n == 1 { "" } else { "s" });
        let bad = self.unreachable_count();
        if bad > 0 {
            s.push_str(&format!(" · {bad} unreachable"));
        }
        s
    }

    /// Whether a stored connection is already in the list.
    pub fn has(&self, id: &TargetId) -> bool {
        self.rows.iter().any(|r| &r.connection.id() == id)
    }

    /// Whether this connection is in the list already: the same id, or the same ssh host (a host picked by its alias has no user, the
    /// stored one may).
    pub fn has_connection(&self, c: &Connection) -> bool {
        if self.has(&c.id()) {
            return true;
        }
        let TargetKind::Docker {
            endpoint: DockerEndpoint::Ssh { destination: new, .. },
        } = &c.kind
        else {
            return false;
        };
        self.rows.iter().any(|r| match &r.connection.kind {
            TargetKind::Docker {
                endpoint: DockerEndpoint::Ssh { destination: old, .. },
            } => {
                old.host == new.host
                    && old.port == new.port
                    && (new.user.is_none() || old.user == new.user)
            }
            _ => false,
        })
    }

    /// The question of Remove, naming the connection (CON-009).
    pub fn remove_question(&self) -> Option<(String, String)> {
        let id = self.confirm_remove.as_ref()?;
        let row = self.rows.iter().find(|r| &r.connection.id() == id)?;
        let name = &row.connection.name;
        let mut message =
            "Colima Desk forgets this connection. The host and its containers are not touched."
                .to_string();
        if row.connection.is_prod() {
            message.push_str(" It is tagged prod.");
        }
        Some((format!("Remove {name}?"), message))
    }

    fn keep_selection_valid(&mut self) {
        let ok = self
            .selected
            .as_ref()
            .is_some_and(|id| self.rows.iter().any(|r| &r.connection.id() == id));
        if !ok {
            self.selected = self.visible().first().map(|r| r.connection.id());
        }
    }
}

/// The address a row shows under its name: `deploy@prod-1`, `tcp://lab-tls.local:2376`, the context of a cluster.
pub fn address_of(c: &Connection) -> String {
    match &c.kind {
        TargetKind::Docker { endpoint } => match endpoint {
            DockerEndpoint::Ssh { destination, .. } => destination.to_string(),
            DockerEndpoint::Tcp { url, .. } => {
                if url.contains("://") {
                    url.clone()
                } else {
                    format!("tcp://{url}")
                }
            }
            DockerEndpoint::Unix { path } => path.clone(),
        },
        TargetKind::Kube { context, .. } => context.clone(),
        TargetKind::Colima { profile } => profile.clone(),
    }
}

/// What kind of connection it is, in words.
pub fn kind_word(c: &Connection) -> &'static str {
    match &c.kind {
        TargetKind::Docker {
            endpoint: DockerEndpoint::Ssh { .. },
        } => "Docker over SSH",
        TargetKind::Docker {
            endpoint: DockerEndpoint::Tcp { tls: Some(_), .. },
        } => "Docker over TLS",
        TargetKind::Docker {
            endpoint: DockerEndpoint::Tcp { .. },
        } => "Docker over TCP",
        TargetKind::Docker { .. } => "Docker",
        TargetKind::Kube { .. } => "Kubernetes",
        TargetKind::Colima { .. } => "Colima machine",
    }
}

/// How long ago, in words: "just now", "5 min ago", "3 h ago", "2 days ago".
pub fn ago(now: Timestamp, then: Timestamp) -> String {
    let s = now.signed_duration_since(then).num_seconds().max(0);
    match s {
        0..=59 => "just now".to_string(),
        60..=3599 => format!("{} min ago", s / 60),
        3600..=86399 => format!("{} h ago", s / 3600),
        _ => {
            let d = s / 86400;
            format!("{d} day{} ago", if d == 1 { "" } else { "s" })
        }
    }
}

impl SshForm {
    /// The connection this form would add, or why it is not one yet. `Ok(None)` while nothing is chosen or typed.
    pub fn connection(&self) -> Result<Option<Connection>, String> {
        let socket = Some(self.socket.trim().to_string()).filter(|s| !s.is_empty());
        let (name, destination) = if let Some(alias) = &self.picked {
            (alias.clone(), SshDestination::alias(alias.clone()))
        } else if self.typed.trim().is_empty() {
            return Ok(None);
        } else {
            match SshDestination::parse(&self.typed) {
                Some(d) => (d.host.clone(), d),
                None => {
                    return Err("Type an address like user@host or user@host:port".to_string())
                }
            }
        };
        Ok(Some(Connection::new(
            name,
            TargetKind::Docker {
                endpoint: DockerEndpoint::Ssh {
                    destination,
                    socket,
                },
            },
        )))
    }
}

impl AddSheet {
    pub fn new() -> Self {
        Self::default()
    }

    /// The kubeconfig contexts the person ticked, as connections.
    pub fn kube_connections(&self) -> Vec<Connection> {
        let Fetch::Ready(config) = &self.kube.config else {
            return vec![];
        };
        config
            .contexts
            .iter()
            .filter(|c| self.kube.ticked.contains(&c.name))
            .map(|c| {
                Connection::new(
                    c.name.clone(),
                    TargetKind::Kube {
                        kubeconfig: config.path.clone(),
                        context: c.name.clone(),
                        namespace: None,
                    },
                )
            })
            .collect()
    }

    /// The Docker contexts the person ticked, as connections.
    pub fn import_connections(&self) -> Vec<Connection> {
        let Fetch::Ready(contexts) = &self.import.contexts else {
            return vec![];
        };
        contexts
            .iter()
            .filter(|c| self.import.ticked.contains(&c.name))
            .filter_map(|c| {
                DockerEndpoint::parse(&c.endpoint)
                    .map(|endpoint| Connection::new(c.name.clone(), TargetKind::Docker { endpoint }))
            })
            .collect()
    }

    /// What Add would store now (several for the two tabs with ticks).
    pub fn to_add(&self) -> Vec<Connection> {
        match self.tab {
            SheetTab::Ssh => self.ssh.connection().ok().flatten().into_iter().collect(),
            SheetTab::Kubernetes => self.kube_connections(),
            SheetTab::Import => self.import_connections(),
        }
    }

    /// Whether the Add button is on.
    pub fn can_add(&self, rows: &ConnectionsState) -> bool {
        !self.adding && {
            let list = self.to_add();
            !list.is_empty() && list.iter().all(|c| !rows.has_connection(c))
        }
    }

    /// Whether Test is on (the SSH tab with something to test, the Kubernetes tab with a tick).
    pub fn can_test(&self) -> bool {
        match self.tab {
            SheetTab::Ssh => {
                self.ssh.test != TestState::Testing
                    && matches!(self.ssh.connection(), Ok(Some(_)))
            }
            SheetTab::Kubernetes => {
                !self.kube.ticked.is_empty()
                    && !self
                        .kube
                        .tests
                        .values()
                        .any(|t| matches!(t, TestState::Testing))
            }
            SheetTab::Import => false,
        }
    }

    /// The message under the typed address when it is not an address.
    pub fn typed_problem(&self) -> Option<String> {
        if self.ssh.picked.is_some() {
            return None;
        }
        self.ssh.connection().err()
    }

    /// The label of the Add button of the tab.
    pub fn add_title(&self) -> &'static str {
        match self.tab {
            SheetTab::Import => "Import",
            _ => "Add",
        }
    }

    fn reset_ssh_test(&mut self) {
        self.ssh.test = TestState::Idle;
        self.note = None;
        self.error = None;
    }
}

/// The test state a reply makes: an answer that says Unreachable is a failure with its cause.
fn test_state_of(result: Result<TestReport, DeskError>) -> TestState {
    match result {
        Ok(report) => match report.reachability.clone() {
            Reachability::Unreachable { error, .. } => TestState::Failed(error),
            _ => TestState::Done(report),
        },
        Err(e) => TestState::Failed(e),
    }
}

/// The command the unknown-host-key button would run in a terminal.
pub fn accept_key_command(c: &Connection) -> String {
    let dest = match &c.kind {
        TargetKind::Docker {
            endpoint: DockerEndpoint::Ssh { destination, .. },
        } => destination.to_string(),
        other => format!("{other:?}"),
    };
    format!("ssh -o StrictHostKeyChecking=ask {dest}")
}

pub fn reduce(state: &mut ConnectionsState, action: ConnectionsAction) -> Vec<Fx> {
    use ConnectionsAction as A;
    match action {
        A::Load => {
            if state.rows.is_empty() {
                state.load = Load::Loading;
            }
            vec![load_effect()]
        }
        A::Loaded(Ok(rows)) => {
            state.rows = rows;
            state.load = Load::Loaded;
            state.keep_selection_valid();
            vec![]
        }
        A::Loaded(Err(e)) => {
            state.load = Load::Failed(e);
            vec![]
        }
        A::Select(id) => {
            state.selected = Some(id);
            state.last_test = None;
            vec![]
        }
        A::MoveSelection(delta) => {
            let ids: Vec<TargetId> = state.visible().iter().map(|r| r.connection.id()).collect();
            if ids.is_empty() {
                return vec![];
            }
            let at = state
                .selected
                .as_ref()
                .and_then(|s| ids.iter().position(|i| i == s));
            let next = match at {
                Some(i) => (i as i32 + delta).clamp(0, ids.len() as i32 - 1) as usize,
                None => 0,
            };
            state.selected = Some(ids[next].clone());
            state.last_test = None;
            vec![]
        }
        A::FilterChanged(text) => {
            state.filter = text;
            state.keep_selection_valid_visible();
            vec![]
        }
        A::TagChosen(tag) => {
            state.tag = tag;
            state.keep_selection_valid_visible();
            vec![]
        }
        A::ClearFilter => {
            state.filter.clear();
            state.tag = None;
            state.keep_selection_valid_visible();
            vec![]
        }
        A::ToggleFavourite(id) => {
            let Some(row) = state.rows.iter().find(|r| r.connection.id() == id) else {
                return vec![];
            };
            let mut c = row.connection.clone();
            c.favourite = !c.favourite;
            // The star changes at once; a refusal puts it back when the list is read again.
            if let Some(r) = state.rows.iter_mut().find(|r| r.connection.id() == id) {
                r.connection.favourite = c.favourite;
            }
            vec![update_effect(c)]
        }
        A::Updated(Ok(())) => vec![load_effect()],
        A::Updated(Err(e)) => {
            state.banner = Some(e);
            vec![load_effect()]
        }
        A::DismissBanner => {
            state.banner = None;
            vec![]
        }
        A::RetestPressed(id) => {
            let Some(row) = state.rows.iter().find(|r| r.connection.id() == id) else {
                return vec![];
            };
            state.testing = Some(id);
            vec![Effect::run_one("retest connection", {
                let c = row.connection.clone();
                move |cl| async move {
                    let id = c.id();
                    ConnectionsAction::Retested(id, cl.connections.test(&c).await)
                }
            })]
        }
        A::Retested(id, result) => {
            state.testing = None;
            state.last_test = Some((id, test_state_of(result)));
            vec![load_effect()]
        }
        A::RemovePressed(id) => {
            state.confirm_remove = Some(id);
            vec![]
        }
        A::RemoveCancelled => {
            state.confirm_remove = None;
            vec![]
        }
        A::RemoveConfirmed => {
            let Some(id) = state.confirm_remove.take() else {
                return vec![];
            };
            vec![Effect::run_one("remove connection", move |c| async move {
                ConnectionsAction::Removed(c.connections.remove(&id).await)
            })]
        }
        A::Removed(result) => {
            if let Err(e) = result {
                state.banner = Some(e);
            }
            // Take the removed row out now by reading the list again; the selection moves on when the list answers.
            vec![load_effect()]
        }
        A::EditPressed(id) => {
            if let Some(row) = state.rows.iter().find(|r| r.connection.id() == id) {
                state.edit = Some(EditSheet {
                    id,
                    name: row.connection.name.clone(),
                    tags: row.connection.tags.join(", "),
                });
            }
            vec![]
        }
        A::EditNameChanged(t) => {
            if let Some(e) = &mut state.edit {
                e.name = t;
            }
            vec![]
        }
        A::EditTagsChanged(t) => {
            if let Some(e) = &mut state.edit {
                e.tags = t;
            }
            vec![]
        }
        A::EditCancelled => {
            state.edit = None;
            vec![]
        }
        A::EditSaved => {
            let Some(edit) = state.edit.take() else {
                return vec![];
            };
            let Some(row) = state.rows.iter().find(|r| r.connection.id() == edit.id) else {
                return vec![];
            };
            let name = edit.name.trim();
            if name.is_empty() {
                state.edit = Some(edit);
                return vec![];
            }
            let mut c = row.connection.clone();
            c.name = name.to_string();
            c.tags = parse_tags(&edit.tags);
            vec![update_effect(c)]
        }
        A::AddPressed => {
            state.sheet = Some(AddSheet::new());
            vec![ssh_hosts_effect()]
        }
        A::SheetCancelled => {
            state.sheet = None;
            vec![]
        }
        A::TabChosen(tab) => {
            let Some(sheet) = &mut state.sheet else {
                return vec![];
            };
            sheet.tab = tab;
            sheet.error = None;
            match (tab, &sheet.kube.config, &sheet.import.contexts) {
                (SheetTab::Kubernetes, Fetch::Loading, _) => {
                    let path = sheet.kube.path.clone();
                    vec![kubeconfig_effect(path)]
                }
                (SheetTab::Import, _, Fetch::Loading) => vec![import_effect()],
                _ => vec![],
            }
        }
        A::SshHostsLoaded(result) => {
            if let Some(s) = &mut state.sheet {
                s.ssh.hosts = match result {
                    Ok(h) => Fetch::Ready(h),
                    Err(e) => Fetch::Failed(e),
                };
            }
            vec![]
        }
        A::SshPicked(alias) => {
            if let Some(s) = &mut state.sheet {
                s.ssh.picked = alias;
                s.reset_ssh_test();
            }
            vec![]
        }
        A::SshTypedChanged(text) => {
            if let Some(s) = &mut state.sheet {
                // Typing lets go of a picked host.
                if s.ssh.typed != text {
                    s.ssh.typed = text;
                    s.ssh.picked = None;
                    s.reset_ssh_test();
                }
            }
            vec![]
        }
        A::SshSocketChanged(text) => {
            if let Some(s) = &mut state.sheet {
                if s.ssh.socket != text {
                    s.ssh.socket = text;
                    s.reset_ssh_test();
                }
            }
            vec![]
        }
        A::KubePathChanged(text) => {
            if let Some(s) = &mut state.sheet {
                s.kube.path = text;
            }
            vec![]
        }
        A::KubeReadPressed => {
            let Some(s) = &mut state.sheet else {
                return vec![];
            };
            s.kube.config = Fetch::Loading;
            s.kube.ticked.clear();
            s.kube.tests.clear();
            vec![kubeconfig_effect(s.kube.path.clone())]
        }
        A::KubeconfigLoaded(result) => {
            if let Some(s) = &mut state.sheet {
                s.kube.config = match result {
                    Ok(c) => Fetch::Ready(c),
                    Err(e) => Fetch::Failed(e),
                };
            }
            vec![]
        }
        A::KubeTicked(name) => {
            let taken = state.sheet.as_ref().is_some_and(|s| {
                kube_added(s, &name, state)
            });
            if let Some(s) = &mut state.sheet {
                if !taken {
                    if !s.kube.ticked.remove(&name) {
                        s.kube.ticked.insert(name.clone());
                    }
                    s.kube.tests.remove(&name);
                    s.error = None;
                }
            }
            vec![]
        }
        A::ImportLoaded(result) => {
            if let Some(s) = &mut state.sheet {
                s.import.contexts = match result {
                    Ok(c) => Fetch::Ready(c),
                    Err(e) => Fetch::Failed(e),
                };
            }
            vec![]
        }
        A::ImportTicked(name) => {
            if let Some(s) = &mut state.sheet {
                if !s.import.ticked.remove(&name) {
                    s.import.ticked.insert(name);
                }
                s.error = None;
            }
            vec![]
        }
        A::TestPressed => {
            let Some(s) = &mut state.sheet else {
                return vec![];
            };
            if !s.can_test() {
                return vec![];
            }
            s.note = None;
            match s.tab {
                SheetTab::Ssh => {
                    let Ok(Some(c)) = s.ssh.connection() else {
                        return vec![];
                    };
                    s.ssh.test = TestState::Testing;
                    vec![test_effect(SSH_TEST.to_string(), c)]
                }
                SheetTab::Kubernetes => {
                    let list = s.kube_connections();
                    let mut fx = vec![];
                    for c in list {
                        let key = c.name.clone();
                        s.kube.tests.insert(key.clone(), TestState::Testing);
                        fx.push(test_effect(key, c));
                    }
                    fx
                }
                SheetTab::Import => vec![],
            }
        }
        A::Tested(key, result) => {
            if let Some(s) = &mut state.sheet {
                let t = test_state_of(result);
                if key == SSH_TEST {
                    s.ssh.test = t;
                } else if s.kube.ticked.contains(&key) {
                    s.kube.tests.insert(key, t);
                }
            }
            vec![]
        }
        A::OpenTerminalPressed => {
            let Some(s) = &mut state.sheet else {
                return vec![];
            };
            let Ok(Some(c)) = s.ssh.connection() else {
                return vec![];
            };
            let command = accept_key_command(&c);
            s.note = Some(format!(
                "Demo: a terminal would open here and run: {command}"
            ));
            vec![Effect::run_one("log terminal command", move |_| async move {
                eprintln!("colima-desk demo: would open a terminal and run `{command}`");
                ConnectionsAction::Logged
            })]
        }
        A::Logged => vec![],
        A::AddConfirmed => {
            let Some(s) = &mut state.sheet else {
                return vec![];
            };
            let list = s.to_add();
            if list.is_empty() || s.adding {
                return vec![];
            }
            s.adding = true;
            s.error = None;
            vec![Effect::run_one("add connections", move |c| async move {
                let mut ids = vec![];
                for connection in list {
                    match c.connections.add(connection).await {
                        Ok(id) => ids.push(id),
                        Err(e) => return ConnectionsAction::Added(Err(e)),
                    }
                }
                ConnectionsAction::Added(Ok(ids))
            })]
        }
        A::Added(Ok(ids)) => {
            state.sheet = None;
            state.filter.clear();
            state.tag = None;
            if let Some(first) = ids.into_iter().next() {
                state.selected = Some(first);
            }
            vec![load_effect()]
        }
        A::Added(Err(e)) => {
            if let Some(s) = &mut state.sheet {
                s.adding = false;
                s.error = Some(e);
            }
            // Some of the several may have been stored before the refusal.
            vec![load_effect()]
        }
    }
}

fn kube_added(sheet: &AddSheet, name: &str, state: &ConnectionsState) -> bool {
    let Fetch::Ready(config) = &sheet.kube.config else {
        return false;
    };
    state.has(&TargetId::kube(&config.path, name))
}

fn ssh_hosts_effect() -> Fx {
    Effect::run_one("read ssh config", |c| async move {
        ConnectionsAction::SshHostsLoaded(c.connections.ssh_hosts().await)
    })
}

fn kubeconfig_effect(path: String) -> Fx {
    Effect::run_one("read kubeconfig", move |c| async move {
        let p = path.trim().to_string();
        let arg = (p != DEFAULT_KUBECONFIG && !p.is_empty()).then_some(p.as_str());
        let result = c.connections.kubeconfig(arg).await;
        // The fakes know one file and call it by its path; an empty path reads the default one.
        ConnectionsAction::KubeconfigLoaded(result)
    })
}

fn import_effect() -> Fx {
    Effect::run_one("read docker contexts", |c| async move {
        ConnectionsAction::ImportLoaded(c.connections.importable_docker_contexts().await)
    })
}

impl ConnectionsState {
    /// After a filter change: the selection stays when it is still visible, else it moves to the first visible row.
    fn keep_selection_valid_visible(&mut self) {
        let visible: Vec<TargetId> = self.visible().iter().map(|r| r.connection.id()).collect();
        let keep = self.selected.as_ref().is_some_and(|s| visible.contains(s));
        if !keep {
            self.selected = visible.into_iter().next();
        }
    }
}

/// The plain error for an error code, used where the view needs a short title ("Host key not known").
pub fn error_title(e: &DeskError) -> &'static str {
    match e.code {
        ErrorCode::HostKeyUnknown => "Host key not known",
        ErrorCode::AuthFailed => "Login refused",
        ErrorCode::DockerMissing => "No Docker found",
        ErrorCode::Timeout | ErrorCode::HostUnreachable => "No answer",
        ErrorCode::KubeAuthExpired => "Credentials expired",
        _ => "Problem",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TestStore;
    use ConnectionsAction as A;

    fn store(world: &str) -> TestStore<ConnectionsState, ConnectionsAction> {
        let clients = desk_fakes::World::load(world).unwrap().clients();
        TestStore::new(ConnectionsState::default(), reduce, clients)
    }

    fn loaded(world: &str) -> TestStore<ConnectionsState, ConnectionsAction> {
        let mut s = store(world);
        s.send(A::Load);
        s
    }

    fn id(name: &str) -> TargetId {
        TargetId::new(name)
    }

    fn ssh_id(host: &str) -> TargetId {
        match host {
            "prod-1" => id("docker/ssh://deploy@prod-1"),
            _ => id(&format!("docker/ssh://{host}")),
        }
    }

    fn name_of(r: &ConnectionStatus) -> &str {
        &r.connection.name
    }

    #[test]
    fn connections_s01_loading_until_the_list_answers() {
        let mut s = store("remote");
        assert_eq!(s.state.load, Load::Loading);
        let fx = s.send_no_run(A::Load);
        assert_eq!(fx.len(), 1);
        assert_eq!(s.state.load, Load::Loading);
        s.send(A::Load);
        assert_eq!(s.state.load, Load::Loaded);
    }

    #[test]
    fn connections_s02_rows_show_facts_and_skip_colima() {
        let s = loaded("remote");
        let names: Vec<&str> = s.state.rows.iter().map(name_of).collect();
        assert_eq!(
            names,
            [
                "prod-1",
                "build-box",
                "staging-2",
                "lab-tls",
                "eks-staging",
                "kind-dev",
                "gke-prod"
            ]
        );
        let prod = &s.state.rows[0];
        assert_eq!(prod.reachability, Reachability::Reachable { latency_ms: 38 });
        assert_eq!(prod.engine_version.as_deref(), Some("29.1.0"));
        assert_eq!(prod.containers, Some(14));
        let eks = &s.state.rows[4];
        assert_eq!(eks.kube_version.as_deref(), Some("v1.31.4-eks-aeac579"));
        assert_eq!(kind_word(&eks.connection), "Kubernetes");
        assert_eq!(kind_word(&s.state.rows[3].connection), "Docker over TLS");
        assert_eq!(s.state.subtitle(), "7 connections · 2 unreachable");
        // The Colima machines of busy-20 are not rows.
        assert!(loaded("busy-20").state.rows.is_empty());
    }

    #[test]
    fn connections_s03_unreachable_row_says_why() {
        let s = loaded("remote");
        let row = s.state.rows.iter().find(|r| name_of(r) == "staging-2").unwrap();
        let Reachability::Unreachable { error, .. } = &row.reachability else {
            panic!("staging-2 should be unreachable")
        };
        assert_eq!(error.message, "Connection timed out after 10 s");
        assert!(error.recovery.as_deref().unwrap().contains("press Test"));
        let now = s.state.reference_time().unwrap();
        assert_eq!(ago(now, row.last_seen.unwrap()), "2 h ago");
    }

    #[test]
    fn connections_s04_groups_by_tag() {
        let s = loaded("remote");
        let sections = s.state.sections();
        let titles: Vec<&str> = sections.iter().map(|(t, _)| t.as_str()).collect();
        assert_eq!(titles, ["prod", "ci", "lab", "staging", NO_TAG]);
        assert_eq!(sections[0].1.iter().map(|r| name_of(r)).collect::<Vec<_>>(), ["prod-1", "gke-prod"]);
        // No tag goes last.
        let mut st = s.state.clone();
        st.rows[5].connection.tags.clear();
        assert_eq!(st.sections().last().unwrap().0, NO_TAG);
        assert_eq!(s.state.tags(), ["prod", "ci", "lab", "staging"]);
    }

    #[test]
    fn connections_s05_filter_by_text() {
        let mut s = loaded("remote");
        s.send(A::FilterChanged("STAG".into()));
        let names: Vec<&str> = s.state.visible().into_iter().map(name_of).collect();
        assert_eq!(names, ["staging-2", "eks-staging"]);
        // The selection moved onto a visible row.
        assert!(names.contains(&s.state.selected_row().map(name_of).unwrap()));
        s.send(A::FilterChanged("zzz".into()));
        assert!(s.state.visible().is_empty());
        s.send(A::ClearFilter);
        assert_eq!(s.state.visible().len(), 7);
    }

    #[test]
    fn connections_s06_filter_by_tag() {
        let mut s = loaded("remote");
        s.send(A::TagChosen(Some("prod".into())));
        assert_eq!(s.state.visible().len(), 2);
        s.send(A::TagChosen(None));
        assert_eq!(s.state.visible().len(), 7);
    }

    #[test]
    fn connections_s07_favourite_is_stored() {
        let mut s = loaded("remote");
        let b = ssh_id("build-box");
        s.send(A::ToggleFavourite(b.clone()));
        let row = s.state.rows.iter().find(|r| r.connection.id() == b).unwrap();
        assert!(row.connection.favourite);
        // A favourite shows first in its section.
        let sections = s.state.sections();
        assert_eq!(name_of(sections.iter().find(|(t, _)| t == "ci").unwrap().1[0]), "build-box");
        s.send(A::ToggleFavourite(b.clone()));
        assert!(!s.state.rows.iter().find(|r| r.connection.id() == b).unwrap().connection.favourite);
    }

    #[test]
    fn connections_s08_select_shows_detail() {
        let mut s = loaded("remote");
        // The first visible row is selected when the list arrives.
        assert_eq!(s.state.selected_row().map(name_of), Some("prod-1"));
        s.send(A::Select(ssh_id("build-box")));
        assert_eq!(s.state.selected_row().map(name_of), Some("build-box"));
        s.send(A::MoveSelection(1));
        assert_eq!(s.state.selected_row().map(name_of), Some("lab-tls"));
        s.send(A::MoveSelection(-5));
        assert_eq!(s.state.selected_row().map(name_of), Some("prod-1"));
    }

    #[test]
    fn connections_s09_retest_unreachable() {
        let mut s = loaded("remote");
        let staging = ssh_id("staging-2");
        s.send(A::RetestPressed(staging.clone()));
        assert!(s.ran.contains(&"retest connection"));
        let (got, t) = s.state.last_test.clone().unwrap();
        assert_eq!(got, staging);
        assert!(matches!(t, TestState::Failed(e) if e.code == ErrorCode::Timeout));
        assert_eq!(s.state.testing, None);
    }

    #[test]
    fn connections_s10_edit_name_and_tags() {
        let mut s = loaded("remote");
        let b = ssh_id("build-box");
        s.send(A::EditPressed(b.clone()));
        assert_eq!(s.state.edit.as_ref().unwrap().tags, "ci");
        s.send(A::EditNameChanged("builder".into()));
        s.send(A::EditTagsChanged("ci, Fast , ci".into()));
        s.send(A::EditSaved);
        assert!(s.state.edit.is_none());
        let row = s.state.rows.iter().find(|r| r.connection.id() == b).unwrap();
        assert_eq!(row.connection.name, "builder");
        assert_eq!(row.connection.tags, ["ci", "fast"]);
        // An empty name keeps the sheet open.
        s.send(A::EditPressed(b));
        s.send(A::EditNameChanged("  ".into()));
        s.send(A::EditSaved);
        assert!(s.state.edit.is_some());
    }

    #[test]
    fn connections_s11_remove_asks_naming_the_host() {
        let mut s = loaded("remote");
        s.send(A::RemovePressed(ssh_id("prod-1")));
        let (title, message) = s.state.remove_question().unwrap();
        assert_eq!(title, "Remove prod-1?");
        assert!(message.contains("The host and its containers are not touched."));
        assert!(message.ends_with("It is tagged prod."));
        s.send(A::RemoveCancelled);
        s.send(A::RemovePressed(ssh_id("build-box")));
        assert!(!s.state.remove_question().unwrap().1.contains("prod"));
    }

    #[test]
    fn connections_s12_remove_confirm_and_cancel() {
        let mut s = loaded("remote");
        s.send(A::RemovePressed(ssh_id("prod-1")));
        s.send(A::RemoveCancelled);
        assert_eq!(s.state.rows.len(), 7);
        assert!(!s.ran.contains(&"remove connection"));
        s.send(A::RemovePressed(ssh_id("prod-1")));
        s.send(A::RemoveConfirmed);
        assert_eq!(s.state.rows.len(), 6);
        assert!(s.state.confirm_remove.is_none());
        // The selection moved on.
        assert_ne!(s.state.selected_row().map(name_of), Some("prod-1"));
        assert!(s.state.selected_row().is_some());
    }

    #[test]
    fn connections_s13_empty_page() {
        let s = loaded("busy-20");
        assert_eq!(s.state.load, Load::Loaded);
        assert!(s.state.rows.is_empty());
        assert_eq!(s.state.selected, None);
        assert_eq!(s.state.subtitle(), "0 connections");
    }

    #[test]
    fn connections_s14_error_and_retry() {
        let mut s = store("error");
        s.send(A::Load);
        assert!(matches!(s.state.load, Load::Failed(_)));
        let again = s.send_no_run(A::Load);
        assert_eq!(again.len(), 1);
    }

    #[test]
    fn connections_s15_refresh_keeps_selection() {
        let mut s = loaded("remote");
        s.send(A::Select(id("docker/tcp://lab-tls.local:2376")));
        s.send(A::Load);
        assert_eq!(s.state.load, Load::Loaded);
        assert_eq!(s.state.selected_row().map(name_of), Some("lab-tls"));
    }

    #[test]
    fn connections_s16_add_opens_the_sheet() {
        let mut s = loaded("remote");
        s.send(A::AddPressed);
        let sheet = s.state.sheet.as_ref().unwrap();
        assert_eq!(sheet.tab, SheetTab::Ssh);
        assert_eq!(SheetTab::ALL.map(SheetTab::title), ["SSH", "Kubernetes", "Import"]);
        assert!(!sheet.can_add(&s.state));
        s.send(A::SheetCancelled);
        assert!(s.state.sheet.is_none());
    }

    #[test]
    fn connections_s17_ssh_hosts_listed() {
        let mut s = loaded("remote");
        s.send(A::AddPressed);
        let Fetch::Ready(hosts) = &s.state.sheet.as_ref().unwrap().ssh.hosts else {
            panic!("hosts not read")
        };
        assert_eq!(hosts.len(), 5);
        s.send(A::SshPicked(Some("nas".into())));
        let sheet = s.state.sheet.as_ref().unwrap();
        assert!(sheet.can_test());
        assert!(sheet.can_add(&s.state));
        // An alias already stored cannot be added.
        s.send(A::SshPicked(Some("prod-1".into())));
        let sheet = s.state.sheet.as_ref().unwrap();
        assert!(sheet.can_test());
        assert!(!sheet.can_add(&s.state));
    }

    #[test]
    fn connections_s18_typed_address() {
        let mut s = loaded("remote");
        s.send(A::AddPressed);
        s.send(A::SshPicked(Some("nas".into())));
        s.send(A::SshTypedChanged("deploy@203.0.113.7:2222".into()));
        let sheet = s.state.sheet.as_ref().unwrap();
        assert_eq!(sheet.ssh.picked, None);
        let c = sheet.ssh.connection().unwrap().unwrap();
        assert_eq!(c.name, "203.0.113.7");
        assert_eq!(address_of(&c), "deploy@203.0.113.7:2222");
        s.send(A::SshTypedChanged("bad host".into()));
        let sheet = s.state.sheet.as_ref().unwrap();
        assert_eq!(
            sheet.typed_problem().as_deref(),
            Some("Type an address like user@host or user@host:port")
        );
        assert!(!sheet.can_test() && !sheet.can_add(&s.state));
        s.send(A::SshTypedChanged("@host".into()));
        assert!(s.state.sheet.as_ref().unwrap().typed_problem().is_some());
        s.send(A::SshTypedChanged("host:port".into()));
        assert!(s.state.sheet.as_ref().unwrap().typed_problem().is_some());
    }

    #[test]
    fn connections_s19_socket_is_stored() {
        let mut s = loaded("remote");
        s.send(A::AddPressed);
        s.send(A::SshPicked(Some("nas".into())));
        s.send(A::SshSocketChanged("/run/user/1000/docker.sock".into()));
        let c = s.state.sheet.as_ref().unwrap().ssh.connection().unwrap().unwrap();
        let TargetKind::Docker { endpoint: DockerEndpoint::Ssh { socket, .. } } = c.kind else {
            panic!("not ssh")
        };
        assert_eq!(socket.as_deref(), Some("/run/user/1000/docker.sock"));
    }

    #[test]
    fn connections_s20_test_shows_engine() {
        let mut s = loaded("remote");
        s.send(A::AddPressed);
        s.send(A::SshPicked(Some("nas".into())));
        let mut probe = s.state.clone();
        assert_eq!(reduce(&mut probe, A::TestPressed).len(), 1);
        assert_eq!(probe.sheet.as_ref().unwrap().ssh.test, TestState::Testing);
        s.send(A::TestPressed);
        let TestState::Done(report) = s.state.sheet.as_ref().unwrap().ssh.test.clone() else {
            panic!("test should be done")
        };
        assert_eq!(report.engine.unwrap().version, "28.4.0");
        // Changing the host clears the answer.
        s.send(A::SshPicked(Some("ci-runner-1".into())));
        assert_eq!(s.state.sheet.as_ref().unwrap().ssh.test, TestState::Idle);
    }

    #[test]
    fn connections_s21_test_failures_and_terminal() {
        let mut s = loaded("remote");
        s.send(A::AddPressed);
        s.send(A::SshTypedChanged("deploy@nas-down".into()));
        s.send(A::TestPressed);
        let TestState::Failed(e) = s.state.sheet.as_ref().unwrap().ssh.test.clone() else {
            panic!("a host that is down fails")
        };
        assert_eq!(e.code, ErrorCode::Timeout);
        // The causes the fakes do not script yet are answered by a reply value.
        let causes = [
            (ErrorCode::HostKeyUnknown, "Host key not known"),
            (ErrorCode::AuthFailed, "Login refused"),
            (ErrorCode::DockerMissing, "No Docker found"),
            (ErrorCode::Timeout, "No answer"),
        ];
        for (code, title) in causes {
            let err = DeskError::new(code, "x");
            assert_eq!(error_title(&err), title);
            s.send(A::Tested(SSH_TEST.into(), Err(err)));
            assert!(matches!(&s.state.sheet.as_ref().unwrap().ssh.test, TestState::Failed(e) if e.code == code));
        }
        // The terminal button only logs.
        s.send(A::SshTypedChanged("deploy@nas".into()));
        let fx = s.send_no_run(A::OpenTerminalPressed);
        assert_eq!(fx.len(), 1);
        assert_eq!(fx[0].name(), "log terminal command");
        assert_eq!(
            s.state.sheet.as_ref().unwrap().note.as_deref(),
            Some("Demo: a terminal would open here and run: ssh -o StrictHostKeyChecking=ask deploy@nas")
        );
    }

    #[test]
    fn connections_s22_add_ssh() {
        let mut s = loaded("remote");
        s.send(A::AddPressed);
        s.send(A::SshPicked(Some("nas".into())));
        s.send(A::AddConfirmed);
        assert!(s.state.sheet.is_none());
        assert_eq!(s.state.rows.len(), 8);
        assert_eq!(s.state.selected_row().map(name_of), Some("nas"));
        // The sidebar reads the same client.
        let clients = desk_fakes::World::load("remote").unwrap().clients();
        let mut again = TestStore::new(ConnectionsState::default(), reduce, clients);
        again.send(A::Load);
        again.send(A::AddPressed);
        again.send(A::SshPicked(Some("prod-1".into())));
        again.send(A::TestPressed);
        // Add is off for a host that is in the list; if the client is asked anyway it refuses and the sheet stays.
        assert!(!again.state.sheet.as_ref().unwrap().can_add(&again.state));
        again.send(A::Added(Err(DeskError::invalid_input("prod-1 is already in the list"))));
        assert_eq!(
            again.state.sheet.as_ref().unwrap().error.as_ref().unwrap().message,
            "prod-1 is already in the list"
        );
    }

    #[test]
    fn connections_s23_kubeconfig_contexts() {
        let mut s = loaded("remote");
        s.send(A::AddPressed);
        s.send(A::TabChosen(SheetTab::Kubernetes));
        let sheet = s.state.sheet.as_ref().unwrap();
        let Fetch::Ready(cfg) = &sheet.kube.config else { panic!("no kubeconfig") };
        assert_eq!(cfg.contexts.len(), 3);
        assert_eq!(sheet.kube.path, "~/.kube/config");
        // All three are stored already in the remote world: ticking does nothing.
        s.send(A::KubeTicked("kind-dev".into()));
        assert!(s.state.sheet.as_ref().unwrap().kube.ticked.is_empty());
        // In a world with no cluster they tick.
        let mut e = loaded("busy-20");
        e.send(A::AddPressed);
        e.send(A::TabChosen(SheetTab::Kubernetes));
        assert!(matches!(e.state.sheet.as_ref().unwrap().kube.config, Fetch::Ready(_)));
        let mut f = loaded("remote");
        f.state.rows.clear();
        f.send(A::AddPressed);
        f.send(A::TabChosen(SheetTab::Kubernetes));
        f.send(A::KubeTicked("kind-dev".into()));
        assert!(f.state.sheet.as_ref().unwrap().kube.ticked.contains("kind-dev"));
        f.send(A::KubeTicked("kind-dev".into()));
        assert!(f.state.sheet.as_ref().unwrap().kube.ticked.is_empty());
    }

    #[test]
    fn connections_s24_other_path() {
        let mut s = loaded("remote");
        s.send(A::AddPressed);
        s.send(A::TabChosen(SheetTab::Kubernetes));
        s.send(A::KubePathChanged("/tmp/x".into()));
        s.send(A::KubeReadPressed);
        let sheet = s.state.sheet.as_ref().unwrap();
        assert!(matches!(&sheet.kube.config, Fetch::Failed(e) if e.message == "No kubeconfig at /tmp/x"));
        assert!(sheet.kube.ticked.is_empty());
        s.send(A::KubePathChanged("~/.kube/config".into()));
        s.send(A::KubeReadPressed);
        assert!(matches!(s.state.sheet.as_ref().unwrap().kube.config, Fetch::Ready(_)));
    }

    fn empty_remote() -> TestStore<ConnectionsState, ConnectionsAction> {
        // The remote world with nothing stored yet: its ssh hosts, kubeconfig and Docker contexts stay.
        let clients = desk_fakes::World::load("remote").unwrap().clients();
        let listed = futures_lite::future::block_on(clients.connections.list()).unwrap();
        for row in listed {
            let _ = futures_lite::future::block_on(clients.connections.remove(&row.connection.id()));
        }
        let mut s = TestStore::new(ConnectionsState::default(), reduce, clients);
        s.send(A::Load);
        s
    }

    #[test]
    fn connections_s25_kube_test() {
        let mut s = empty_remote();
        s.send(A::AddPressed);
        s.send(A::TabChosen(SheetTab::Kubernetes));
        assert!(!s.state.sheet.as_ref().unwrap().can_test());
        s.send(A::KubeTicked("eks-staging".into()));
        s.send(A::KubeTicked("gke-prod".into()));
        s.send(A::TestPressed);
        let sheet = s.state.sheet.as_ref().unwrap();
        let TestState::Done(ok) = &sheet.kube.tests["eks-staging"] else { panic!("eks should answer") };
        assert_eq!(ok.namespaces, ["default", "kube-system"]);
        let TestState::Failed(e) = &sheet.kube.tests["gke-prod"] else { panic!("gke-prod should fail") };
        assert_eq!(e.message, "The credentials for gke-prod have expired");
        assert_eq!(e.code, ErrorCode::KubeAuthExpired);
    }

    #[test]
    fn connections_s26_add_ticked_contexts() {
        let mut s = empty_remote();
        s.send(A::AddPressed);
        s.send(A::TabChosen(SheetTab::Kubernetes));
        assert!(!s.state.sheet.as_ref().unwrap().can_add(&s.state));
        s.send(A::KubeTicked("eks-staging".into()));
        s.send(A::KubeTicked("kind-dev".into()));
        s.send(A::AddConfirmed);
        assert!(s.state.sheet.is_none());
        let names: Vec<&str> = s.state.rows.iter().map(name_of).collect();
        assert_eq!(names, ["eks-staging", "kind-dev"]);
        assert_eq!(s.state.selected_row().map(name_of), Some("eks-staging"));
    }

    #[test]
    fn connections_s27_import_lists_remote_contexts() {
        let mut s = empty_remote();
        s.send(A::AddPressed);
        s.send(A::TabChosen(SheetTab::Import));
        let Fetch::Ready(list) = &s.state.sheet.as_ref().unwrap().import.contexts else { panic!("no contexts") };
        let names: Vec<&str> = list.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["ci-ssh", "lab-tcp"]);
        let mut b = loaded("busy-20");
        b.send(A::AddPressed);
        b.send(A::TabChosen(SheetTab::Import));
        assert!(matches!(&b.state.sheet.as_ref().unwrap().import.contexts, Fetch::Ready(l) if l.is_empty()));
    }

    #[test]
    fn connections_s28_import_adds() {
        let mut s = empty_remote();
        s.send(A::AddPressed);
        s.send(A::TabChosen(SheetTab::Import));
        s.send(A::ImportTicked("ci-ssh".into()));
        s.send(A::ImportTicked("lab-tcp".into()));
        assert_eq!(s.state.sheet.as_ref().unwrap().add_title(), "Import");
        s.send(A::AddConfirmed);
        let names: Vec<&str> = s.state.rows.iter().map(name_of).collect();
        assert_eq!(names, ["ci-ssh", "lab-tcp"]);
        assert_eq!(kind_word(&s.state.rows[0].connection), "Docker over SSH");
        assert_eq!(kind_word(&s.state.rows[1].connection), "Docker over TCP");
    }

    #[test]
    fn connections_s31_confirmation_names_host() {
        let mut s = loaded("remote");
        s.send(A::RemovePressed(ssh_id("build-box")));
        assert_eq!(s.state.remove_question().unwrap().0, "Remove build-box?");
        s.send(A::RemovePressed(id("kube/gke-prod")));
        assert_eq!(s.state.remove_question().unwrap().0, "Remove gke-prod?");
    }

    #[test]
    fn connections_s32_failed_action_banner() {
        let mut s = loaded("remote");
        s.send(A::Removed(Err(DeskError::unsupported("Removing", "prod-1"))));
        assert_eq!(s.state.banner.as_ref().unwrap().message, "Removing is not available on prod-1");
        assert_eq!(s.state.rows.len(), 7);
        s.send(A::DismissBanner);
        assert!(s.state.banner.is_none());
    }
}
