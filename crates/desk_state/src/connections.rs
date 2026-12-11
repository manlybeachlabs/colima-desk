// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Connections page and the Add connection sheet: state, actions and the composed reducer (`docs/spec-connections.md`, CON-T1).
//!
//! The page lists SSH hosts, TLS hosts and Kubernetes clusters (never Colima machines). The Add sheet (three tabs, each with its own
//! form and Test) and the Edit sheet are `Presents` children; the Remove question is a `Presents<AlertState>`. Effects are closures
//! over `Deps`, cancellable by a typed id. The page tells the shell that the list of connections changed with a delegate action.

pub mod notices;

use crate::app::Page;
use crate::binding::{BindingAction, BindingReducer};
use crate::compose::{
    AlertState, ButtonRole, PresentationAction, Presents, Reduce, Reducer, ReducerExt, Scope,
};
use crate::deps::NavigationRequest;
use crate::fleet::{self, FleetAction, FleetState};
use crate::{case_path, Effect};
use desk_model::{
    Connection, ConnectionStatus, DeskContext, DeskError, DockerEndpoint, ErrorCode, Kubeconfig,
    Reachability, SshDestination, SshHostEntry, TargetId, TargetKind, TestReport, Timestamp,
    DEFAULT_KUBECONFIG,
};
use std::collections::{BTreeMap, BTreeSet};

/// The key of the one Test of the SSH tab (the Kubernetes tab keys its tests by context name).
pub const SSH_TEST: &str = "ssh";

#[derive(Hash, PartialEq, Eq, Debug)]
enum CancelID {
    Load,
    Retest,
    SshTest,
    KubeTest,
}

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

/// The Add connection sheet (`@Presents`): three tabs, each with its form.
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
    /// The connections that are stored already (a copy of the page's list, so the sheet can say "Added").
    pub existing: Vec<Connection>,
}

/// The Edit connection sheet (`@Presents`).
#[derive(Clone, Debug, PartialEq)]
pub struct EditSheet {
    pub id: TargetId,
    pub name: String,
    /// Tags separated by commas.
    pub tags: String,
}

