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
    ColimaOnHost, Connection, ConnectionStatus, DeskContext, DeskError, DockerEndpoint, ErrorCode,
    Kubeconfig, Reachability, SshDestination, SshHostEntry, TargetId, TargetKind, TestReport,
    Timestamp, DEFAULT_KUBECONFIG,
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
            SheetTab::Import => "Docker contexts",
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

/// What the rows are ordered by (the table's header and the Sort menu).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SortKey {
    #[default]
    Name,
    Address,
    /// Unreachable first, then connecting, then reachable by latency.
    Status,
    Engine,
    /// The most recently used first.
    Used,
}

impl SortKey {
    pub const ALL: [SortKey; 5] = [
        SortKey::Name,
        SortKey::Address,
        SortKey::Status,
        SortKey::Engine,
        SortKey::Used,
    ];
    /// The keys the Sort menu offers.
    pub const MENU: [SortKey; 3] = [SortKey::Name, SortKey::Status, SortKey::Used];
    pub fn title(self) -> &'static str {
        match self {
            SortKey::Name => "Name",
            SortKey::Address => "Address",
            SortKey::Status => "Status",
            SortKey::Engine => "Engine",
            SortKey::Used => "Used",
        }
    }
    /// The Sort menu's word ("Last Used" for the Used column).
    pub fn menu_title(self) -> &'static str {
        match self {
            SortKey::Used => "Last Used",
            k => k.title(),
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            SortKey::Name => "name",
            SortKey::Address => "address",
            SortKey::Status => "status",
            SortKey::Engine => "engine",
            SortKey::Used => "used",
        }
    }
    pub fn from_id(id: &str) -> Option<SortKey> {
        Self::ALL.into_iter().find(|k| k.id() == id)
    }
}

/// How the list is cut into sections (Favourites is always the first section, whatever this is).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum GroupBy {
    #[default]
    Tag,
    Kind,
    None,
}

impl GroupBy {
    pub const ALL: [GroupBy; 3] = [GroupBy::Tag, GroupBy::Kind, GroupBy::None];
    pub fn title(self) -> &'static str {
        match self {
            GroupBy::Tag => "Tag",
            GroupBy::Kind => "Kind",
            GroupBy::None => "None",
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            GroupBy::Tag => "tag",
            GroupBy::Kind => "kind",
            GroupBy::None => "none",
        }
    }
}

/// The title of the section of favourites.
pub const FAVOURITES: &str = "Favourites";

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
    /// The aliases ticked in the list of `~/.ssh/config`, in the order they were ticked.
    pub ticked: Vec<String>,
    /// What the filter above the list says.
    pub host_filter: String,
    /// The tag the new hosts get ("Tag the 4 new hosts:"), several separated by commas.
    pub tag: String,
    /// The typed `user@host:port`; it counts as one more host.
    pub typed: String,
    /// The Docker socket on the host; empty for the default.
    pub socket: String,
    /// The Test of the typed host.
    pub test: TestState,
    /// The Test of each ticked host, by alias.
    pub tests: BTreeMap<String, TestState>,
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

/// What the Edit sheet can change of the connection it is about.
#[derive(Clone, Debug, PartialEq)]
pub enum EditKind {
    /// A host added by hand: the address, the identity file and the Docker socket are fields.
    Ssh,
    /// A host from `~/.ssh/config` (the alias): the address and the key are the config's, read only; the socket is a field.
    SshConfig(String),
    /// A TLS host or a cluster: only the name and the tags.
    Other,
}

/// The Edit connection sheet (`@Presents`); Duplicate opens it on a copy.
#[derive(Clone, Debug, PartialEq)]
pub struct EditSheet {
    pub id: TargetId,
    pub kind: EditKind,
    /// Save adds a second connection (Duplicate) instead of changing this one.
    pub duplicate: bool,
    pub name: String,
    /// `user@host:port` (read only for a host from the config).
    pub address: String,
    pub identity: String,
    pub socket: String,
    /// Tags separated by commas.
    pub tags: String,
}

impl EditSheet {
    /// Whether the address field is the person's to change.
    pub fn address_editable(&self) -> bool {
        self.kind == EditKind::Ssh
    }
    pub fn socket_editable(&self) -> bool {
        matches!(self.kind, EditKind::Ssh | EditKind::SshConfig(_))
    }
    /// The words under the address when it is not an address.
    pub fn address_problem(&self) -> Option<String> {
        (self.kind == EditKind::Ssh && SshDestination::parse(&self.address).is_none())
            .then(|| "Type an address like user@host or user@host:port".to_string())
    }
}