/// What the Remove alert's button sends.
#[derive(Clone, Debug, PartialEq)]
pub enum RemoveAlert {
    Confirm(TargetId),
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct ConnectionsState {
    pub load: Load,
    /// Every stored connection (Colima machines left out), as the client listed them.
    pub rows: Vec<ConnectionStatus>,
    pub selected: Option<TargetId>,
    pub filter: String,
    pub tag: Option<String>,
    pub remove: Presents<AlertState<RemoveAlert>>,
    pub edit: Presents<EditSheet>,
    pub sheet: Presents<AddSheet>,
    /// A failed Remove, Edit or Favourite.
    pub banner: Option<DeskError>,
    /// A Test of a stored connection is running.
    pub testing: Option<TargetId>,
    /// The answer of the last Test of a stored connection.
    pub last_test: Option<(TargetId, TestState)>,
    /// Selecting several connections, the Run sheet and the watch on favourites: a child feature (`desk_state::fleet`).
    pub fleet: FleetState,
}

/// What the page asks of the shell above it (`ConnectionsFeature.Delegate`).
#[derive(Clone, Debug, PartialEq)]
pub enum Delegate {
    /// A connection was added, removed or changed: the sidebar list and the target chip read the client again.
    ConnectionsChanged,
}

/// Actions of the Edit sheet.
#[derive(Clone, Debug, PartialEq)]
pub enum EditAction {
    Binding(BindingAction<EditSheet>),
    SaveTapped,
}

/// Actions of the Add sheet.
#[derive(Clone, Debug, PartialEq)]
pub enum SheetAction {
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
    /// The sheet is done: the page closes it.
    Delegate(SheetDelegate),
    /// Nothing to do (an effect that only logs).
    Logged,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SheetDelegate {
    Added(Vec<TargetId>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum ConnectionsAction {
    OnAppear,
    OnDisappear,
    /// Read the list again (Refresh, Try Again).
    Load,
    Loaded(Result<Vec<ConnectionStatus>, DeskError>),
    Select(TargetId),
    /// The arrow keys: -1 up, 1 down, through the visible rows.
    MoveSelection(i32),
    FilterChanged(String),
    TagChosen(Option<String>),
    ClearFilter,
    ToggleFavourite(TargetId),
    /// The result of an update (favourite, edit); reads the list again.
    Updated(Result<(), DeskError>),
    DismissBanner,
    // Test a stored connection (the detail's Test button).
    RetestPressed(TargetId),
    Retested(TargetId, Result<TestReport, DeskError>),
    /// The detail's Use: make this connection the target the pages show, and open the page it starts on (Containers, or Pods for a
    /// cluster), as a press on its sidebar row does.
    UsePressed(TargetId),
    // Remove
    RemovePressed(TargetId),
    Remove(PresentationAction<RemoveAlert>),
    Removed(Result<(), DeskError>),
    // Edit
    EditPressed(TargetId),
    Edit(PresentationAction<EditAction>),
    // Add
    AddPressed,
    Sheet(PresentationAction<SheetAction>),
    /// An action of the fleet child (selection, Run on N connections, the watch).
    Fleet(FleetAction),
    Delegate(Delegate),
}

impl ConnectionsAction {
    /// An action of the Add sheet, as the page sees it.
    pub fn sheet(action: SheetAction) -> Self {
        ConnectionsAction::Sheet(PresentationAction::Presented(action))
    }
    pub fn edit(action: EditAction) -> Self {
        ConnectionsAction::Edit(PresentationAction::Presented(action))
    }
    pub fn dismiss_sheet() -> Self {
        ConnectionsAction::Sheet(PresentationAction::Dismiss)
    }
    pub fn dismiss_edit() -> Self {
        ConnectionsAction::Edit(PresentationAction::Dismiss)
    }
    pub fn confirm_remove(id: TargetId) -> Self {
        ConnectionsAction::Remove(PresentationAction::Presented(RemoveAlert::Confirm(id)))
    }
    pub fn dismiss_remove() -> Self {
        ConnectionsAction::Remove(PresentationAction::Dismiss)
    }
}

type Fx = Effect<ConnectionsAction>;
type SFx = Effect<SheetAction>;

fn load_effect() -> Fx {
    Effect::run_with("list connections", |deps, send| async move {
        let result = deps.clients.connections.list().await.map(remote_only);
        send.send(ConnectionsAction::Loaded(result));
    })
    .cancellable(CancelID::Load, true)
}

/// The Connections page shows SSH hosts, TLS hosts and clusters, not the Colima machines.
fn remote_only(all: Vec<ConnectionStatus>) -> Vec<ConnectionStatus> {
    all.into_iter()
        .filter(|s| !matches!(s.connection.kind, TargetKind::Colima { .. }))
        .collect()
}

fn update_effect(connection: Connection) -> Fx {
    Effect::run_with("update connection", |deps, send| async move {
        let result = deps.clients.connections.update(connection).await;
        send.send(ConnectionsAction::Updated(result));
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

fn has_in(existing: &[Connection], c: &Connection) -> bool {
    if existing.iter().any(|e| e.id() == c.id()) {
        return true;
    }
    let TargetKind::Docker {
        endpoint: DockerEndpoint::Ssh {
            destination: new, ..
        },
    } = &c.kind
    else {
        return false;
    };
    existing.iter().any(|e| match &e.kind {
        TargetKind::Docker {
            endpoint: DockerEndpoint::Ssh {
                destination: old, ..
            },
        } => {
            old.host == new.host
                && old.port == new.port
                && (new.user.is_none() || old.user == new.user)
        }
        _ => false,
    })
}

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

    fn connections(&self) -> Vec<Connection> {
        self.rows.iter().map(|r| r.connection.clone()).collect()
    }

    /// After the list or a filter changed: the selection stays while it is visible, else it moves to the first visible row.
    fn keep_selection_valid(&mut self) {
        let visible: Vec<TargetId> = self.visible().iter().map(|r| r.connection.id()).collect();
        let keep = self.selected.as_ref().is_some_and(|s| visible.contains(s));
        if !keep {
            self.selected = visible.into_iter().next();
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
                None => return Err("Type an address like user@host or user@host:port".to_string()),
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
    pub fn new(existing: Vec<Connection>) -> Self {
        Self {
            existing,
            ..Self::default()
        }
    }

    /// Whether this connection is in the list already: the same id, or the same ssh host (a host picked by its alias has no user,
    /// the stored one may).
    pub fn has_connection(&self, c: &Connection) -> bool {
        has_in(&self.existing, c)
    }

    pub fn has_id(&self, id: &TargetId) -> bool {
        self.existing.iter().any(|e| &e.id() == id)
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
                DockerEndpoint::parse(&c.endpoint).map(|endpoint| {
                    Connection::new(c.name.clone(), TargetKind::Docker { endpoint })
                })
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
    pub fn can_add(&self) -> bool {
        !self.adding && {
            let list = self.to_add();
            !list.is_empty() && list.iter().all(|c| !self.has_connection(c))
        }
    }

    /// Whether Test is on (the SSH tab with something to test, the Kubernetes tab with a tick).
    pub fn can_test(&self) -> bool {
        match self.tab {
            SheetTab::Ssh => {
                self.ssh.test != TestState::Testing && matches!(self.ssh.connection(), Ok(Some(_)))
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

// ---- the reducers --------------------------------------------------------------------------------------------------------------

/// The page's reducer, with the Remove alert, the Edit sheet and the Add sheet presented from it.
pub fn reducer() -> impl Reducer<State = ConnectionsState, Action = ConnectionsAction> {
    // The child first (it sees its own actions), then the page's own reducer (it sees the same action and listens for its delegate).
    Scope::new(
        |s: &mut ConnectionsState| &mut s.fleet,
        case_path!(ConnectionsAction::Fleet),
        fleet::reducer(),
    )
    .then(Reduce::new(logic))
    .presents_alert(|s| &mut s.remove, case_path!(ConnectionsAction::Remove))
    .presents(
        |s| &mut s.edit,
        case_path!(ConnectionsAction::Edit),
        BindingReducer::new(|a: &EditAction| match a {
            EditAction::Binding(b) => Some(b),
            _ => None,
        }),
    )
    .presents(
        |s| &mut s.sheet,
        case_path!(ConnectionsAction::Sheet),
        Reduce::new(sheet_logic),
    )
}

fn logic(state: &mut ConnectionsState, action: ConnectionsAction) -> Fx {
    use ConnectionsAction as A;
    match action {
        A::OnAppear | A::Load => {
            if state.rows.is_empty() {
                state.load = Load::Loading;
            }
            load_effect()
        }
        A::OnDisappear => Effect::merge([
            Effect::cancel(CancelID::Load),
            Effect::cancel(CancelID::Retest),
        ]),
        A::Loaded(Ok(rows)) => {
            state.rows = rows.clone();
            state.load = Load::Loaded;
            let existing = state.connections();
            if let Some(sheet) = state.sheet.as_mut() {
                sheet.existing = existing;
            }
            state.keep_selection_valid();
            // The fleet child reads the same rows (names, tags, favourites for the selection and the sheets).
            if state.fleet.rows != rows {
                return Effect::send(A::Fleet(FleetAction::RowsRefreshed(rows)));
            }
            Effect::none()
        }
        // A run ended: versions and counts may have changed, so the list is read again.
        A::Fleet(FleetAction::Delegate(fleet::Delegate::RunFinished)) => Effect::send(A::Load),
        A::Fleet(_) => Effect::none(),
        A::Loaded(Err(e)) => {
            state.load = Load::Failed(e);
            Effect::none()
        }
        A::Select(id) => {
            state.selected = Some(id);
            state.last_test = None;
            Effect::none()
        }
        A::MoveSelection(delta) => {
            let ids: Vec<TargetId> = state.visible().iter().map(|r| r.connection.id()).collect();
            if ids.is_empty() {
                return Effect::none();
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
            Effect::none()
        }
        A::FilterChanged(text) => {
            state.filter = text;
            state.keep_selection_valid();
            Effect::none()
        }
        A::TagChosen(tag) => {
            state.tag = tag;
            state.keep_selection_valid();
            Effect::none()
        }
        A::ClearFilter => {
            state.filter.clear();
            state.tag = None;
            state.keep_selection_valid();
            Effect::none()
        }
        A::ToggleFavourite(id) => {
            let Some(row) = state.rows.iter_mut().find(|r| r.connection.id() == id) else {
                return Effect::none();
            };
            // The star changes at once; a refusal puts it back when the list is read again.
            row.connection.favourite = !row.connection.favourite;
            update_effect(row.connection.clone())
        }
        A::Updated(Ok(())) => Effect::merge([
            load_effect(),
            Effect::send(A::Delegate(Delegate::ConnectionsChanged)),
        ]),
        A::Updated(Err(e)) => {
            state.banner = Some(e);
            load_effect()
        }
        A::DismissBanner => {
            state.banner = None;
            Effect::none()
        }
        A::RetestPressed(id) => {
            let Some(row) = state.rows.iter().find(|r| r.connection.id() == id) else {
                return Effect::none();
            };
            let connection = row.connection.clone();
            state.testing = Some(id);
            Effect::run_with("retest connection", |deps, send| async move {
                let id = connection.id();
                let result = deps.clients.connections.test(&connection).await;
                send.send(A::Retested(id, result));
            })
            .cancellable(CancelID::Retest, true)
        }
        A::Retested(id, result) => {
            state.testing = None;
            state.last_test = Some((id, test_state_of(result)));
            load_effect()
        }
        A::RemovePressed(id) => {
            let Some(row) = state.rows.iter().find(|r| r.connection.id() == id) else {
                return Effect::none();
            };
            let name = row.connection.name.clone();
            let mut message =
                "Colima Desk forgets this connection. The host and its containers are not touched."
                    .to_string();
            if row.connection.is_prod() {
                message.push_str(" It is tagged prod.");
            }
            state.remove.present(
                AlertState::new(format!("Remove {name}?"))
                    .message(message)
                    .button(
                        "Remove",
                        ButtonRole::Destructive,
                        Some(RemoveAlert::Confirm(id)),
                    )
                    .button("Cancel", ButtonRole::Cancel, None),
            );
            Effect::none()
        }
        // The alert closes after this (`presents_alert`).
        A::Remove(PresentationAction::Presented(RemoveAlert::Confirm(id))) => {
            Effect::run_with("remove connection", |deps, send| async move {
                let result = deps.clients.connections.remove(&id).await;
                send.send(A::Removed(result));
            })
        }
        A::Remove(PresentationAction::Dismiss) => Effect::none(),
        A::Removed(result) => {
            let ok = result.is_ok();
            if let Err(e) = result {
                state.banner = Some(e);
            }
            // The list answers with the row gone; the selection moves on then.
            let mut fx = vec![load_effect()];
            if ok {
                fx.push(Effect::send(A::Delegate(Delegate::ConnectionsChanged)));
            }
            Effect::merge(fx)
        }
        A::EditPressed(id) => {
            if let Some(row) = state.rows.iter().find(|r| r.connection.id() == id) {
                state.edit.present(EditSheet {
                    id,
                    name: row.connection.name.clone(),
                    tags: row.connection.tags.join(", "),
                });
            }
            Effect::none()
        }
        A::Edit(PresentationAction::Presented(EditAction::SaveTapped)) => {
            let Some(edit) = state.edit.as_ref().cloned() else {
                return Effect::none();
            };
            let name = edit.name.trim();
            if name.is_empty() {
                return Effect::none();
            }
            let Some(row) = state.rows.iter().find(|r| r.connection.id() == edit.id) else {
                state.edit.dismiss();
                return Effect::none();
            };
            let mut c = row.connection.clone();
            c.name = name.to_string();
            c.tags = parse_tags(&edit.tags);
            state.edit.dismiss();
            update_effect(c)
        }
        A::Edit(_) => Effect::none(),
        A::UsePressed(id) => {
            let kube = state
                .rows
                .iter()
                .find(|r| r.connection.id() == id)
                .is_some_and(|r| matches!(r.connection.kind, TargetKind::Kube { .. }));
            let page = if kube {
                Page::Kubernetes
            } else {
                Page::Containers
            };
            Effect::fire_and_forget("use connection", move |deps| async move {
                deps.navigator
                    .open(NavigationRequest::page(page).with_target(id));
            })
        }
        A::AddPressed => {
            let sheet = AddSheet::new(state.connections());
            state.sheet.present(sheet);
            Effect::run_with("read ssh config", |deps, send| async move {
                let result = deps.clients.connections.ssh_hosts().await;
                send.send(A::sheet(SheetAction::SshHostsLoaded(result)));
            })
        }
        // The sheet says it is done: close it, show the new connection.
        A::Sheet(PresentationAction::Presented(SheetAction::Delegate(SheetDelegate::Added(
            ids,
        )))) => {
            state.sheet.dismiss();
            state.filter.clear();
            state.tag = None;
            if let Some(first) = ids.into_iter().next() {
                state.selected = Some(first);
            }
            Effect::merge([
                load_effect(),
                Effect::send(A::Delegate(Delegate::ConnectionsChanged)),
            ])
        }
        // Some of several may have been stored before a refusal.
        A::Sheet(PresentationAction::Presented(SheetAction::Added(Err(_)))) => load_effect(),
        A::Sheet(_) => Effect::none(),
        A::Delegate(_) => Effect::none(),
    }
}

fn kubeconfig_effect(path: String) -> SFx {
    Effect::run_with("read kubeconfig", move |deps, send| async move {
        let p = path.trim().to_string();
        let arg = (p != DEFAULT_KUBECONFIG && !p.is_empty()).then_some(p.as_str());
        let result = deps.clients.connections.kubeconfig(arg).await;
        send.send(SheetAction::KubeconfigLoaded(result));
    })
}

fn import_effect() -> SFx {
    Effect::run_with("read docker contexts", |deps, send| async move {
        let result = deps.clients.connections.importable_docker_contexts().await;
        send.send(SheetAction::ImportLoaded(result));
    })
}

fn sheet_logic(sheet: &mut AddSheet, action: SheetAction) -> SFx {
    use SheetAction as A;
    match action {
        A::TabChosen(tab) => {
            sheet.tab = tab;
            sheet.error = None;
            match (tab, &sheet.kube.config, &sheet.import.contexts) {
                (SheetTab::Kubernetes, Fetch::Loading, _) => {
                    kubeconfig_effect(sheet.kube.path.clone())
                }
                (SheetTab::Import, _, Fetch::Loading) => import_effect(),
                _ => Effect::none(),
            }
        }
        A::SshHostsLoaded(result) => {
            sheet.ssh.hosts = match result {
                Ok(h) => Fetch::Ready(h),
                Err(e) => Fetch::Failed(e),
            };
            Effect::none()
        }
        A::SshPicked(alias) => {
            sheet.ssh.picked = alias;
            sheet.reset_ssh_test();
            Effect::cancel(CancelID::SshTest)
        }
        A::SshTypedChanged(text) => {
            // Typing lets go of a picked host.
            if sheet.ssh.typed == text {
                return Effect::none();
            }
            sheet.ssh.typed = text;
            sheet.ssh.picked = None;
            sheet.reset_ssh_test();
            Effect::cancel(CancelID::SshTest)
        }
        A::SshSocketChanged(text) => {
            if sheet.ssh.socket == text {
                return Effect::none();
            }
            sheet.ssh.socket = text;
            sheet.reset_ssh_test();
            Effect::cancel(CancelID::SshTest)
        }
        A::KubePathChanged(text) => {
            sheet.kube.path = text;
            Effect::none()
        }
        A::KubeReadPressed => {
            sheet.kube.config = Fetch::Loading;
            sheet.kube.ticked.clear();
            sheet.kube.tests.clear();
            kubeconfig_effect(sheet.kube.path.clone())
        }
        A::KubeconfigLoaded(result) => {
            sheet.kube.config = match result {
                Ok(c) => Fetch::Ready(c),
                Err(e) => Fetch::Failed(e),
            };
            Effect::none()
        }
        A::KubeTicked(name) => {
            let Fetch::Ready(config) = &sheet.kube.config else {
                return Effect::none();
            };
            // A context that is stored already cannot be ticked.
            if sheet.has_id(&TargetId::kube(&config.path, &name)) {
                return Effect::none();
            }
            if !sheet.kube.ticked.remove(&name) {
                sheet.kube.ticked.insert(name.clone());
            }
            sheet.kube.tests.remove(&name);
            sheet.error = None;
            Effect::none()
        }
        A::ImportLoaded(result) => {
            sheet.import.contexts = match result {
                Ok(c) => Fetch::Ready(c),
                Err(e) => Fetch::Failed(e),
            };
            Effect::none()
        }
        A::ImportTicked(name) => {
            if !sheet.import.ticked.remove(&name) {
                sheet.import.ticked.insert(name);
            }
            sheet.error = None;
            Effect::none()
        }
        A::TestPressed => {
            if !sheet.can_test() {
                return Effect::none();
            }
            sheet.note = None;
            match sheet.tab {
                SheetTab::Ssh => {
                    let Ok(Some(connection)) = sheet.ssh.connection() else {
                        return Effect::none();
                    };
                    sheet.ssh.test = TestState::Testing;
                    Effect::run_with("test connection", |deps, send| async move {
                        let result = deps.clients.connections.test(&connection).await;
                        send.send(A::Tested(SSH_TEST.to_string(), result));
                    })
                    .cancellable(CancelID::SshTest, true)
                }
                SheetTab::Kubernetes => {
                    let list = sheet.kube_connections();
                    for c in &list {
                        sheet.kube.tests.insert(c.name.clone(), TestState::Testing);
                    }
                    Effect::run_with("test contexts", |deps, send| async move {
                        for c in list {
                            let result = deps.clients.connections.test(&c).await;
                            send.send(A::Tested(c.name.clone(), result));
                        }
                    })
                    .cancellable(CancelID::KubeTest, true)
                }
                SheetTab::Import => Effect::none(),
            }
        }
        A::Tested(key, result) => {
            let t = test_state_of(result);
            if key == SSH_TEST {
                sheet.ssh.test = t;
            } else if sheet.kube.ticked.contains(&key) {
                sheet.kube.tests.insert(key, t);
            }
            Effect::none()
        }
        A::OpenTerminalPressed => {
            let Ok(Some(c)) = sheet.ssh.connection() else {
                return Effect::none();
            };
            let command = accept_key_command(&c);
            sheet.note = Some(format!(
                "Demo: a terminal would open here and run: {command}"
            ));
            Effect::fire_and_forget("log terminal command", move |_deps| async move {
                eprintln!("colima-desk demo: would open a terminal and run `{command}`");
            })
        }
        A::Logged => Effect::none(),
        A::AddConfirmed => {
            let list = sheet.to_add();
            if list.is_empty() || sheet.adding {
                return Effect::none();
            }
            sheet.adding = true;
            sheet.error = None;
            Effect::run_with("add connections", |deps, send| async move {
                let mut ids = vec![];
                for connection in list {
                    match deps.clients.connections.add(connection).await {
                        Ok(id) => ids.push(id),
                        Err(e) => {
                            send.send(A::Added(Err(e)));
                            return;
                        }
                    }
                }
                send.send(A::Added(Ok(ids)));
            })
        }
        A::Added(Ok(ids)) => Effect::send(A::Delegate(SheetDelegate::Added(ids))),
        A::Added(Err(e)) => {
            sheet.adding = false;
            sheet.error = Some(e);
            Effect::none()
        }
        A::Delegate(_) => Effect::none(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::binding;
    use crate::deps::Deps;
    use crate::testing::{Exhaustivity, TcaStore};
    use desk_model::DeskClients;
    use futures_lite::future::block_on;
    use std::time::Duration;
    use ConnectionsAction as A;
    use SheetAction as SA;

    type Store = TcaStore<ConnectionsState, ConnectionsAction>;

    fn world(name: &str) -> DeskClients {
        desk_fakes::World::load(name)
            .unwrap()
            .with_delay(Duration::ZERO)
            .clients()
    }

    fn make_with(clients: DeskClients) -> Store {
        TcaStore::with_reducer(
            ConnectionsState::default(),
            reducer(),
            Deps::test().with_clients(clients),
        )
    }

    fn make(name: &str) -> Store {
        make_with(world(name))
    }

    fn rows_now(clients: &DeskClients) -> Vec<ConnectionStatus> {
        remote_only(block_on(clients.connections.list()).unwrap())
    }

    fn first_visible(rows: &[ConnectionStatus]) -> Option<TargetId> {
        let st = ConnectionsState {
            rows: rows.to_vec(),
            ..Default::default()
        };
        st.visible().first().map(|r| r.connection.id())
    }

    /// Swift `load(store)`: `store.send(.onAppear)`, `store.receive(\.loaded)`; exhaustive.
    fn load_exhaustive(s: &mut Store, clients: &DeskClients) -> Vec<ConnectionStatus> {
        let rows = rows_now(clients);
        let (r, sel) = (rows.clone(), first_visible(&rows));
        s.send(A::OnAppear, |_| {});
        s.receive(A::Loaded(Ok(rows.clone())), move |st| {
            st.rows = r;
            st.load = Load::Loaded;
            st.selected = sel;
        });
        // The page hands the same rows to its fleet child.
        let r = rows.clone();
        s.receive(
            A::Fleet(FleetAction::RowsRefreshed(rows.clone())),
            move |st| st.fleet.rows = r,
        );
        rows
    }

    /// A page-flow store: not exhaustive (`makeListStore` in Swift), actions go through and the effects they start are let to finish.
    fn flow(name: &str) -> Store {
        let mut s = make(name);
        s.exhaustivity(Exhaustivity::Off);
        go(&mut s, A::OnAppear);
        s
    }

    fn flush(s: &mut Store) {
        for _ in 0..4 {
            s.finish();
            s.skip_received();
        }
    }

    fn go(s: &mut Store, a: A) {
        s.send(a, |_| {});
        flush(s);
    }

    fn sh(s: &mut Store, a: SheetAction) {
        go(s, A::sheet(a));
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

    fn names(s: &Store) -> Vec<String> {
        s.state()
            .rows
            .iter()
            .map(|r| name_of(r).to_string())
            .collect()
    }

    fn sheet(s: &Store) -> &AddSheet {
        s.state().sheet.as_ref().expect("the sheet is open")
    }

    /// The remote world with nothing stored yet: its ssh hosts, kubeconfig and Docker contexts stay.
    fn empty_remote() -> Store {
        let clients = world("remote");
        for row in rows_now(&clients) {
            block_on(clients.connections.remove(&row.connection.id())).unwrap();
        }
        let mut s = make_with(clients);
        s.exhaustivity(Exhaustivity::Off);
        go(&mut s, A::OnAppear);
        s
    }

    #[test]
    fn connections_s01_loading_until_the_list_answers() {
        let clients = world("remote");
        let mut s = make_with(clients.clone());
        assert_eq!(s.state().load, Load::Loading);
        let rows = load_exhaustive(&mut s, &clients);
        assert_eq!(s.state().load, Load::Loaded);
        assert_eq!(rows.len(), 7);
        s.finish();
    }

    #[test]
    fn connections_s02_rows_show_facts_and_skip_colima() {
        let s = flow("remote");
        assert_eq!(
            names(&s),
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
        let prod = &s.state().rows[0];
        assert_eq!(
            prod.reachability,
            Reachability::Reachable { latency_ms: 38 }
        );
        assert_eq!(prod.engine_version.as_deref(), Some("29.1.0"));
        assert_eq!(prod.containers, Some(14));
        let eks = &s.state().rows[4];
        assert_eq!(eks.kube_version.as_deref(), Some("v1.31.4-eks-aeac579"));
        assert_eq!(kind_word(&eks.connection), "Kubernetes");
        assert_eq!(kind_word(&s.state().rows[3].connection), "Docker over TLS");
        assert_eq!(s.state().subtitle(), "7 connections · 2 unreachable");
        // The Colima machines of busy-20 are not rows.
        assert!(flow("busy-20").state().rows.is_empty());
    }

    #[test]
    fn connections_s03_unreachable_row_says_why() {
        let s = flow("remote");
        let row = s
            .state()
            .rows
            .iter()
            .find(|r| name_of(r) == "staging-2")
            .unwrap();
        let Reachability::Unreachable { error, .. } = &row.reachability else {
            panic!("staging-2 should be unreachable")
        };
        assert_eq!(error.message, "Connection timed out after 10 s");
        assert!(error.recovery.as_deref().unwrap().contains("press Test"));
        let now = s.state().reference_time().unwrap();
        assert_eq!(ago(now, row.last_seen.unwrap()), "2 h ago");
    }

    #[test]
    fn connections_s04_groups_by_tag() {
        let s = flow("remote");
        let sections = s.state().sections();
        let titles: Vec<&str> = sections.iter().map(|(t, _)| t.as_str()).collect();
        assert_eq!(titles, ["prod", "ci", "lab", "staging", NO_TAG]);
        assert_eq!(
            sections[0].1.iter().map(|r| name_of(r)).collect::<Vec<_>>(),
            ["prod-1", "gke-prod"]
        );
        assert_eq!(s.state().tags(), ["prod", "ci", "lab", "staging"]);
    }

    #[test]
    fn connections_s05_filter_by_text() {
        let mut s = flow("remote");
        go(&mut s, A::FilterChanged("STAG".into()));
        let names: Vec<&str> = s.state().visible().into_iter().map(name_of).collect();
        assert_eq!(names, ["staging-2", "eks-staging"]);
        assert!(names.contains(&s.state().selected_row().map(name_of).unwrap()));
        go(&mut s, A::FilterChanged("zzz".into()));
        assert!(s.state().visible().is_empty());
        go(&mut s, A::ClearFilter);
        assert_eq!(s.state().visible().len(), 7);
    }

    #[test]
    fn connections_s06_filter_by_tag() {
        let mut s = flow("remote");
        go(&mut s, A::TagChosen(Some("prod".into())));
        assert_eq!(s.state().visible().len(), 2);
        go(&mut s, A::TagChosen(None));
        assert_eq!(s.state().visible().len(), 7);
    }

    #[test]
    fn connections_s07_favourite_is_stored() {
        let mut s = flow("remote");
        let b = ssh_id("build-box");
        go(&mut s, A::ToggleFavourite(b.clone()));
        let row = s
            .state()
            .rows
            .iter()
            .find(|r| r.connection.id() == b)
            .unwrap();
        assert!(row.connection.favourite);
        let sections = s.state().sections();
        assert_eq!(
            name_of(sections.iter().find(|(t, _)| t == "ci").unwrap().1[0]),
            "build-box"
        );
        go(&mut s, A::ToggleFavourite(b.clone()));
        assert!(
            !s.state()
                .rows
                .iter()
                .find(|r| r.connection.id() == b)
                .unwrap()
                .connection
                .favourite
        );
    }

    #[test]
    fn connections_s08_select_shows_detail() {
        let mut s = flow("remote");
        assert_eq!(s.state().selected_row().map(name_of), Some("prod-1"));
        go(&mut s, A::Select(ssh_id("build-box")));
        assert_eq!(s.state().selected_row().map(name_of), Some("build-box"));
        go(&mut s, A::MoveSelection(1));
        assert_eq!(s.state().selected_row().map(name_of), Some("lab-tls"));
        go(&mut s, A::MoveSelection(-5));
        assert_eq!(s.state().selected_row().map(name_of), Some("prod-1"));
    }

    #[test]
    fn connections_s09_retest_unreachable() {
        let mut s = flow("remote");
        let staging = ssh_id("staging-2");
        go(&mut s, A::RetestPressed(staging.clone()));
        let (got, t) = s.state().last_test.clone().unwrap();
        assert_eq!(got, staging);
        assert!(matches!(t, TestState::Failed(e) if e.code == ErrorCode::Timeout));
        assert_eq!(s.state().testing, None);
    }

    #[test]
    fn connections_s10_edit_name_and_tags() {
        let clients = world("remote");
        let mut s = make_with(clients.clone());
        load_exhaustive(&mut s, &clients);
        let b = ssh_id("build-box");
        let sheet0 = EditSheet {
            id: b.clone(),
            name: "build-box".into(),
            tags: "ci".into(),
        };
        let expected = sheet0.clone();
        s.send(A::EditPressed(b.clone()), move |st| {
            st.edit = Presents::some(expected)
        });
        s.send(
            A::edit(EditAction::Binding(binding!(
                EditSheet,
                name,
                "builder".to_string()
            ))),
            |st| st.edit.as_mut().unwrap().name = "builder".into(),
        );
        s.send(
            A::edit(EditAction::Binding(binding!(
                EditSheet,
                tags,
                "ci, Fast , ci".to_string()
            ))),
            |st| st.edit.as_mut().unwrap().tags = "ci, Fast , ci".into(),
        );
        s.send(A::edit(EditAction::SaveTapped), |st| {
            st.edit = Presents::none()
        });
        s.skip_received();
        s.finish();
        let row = s
            .state()
            .rows
            .iter()
            .find(|r| r.connection.id() == b)
            .unwrap();
        assert_eq!(row.connection.name, "builder");
        assert_eq!(row.connection.tags, ["ci", "fast"]);
        // An empty name keeps the sheet open.
        s.exhaustivity(Exhaustivity::Off);
        go(&mut s, A::EditPressed(b));
        go(
            &mut s,
            A::edit(EditAction::Binding(binding!(
                EditSheet,
                name,
                "  ".to_string()
            ))),
        );
        go(&mut s, A::edit(EditAction::SaveTapped));
        assert!(s.state().edit.is_presented());
    }

    #[test]
    fn connections_s11_remove_asks_naming_the_host() {
        let clients = world("remote");
        let mut s = make_with(clients.clone());
        load_exhaustive(&mut s, &clients);
        let alert = AlertState::new("Remove prod-1?")
            .message("Colima Desk forgets this connection. The host and its containers are not touched. It is tagged prod.")
            .button("Remove", ButtonRole::Destructive, Some(RemoveAlert::Confirm(ssh_id("prod-1"))))
            .button("Cancel", ButtonRole::Cancel, None);
        s.send(A::RemovePressed(ssh_id("prod-1")), |st| {
            st.remove = Presents::some(alert)
        });
        s.send(A::dismiss_remove(), |st| st.remove = Presents::none());
        s.send(A::RemovePressed(ssh_id("build-box")), |st| {
            st.remove = Presents::some(
                AlertState::new("Remove build-box?")
                    .message("Colima Desk forgets this connection. The host and its containers are not touched.")
                    .button("Remove", ButtonRole::Destructive, Some(RemoveAlert::Confirm(ssh_id("build-box"))))
                    .button("Cancel", ButtonRole::Cancel, None),
            )
        });
        s.send(A::dismiss_remove(), |st| st.remove = Presents::none());
        s.finish();
    }

    #[test]
    fn connections_s12_remove_confirm_and_cancel() {
        let clients = world("remote");
        let mut s = make_with(clients.clone());
        load_exhaustive(&mut s, &clients);
        let prod = ssh_id("prod-1");
        let alert = |p: &TargetId| {
            AlertState::new("Remove prod-1?")
                .message("Colima Desk forgets this connection. The host and its containers are not touched. It is tagged prod.")
                .button("Remove", ButtonRole::Destructive, Some(RemoveAlert::Confirm(p.clone())))
                .button("Cancel", ButtonRole::Cancel, None)
        };
        // Cancel: nothing is asked of the client.
        s.send(A::RemovePressed(prod.clone()), |st| {
            st.remove = Presents::some(alert(&prod))
        });
        s.send(A::dismiss_remove(), |st| st.remove = Presents::none());
        assert_eq!(s.state().rows.len(), 7);
        // Confirm: the client removes it, the list is read again, the shell is told.
        s.send(A::RemovePressed(prod.clone()), |st| {
            st.remove = Presents::some(alert(&prod))
        });
        s.send(A::confirm_remove(prod.clone()), |st| {
            st.remove = Presents::none()
        });
        s.receive(A::Removed(Ok(())), |_| {});
        s.skip_received();
        s.finish();
        assert_eq!(s.state().rows.len(), 6);
        assert_ne!(s.state().selected_row().map(name_of), Some("prod-1"));
        assert!(s.state().selected_row().is_some());
    }

    #[test]
    fn connections_s13_empty_page() {
        let s = flow("busy-20");
        assert_eq!(s.state().load, Load::Loaded);
        assert!(s.state().rows.is_empty());
        assert_eq!(s.state().selected, None);
        assert_eq!(s.state().subtitle(), "0 connections");
    }

    #[test]
    fn connections_s14_error_and_retry() {
        let clients = world("error");
        let mut s = make_with(clients.clone());
        let error = block_on(clients.connections.list()).unwrap_err();
        s.send(A::OnAppear, |_| {});
        s.receive(A::Loaded(Err(error.clone())), |st| {
            st.load = Load::Failed(error.clone())
        });
        // Try Again asks again.
        s.send(A::Load, |st| st.load = Load::Loading);
        s.receive(A::Loaded(Err(error.clone())), |st| {
            st.load = Load::Failed(error.clone())
        });
        s.finish();
    }

    #[test]
    fn connections_s15_refresh_keeps_selection() {
        let mut s = flow("remote");
        go(&mut s, A::Select(id("docker/tcp://lab-tls.local:2376")));
        go(&mut s, A::Load);
        assert_eq!(s.state().load, Load::Loaded);
        assert_eq!(s.state().selected_row().map(name_of), Some("lab-tls"));
    }

    #[test]
    fn connections_s16_add_opens_the_sheet() {
        let mut s = flow("remote");
        go(&mut s, A::AddPressed);
        assert_eq!(sheet(&s).tab, SheetTab::Ssh);
        assert_eq!(
            SheetTab::ALL.map(SheetTab::title),
            ["SSH", "Kubernetes", "Import"]
        );
        assert!(!sheet(&s).can_add());
        go(&mut s, A::dismiss_sheet());
        assert!(!s.state().sheet.is_presented());
    }

    #[test]
    fn connections_s17_ssh_hosts_listed() {
        let mut s = flow("remote");
        go(&mut s, A::AddPressed);
        let Fetch::Ready(hosts) = &sheet(&s).ssh.hosts else {
            panic!("hosts not read")
        };
        assert_eq!(hosts.len(), 5);
        sh(&mut s, SA::SshPicked(Some("nas".into())));
        assert!(sheet(&s).can_test());
        assert!(sheet(&s).can_add());
        // An alias already stored cannot be added.
        sh(&mut s, SA::SshPicked(Some("prod-1".into())));
        assert!(sheet(&s).can_test());
        assert!(!sheet(&s).can_add());
    }

    #[test]
    fn connections_s18_typed_address() {
        let mut s = flow("remote");
        go(&mut s, A::AddPressed);
        sh(&mut s, SA::SshPicked(Some("nas".into())));
        sh(
            &mut s,
            SA::SshTypedChanged("deploy@203.0.113.7:2222".into()),
        );
        assert_eq!(sheet(&s).ssh.picked, None);
        let c = sheet(&s).ssh.connection().unwrap().unwrap();
        assert_eq!(c.name, "203.0.113.7");
        assert_eq!(address_of(&c), "deploy@203.0.113.7:2222");
        sh(&mut s, SA::SshTypedChanged("bad host".into()));
        assert_eq!(
            sheet(&s).typed_problem().as_deref(),
            Some("Type an address like user@host or user@host:port")
        );
        assert!(!sheet(&s).can_test() && !sheet(&s).can_add());
        sh(&mut s, SA::SshTypedChanged("@host".into()));
        assert!(sheet(&s).typed_problem().is_some());
        sh(&mut s, SA::SshTypedChanged("host:port".into()));
        assert!(sheet(&s).typed_problem().is_some());
    }

    #[test]
    fn connections_s19_socket_is_stored() {
        let mut s = flow("remote");
        go(&mut s, A::AddPressed);
        sh(&mut s, SA::SshPicked(Some("nas".into())));
        sh(
            &mut s,
            SA::SshSocketChanged("/run/user/1000/docker.sock".into()),
        );
        let c = sheet(&s).ssh.connection().unwrap().unwrap();
        let TargetKind::Docker {
            endpoint: DockerEndpoint::Ssh { socket, .. },
        } = c.kind
        else {
            panic!("not ssh")
        };
        assert_eq!(socket.as_deref(), Some("/run/user/1000/docker.sock"));
    }

    #[test]
    fn connections_s20_test_shows_engine() {
        let clients = world("remote");
        let mut s = make_with(clients.clone());
        load_exhaustive(&mut s, &clients);
        s.exhaustivity(Exhaustivity::Off);
        go(&mut s, A::AddPressed);
        s.exhaustivity(Exhaustivity::On);
        let nas = Connection::new(
            "nas",
            TargetKind::Docker {
                endpoint: DockerEndpoint::Ssh {
                    destination: SshDestination::alias("nas"),
                    socket: None,
                },
            },
        );
        let expected_report = block_on(clients.connections.test(&nas)).unwrap();
        // Pick nas, press Test: Testing at once, the answer is received.
        s.send(A::sheet(SA::SshPicked(Some("nas".into()))), |st| {
            st.sheet.as_mut().unwrap().ssh.picked = Some("nas".into())
        });
        s.send(A::sheet(SA::TestPressed), |st| {
            st.sheet.as_mut().unwrap().ssh.test = TestState::Testing
        });
        s.receive_where(
            |a| matches!(a, A::Sheet(PresentationAction::Presented(SA::Tested(k, Ok(_)))) if k == SSH_TEST),
            |st| st.sheet.as_mut().unwrap().ssh.test = TestState::Done(expected_report),
        );
        let TestState::Done(report) = sheet(&s).ssh.test.clone() else {
            panic!("test should be done")
        };
        assert_eq!(report.engine.unwrap().version, "28.4.0");
        // Changing the host clears the answer.
        s.exhaustivity(Exhaustivity::Off);
        sh(&mut s, SA::SshPicked(Some("ci-runner-1".into())));
        assert_eq!(sheet(&s).ssh.test, TestState::Idle);
    }

    #[test]
    fn connections_s21_test_failures_and_terminal() {
        let mut s = flow("remote");
        go(&mut s, A::AddPressed);
        sh(&mut s, SA::SshTypedChanged("deploy@nas-down".into()));
        sh(&mut s, SA::TestPressed);
        let TestState::Failed(e) = sheet(&s).ssh.test.clone() else {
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
            sh(&mut s, SA::Tested(SSH_TEST.into(), Err(err)));
            assert!(matches!(&sheet(&s).ssh.test, TestState::Failed(e) if e.code == code));
        }
        // The terminal button only logs.
        sh(&mut s, SA::SshTypedChanged("deploy@nas".into()));
        sh(&mut s, SA::OpenTerminalPressed);
        assert_eq!(
            sheet(&s).note.as_deref(),
            Some("Demo: a terminal would open here and run: ssh -o StrictHostKeyChecking=ask deploy@nas")
        );
    }

    #[test]
    fn connections_s22_add_ssh() {
        let clients = world("remote");
        let mut s = make_with(clients.clone());
        load_exhaustive(&mut s, &clients);
        s.exhaustivity(Exhaustivity::Off);
        go(&mut s, A::AddPressed);
        sh(&mut s, SA::SshPicked(Some("nas".into())));
        sh(&mut s, SA::AddConfirmed);
        assert!(!s.state().sheet.is_presented());
        assert_eq!(s.state().rows.len(), 8);
        assert_eq!(s.state().selected_row().map(name_of), Some("nas"));
        // A host that is in the list cannot be added; if the client refuses anyway the sheet stays and says why.
        go(&mut s, A::AddPressed);
        sh(&mut s, SA::SshPicked(Some("prod-1".into())));
        assert!(!sheet(&s).can_add());
        sh(
            &mut s,
            SA::Added(Err(DeskError::invalid_input(
                "prod-1 is already in the list",
            ))),
        );
        assert_eq!(
            sheet(&s).error.as_ref().unwrap().message,
            "prod-1 is already in the list"
        );
    }

    #[test]
    fn connections_s23_kubeconfig_contexts() {
        let mut s = flow("remote");
        go(&mut s, A::AddPressed);
        sh(&mut s, SA::TabChosen(SheetTab::Kubernetes));
        let Fetch::Ready(cfg) = &sheet(&s).kube.config else {
            panic!("no kubeconfig")
        };
        assert_eq!(cfg.contexts.len(), 3);
        assert_eq!(sheet(&s).kube.path, "~/.kube/config");
        // All three are stored already in the remote world: ticking does nothing.
        sh(&mut s, SA::KubeTicked("kind-dev".into()));
        assert!(sheet(&s).kube.ticked.is_empty());
        // In a world with no cluster stored they tick.
        let mut f = empty_remote();
        go(&mut f, A::AddPressed);
        sh(&mut f, SA::TabChosen(SheetTab::Kubernetes));
        sh(&mut f, SA::KubeTicked("kind-dev".into()));
        assert!(sheet(&f).kube.ticked.contains("kind-dev"));
        sh(&mut f, SA::KubeTicked("kind-dev".into()));
        assert!(sheet(&f).kube.ticked.is_empty());
    }

    #[test]
    fn connections_s24_other_path() {
        let mut s = flow("remote");
        go(&mut s, A::AddPressed);
        sh(&mut s, SA::TabChosen(SheetTab::Kubernetes));
        sh(&mut s, SA::KubePathChanged("/tmp/x".into()));
        sh(&mut s, SA::KubeReadPressed);
        assert!(
            matches!(&sheet(&s).kube.config, Fetch::Failed(e) if e.message == "No kubeconfig at /tmp/x")
        );
        assert!(sheet(&s).kube.ticked.is_empty());
        sh(&mut s, SA::KubePathChanged("~/.kube/config".into()));
        sh(&mut s, SA::KubeReadPressed);
        assert!(matches!(sheet(&s).kube.config, Fetch::Ready(_)));
    }

    #[test]
    fn connections_s25_kube_test() {
        let mut s = empty_remote();
        go(&mut s, A::AddPressed);
        sh(&mut s, SA::TabChosen(SheetTab::Kubernetes));
        assert!(!sheet(&s).can_test());
        sh(&mut s, SA::KubeTicked("eks-staging".into()));
        sh(&mut s, SA::KubeTicked("gke-prod".into()));
        sh(&mut s, SA::TestPressed);
        let TestState::Done(ok) = &sheet(&s).kube.tests["eks-staging"] else {
            panic!("eks should answer")
        };
        assert_eq!(ok.namespaces, ["default", "kube-system"]);
        let TestState::Failed(e) = &sheet(&s).kube.tests["gke-prod"] else {
            panic!("gke-prod should fail")
        };
        assert_eq!(e.message, "The credentials for gke-prod have expired");
        assert_eq!(e.code, ErrorCode::KubeAuthExpired);
    }

    #[test]
    fn connections_s26_add_ticked_contexts() {
        let mut s = empty_remote();
        go(&mut s, A::AddPressed);
        sh(&mut s, SA::TabChosen(SheetTab::Kubernetes));
        assert!(!sheet(&s).can_add());
        sh(&mut s, SA::KubeTicked("eks-staging".into()));
        sh(&mut s, SA::KubeTicked("kind-dev".into()));
        sh(&mut s, SA::AddConfirmed);
        assert!(!s.state().sheet.is_presented());
        assert_eq!(names(&s), ["eks-staging", "kind-dev"]);
        assert_eq!(s.state().selected_row().map(name_of), Some("eks-staging"));
    }

    #[test]
    fn connections_s27_import_lists_remote_contexts() {
        let mut s = empty_remote();
        go(&mut s, A::AddPressed);
        sh(&mut s, SA::TabChosen(SheetTab::Import));
        let Fetch::Ready(list) = &sheet(&s).import.contexts else {
            panic!("no contexts")
        };
        let names: Vec<&str> = list.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["ci-ssh", "lab-tcp"]);
        let mut b = flow("busy-20");
        go(&mut b, A::AddPressed);
        sh(&mut b, SA::TabChosen(SheetTab::Import));
        assert!(matches!(&sheet(&b).import.contexts, Fetch::Ready(l) if l.is_empty()));
    }

    #[test]
    fn connections_s28_import_adds() {
        let mut s = empty_remote();
        go(&mut s, A::AddPressed);
        sh(&mut s, SA::TabChosen(SheetTab::Import));
        sh(&mut s, SA::ImportTicked("ci-ssh".into()));
        sh(&mut s, SA::ImportTicked("lab-tcp".into()));
        assert_eq!(sheet(&s).add_title(), "Import");
        sh(&mut s, SA::AddConfirmed);
        assert_eq!(names(&s), ["ci-ssh", "lab-tcp"]);
        assert_eq!(kind_word(&s.state().rows[0].connection), "Docker over SSH");
        assert_eq!(kind_word(&s.state().rows[1].connection), "Docker over TCP");
    }

    #[test]
    fn connections_s31_confirmation_names_host() {
        let mut s = flow("remote");
        go(&mut s, A::RemovePressed(ssh_id("build-box")));
        assert_eq!(
            s.state().remove.as_ref().unwrap().title,
            "Remove build-box?"
        );
        go(&mut s, A::RemovePressed(id("kube/gke-prod")));
        assert_eq!(s.state().remove.as_ref().unwrap().title, "Remove gke-prod?");
    }

    #[test]
    fn connections_s32_failed_action_banner() {
        let mut s = flow("remote");
        go(
            &mut s,
            A::Removed(Err(DeskError::unsupported("Removing", "prod-1"))),
        );
        assert_eq!(
            s.state().banner.as_ref().unwrap().message,
            "Removing is not available on prod-1"
        );
        assert_eq!(s.state().rows.len(), 7);
        go(&mut s, A::DismissBanner);
        assert!(s.state().banner.is_none());
    }

    // ---- the fleet is a child of the page (review T7) --------------------------------------------------------------------------

    /// The page hands the rows of its list to the fleet child, and the child's selection is the page's state in `fleet`.
    #[test]
    fn connections_s90_the_page_scopes_the_fleet_child() {
        let clients = world("remote");
        let mut s = make_with(clients.clone());
        let rows = load_exhaustive(&mut s, &clients);
        assert_eq!(s.state().fleet.rows, rows);
        let ids: Vec<TargetId> = rows.iter().take(2).map(|r| r.connection.id()).collect();
        let picked = ids.clone();
        s.send(A::Fleet(FleetAction::SelectionSet(ids)), move |st| {
            st.fleet.selecting = true;
            st.fleet.anchor = picked.last().cloned();
            st.fleet.selected = picked;
        });
        // an action of the child touches nothing of the page
        s.send(A::Fleet(FleetAction::SelectNonePressed), |st| {
            st.fleet.selected.clear();
            st.fleet.anchor = None;
        });
        s.finish();
    }

    /// A finished run is the child's delegate; the page answers by reading its list again (it used to be wired in the view).
    #[test]
    fn connections_s91_a_finished_run_reads_the_list_again() {
        let clients = world("remote");
        let mut s = make_with(clients.clone());
        let rows = load_exhaustive(&mut s, &clients);
        s.send(
            A::Fleet(FleetAction::Delegate(fleet::Delegate::RunFinished)),
            |_| {},
        );
        s.receive(A::Load, |_| {});
        let again = rows.clone();
        s.receive(A::Loaded(Ok(again)), |_| {});
        s.finish();
    }

    /// A connection that left the list leaves the child's rows and ticks with it.
    #[test]
    fn connections_s92_rows_that_leave_leave_the_fleet_ticks() {
        let clients = world("remote");
        let mut s = make_with(clients.clone());
        let rows = load_exhaustive(&mut s, &clients);
        let gone = rows[0].connection.id();
        let ticked = gone.clone();
        s.send(A::Fleet(FleetAction::Toggled(ticked.clone())), move |st| {
            st.fleet.selecting = true;
            st.fleet.selected = vec![ticked.clone()];
            st.fleet.anchor = Some(ticked);
        });
        let rest: Vec<ConnectionStatus> = rows.iter().skip(1).cloned().collect();
        let (a, b) = (rest.clone(), rest.clone());
        s.send(A::Loaded(Ok(rest.clone())), move |st| {
            st.rows = a;
            st.selected = first_visible(&b);
        });
        s.receive(
            A::Fleet(FleetAction::RowsRefreshed(rest.clone())),
            move |st| {
                st.fleet.rows = rest;
                st.fleet.selected.clear();
            },
        );
        assert!(!s.state().fleet.selected.contains(&gone));
        s.finish();
    }

    /// N8: the detail's Use makes the connection the target and opens its start page, through the navigator the shell listens on.
    #[test]
    fn connections_s93_use_opens_the_target_and_its_start_page() {
        use crate::deps::Navigator;
        let clients = world("remote");
        let navigator = Navigator::new();
        let mut s = TcaStore::with_reducer(
            ConnectionsState::default(),
            reducer(),
            Deps::test()
                .with_clients(clients.clone())
                .with_navigator(navigator.clone()),
        );
        let rows = load_exhaustive(&mut s, &clients);
        let host = rows
            .iter()
            .find(|r| matches!(r.connection.kind, TargetKind::Docker { .. }))
            .expect("the remote world has an SSH host")
            .connection
            .id();
        let cluster = rows
            .iter()
            .find(|r| matches!(r.connection.kind, TargetKind::Kube { .. }))
            .expect("the remote world has a cluster")
            .connection
            .id();
        s.send(A::UsePressed(host.clone()), |_| {});
        s.send(A::UsePressed(cluster.clone()), |_| {});
        s.finish();
        assert_eq!(
            navigator.opened(),
            vec![
                NavigationRequest::page(Page::Containers).with_target(host),
                NavigationRequest::page(Page::Kubernetes).with_target(cluster),
            ]
        );
    }
}