/// What the Remove alerts' buttons send.
#[derive(Clone, Debug, PartialEq)]
pub enum RemoveAlert {
    Confirm(TargetId),
    /// The question over several ticked connections.
    ConfirmMany(Vec<TargetId>),
    /// The second question when one of them is tagged prod.
    ConfirmManyProd(Vec<TargetId>),
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct ConnectionsState {
    pub load: Load,
    /// Every stored connection (Colima machines left out), as the client listed them.
    pub rows: Vec<ConnectionStatus>,
    pub selected: Option<TargetId>,
    pub filter: String,
    pub tag: Option<String>,
    /// The orange chip: only the connections that do not answer.
    pub only_unreachable: bool,
    pub sort: SortKey,
    pub descending: bool,
    pub group: GroupBy,
    /// A line the page says in the detail (a copied command, what the demo's terminal would run).
    pub info: Option<String>,
    /// `~/.ssh/config` has hosts (the empty page offers them); read when the list is empty.
    pub config_has_hosts: bool,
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
    /// A host of `~/.ssh/config` ticked or unticked.
    SshTicked(String),
    /// Select All: every host that is not added yet and matches the filter.
    SshSelectAll,
    SshSelectNone,
    SshHostFilterChanged(String),
    SshTagChanged(String),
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
    /// The chip of unreachable connections.
    StatusChipPressed,
    /// A header of the table (the same key again reverses the order).
    SortPressed(SortKey),
    /// A choice in the Sort menu.
    SortChosen(SortKey),
    GroupChosen(GroupBy),
    /// The first words of a name typed on the table.
    TypeAhead(String),
    /// What `~/.ssh/config` holds (read when the list is empty).
    ConfigCounted(usize),
    DuplicatePressed(TargetId),
    /// The detail's "Install…" beside "Colima: Not installed": the Machines page of that host, which shows the install plan.
    InstallColimaPressed(TargetId),
    CopySshCommandPressed(TargetId),
    OpenInTerminalPressed(TargetId),
    /// "Edit in ~/.ssh/config…": the file opens in the editor.
    EditConfigPressed,
    /// The selection bar's Remove….
    RemoveManyPressed,
    /// The prod question over several connections.
    RemoveManyAsk(Vec<TargetId>),
    RemovedMany(Vec<String>, Vec<DeskError>),
    /// Save of the Edit sheet came back: the new id of what was stored.
    EditSaved(Result<TargetId, DeskError>),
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

/// What the Edit sheet starts with for `c` (a copy named "<name> copy" for Duplicate).
fn edit_sheet_for(c: &Connection, duplicate: bool) -> EditSheet {
    let (kind, address, socket) = match &c.kind {
        TargetKind::Docker {
            endpoint:
                DockerEndpoint::Ssh {
                    destination,
                    socket,
                },
        } => (
            match &c.ssh_alias {
                Some(alias) => EditKind::SshConfig(alias.clone()),
                None => EditKind::Ssh,
            },
            destination.to_string(),
            socket.clone().unwrap_or_default(),
        ),
        _ => (EditKind::Other, address_of(c), String::new()),
    };
    EditSheet {
        id: c.id(),
        kind,
        duplicate,
        name: if duplicate {
            format!("{} copy", c.name)
        } else {
            c.name.clone()
        },
        address,
        identity: c.identity_file.clone().unwrap_or_default(),
        socket,
        tags: c.tags.join(", "),
    }
}

impl EditSheet {
    /// The connection Save stores: `old` with what the sheet changed.
    pub fn connection_from(&self, old: &Connection) -> Connection {
        let mut c = old.clone();
        c.name = self.name.trim().to_string();
        c.tags = parse_tags(&self.tags);
        if let TargetKind::Docker {
            endpoint:
                DockerEndpoint::Ssh {
                    destination,
                    socket,
                },
        } = &mut c.kind
        {
            *socket = Some(self.socket.trim().to_string()).filter(|s| !s.is_empty());
            if self.kind == EditKind::Ssh {
                if let Some(d) = SshDestination::parse(&self.address) {
                    *destination = d;
                }
                c.identity_file = Some(self.identity.trim().to_string()).filter(|s| !s.is_empty());
            }
        }
        if self.duplicate {
            c.favourite = false;
            c.last_used = None;
        }
        c
    }
}

/// Stores what the Edit sheet made. The id comes from the address and the socket, so a change of either is a new entry: the new one is
/// added (with the old one's favourite mark) and the old one removed; Duplicate only adds.
fn save_edit_effect(old: Connection, new: Connection, duplicate: bool) -> Fx {
    Effect::run_with("save connection", move |deps, send| async move {
        let id = new.id();
        let result = if duplicate {
            deps.clients.connections.add(new).await
        } else if id == old.id() {
            deps.clients.connections.update(new).await.map(|_| id)
        } else {
            match deps.clients.connections.add(new).await {
                Ok(id) => deps.clients.connections.remove(&old.id()).await.map(|_| id),
                Err(e) => Err(e),
            }
        };
        send.send(ConnectionsAction::EditSaved(result));
    })
}

/// `ssh -i ~/.ssh/id_ed25519 -p 2222 deploy@nas` for an SSH host; `None` for anything else.
pub fn ssh_command(c: &Connection) -> Option<String> {
    let TargetKind::Docker {
        endpoint: DockerEndpoint::Ssh { destination, .. },
    } = &c.kind
    else {
        return None;
    };
    let mut out = String::from("ssh");
    if let Some(key) = &c.identity_file {
        out.push_str(&format!(" -i {key}"));
    }
    if let Some(port) = destination.port {
        out.push_str(&format!(" -p {port}"));
    }
    let mut host = String::new();
    if let Some(u) = &destination.user {
        host.push_str(&format!("{u}@"));
    }
    host.push_str(&destination.host);
    out.push(' ');
    out.push_str(&host);
    Some(out)
}

/// "prod-1, prod-2 and nas".
pub fn join_names(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [init @ .., last] => format!("{} and {last}", init.join(", ")),
    }
}

fn names_of(rows: &[ConnectionStatus], ids: &[TargetId]) -> Vec<String> {
    rows.iter()
        .filter(|r| ids.contains(&r.connection.id()))
        .map(|r| r.connection.name.clone())
        .collect()
}

/// Removes each connection in turn; a refusal on one is kept and the others still go.
fn remove_many_effect(ids: Vec<TargetId>, names: Vec<String>) -> Fx {
    Effect::run_with("remove connections", |deps, send| async move {
        let mut errors = vec![];
        for id in ids {
            if let Err(e) = deps.clients.connections.remove(&id).await {
                errors.push(e);
            }
        }
        send.send(ConnectionsAction::RemovedMany(names, errors));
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
                [r.last_seen, since, r.connection.last_used]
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

    /// How many connections carry each tag (a connection with two tags counts in both), prod first, then by name.
    pub fn tag_counts(&self) -> Vec<(String, usize)> {
        self.tags()
            .into_iter()
            .map(|t| {
                let n = self
                    .rows
                    .iter()
                    .filter(|r| r.connection.tags.contains(&t))
                    .count();
                (t, n)
            })
            .collect()
    }

    fn matches(&self, row: &ConnectionStatus) -> bool {
        if let Some(tag) = &self.tag {
            if !row.connection.tags.contains(tag) {
                return false;
            }
        }
        if self.only_unreachable && !is_unreachable(row) {
            return false;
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

    /// Whether a search, a tag chip or the status chip narrows the list.
    pub fn is_narrowed(&self) -> bool {
        !self.filter.trim().is_empty() || self.tag.is_some() || self.only_unreachable
    }

    fn order(&self, a: &ConnectionStatus, b: &ConnectionStatus) -> std::cmp::Ordering {
        let by_name = |a: &ConnectionStatus, b: &ConnectionStatus| {
            a.connection
                .name
                .to_lowercase()
                .cmp(&b.connection.name.to_lowercase())
        };
        let ord = match self.sort {
            SortKey::Name => by_name(a, b),
            SortKey::Address => address_of(&a.connection)
                .to_lowercase()
                .cmp(&address_of(&b.connection).to_lowercase())
                .then_with(|| by_name(a, b)),
            SortKey::Status => status_rank(a)
                .cmp(&status_rank(b))
                .then_with(|| by_name(a, b)),
            SortKey::Engine => engine_label(a)
                .to_lowercase()
                .cmp(&engine_label(b).to_lowercase())
                .then_with(|| by_name(a, b)),
            // The newest first; never used last.
            SortKey::Used => b
                .connection
                .last_used
                .cmp(&a.connection.last_used)
                .then_with(|| by_name(a, b)),
        };
        if self.descending {
            ord.reverse()
        } else {
            ord
        }
    }

    /// The rows that pass the search and the chips, in sections: Favourites first (whatever the group), then by tag (prod first, "No tag"
    /// last), by kind or in one list (the empty title); each section in the chosen order.
    pub fn sections(&self) -> Vec<(String, Vec<&ConnectionStatus>)> {
        let mut shown: Vec<&ConnectionStatus> =
            self.rows.iter().filter(|r| self.matches(r)).collect();
        shown.sort_by(|a, b| self.order(a, b));
        let mut out: Vec<(String, Vec<&ConnectionStatus>)> = vec![];
        let (favs, rest): (Vec<_>, Vec<_>) =
            shown.into_iter().partition(|r| r.connection.favourite);
        if !favs.is_empty() {
            out.push((FAVOURITES.to_string(), favs));
        }
        match self.group {
            GroupBy::None => {
                if !rest.is_empty() {
                    out.push((String::new(), rest));
                }
            }
            GroupBy::Kind => {
                let (clusters, hosts): (Vec<_>, Vec<_>) = rest
                    .into_iter()
                    .partition(|r| matches!(r.connection.kind, TargetKind::Kube { .. }));
                if !hosts.is_empty() {
                    out.push(("Hosts".to_string(), hosts));
                }
                if !clusters.is_empty() {
                    out.push(("Clusters".to_string(), clusters));
                }
            }
            GroupBy::Tag => {
                let mut map: BTreeMap<String, Vec<&ConnectionStatus>> = BTreeMap::new();
                for row in rest {
                    let tag = row
                        .connection
                        .tags
                        .first()
                        .cloned()
                        .unwrap_or_else(|| NO_TAG.to_string());
                    map.entry(tag).or_default().push(row);
                }
                let mut tagged: Vec<_> = map.into_iter().collect();
                tagged.sort_by_key(|(t, _)| (t == NO_TAG, t != "prod", t.clone()));
                out.extend(tagged);
            }
        }
        out
    }

    /// The visible rows in the order they are drawn.
    pub fn visible(&self) -> Vec<&ConnectionStatus> {
        self.sections().into_iter().flat_map(|(_, r)| r).collect()
    }

    /// The first visible row whose name starts with `text` (type-ahead on the table).
    pub fn first_starting_with(&self, text: &str) -> Option<TargetId> {
        let needle = text.trim().to_lowercase();
        if needle.is_empty() {
            return None;
        }
        self.visible()
            .into_iter()
            .find(|r| r.connection.name.to_lowercase().starts_with(&needle))
            .map(|r| r.connection.id())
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

    /// "7 connections · 2 unreachable", or "3 of 54 connections · 3 unreachable" while a search or a chip narrows the list.
    pub fn subtitle(&self) -> String {
        let n = self.rows.len();
        let mut s = if self.is_narrowed() {
            format!(
                "{} of {n} connection{}",
                self.visible().len(),
                if n == 1 { "" } else { "s" }
            )
        } else {
            format!("{n} connection{}", if n == 1 { "" } else { "s" })
        };
        let bad = self.unreachable_count();
        if bad > 0 {
            s.push_str(&format!(" · {bad} unreachable"));
        }
        s
    }

    /// Why Save of the Edit sheet is off: no name, not an address, or it would be a connection that is there already.
    pub fn edit_problem(&self) -> Option<String> {
        let edit = self.edit.as_ref()?;
        if edit.name.trim().is_empty() {
            return Some("A connection needs a name".to_string());
        }
        if let Some(p) = edit.address_problem() {
            return Some(p);
        }
        let old = self.rows.iter().find(|r| r.connection.id() == edit.id)?;
        let new = edit.connection_from(&old.connection);
        let same_entry = new.id() == edit.id && !edit.duplicate;
        if !same_entry && self.rows.iter().any(|r| r.connection.id() == new.id()) {
            return Some(format!("{} is already in your connections", new.name));
        }
        None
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

/// Whether the connection does not answer (the orange chip counts these).
pub fn is_unreachable(row: &ConnectionStatus) -> bool {
    matches!(row.reachability, Reachability::Unreachable { .. })
}

fn status_rank(row: &ConnectionStatus) -> (u8, u32) {
    match row.reachability {
        Reachability::Unreachable { .. } => (0, 0),
        Reachability::Connecting => (1, 0),
        Reachability::Reachable { latency_ms } => (2, latency_ms),
    }
}

/// "Docker 29.1", "Kubernetes v1.31" or "Docker 28.4 · no Colima": the Engine column.
pub fn engine_label(row: &ConnectionStatus) -> String {
    let short = |v: &str| -> String { v.split('.').take(2).collect::<Vec<_>>().join(".") };
    if let Some(v) = &row.kube_version {
        let v = v.split('-').next().unwrap_or(v);
        return format!("Kubernetes {}", short(v));
    }
    match &row.engine_version {
        Some(v) => {
            let mut s = format!("Docker {}", short(v));
            if row.connection.facts.colima == Some(ColimaOnHost::NotInstalled) {
                s.push_str(" · no Colima");
            }
            s
        }
        None => "—".to_string(),
    }
}

/// How long ago the connection was last chosen, short: "now", "2 min", "3 h", "4 d".
pub fn used_label(now: Option<Timestamp>, row: &ConnectionStatus) -> String {
    let (Some(n), Some(t)) = (now, row.connection.last_used) else {
        return "—".to_string();
    };
    let s = n.signed_duration_since(t).num_seconds().max(0);
    match s {
        0..=59 => "now".to_string(),
        60..=3599 => format!("{} min", s / 60),
        3600..=86399 => format!("{} h", s / 3600),
        _ => format!("{} d", s / 86400),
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
    /// The connection the typed address would add, or why it is not one yet. `Ok(None)` while nothing is typed.
    pub fn typed_connection(&self) -> Result<Option<Connection>, String> {
        if self.typed.trim().is_empty() {
            return Ok(None);
        }
        match SshDestination::parse(&self.typed) {
            Some(d) => Ok(Some(Connection::new(
                d.host.clone(),
                TargetKind::Docker {
                    endpoint: DockerEndpoint::Ssh {
                        destination: d,
                        socket: self.socket_option(),
                    },
                },
            ))),
            None => Err("Type an address like user@host or user@host:port".to_string()),
        }
    }

    fn socket_option(&self) -> Option<String> {
        Some(self.socket.trim().to_string()).filter(|s| !s.is_empty())
    }

    /// The connection a ticked host of `~/.ssh/config` becomes: the alias is the destination (ssh resolves it) and is remembered.
    pub fn config_connection(&self, alias: &str) -> Connection {
        let mut c = Connection::new(
            alias.to_string(),
            TargetKind::Docker {
                endpoint: DockerEndpoint::Ssh {
                    destination: SshDestination::alias(alias.to_string()),
                    socket: self.socket_option(),
                },
            },
        );
        c.ssh_alias = Some(alias.to_string());
        c.tags = parse_tags(&self.tag);
        c
    }

    /// The hosts of the config the filter lets through, patterns included (they are shown grey).
    pub fn shown_hosts(&self) -> Vec<&SshHostEntry> {
        let Fetch::Ready(hosts) = &self.hosts else {
            return vec![];
        };
        let needle = self.host_filter.trim().to_lowercase();
        hosts
            .iter()
            .filter(|h| {
                needle.is_empty()
                    || h.alias.to_lowercase().contains(&needle)
                    || host_address(h).to_lowercase().contains(&needle)
            })
            .collect()
    }
}

/// A `Host` line that is a pattern (`*.internal`, `10.0.*`, `!bad`), not one host.
pub fn is_pattern(alias: &str) -> bool {
    alias.contains(['*', '?', '!'])
}

/// "deploy@nas:2222" for a host of the config: its user, its real name and its port; the alias alone when the config says nothing more.
pub fn host_address(h: &SshHostEntry) -> String {
    if is_pattern(&h.alias) {
        return "pattern — not a host".to_string();
    }
    let mut out = String::new();
    if let Some(u) = &h.user {
        out.push_str(u);
        out.push('@');
    }
    out.push_str(h.hostname.as_deref().unwrap_or(&h.alias));
    if let Some(p) = h.port {
        out.push_str(&format!(":{p}"));
    }
    out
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

    /// Whether a host of the config is in the list already (by the alias it came from, or by its address).
    pub fn config_host_added(&self, alias: &str) -> bool {
        self.existing
            .iter()
            .any(|e| e.ssh_alias.as_deref() == Some(alias))
            || self.has_connection(&self.ssh.config_connection(alias))
    }

    /// The hosts Select All would tick: not added, not a pattern, matching the filter.
    pub fn tickable_hosts(&self) -> Vec<String> {
        self.ssh
            .shown_hosts()
            .into_iter()
            .filter(|h| !is_pattern(&h.alias) && !self.config_host_added(&h.alias))
            .map(|h| h.alias.clone())
            .collect()
    }

    /// The hosts that Add and Test would take on the SSH tab: the ticked ones (in the order of the list), then the typed address.
    pub fn ssh_connections(&self) -> Vec<Connection> {
        let mut out: Vec<Connection> = vec![];
        if let Fetch::Ready(hosts) = &self.ssh.hosts {
            for h in hosts {
                if self.ssh.ticked.contains(&h.alias) {
                    out.push(self.ssh.config_connection(&h.alias));
                }
            }
        }
        if let Ok(Some(mut c)) = self.ssh.typed_connection() {
            c.tags = parse_tags(&self.ssh.tag);
            out.push(c);
        }
        out
    }

    /// The Add button's number: how many hosts the SSH tab would add.
    pub fn ssh_count(&self) -> usize {
        self.ssh_connections().len()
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

    /// What Add would store now (several for the tabs with ticks).
    pub fn to_add(&self) -> Vec<Connection> {
        match self.tab {
            SheetTab::Ssh => self.ssh_connections(),
            SheetTab::Kubernetes => self.kube_connections(),
            SheetTab::Import => self.import_connections(),
        }
    }

    /// Whether the Add button is on.
    pub fn can_add(&self) -> bool {
        !self.adding && {
            let list = self.to_add();
            !list.is_empty()
                && list.iter().all(|c| !self.has_connection(c))
                && (self.tab != SheetTab::Ssh || self.typed_problem().is_none())
        }
    }

    /// Whether Test is on (the SSH tab with something to test, the Kubernetes tab with a tick).
    pub fn can_test(&self) -> bool {
        match self.tab {
            SheetTab::Ssh => {
                self.ssh_count() > 0
                    && self.typed_problem().is_none()
                    && self.ssh.test != TestState::Testing
                    && !self
                        .ssh
                        .tests
                        .values()
                        .any(|t| matches!(t, TestState::Testing))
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
        self.ssh.typed_connection().err()
    }

    /// The label of the Add button of the tab ("Add 4 Hosts").
    pub fn add_title(&self) -> String {
        match self.tab {
            SheetTab::Import => "Import".to_string(),
            SheetTab::Ssh => match self.ssh_count() {
                0 | 1 => "Add".to_string(),
                n => format!("Add {n} Hosts"),
            },
            SheetTab::Kubernetes => "Add".to_string(),
        }
    }

    /// The label of the Test button ("Test 4").
    pub fn test_title(&self) -> String {
        match (self.tab, self.ssh_count()) {
            (SheetTab::Ssh, n) if n > 1 => format!("Test {n}"),
            _ => "Test".to_string(),
        }
    }

    /// "Tag the 4 new hosts:" (the word follows the number).
    pub fn tag_label(&self) -> String {
        match self.ssh_count() {
            0 | 1 => "Tag the new host:".to_string(),
            n => format!("Tag the {n} new hosts:"),
        }
    }

    fn reset_ssh_test(&mut self) {
        self.ssh.test = TestState::Idle;
        self.ssh.tests.clear();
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
            let mut fx = vec![];
            // The empty page offers the hosts of ~/.ssh/config when there are some.
            if rows.is_empty() {
                fx.push(Effect::run_with(
                    "count ssh config hosts",
                    |deps, send| async move {
                        let n = deps
                            .clients
                            .connections
                            .ssh_hosts()
                            .await
                            .map(|h| h.iter().filter(|h| !is_pattern(&h.alias)).count())
                            .unwrap_or(0);
                        send.send(A::ConfigCounted(n));
                    },
                ));
            }
            // The fleet child reads the same rows (names, tags, favourites for the selection and the sheets).
            if state.fleet.rows != rows {
                fx.push(Effect::send(A::Fleet(FleetAction::RowsRefreshed(rows))));
            }
            Effect::merge(fx)
        }
        A::ConfigCounted(n) => {
            state.config_has_hosts = n > 0;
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
            state.info = None;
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
            state.only_unreachable = false;
            state.keep_selection_valid();
            Effect::none()
        }
        A::ClearFilter => {
            state.filter.clear();
            state.tag = None;
            state.only_unreachable = false;
            state.keep_selection_valid();
            Effect::none()
        }
        A::StatusChipPressed => {
            state.only_unreachable = !state.only_unreachable;
            if state.only_unreachable {
                state.tag = None; // the chips are one choice: All, a tag, or Unreachable
            }
            state.keep_selection_valid();
            Effect::none()
        }
        A::SortPressed(key) => {
            if state.sort == key {
                state.descending = !state.descending;
            } else {
                state.sort = key;
                state.descending = false;
            }
            Effect::none()
        }
        A::SortChosen(key) => {
            state.sort = key;
            state.descending = false;
            Effect::none()
        }
        A::GroupChosen(group) => {
            state.group = group;
            Effect::none()
        }
        A::TypeAhead(text) => {
            if let Some(id) = state.first_starting_with(&text) {
                state.selected = Some(id);
                state.last_test = None;
                state.info = None;
            }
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
        A::RemoveManyPressed => {
            let ids: Vec<TargetId> = state.fleet.selected.clone();
            let rows: Vec<&ConnectionStatus> = state
                .rows
                .iter()
                .filter(|r| ids.contains(&r.connection.id()))
                .collect();
            if rows.is_empty() {
                return Effect::none();
            }
            let names: Vec<String> = rows.iter().map(|r| r.connection.name.clone()).collect();
            let ids: Vec<TargetId> = rows.iter().map(|r| r.connection.id()).collect();
            let n = names.len();
            let title = if n == 1 {
                format!("Remove {}?", names[0])
            } else {
                format!("Remove {n} connections?")
            };
            let message = format!(
                "{} {} forgotten. The hosts and their containers are not touched.",
                join_names(&names),
                if n == 1 { "is" } else { "are" }
            );
            state.remove.present(
                AlertState::new(title)
                    .message(message)
                    .button(
                        "Remove",
                        ButtonRole::Destructive,
                        Some(RemoveAlert::ConfirmMany(ids)),
                    )
                    .button("Cancel", ButtonRole::Cancel, None),
            );
            Effect::none()
        }
        A::Remove(PresentationAction::Presented(RemoveAlert::ConfirmMany(ids))) => {
            let prod: Vec<String> = state
                .rows
                .iter()
                .filter(|r| ids.contains(&r.connection.id()) && r.connection.is_prod())
                .map(|r| r.connection.name.clone())
                .collect();
            if prod.is_empty() {
                let names = names_of(&state.rows, &ids);
                return remove_many_effect(ids, names);
            }
            // The alert is closed by `presents_alert` after this reducer: ask again from the next action.
            Effect::send(A::RemoveManyAsk(ids))
        }
        A::Remove(PresentationAction::Presented(RemoveAlert::ConfirmManyProd(ids))) => {
            remove_many_effect(ids.clone(), names_of(&state.rows, &ids))
        }
        // The second question, when one of the ticked connections is tagged prod (connections-S38's rule).
        A::RemoveManyAsk(ids) => {
            let prod: Vec<String> = state
                .rows
                .iter()
                .filter(|r| ids.contains(&r.connection.id()) && r.connection.is_prod())
                .map(|r| r.connection.name.clone())
                .collect();
            let (title, message) = if prod.len() == 1 {
                (
                    format!("Really remove {}?", prod[0]),
                    format!("{} is tagged prod.", prod[0]),
                )
            } else {
                (
                    format!("Really remove {}?", join_names(&prod)),
                    format!("{} are tagged prod.", join_names(&prod)),
                )
            };
            state.remove.present(
                AlertState::new(title)
                    .message(message)
                    .button(
                        "Remove",
                        ButtonRole::Destructive,
                        Some(RemoveAlert::ConfirmManyProd(ids)),
                    )
                    .button("Cancel", ButtonRole::Cancel, None),
            );
            Effect::none()
        }
        A::RemovedMany(names, errors) => {
            if let Some(first) = errors.first() {
                let mut e = first.clone();
                if errors.len() > 1 {
                    e.message = format!("{} ({} more also failed)", e.message, errors.len() - 1);
                }
                state.banner = Some(e);
            } else {
                state.info = Some(match names.len() {
                    1 => format!("Removed {}", names[0]),
                    n => format!("Removed {n} connections"),
                });
            }
            Effect::merge([
                load_effect(),
                Effect::send(A::Fleet(FleetAction::SelectDonePressed)),
                Effect::send(A::Delegate(Delegate::ConnectionsChanged)),
            ])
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
                state.edit.present(edit_sheet_for(&row.connection, false));
            }
            Effect::none()
        }
        A::DuplicatePressed(id) => {
            if let Some(row) = state.rows.iter().find(|r| r.connection.id() == id) {
                state.edit.present(edit_sheet_for(&row.connection, true));
            }
            Effect::none()
        }
        A::Edit(PresentationAction::Presented(EditAction::SaveTapped)) => {
            let Some(edit) = state.edit.as_ref().cloned() else {
                return Effect::none();
            };
            if state.edit_problem().is_some() {
                return Effect::none();
            }
            let Some(row) = state.rows.iter().find(|r| r.connection.id() == edit.id) else {
                state.edit.dismiss();
                return Effect::none();
            };
            let old = row.connection.clone();
            let new = edit.connection_from(&old);
            state.edit.dismiss();
            save_edit_effect(old, new, edit.duplicate)
        }
        A::Edit(_) => Effect::none(),
        A::EditSaved(Ok(id)) => {
            state.selected = Some(id);
            Effect::merge([
                load_effect(),
                Effect::send(A::Delegate(Delegate::ConnectionsChanged)),
            ])
        }
        A::EditSaved(Err(e)) => {
            state.banner = Some(e);
            load_effect()
        }
        A::InstallColimaPressed(id) => {
            Effect::fire_and_forget("open the install page", move |deps| async move {
                deps.navigator
                    .open(NavigationRequest::page(Page::Machines).with_target(id));
            })
        }
        A::EditConfigPressed => Effect::open_url("file://~/.ssh/config"),
        A::CopySshCommandPressed(id) => {
            let Some(row) = state.rows.iter().find(|r| r.connection.id() == id) else {
                return Effect::none();
            };
            let Some(command) = ssh_command(&row.connection) else {
                return Effect::none();
            };
            state.info = Some("Copied the ssh command".to_string());
            Effect::copy(command)
        }
        A::OpenInTerminalPressed(id) => {
            let Some(row) = state.rows.iter().find(|r| r.connection.id() == id) else {
                return Effect::none();
            };
            let Some(command) = ssh_command(&row.connection) else {
                return Effect::none();
            };
            state.info = Some(format!(
                "Demo: a terminal would open here and run: {command}"
            ));
            Effect::fire_and_forget("log terminal command", move |_deps| async move {
                eprintln!("colima-desk demo: would open a terminal and run `{command}`");
            })
        }
        A::UsePressed(id) => {
            // The connection switches; the window stays on this page (it does not jump to Containers or Pods).
            let mut fx = vec![Effect::fire_and_forget("use connection", {
                let id = id.clone();
                move |deps| async move {
                    deps.navigator
                        .open(NavigationRequest::page(Page::Connections).with_target(id));
                }
            })];
            if let Some(row) = state.rows.iter().find(|r| r.connection.id() == id) {
                let mut c = row.connection.clone();
                fx.push(Effect::run_with(
                    "remember last use",
                    move |deps, send| async move {
                        let at: Timestamp = deps.date.now().into();
                        c.last_used = Some(at);
                        let result = deps.clients.connections.update(c).await;
                        send.send(A::Updated(result));
                    },
                ));
            }
            Effect::merge(fx)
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
        A::SshTicked(alias) => {
            // A pattern is not a host, and a host that is in the list already cannot be ticked.
            if is_pattern(&alias) || sheet.config_host_added(&alias) {
                return Effect::none();
            }
            match sheet.ssh.ticked.iter().position(|a| a == &alias) {
                Some(i) => {
                    sheet.ssh.ticked.remove(i);
                }
                None => sheet.ssh.ticked.push(alias),
            }
            sheet.reset_ssh_test();
            Effect::cancel(CancelID::SshTest)
        }
        A::SshSelectAll => {
            for alias in sheet.tickable_hosts() {
                if !sheet.ssh.ticked.contains(&alias) {
                    sheet.ssh.ticked.push(alias);
                }
            }
            sheet.reset_ssh_test();
            Effect::cancel(CancelID::SshTest)
        }
        A::SshSelectNone => {
            sheet.ssh.ticked.clear();
            sheet.reset_ssh_test();
            Effect::cancel(CancelID::SshTest)
        }
        A::SshHostFilterChanged(text) => {
            sheet.ssh.host_filter = text;
            Effect::none()
        }
        A::SshTagChanged(text) => {
            sheet.ssh.tag = text;
            Effect::none()
        }
        A::SshTypedChanged(text) => {
            if sheet.ssh.typed == text {
                return Effect::none();
            }
            sheet.ssh.typed = text;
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
                    // Each ticked host, then the typed one; the typed one's answer is the sheet's own line.
                    let typed_name = sheet
                        .ssh
                        .typed_connection()
                        .ok()
                        .flatten()
                        .map(|c| c.name.clone());
                    let list = sheet.ssh_connections();
                    for c in &list {
                        if Some(&c.name) == typed_name.as_ref() && c.ssh_alias.is_none() {
                            sheet.ssh.test = TestState::Testing;
                        } else {
                            sheet.ssh.tests.insert(c.name.clone(), TestState::Testing);
                        }
                    }
                    Effect::run_with("test connections", move |deps, send| async move {
                        for c in list {
                            let key = if c.ssh_alias.is_none() {
                                SSH_TEST.to_string()
                            } else {
                                c.name.clone()
                            };
                            let result = deps.clients.connections.test(&c).await;
                            send.send(A::Tested(key, result));
                        }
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
            } else if let Some(slot) = sheet.ssh.tests.get_mut(&key) {
                *slot = t;
            } else if sheet.kube.ticked.contains(&key) {
                sheet.kube.tests.insert(key, t);
            }
            Effect::none()
        }
        A::OpenTerminalPressed => {
            let Some(c) = sheet.ssh_connections().into_iter().next() else {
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
        // Favourites are their own section on top (connections-S46); prod-1 is the favourite of the remote world.
        assert_eq!(titles, [FAVOURITES, "prod", "ci", "lab", "staging", NO_TAG]);
        assert_eq!(
            sections[0].1.iter().map(|r| name_of(r)).collect::<Vec<_>>(),
            ["prod-1"]
        );
        assert_eq!(
            sections[1].1.iter().map(|r| name_of(r)).collect::<Vec<_>>(),
            ["gke-prod"]
        );
        assert_eq!(s.state().tags(), ["prod", "ci", "lab", "staging"]);
    }

    #[test]
    fn connections_s05_filter_by_text() {
        let mut s = flow("remote");
        go(&mut s, A::FilterChanged("STAG".into()));
        let names: Vec<&str> = s.state().visible().into_iter().map(name_of).collect();
        assert_eq!(names, ["eks-staging", "staging-2"], "sorted by name");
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
        assert_eq!(sections[0].0, FAVOURITES);
        assert_eq!(name_of(sections[0].1[0]), "build-box");
        assert!(sections
            .iter()
            .filter(|(t, _)| t != FAVOURITES)
            .all(|(_, r)| r.iter().all(|r| name_of(r) != "build-box")));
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
        let sheet0 = edit_sheet_for(
            &s.state()
                .rows
                .iter()
                .find(|r| r.connection.id() == b)
                .unwrap()
                .connection,
            false,
        );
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
            ["SSH", "Kubernetes", "Docker contexts"]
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
        sh(&mut s, SA::SshTicked("nas".into()));
        assert!(sheet(&s).can_test());
        assert!(sheet(&s).can_add());
        assert_eq!(sheet(&s).add_title(), "Add");
        // An alias already stored cannot be ticked.
        sh(&mut s, SA::SshTicked("prod-1".into()));
        assert_eq!(sheet(&s).ssh.ticked, ["nas"]);
        // Ticking is a toggle.
        sh(&mut s, SA::SshTicked("nas".into()));
        assert!(!sheet(&s).can_add() && !sheet(&s).can_test());
    }

    #[test]
    fn connections_s18_typed_address() {
        let mut s = flow("remote");
        go(&mut s, A::AddPressed);
        sh(&mut s, SA::SshTicked("nas".into()));
        sh(
            &mut s,
            SA::SshTypedChanged("deploy@203.0.113.7:2222".into()),
        );
        // The typed address counts as one more host beside the ticked one.
        assert_eq!(sheet(&s).ssh.ticked, ["nas"]);
        assert_eq!(sheet(&s).ssh_count(), 2);
        assert_eq!(sheet(&s).add_title(), "Add 2 Hosts");
        let c = sheet(&s).ssh.typed_connection().unwrap().unwrap();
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
        sh(&mut s, SA::SshTicked("nas".into()));
        sh(
            &mut s,
            SA::SshSocketChanged("/run/user/1000/docker.sock".into()),
        );
        let c = sheet(&s).ssh_connections().remove(0);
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
        s.send(A::sheet(SA::SshTicked("nas".into())), |st| {
            st.sheet.as_mut().unwrap().ssh.ticked = vec!["nas".into()]
        });
        s.send(A::sheet(SA::TestPressed), |st| {
            st.sheet
                .as_mut()
                .unwrap()
                .ssh
                .tests
                .insert("nas".into(), TestState::Testing);
        });
        s.receive_where(
            |a| matches!(a, A::Sheet(PresentationAction::Presented(SA::Tested(k, Ok(_)))) if k == "nas"),
            |st| {
                st.sheet
                    .as_mut()
                    .unwrap()
                    .ssh
                    .tests
                    .insert("nas".into(), TestState::Done(expected_report));
            },
        );
        let TestState::Done(report) = sheet(&s).ssh.tests["nas"].clone() else {
            panic!("test should be done")
        };
        assert_eq!(report.engine.unwrap().version, "28.4.0");
        // Changing the socket clears the answer.
        s.exhaustivity(Exhaustivity::Off);
        sh(&mut s, SA::SshSocketChanged("/run/docker.sock".into()));
        assert!(sheet(&s).ssh.tests.is_empty());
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
        sh(&mut s, SA::SshTicked("nas".into()));
        sh(&mut s, SA::AddConfirmed);
        assert!(!s.state().sheet.is_presented());
        assert_eq!(s.state().rows.len(), 8);
        assert_eq!(s.state().selected_row().map(name_of), Some("nas"));
        // The connection remembers the ~/.ssh/config host it came from.
        assert_eq!(
            s.state()
                .selected_row()
                .unwrap()
                .connection
                .ssh_alias
                .as_deref(),
            Some("nas")
        );
        // A host that is in the list cannot be added; if the client refuses anyway the sheet stays and says why.
        go(&mut s, A::AddPressed);
        sh(&mut s, SA::SshTicked("prod-1".into()));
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

    // ---- the management of many hosts (design O3, connections-S43 to S55) ------------------------------------------------------

    fn by_name(s: &Store, name: &str) -> TargetId {
        s.state()
            .rows
            .iter()
            .find(|r| r.connection.name == name)
            .unwrap_or_else(|| panic!("no connection called {name}"))
            .connection
            .id()
    }

    fn row<'a>(s: &'a Store, name: &str) -> &'a ConnectionStatus {
        s.state()
            .rows
            .iter()
            .find(|r| r.connection.name == name)
            .unwrap()
    }

    fn full(
        name: &str,
        nav: crate::deps::Navigator,
        host: std::sync::Arc<dyn crate::host::HostClient>,
    ) -> Store {
        let mut s = TcaStore::with_reducer(
            ConnectionsState::default(),
            reducer(),
            Deps::test()
                .with_clients(world(name))
                .with_navigator(nav)
                .with_host(host)
                .with_date(std::sync::Arc::new(crate::deps::ConstantDate(
                    std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(1_796_115_600),
                ))),
        );
        s.exhaustivity(Exhaustivity::Off);
        go(&mut s, A::OnAppear);
        s
    }

    #[test]
    fn connections_s43_table_header_and_chips() {
        let s = flow("busy-54-linux");
        let st = s.state();
        assert_eq!(st.rows.len(), 54);
        assert_eq!(st.unreachable_count(), 3);
        assert_eq!(st.subtitle(), "54 connections · 3 unreachable");
        let counts = st.tag_counts();
        assert_eq!(counts.len(), 9, "nine tags: {counts:?}");
        assert_eq!(counts[0].0, "prod");
        assert_eq!(counts.iter().find(|(t, _)| t == "ci").unwrap().1, 12);
        // The list is one line per connection: the table draws only what is on screen (checked by the view tests); the state holds all 54.
        assert_eq!(st.visible().len(), 54);
    }

    #[test]
    fn connections_s44_chips_filter_by_tag_and_status() {
        let mut s = flow("busy-54-linux");
        go(&mut s, A::TagChosen(Some("ci".into())));
        assert_eq!(s.state().visible().len(), 12);
        assert_eq!(s.state().subtitle(), "12 of 54 connections · 3 unreachable");
        // The chips are one choice: the status chip replaces the tag chip.
        go(&mut s, A::StatusChipPressed);
        assert_eq!(s.state().tag, None);
        let names: Vec<&str> = s.state().visible().into_iter().map(name_of).collect();
        assert_eq!(names, ["gke-prod", "prod-db-1", "staging-2"]);
        assert_eq!(s.state().subtitle(), "3 of 54 connections · 3 unreachable");
        go(&mut s, A::StatusChipPressed);
        assert_eq!(s.state().visible().len(), 54);
        go(&mut s, A::FilterChanged("stag".into()));
        let n = s.state().visible().len();
        assert!(n > 0 && n < 54);
        assert!(
            s.state()
                .subtitle()
                .starts_with(&format!("{n} of 54 connections")),
            "{}",
            s.state().subtitle()
        );
        go(&mut s, A::FilterChanged(String::new()));
        let mut none = flow("remote");
        go(&mut none, A::StatusChipPressed);
        assert_eq!(none.state().visible().len(), 2);
    }

    #[test]
    fn connections_s45_sort_orders_rows() {
        let mut s = flow("busy-54-linux");
        go(&mut s, A::GroupChosen(GroupBy::None));
        go(&mut s, A::SortChosen(SortKey::Status));
        let rest: Vec<&str> = s.state().sections()[1]
            .1
            .iter()
            .map(|r| name_of(r))
            .collect();
        assert_eq!(
            &rest[..3],
            ["gke-prod", "prod-db-1", "staging-2"],
            "unreachable first"
        );
        go(&mut s, A::SortPressed(SortKey::Status));
        assert!(s.state().descending);
        let rest: Vec<&str> = s.state().sections()[1]
            .1
            .iter()
            .map(|r| name_of(r))
            .collect();
        assert_eq!(rest.last(), Some(&"gke-prod"));
        go(&mut s, A::SortPressed(SortKey::Name));
        assert!(!s.state().descending);
        let rest: Vec<&str> = s.state().sections()[1]
            .1
            .iter()
            .map(|r| name_of(r))
            .collect();
        assert_eq!(rest.first(), Some(&"aks-edge"));
        go(&mut s, A::SortChosen(SortKey::Used));
        let rest = s.state().sections()[1].1.clone();
        let used: Vec<_> = rest.iter().map(|r| r.connection.last_used).collect();
        assert!(
            used.windows(2).all(|w| w[0] >= w[1] || w[1].is_none()),
            "most recent first, never used last"
        );
    }

    #[test]
    fn connections_s46_group_and_favourites_section() {
        let mut s = flow("busy-54-linux");
        let titles = |s: &Store| -> Vec<String> {
            s.state().sections().into_iter().map(|(t, _)| t).collect()
        };
        let t = titles(&s);
        assert_eq!(t[0], FAVOURITES);
        assert_eq!(t[1], "prod");
        assert_eq!(t.last().unwrap(), NO_TAG);
        let favs: Vec<&str> = s.state().sections()[0]
            .1
            .iter()
            .map(|r| name_of(r))
            .collect();
        assert_eq!(favs, ["ci-runner-1", "eks-prod", "prod-1"]);
        // A favourite is not repeated in its tag's section.
        let ci = s
            .state()
            .sections()
            .into_iter()
            .find(|(t, _)| t == "ci")
            .unwrap();
        assert!(!ci.1.iter().any(|r| name_of(r) == "ci-runner-1"));
        go(&mut s, A::GroupChosen(GroupBy::Kind));
        assert_eq!(titles(&s), [FAVOURITES, "Hosts", "Clusters"]);
        go(&mut s, A::GroupChosen(GroupBy::None));
        assert_eq!(titles(&s), [FAVOURITES, ""]);
        // The star moves a connection into Favourites at once.
        let nas = by_name(&s, "nas");
        go(&mut s, A::ToggleFavourite(nas));
        assert!(s.state().sections()[0]
            .1
            .iter()
            .any(|r| name_of(r) == "nas"));
    }

    #[test]
    fn connections_s47_detail_has_actions_and_facts() {
        let s = flow("busy-54-linux");
        let nas = row(&s, "nas");
        assert_eq!(nas.connection.ssh_alias.as_deref(), Some("nas"));
        assert_eq!(
            nas.connection.identity_file.as_deref(),
            Some("~/.ssh/id_ed25519")
        );
        assert_eq!(nas.connection.facts.os.as_deref(), Some("Fedora 41"));
        assert_eq!(
            nas.connection.facts.colima,
            Some(ColimaOnHost::NotInstalled)
        );
        assert_eq!(engine_label(nas), "Docker 28.4 · no Colima");
        assert_eq!(engine_label(row(&s, "prod-1")), "Docker 29.1");
        assert_eq!(engine_label(row(&s, "eks-prod")), "Kubernetes v1.31");
        assert_eq!(
            ssh_command(&nas.connection).as_deref(),
            Some("ssh -i ~/.ssh/id_ed25519 -p 2222 deploy@nas")
        );
        assert_eq!(ssh_command(&row(&s, "eks-prod").connection), None);
    }

    #[test]
    fn connections_s48_use_switches_the_connection() {
        use crate::deps::Navigator;
        let nav = Navigator::new();
        let mut s = full(
            "remote",
            nav.clone(),
            std::sync::Arc::new(crate::host::RecordingHost::new()),
        );
        let host = by_name(&s, "prod-1");
        let cluster = by_name(&s, "eks-staging");
        go(&mut s, A::UsePressed(host.clone()));
        go(&mut s, A::UsePressed(cluster.clone()));
        // The window stays on the Connections page whatever the connection is (no jump to Containers or Pods).
        assert_eq!(
            nav.opened()
                .into_iter()
                .filter(|r| !r.refresh_targets)
                .collect::<Vec<_>>(),
            vec![
                NavigationRequest::page(Page::Connections).with_target(host.clone()),
                NavigationRequest::page(Page::Connections).with_target(cluster),
            ]
        );
        // The time of the use is stored.
        assert!(s
            .state()
            .rows
            .iter()
            .find(|r| r.connection.id() == host)
            .unwrap()
            .connection
            .last_used
            .is_some());
    }

    #[test]
    fn connections_s49_edit_changes_every_field() {
        let mut s = full(
            "busy-54-linux",
            crate::deps::Navigator::new(),
            std::sync::Arc::new(crate::host::RecordingHost::new()),
        );
        let old = by_name(&s, "prod-1");
        go(&mut s, A::EditPressed(old.clone()));
        let e = s.state().edit.as_ref().unwrap().clone();
        assert_eq!(e.kind, EditKind::Ssh);
        assert!(e.address_editable() && e.socket_editable());
        assert_eq!(e.address, "deploy@10.0.1.10");
        let set =
            |s: &mut Store, f: fn(String) -> EditAction, v: &str| go(s, A::edit(f(v.to_string())));
        set(
            &mut s,
            |v| EditAction::Binding(binding!(EditSheet, address, v)),
            "deploy@10.0.1.99:2200",
        );
        set(
            &mut s,
            |v| EditAction::Binding(binding!(EditSheet, identity, v)),
            "~/.ssh/prod",
        );
        set(
            &mut s,
            |v| EditAction::Binding(binding!(EditSheet, socket, v)),
            "/run/user/1000/docker.sock",
        );
        set(
            &mut s,
            |v| EditAction::Binding(binding!(EditSheet, tags, v)),
            "prod, eu",
        );
        // A bad address keeps Save off.
        set(
            &mut s,
            |v| EditAction::Binding(binding!(EditSheet, address, v)),
            "deploy@ host",
        );
        assert!(s.state().edit_problem().is_some());
        go(&mut s, A::edit(EditAction::SaveTapped));
        assert!(
            s.state().edit.is_presented(),
            "Save is off for a bad address"
        );
        set(
            &mut s,
            |v| EditAction::Binding(binding!(EditSheet, address, v)),
            "deploy@10.0.1.99:2200",
        );
        go(&mut s, A::edit(EditAction::SaveTapped));
        assert!(!s.state().edit.is_presented());
        // The address changed, so it is a new entry with the old favourite mark and the old one is gone.
        assert!(!s.state().has(&old));
        let new = row(&s, "prod-1");
        assert!(new.connection.favourite);
        assert_eq!(new.connection.identity_file.as_deref(), Some("~/.ssh/prod"));
        assert_eq!(address_of(&new.connection), "deploy@10.0.1.99:2200");
        assert_eq!(new.connection.tags, ["prod", "eu"]);
        assert_eq!(s.state().selected, Some(new.connection.id()));
        // A host from ~/.ssh/config: the address and the key are read only, the socket and the tags are not.
        let nas = by_name(&s, "nas");
        go(&mut s, A::EditPressed(nas));
        let e = s.state().edit.as_ref().unwrap().clone();
        assert_eq!(e.kind, EditKind::SshConfig("nas".into()));
        assert!(!e.address_editable() && e.socket_editable());
        // A TLS host or a cluster: name and tags only.
        go(&mut s, A::dismiss_edit());
        let eks = by_name(&s, "eks-prod");
        go(&mut s, A::EditPressed(eks));
        let e = s.state().edit.as_ref().unwrap().clone();
        assert_eq!(e.kind, EditKind::Other);
        assert!(!e.address_editable() && !e.socket_editable());
    }

    #[test]
    fn connections_s50_duplicate_adds_a_copy() {
        let mut s = flow("busy-54-linux");
        let prod = by_name(&s, "prod-1");
        go(&mut s, A::DuplicatePressed(prod.clone()));
        let e = s.state().edit.as_ref().unwrap().clone();
        assert_eq!(e.name, "prod-1 copy");
        assert!(e.duplicate);
        // The same destination would be the same connection, whatever the socket.
        assert!(s.state().edit_problem().is_some());
        go(
            &mut s,
            A::edit(EditAction::Binding(binding!(
                EditSheet,
                socket,
                "/var/run/docker.sock".to_string()
            ))),
        );
        assert!(s.state().edit_problem().is_some());
        // Another user on the same host is a second connection.
        go(
            &mut s,
            A::edit(EditAction::Binding(binding!(
                EditSheet,
                address,
                "ops@10.0.1.10".to_string()
            ))),
        );
        assert_eq!(s.state().edit_problem(), None);
        go(&mut s, A::edit(EditAction::SaveTapped));
        assert_eq!(s.state().rows.len(), 55);
        let copy = row(&s, "prod-1 copy");
        assert!(!copy.connection.favourite, "a copy starts without the star");
        assert!(s.state().has(&prod), "the original stays");
        // A host from ~/.ssh/config cannot change its address, so its copy has nothing to tell it apart.
        let nas = by_name(&s, "nas");
        go(&mut s, A::DuplicatePressed(nas));
        assert!(s.state().edit_problem().is_some());
    }

    #[test]
    fn connections_s51_copy_ssh_command_and_terminal() {
        let host = std::sync::Arc::new(crate::host::RecordingHost::new());
        let mut s = full("busy-54-linux", crate::deps::Navigator::new(), host.clone());
        let nas = by_name(&s, "nas");
        go(&mut s, A::CopySshCommandPressed(nas.clone()));
        assert_eq!(
            host.copied(),
            ["ssh -i ~/.ssh/id_ed25519 -p 2222 deploy@nas"]
        );
        assert_eq!(s.state().info.as_deref(), Some("Copied the ssh command"));
        go(&mut s, A::OpenInTerminalPressed(nas));
        assert_eq!(
            s.state().info.as_deref(),
            Some("Demo: a terminal would open here and run: ssh -i ~/.ssh/id_ed25519 -p 2222 deploy@nas")
        );
        // Not for a cluster.
        let eks = by_name(&s, "eks-prod");
        go(&mut s, A::CopySshCommandPressed(eks));
        assert_eq!(host.copied().len(), 1);
    }

    #[test]
    fn connections_s52_remove_several() {
        let mut s = flow("busy-54-linux");
        go(&mut s, A::Fleet(FleetAction::SelectPressed));
        let ids: Vec<TargetId> = ["ci-runner-2", "nas", "ci-runner-3", "ci-runner-4"]
            .iter()
            .map(|n| by_name(&s, n))
            .collect();
        go(&mut s, A::Fleet(FleetAction::SelectionSet(ids.clone())));
        go(&mut s, A::RemoveManyPressed);
        let alert = s.state().remove.as_ref().unwrap().clone();
        assert_eq!(alert.title, "Remove 4 connections?");
        assert_eq!(
            alert.message.as_deref(),
            Some("ci-runner-2, ci-runner-3, ci-runner-4 and nas are forgotten. The hosts and their containers are not touched.")
        );
        go(
            &mut s,
            A::Remove(PresentationAction::Presented(RemoveAlert::ConfirmMany(ids))),
        );
        assert_eq!(s.state().rows.len(), 50);
        assert_eq!(s.state().info.as_deref(), Some("Removed 4 connections"));
        assert!(!s.state().fleet.selecting, "Select mode ends");
        // A prod-tagged one asks a second time, naming it.
        go(&mut s, A::Fleet(FleetAction::SelectPressed));
        let ids: Vec<TargetId> = ["prod-2", "prod-3", "ci-runner-5"]
            .iter()
            .map(|n| by_name(&s, n))
            .collect();
        go(&mut s, A::Fleet(FleetAction::SelectionSet(ids.clone())));
        go(&mut s, A::RemoveManyPressed);
        go(
            &mut s,
            A::Remove(PresentationAction::Presented(RemoveAlert::ConfirmMany(
                ids.clone(),
            ))),
        );
        let alert = s
            .state()
            .remove
            .as_ref()
            .expect("the second question")
            .clone();
        assert_eq!(alert.title, "Really remove prod-2 and prod-3?");
        assert_eq!(
            alert.message.as_deref(),
            Some("prod-2 and prod-3 are tagged prod.")
        );
        assert_eq!(
            s.state().rows.len(),
            50,
            "nothing is removed before the second answer"
        );
        go(
            &mut s,
            A::Remove(PresentationAction::Presented(RemoveAlert::ConfirmManyProd(
                ids,
            ))),
        );
        assert_eq!(s.state().rows.len(), 47);
    }

    #[test]
    fn connections_s53_add_many_from_the_config() {
        let mut s = flow("busy-54-linux");
        go(&mut s, A::AddPressed);
        let Fetch::Ready(hosts) = &sheet(&s).ssh.hosts else {
            panic!("hosts")
        };
        assert_eq!(hosts.len(), 31);
        // Patterns are not hosts; a host in the list says Added.
        assert!(is_pattern("*.internal") && is_pattern("10.0.*") && !is_pattern("nas"));
        assert!(sheet(&s).config_host_added("nas"));
        sh(&mut s, SA::SshTicked("*.acme.io".into()));
        assert!(
            sheet(&s).ssh.ticked.is_empty(),
            "a pattern cannot be ticked"
        );
        sh(&mut s, SA::SshTicked("lab-gpu-5".into()));
        sh(&mut s, SA::SshTicked("lab-gpu-6".into()));
        sh(&mut s, SA::SshTicked("git-mirror".into()));
        sh(&mut s, SA::SshTicked("ci-runner-13".into()));
        assert_eq!(sheet(&s).add_title(), "Add 4 Hosts");
        assert_eq!(sheet(&s).test_title(), "Test 4");
        assert_eq!(sheet(&s).tag_label(), "Tag the 4 new hosts:");
        // Select All takes what the filter lets through, not the added ones nor the patterns.
        sh(&mut s, SA::SshSelectNone);
        sh(&mut s, SA::SshHostFilterChanged("lab".into()));
        sh(&mut s, SA::SshSelectAll);
        let ticked = sheet(&s).ssh.ticked.clone();
        assert!(
            ticked.iter().all(|h| h.contains("lab")) && ticked.contains(&"lab-gpu-5".to_string())
        );
        assert!(!ticked.contains(&"lab-gpu-1".to_string()), "added already");
        sh(&mut s, SA::SshHostFilterChanged(String::new()));
        sh(&mut s, SA::SshSelectNone);
        sh(&mut s, SA::SshTicked("lab-gpu-5".into()));
        sh(&mut s, SA::SshTicked("lab-gpu-6".into()));
        sh(&mut s, SA::SshTagChanged("lab, new".into()));
        sh(&mut s, SA::AddConfirmed);
        assert_eq!(s.state().rows.len(), 56);
        let added = row(&s, "lab-gpu-5");
        assert_eq!(added.connection.tags, ["lab", "new"]);
        assert_eq!(added.connection.ssh_alias.as_deref(), Some("lab-gpu-5"));
    }

    #[test]
    fn connections_s54_empty_page_offers_the_config() {
        let s = empty_remote();
        let mut s = s;
        go(&mut s, A::Load);
        assert!(s.state().rows.is_empty());
        assert!(
            s.state().config_has_hosts,
            "the remote world's ~/.ssh/config has hosts"
        );
    }

    #[test]
    fn connections_s55_many_connections_type_ahead() {
        let mut s = flow("busy-54-linux");
        go(&mut s, A::TypeAhead("ci-runner-1".into()));
        assert_eq!(s.state().selected_row().map(name_of), Some("ci-runner-1"));
        go(&mut s, A::TypeAhead("sta".into()));
        assert_eq!(s.state().selected_row().map(name_of), Some("stage-1"));
        go(&mut s, A::TypeAhead("zzz".into()));
        assert_eq!(
            s.state().selected_row().map(name_of),
            Some("stage-1"),
            "no match leaves the selection"
        );
    }
}
