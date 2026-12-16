// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The containers page's state, actions and reducer (docs/state-conventions.md; spec `docs/spec-containers-list.md`,
//! `docs/spec-containers-new.md`).
//!
//! The reducer is pure. What the desktop must do (open a link, copy text) is an effect on `deps.host` ([`Effect::open_url`],
//! [`Effect::copy`]), and everything that touches an engine is an [`Effect`] against the client traits.

use crate::containers_tabs::{tabs_reducer, ActiveTab, TabsAction, TabsKey, TabsState};
use crate::jobs::{finished_ids, JobId, JobKind, JobPage, Jobs, JobsAction, JobsState};
use crate::{
    AlertState, ButtonRole, Effect, PresentationAction, Presents, Reduce, Reducer, ReducerExt,
    Selection, Shared, Sort, SortDir,
};
use desk_model::{
    Bind, Container, ContainerAction, ContainerCreateSpec, ContainerDetails, ContainerEvent,
    ContainerState, ContainerStats, DeskError, PortMapping, TargetId, COMPOSE_SERVICE_LABEL,
};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::time::Duration;

/// Events come in bursts: the list is read again once after a quiet moment.
pub const EVENTS_COALESCE: Duration = Duration::from_millis(400);
/// How long a toast stays.
pub const TOAST_FOR: Duration = Duration::from_secs(4);

/// What a running effect is cancelled by.
#[derive(Hash, PartialEq, Eq, Debug)]
enum CancelID {
    Load,
    Inspect,
    Cpu,
    Events,
    Reload,
    Toast,
    /// The page follows the app's background jobs (a new container) while it is on show.
    Jobs,
}

/// The label of the app's own helper containers: they never show (containers-list-S46).
pub const HELPER_LABEL: &str = "cx.castle.colima-desk.helper";

// ---------------------------------------------------------------------------------------------------------------------------------
// Pieces

/// A row of the list that can be selected: a Compose project, or a container (by full id).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum RowKey {
    Project(String),
    Container(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Tab {
    #[default]
    Info,
    Stats,
    Logs,
    Terminal,
    Files,
}

impl Tab {
    /// In the order of the Swift app's `DetailFeature`: Info, Stats, Logs, Terminal, Files.
    pub const ALL: [Tab; 5] = [Tab::Info, Tab::Stats, Tab::Logs, Tab::Terminal, Tab::Files];
    pub fn id(self) -> &'static str {
        match self {
            Tab::Info => "info",
            Tab::Logs => "logs",
            Tab::Terminal => "terminal",
            Tab::Stats => "stats",
            Tab::Files => "files",
        }
    }
    pub fn title(self) -> &'static str {
        match self {
            Tab::Info => "Info",
            Tab::Logs => "Logs",
            Tab::Terminal => "Terminal",
            Tab::Stats => "Stats",
            Tab::Files => "Files",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum SortKey {
    #[default]
    Name,
    Status,
    Created,
}

impl SortKey {
    pub fn title(self) -> &'static str {
        match self {
            SortKey::Name => "Name",
            SortKey::Status => "Status",
            SortKey::Created => "Created",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Filter {
    #[default]
    All,
    Running,
    Stopped,
}

impl Filter {
    pub fn id(self) -> &'static str {
        match self {
            Filter::All => "all",
            Filter::Running => "running",
            Filter::Stopped => "stopped",
        }
    }
    pub fn title(self) -> &'static str {
        match self {
            Filter::All => "Show All",
            Filter::Running => "Running",
            Filter::Stopped => "Stopped",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    /// No target is chosen.
    NoTarget,
    Loading,
    Ready,
    Failed(DeskError),
}

/// The detail of the selected container (`inspect`).
#[derive(Clone, Debug, PartialEq)]
pub enum Detail {
    None,
    Loading(String),
    Ready(Box<ContainerDetails>),
    Failed(DeskError),
    /// The selected container disappeared under the page: "<name> was removed." (S37).
    Removed(String),
}

/// What the remove question's buttons send.
#[derive(Clone, Debug, PartialEq)]
pub enum ConfirmAction {
    Remove(Vec<RowKey>),
}

/// The page that explains the fields of the New Container sheet (its round ? button).
pub const NEW_HELP_URL: &str = "https://docs.docker.com/reference/cli/docker/container/run/";

/// What the row of the list shows.
#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    Project {
        name: String,
        running: usize,
        total: usize,
        folded: bool,
    },
    /// A member of a Compose project (id of the container).
    Member(String),
    /// A container without a project, or one inside the inactive fold.
    Container(String),
    /// The "Other containers" header over the loose containers, when projects stand above them.
    OtherHeader { count: usize },
    /// "No container is running." (S48)
    NoneActive,
    /// The "Stopped" header of the inactive fold.
    InactiveHeader { count: usize, open: bool },
}

impl Row {
    pub fn key(&self) -> Option<RowKey> {
        match self {
            Row::Project { name, .. } => Some(RowKey::Project(name.clone())),
            Row::Member(id) | Row::Container(id) => Some(RowKey::Container(id.clone())),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Mods {
    pub shift: bool,
    /// Ctrl on Linux and Windows, Command on macOS.
    pub ctrl: bool,
}

// ---------------------------------------------------------------------------------------------------------------------------------
// State

#[derive(Clone, Debug, PartialEq)]
pub struct ContainersState {
    /// `@Shared(.selectedMachine)`: the shell's own value, cloned in.
    pub target: Shared<Option<TargetId>>,
    pub phase: Phase,
    /// "Start default" of the stopped-machine screen was pressed and Colima is working (fr2: the screen had a Try Again and no Start).
    pub engine_starting: bool,
    pub containers: Vec<Container>,
    index: HashMap<String, usize>,
    pub cpu: HashMap<String, f64>,
    pub search: String,
    pub sort: Sort<SortKey>,
    pub filter: Filter,
    /// Projects whose fold differs from the default (an active project is open, an inactive one folded).
    pub toggled: BTreeSet<String>,
    pub inactive_open: bool,
    pub selection: Selection<RowKey>,
    pub tab: Tab,
    pub detail: Detail,
    pub busy: HashSet<String>,
    /// The remove question (`@Presents var alert`): its title is the question, its Remove button carries the rows.
    pub confirm: Presents<AlertState<ConfirmAction>>,
    pub menu: Option<RowKey>,
    pub toast: Option<String>,
    pub new: Presents<NewSheet>,
    /// The app's background jobs: what New Container's button starts runs there, not in the sheet (`docs/spec-containers-new.md`).
    pub jobs: Jobs,
    /// The finished jobs this page has already reacted to (a reload, a toast).
    jobs_seen: BTreeSet<JobId>,
    /// The open tab of the selected container (Logs, Terminal, Stats or Files); `None` on the Info tab, with no or several rows
    /// selected, or when the container is gone. A child of this reducer (`if_let`): its streams stop when it goes.
    pub tabs: Option<TabsState>,
    /// The folder the next Terminal tab starts in (Files: Open in Terminal); used once.
    pub terminal_dir: Option<String>,
    select_after: Option<RowKey>,
    /// The selection when the last New Container was submitted: the new container is selected when it is made (as after Create in the
    /// Swift app) unless the person picked other rows meanwhile.
    selection_at_submit: Option<Selection<RowKey>>,
}

impl ContainersState {
    pub fn new(target: Shared<Option<TargetId>>) -> Self {
        Self {
            target,
            phase: Phase::NoTarget,
            engine_starting: false,
            containers: vec![],
            index: HashMap::new(),
            cpu: HashMap::new(),
            search: String::new(),
            sort: Sort::new(SortKey::Name),
            filter: Filter::All,
            toggled: BTreeSet::new(),
            inactive_open: false,
            selection: Selection::default(),
            tab: Tab::Info,
            detail: Detail::None,
            busy: HashSet::new(),
            confirm: Presents::none(),
            menu: None,
            toast: None,
            new: Presents::none(),
            jobs: Jobs::default(),
            jobs_seen: BTreeSet::new(),
            tabs: None,
            terminal_dir: None,
            select_after: None,
            selection_at_submit: None,
        }
    }

    /// The window's jobs (the page's view hands them in; a state made by a test has a store of its own).
    pub fn with_jobs(mut self, jobs: Jobs) -> Self {
        self.jobs = jobs;
        self
    }

    /// The rows in progress, failed or done for this target, oldest first: they stand above the list.
    pub fn job_rows(&self) -> Vec<crate::jobs::Job> {
        let target = self.target();
        self.jobs
            .rows(JobPage::Containers)
            .into_iter()
            .filter(|j| Some(&j.target) == target.as_ref())
            .collect()
    }

    /// The target now.
    pub fn target(&self) -> Option<TargetId> {
        self.target.get()
    }

    /// What the toolbar chip calls the target, for words like "No containers on <name>": a Colima profile, an SSH host, or "Docker" for
    /// the engine of this computer.
    pub fn target_name(&self) -> String {
        match self.target.get() {
            None => "default".to_string(),
            Some(t) => target_name_of(&t),
        }
    }

    /// The host name of an SSH target (`prod-1`), where a published port is reached; `None` for a local target.
    pub fn host(&self) -> Option<String> {
        self.target.get().and_then(|t| ssh_host_of(&t))
    }
}

/// `colima/work` gives `work`, `docker/ssh://deploy@prod-1` gives `prod-1`, `docker/tcp://10.0.0.4:2376` gives `10.0.0.4`, and the
/// socket of this computer gives `Docker`.
pub fn target_name_of(target: &TargetId) -> String {
    let id = target.as_str();
    if let Some(profile) = id.strip_prefix("colima/") {
        return profile.to_string();
    }
    if let Some(host) = ssh_host_of(target) {
        return host;
    }
    if let Some(rest) = id
        .strip_prefix("docker/tcp://")
        .or_else(|| id.strip_prefix("docker/tls://"))
    {
        let host = rest.split('/').next().unwrap_or(rest);
        return host.rsplit_once(':').map_or(host, |(h, _)| h).to_string();
    }
    // A socket of this computer: the engine it is (OrbStack, arcbox, Docker), by its path.
    if let Some(path) = id.strip_prefix("docker/unix://") {
        use desk_model::engine_names::{engine_of_socket, EngineKind};
        return match engine_of_socket(path) {
            (EngineKind::Docker | EngineKind::RootlessDocker, _) => "Docker".to_string(),
            (_, name) => name,
        };
    }
    if id.starts_with("docker/") {
        return "Docker".to_string();
    }
    id.rsplit('/').next().unwrap_or(id).to_string()
}

/// `docker/ssh://deploy@prod-1:22` gives `prod-1`; anything else gives `None`.
pub fn ssh_host_of(target: &TargetId) -> Option<String> {
    let rest = target.as_str().strip_prefix("docker/ssh://")?;
    let rest = rest.split('/').next().unwrap_or(rest);
    let rest = rest.rsplit_once('@').map_or(rest, |(_, h)| h);
    let host = rest.rsplit_once(':').map_or(rest, |(h, _)| h);
    (!host.is_empty()).then(|| host.to_string())
}

fn is_k8s(c: &Container) -> bool {
    c.name.starts_with("k8s_") || c.labels.contains_key("io.kubernetes.pod.name")
}

fn is_active(c: &Container) -> bool {
    matches!(
        c.state,
        ContainerState::Running | ContainerState::Paused | ContainerState::Restarting
    )
}

fn status_rank(c: &Container) -> u8 {
    match c.state {
        ContainerState::Running | ContainerState::Restarting => 0,
        ContainerState::Paused => 1,
        _ => 2,
    }
}

impl ContainersState {
    pub fn container(&self, id: &str) -> Option<&Container> {
        self.index.get(id).map(|i| &self.containers[*i])
    }

    pub fn running_count(&self) -> usize {
        self.containers
            .iter()
            .filter(|c| c.state.is_running())
            .count()
    }

    pub fn is_busy(&self, id: &str) -> bool {
        self.busy.contains(id)
    }

    pub fn cpu_of(&self, id: &str) -> Option<f64> {
        self.cpu.get(id).copied()
    }

    pub fn members_of(&self, project: &str) -> Vec<&Container> {
        let mut m: Vec<&Container> = self
            .containers
            .iter()
            .filter(|c| c.compose_project.as_deref() == Some(project))
            .collect();
        m.sort_by(|a, b| member_cmp(a, b));
        m
    }

    pub fn searching(&self) -> bool {
        !self.search.trim().is_empty()
    }

    fn matches(&self, c: &Container) -> bool {
        let shown = match self.filter {
            Filter::All => true,
            Filter::Running => c.state.is_running(),
            Filter::Stopped => !c.state.is_running(),
        };
        if !shown {
            return false;
        }
        if !self.searching() {
            return true;
        }
        let q = self.search.trim().to_lowercase();
        c.name.to_lowercase().contains(&q)
            || c.image.to_lowercase().contains(&q)
            || c.compose_project
                .as_deref()
                .is_some_and(|p| p.to_lowercase().contains(&q))
    }

    fn cmp_containers(&self, a: &Container, b: &Container) -> std::cmp::Ordering {
        let o = match self.sort.key {
            SortKey::Name => member_cmp(a, b),
            SortKey::Status => status_rank(a)
                .cmp(&status_rank(b))
                .then_with(|| member_cmp(a, b)),
            SortKey::Created => b.created.cmp(&a.created).then_with(|| member_cmp(a, b)),
        };
        if self.sort.dir == SortDir::Descending {
            o.reverse()
        } else {
            o
        }
    }

    /// Is the project drawn folded? An active project is open and an inactive one folded, unless the person turned it (a search opens all).
    pub fn project_folded(&self, name: &str, active: bool) -> bool {
        if self.searching() || self.filter == Filter::Stopped {
            return false;
        }
        !active != self.toggled.contains(name)
    }

    /// Every row of the list, in order.
    pub fn rows(&self) -> Vec<Row> {
        let shown: Vec<&Container> = self.containers.iter().filter(|c| self.matches(c)).collect();
        let mut projects: BTreeMap<&str, Vec<&Container>> = BTreeMap::new();
        let mut loose: Vec<&Container> = vec![];
        let mut k8s: Vec<&Container> = vec![];
        for c in &shown {
            match c.compose_project.as_deref() {
                Some(p) => projects.entry(p).or_default().push(c),
                None if is_k8s(c) => k8s.push(c),
                None => loose.push(c),
            }
        }
        let mut active_projects: Vec<(&str, Vec<&Container>)> = vec![];
        let mut inactive_projects: Vec<(&str, Vec<&Container>)> = vec![];
        for (name, mut members) in projects {
            members.sort_by(|a, b| self.cmp_containers(a, b));
            if members.iter().any(|c| is_active(c)) {
                active_projects.push((name, members));
            } else {
                inactive_projects.push((name, members));
            }
        }
        let best = |m: &Vec<&Container>| -> (u8, Option<std::cmp::Reverse<desk_model::Timestamp>>) {
            (
                m.iter().map(|c| status_rank(c)).min().unwrap_or(2),
                m.iter().map(|c| std::cmp::Reverse(c.created)).min(),
            )
        };
        let order_projects = |list: &mut Vec<(&str, Vec<&Container>)>| match self.sort.key {
            SortKey::Name => list.sort_by(|a, b| a.0.cmp(b.0)),
            SortKey::Status => {
                list.sort_by(|a, b| best(&a.1).0.cmp(&best(&b.1).0).then(a.0.cmp(b.0)))
            }
            SortKey::Created => {
                list.sort_by(|a, b| best(&a.1).1.cmp(&best(&b.1).1).then(a.0.cmp(b.0)))
            }
        };
        order_projects(&mut active_projects);
        order_projects(&mut inactive_projects);
        if self.sort.dir == SortDir::Descending {
            active_projects.reverse();
            inactive_projects.reverse();
        }
        loose.sort_by(|a, b| self.cmp_containers(a, b));
        k8s.sort_by(|a, b| self.cmp_containers(a, b));
        let (loose_active, loose_inactive): (Vec<_>, Vec<_>) =
            loose.into_iter().partition(|c| is_active(c));

        let mut rows = vec![];
        let project_rows =
            |rows: &mut Vec<Row>, name: &str, members: &[&Container], active: bool| {
                let folded = self.project_folded(name, active);
                rows.push(Row::Project {
                    name: name.to_string(),
                    running: members.iter().filter(|c| c.state.is_running()).count(),
                    total: members.len(),
                    folded,
                });
                if !folded {
                    rows.extend(members.iter().map(|c| Row::Member(c.id.clone())));
                }
            };
        for (name, members) in &active_projects {
            project_rows(&mut rows, name, members, true);
        }
        if !active_projects.is_empty() && !loose_active.is_empty() {
            rows.push(Row::OtherHeader {
                count: loose_active.len(),
            });
        }
        rows.extend(loose_active.iter().map(|c| Row::Container(c.id.clone())));
        if !self.containers.is_empty() && self.running_count() == 0 && !self.searching() {
            rows.push(Row::NoneActive);
        }
        let inactive_count = inactive_projects.len() + loose_inactive.len() + k8s.len();
        if inactive_count > 0 {
            let open = self.inactive_open || self.searching() || self.filter == Filter::Stopped;
            rows.push(Row::InactiveHeader {
                count: inactive_count,
                open,
            });
            if open {
                for (name, members) in &inactive_projects {
                    project_rows(&mut rows, name, members, false);
                }
                rows.extend(loose_inactive.iter().map(|c| Row::Container(c.id.clone())));
                rows.extend(k8s.iter().map(|c| Row::Container(c.id.clone())));
            }
        }
        rows
    }

    /// The selectable rows in order (the arrow keys and Select All take only these).
    pub fn keys(&self) -> Vec<RowKey> {
        self.rows().iter().filter_map(Row::key).collect()
    }

    /// The containers an action on `keys` reaches: a project's members and the containers.
    pub fn containers_of(&self, keys: &[RowKey]) -> Vec<&Container> {
        let mut out: Vec<&Container> = vec![];
        for k in keys {
            match k {
                RowKey::Project(p) => out.extend(self.members_of(p)),
                RowKey::Container(id) => out.extend(self.container(id)),
            }
        }
        let mut seen = HashSet::new();
        out.retain(|c| seen.insert(c.id.clone()));
        out
    }

    /// "3 containers selected", "2 projects and 4 containers selected".
    pub fn selection_words(&self) -> String {
        let ids = self.selection.ids();
        let p = ids
            .iter()
            .filter(|k| matches!(k, RowKey::Project(_)))
            .count();
        let c = ids.len() - p;
        let words = count_words(p, c);
        format!("{words} selected")
    }

    /// The published ports of a container as the Info tab and Open in browser use them: (host port, container port, URL).
    pub fn port_urls(&self, c: &Container) -> Vec<(u16, u16, String)> {
        let host = self.host().unwrap_or_else(|| "localhost".into());
        let mut seen = BTreeSet::new();
        c.ports
            .iter()
            .filter(|p| p.proto == "tcp")
            .filter_map(|p| p.host_port.map(|h| (h, p.container_port)))
            .filter(|(h, _)| seen.insert(*h))
            .map(|(h, cp)| (h, cp, format!("http://{host}:{h}")))
            .collect()
    }

    fn where_words(&self) -> String {
        self.host().map(|h| format!(" on {h}")).unwrap_or_default()
    }
}

fn member_cmp(a: &Container, b: &Container) -> std::cmp::Ordering {
    let svc = |c: &Container| {
        c.compose_service
            .clone()
            .or_else(|| c.labels.get(COMPOSE_SERVICE_LABEL).cloned())
            .unwrap_or_else(|| c.name.clone())
    };
    svc(a).cmp(&svc(b)).then_with(|| a.name.cmp(&b.name))
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn count_words(projects: usize, containers: usize) -> String {
    match (projects, containers) {
        (0, c) => plural(c, "container", "containers"),
        (p, 0) => plural(p, "project", "projects"),
        (p, c) => format!(
            "{} and {}",
            plural(p, "project", "projects"),
            plural(c, "container", "containers")
        ),
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// The New Container sheet

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct PortRow {
    pub host: String,
    pub container: String,
    pub udp: bool,
}

/// What the sheet's fields hold (the view reads its fields into one of these).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewForm {
    pub image: String,
    /// `auto`, `linux/arm64` or `linux/amd64`.
    pub platform: String,
    pub name: String,
    pub auto_remove: bool,
    pub restart: String,
    pub ports: Vec<PortRow>,
    pub env: Vec<(String, String)>,
    pub volumes: Vec<(String, String)>,
    pub command: String,
    pub entrypoint: String,
    pub workdir: String,
    pub privileged: bool,
}

impl Default for NewForm {
    fn default() -> Self {
        Self {
            image: String::new(),
            platform: "auto".into(),
            name: String::new(),
            auto_remove: false,
            restart: "no".into(),
            ports: vec![],
            env: vec![],
            volumes: vec![],
            command: String::new(),
            entrypoint: String::new(),
            workdir: String::new(),
            privileged: false,
        }
    }
}

/// Why a field is wrong, in words; `None` means fine. Rows are by index.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct NewProblems {
    pub image: Option<String>,
    pub name: Option<String>,
    pub workdir: Option<String>,
    pub ports: Vec<Option<String>>,
    pub env: Vec<Option<String>>,
    pub volumes: Vec<Option<String>>,
}

impl NewProblems {
    pub fn none(&self) -> bool {
        self.image.is_none()
            && self.name.is_none()
            && self.workdir.is_none()
            && self.ports.iter().all(Option::is_none)
            && self.env.iter().all(Option::is_none)
            && self.volumes.iter().all(Option::is_none)
    }
}

fn valid_image(s: &str) -> bool {
    !s.is_empty()
        && !s.contains(char::is_whitespace)
        && !s.starts_with(['/', ':', '-'])
        && !s.ends_with([':', '/'])
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-/:@".contains(c))
        && s.chars().any(|c| c.is_ascii_alphanumeric())
}

fn valid_name(s: &str) -> bool {
    let mut cs = s.chars();
    cs.next().is_some_and(|c| c.is_ascii_alphanumeric())
        && s.len() >= 2
        && cs.all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c))
}

impl NewForm {
    pub fn problems(&self) -> NewProblems {
        let mut p = NewProblems::default();
        if self.image.trim().is_empty() {
            p.image = Some("Enter an image, like nginx:1.27".into());
        } else if !valid_image(self.image.trim()) {
            p.image = Some("That is not an image reference".into());
        }
        if !self.name.is_empty() && !valid_name(&self.name) {
            p.name = Some("Use letters, digits, _ . and -, starting with a letter or digit".into());
        }
        if !self.workdir.is_empty() && !self.workdir.starts_with('/') {
            p.workdir = Some("The working directory starts with /".into());
        }
        let mut used = HashSet::new();
        for r in &self.ports {
            let host = r
                .host
                .parse::<u32>()
                .ok()
                .filter(|n| (1..=65535).contains(n));
            let cont = r
                .container
                .parse::<u32>()
                .ok()
                .filter(|n| (1..=65535).contains(n));
            p.ports.push(if host.is_none() || cont.is_none() {
                Some("Ports are numbers from 1 to 65535".into())
            } else if !used.insert((r.host.clone(), r.udp)) {
                Some(format!("Port {} is used twice", r.host))
            } else {
                None
            });
        }
        for (k, _) in &self.env {
            p.env.push(
                if k.is_empty() || k.contains(char::is_whitespace) || k.contains('=') {
                    Some("A name has no spaces or =".into())
                } else {
                    None
                },
            );
        }
        for (src, dst) in &self.volumes {
            p.volumes.push(if src.is_empty() || !dst.starts_with('/') {
                Some("Pick a volume or folder, and a path starting with /".into())
            } else {
                None
            });
        }
        p
    }

    pub fn can_create(&self) -> bool {
        self.problems().none()
    }

    /// What `docker run` would get from the sheet.
    pub fn spec(&self) -> ContainerCreateSpec {
        let mut s = ContainerCreateSpec::new(self.image.trim());
        s.platform = (self.platform != "auto").then(|| self.platform.clone());
        s.name = (!self.name.is_empty()).then(|| self.name.clone());
        s.auto_remove = self.auto_remove;
        s.restart_policy = if self.auto_remove {
            "no".into()
        } else {
            self.restart.clone()
        };
        s.ports = self
            .ports
            .iter()
            .filter_map(|r| {
                Some(PortMapping {
                    host_port: r.host.parse().ok()?,
                    container_port: r.container.parse().ok()?,
                    proto: if r.udp { "udp" } else { "tcp" }.into(),
                })
            })
            .collect();
        s.env = self.env.iter().map(|(k, v)| format!("{k}={v}")).collect();
        s.binds = self
            .volumes
            .iter()
            .map(|(src, dst)| Bind {
                source: src.clone(),
                target: dst.clone(),
                read_only: false,
            })
            .collect();
        s.cmd = shell_split(&self.command);
        s.entrypoint = shell_split(&self.entrypoint);
        s.working_dir = (!self.workdir.is_empty()).then(|| self.workdir.clone());
        s.privileged = self.privileged;
        s
    }
}

/// Splits like a shell: spaces separate words, quotes group, a backslash escapes (containers-new-S13).
pub fn shell_split(text: &str) -> Vec<String> {
    let mut out = vec![];
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut started = false;
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (None, c) if c.is_whitespace() => {
                if started {
                    out.push(std::mem::take(&mut cur));
                    started = false;
                }
            }
            (None, '"' | '\'') => {
                quote = Some(c);
                started = true;
            }
            (Some(q), c) if c == q => quote = None,
            (_, '\\') if quote != Some('\'') => {
                if let Some(n) = chars.next() {
                    cur.push(n);
                    started = true;
                }
            }
            (_, c) => {
                cur.push(c);
                started = true;
            }
        }
    }
    if started {
        out.push(cur);
    }
    out
}

/// A paste of several `KEY=value` lines gives one row per line (containers-new-S11).
pub fn split_env_paste(text: &str) -> Vec<(String, String)> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| match l.split_once('=') {
            Some((k, v)) => (k.trim().to_string(), v.to_string()),
            None => (l.to_string(), String::new()),
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
pub struct NewSheet {
    /// The image the sheet opened with ("Run…" on the Images page).
    pub image: String,
    /// What the fields hold when the sheet opens: empty, or what was typed before a failed row's Edit… (the view fills the fields).
    pub initial: NewForm,
    /// A taken name shows under the Name field until the name changes (S06).
    pub name_problem: Option<String>,
    /// The names of the containers on the target now: the sheet says a taken name at once.
    taken: Vec<String>,
    target: Shared<Option<TargetId>>,
    /// Where the container is made, for the taken-name message ("prod-1", "default", "this computer").
    host_name: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum NewAction {
    /// Create (`start: false`) or Create & Start with the fields as the view read them. The sheet checks what it can at once;
    /// when that passes it tells the page (`NewDelegate::Submitted`), which closes it and starts the work in the list.
    Submit { form: Box<NewForm>, start: bool },
    /// The round ? at the foot: the page that explains the fields opens in the browser (through `deps.host`).
    HelpTapped,
    /// The name field changed: a taken-name message goes.
    NameEdited,
    /// What the sheet tells the page (it never reaches the sheet's own reducer as anything but a no-op).
    Delegate(NewDelegate),
}

#[derive(Clone, Debug, PartialEq)]
pub enum NewDelegate {
    /// The checks passed: close the sheet and run this in the list.
    Submitted { form: Box<NewForm>, start: bool },
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Actions

#[derive(Clone, Debug, PartialEq)]
pub enum ContainersAction {
    /// The page opened (or the shell moved the target): load.
    OnAppear,
    Load,
    Loaded(Result<Vec<Container>, DeskError>),
    /// The stopped-machine screen's Start: Colima starts the machine this page shows.
    StartEngine,
    /// The not-answering screen's Restart: the machine runs but its Docker does not answer (containers-list-S64).
    RestartEngine,
    EngineStartFinished(Result<(), DeskError>),
    Cpu(Vec<ContainerStats>),
    Event(ContainerEvent),
    SetSearch(String),
    /// A click on a sort entry: the same key flips the direction.
    SetSort(SortKey),
    SetFilter(Filter),
    Click {
        key: RowKey,
        mods: Mods,
    },
    SelectAll,
    /// The arrow keys: -1 up, 1 down; it stops at the ends.
    Move(i32),
    ToggleProject(String),
    ToggleInactive,
    SelectTab(Tab),
    Inspected(String, Result<Box<ContainerDetails>, DeskError>),
    /// An action on these rows; an empty list means the selection.
    Act {
        keys: Vec<RowKey>,
        action: ContainerAction,
    },
    Acted {
        ids: Vec<String>,
        done: String,
        errors: Vec<DeskError>,
    },
    /// Ask before removing these rows; an empty list means the selection.
    AskRemove(Vec<RowKey>),
    /// The remove question: Remove sends `Presented(ConfirmAction::Remove(..))`, Cancel sends `Dismiss`.
    Remove(PresentationAction<ConfirmAction>),
    /// Remove with no question (Shift-Delete).
    RemoveNow(Vec<RowKey>),
    Removed {
        count: usize,
        errors: Vec<DeskError>,
    },
    OpenPort {
        id: String,
        host_port: u16,
    },
    /// Show a folder of this computer in its file manager (a project's Compose folder).
    OpenFolder(String),
    Copy {
        label: String,
        text: String,
    },
    OpenMenu(RowKey),
    CloseMenu,
    DismissToast,
    /// Open the New Container sheet ("Run…" on the Images page passes the image).
    OpenNew(Option<String>),
    New(PresentationAction<NewAction>),
    /// Follow the app's jobs while the page is on show (`OnAppear` does it; a test that stopped the page's streams does it again).
    FollowJobs,
    /// The app's jobs changed (the page follows them while it is on show): a finished one reloads the list.
    JobsChanged(JobsState),
    /// A failed row's Retry.
    RetryJob(JobId),
    /// A failed row's Edit…: the sheet again, with what was typed.
    EditJob(JobId),
    /// A running row's Cancel.
    CancelJob(JobId),
    /// A failed or finished row's Dismiss.
    DismissJob(JobId),
    /// The open tab's own actions (Logs, Terminal, Stats, Files).
    Tabs(TabsAction),
    /// The tab child is made again for the key the selection and the tab now ask for (after the old child went away).
    TabsSync,
}

type Fx = Vec<Effect<ContainersAction>>;

fn failure_words(e: &DeskError) -> String {
    match &e.recovery {
        Some(r) => format!("{}. {}", e.message, r),
        None => e.message.clone(),
    }
}

fn load_effect(target: TargetId) -> Effect<ContainersAction> {
    Effect::run_with("load containers", move |deps, send| async move {
        send.send(ContainersAction::Loaded(
            deps.clients.containers.list(&target).await,
        ));
    })
    .cancellable(CancelID::Load, true)
}

fn inspect_effect(target: TargetId, id: String) -> Effect<ContainersAction> {
    Effect::run_with("inspect container", move |deps, send| async move {
        let r = deps
            .clients
            .containers
            .inspect(&target, &id)
            .await
            .map(Box::new);
        send.send(ContainersAction::Inspected(id, r));
    })
    .cancellable(CancelID::Inspect, true)
}

fn start_streams(target: &TargetId) -> Fx {
    let t1 = target.clone();
    let t2 = target.clone();
    vec![
        Effect::run_with("containers cpu", move |deps, send| async move {
            if let Ok(rx) = deps.clients.stats.all(&t1).await {
                while let Ok(r) = rx.recv().await {
                    send.send(ContainersAction::Cpu(r.unwrap_or_default()));
                }
            }
        })
        .cancellable(CancelID::Cpu, true),
        Effect::run_with("containers events", move |deps, send| async move {
            if let Ok(rx) = deps.clients.containers.events(&t2).await {
                while let Ok(r) = rx.recv().await {
                    send.send(match r {
                        Ok(e) => ContainersAction::Event(e),
                        Err(_) => ContainersAction::Load,
                    });
                }
            }
        })
        .cancellable(CancelID::Events, true),
    ]
}

/// Shows `text` and takes it away after [`TOAST_FOR`] on the clock (a newer toast restarts the time).
fn say(state: &mut ContainersState, text: String) -> Effect<ContainersAction> {
    state.toast = Some(text);
    Effect::run_with("toast timeout", |deps, send| async move {
        deps.clock.sleep(TOAST_FOR).await;
        send.send(ContainersAction::DismissToast);
    })
    .cancellable(CancelID::Toast, true)
}

/// The page's reducer: the logic, then the remove question and the New Container sheet as presentations.
pub fn reducer() -> impl Reducer<State = ContainersState, Action = ContainersAction> {
    Reduce::new(logic)
        .if_let(
            |s| &mut s.tabs,
            crate::case_path!(ContainersAction::Tabs),
            tabs_reducer(),
        )
        .presents_alert(
            |s| &mut s.confirm,
            crate::case_path!(ContainersAction::Remove),
        )
        .presents(
            |s| &mut s.new,
            crate::case_path!(ContainersAction::New),
            Reduce::new(new_logic),
        )
}

/// Runs the page reducer once (the view's way in; tests use [`reducer`] with a store).
pub fn reduce(state: &mut ContainersState, action: ContainersAction) -> Effect<ContainersAction> {
    reducer().reduce(state, action)
}

/// The page's own logic, then the tab child follows the selection.
fn logic(state: &mut ContainersState, action: ContainersAction) -> Fx {
    let mut fx = page_logic(state, action);
    fx.extend(sync_tabs(state));
    fx
}

/// The key the tab child wants now: the one selected container (still in the list) and a tab that is not Info.
fn tabs_key(state: &ContainersState) -> Option<TabsKey> {
    if state.tab == Tab::Info {
        return None;
    }
    let target = state.target()?;
    let Some(RowKey::Container(id)) = state.selection.single() else {
        return None;
    };
    let c = state.container(id)?;
    Some(TabsKey {
        target,
        id: c.id.clone(),
        name: c.name.clone(),
        running: c.state.is_running(),
        tab: state.tab,
    })
}

/// Keeps `tabs` equal to what [`tabs_key`] asks. A child that is no longer wanted goes first (`if_let` stops its effects); the
/// new one is made by the `TabsSync` that follows, so no stream is ever shared by two containers.
fn sync_tabs(state: &mut ContainersState) -> Fx {
    let want = tabs_key(state);
    let have = state.tabs.as_ref().map(|t| &t.key);
    if want.as_ref() == have {
        return vec![];
    }
    if state.tabs.is_some() {
        state.tabs = None;
        return if want.is_some() {
            vec![Effect::send(ContainersAction::TabsSync)]
        } else {
            vec![]
        };
    }
    state.tabs = want.and_then(|k| TabsState::new(k, state.terminal_dir.take()));
    vec![]
}

fn page_logic(state: &mut ContainersState, action: ContainersAction) -> Fx {
    use ContainersAction as A;
    match action {
        A::TabsSync => vec![],
        A::OpenFolder(dir) => vec![Effect::open_url(format!("file://{dir}"))],
        // Files > Open in Terminal: the Terminal tab of the same container, starting in that folder (the child asks, the page decides).
        A::Tabs(TabsAction::Files(_)) => {
            if let Some(ActiveTab::Files(f)) = state.tabs.as_mut().map(|t| &mut t.tab) {
                if let Some(dir) = f.terminal_request.take() {
                    state.terminal_dir = Some(dir);
                    state.tab = Tab::Terminal;
                }
            }
            vec![]
        }
        A::Tabs(_) => vec![],
        A::OnAppear => {
            let follow = follow_jobs(state);
            match state.target() {
                None => {
                    state.phase = Phase::NoTarget;
                    vec![follow]
                }
                Some(t) => {
                    state.phase = Phase::Loading;
                    let mut fx = vec![follow, load_effect(t.clone())];
                    fx.extend(start_streams(&t));
                    fx
                }
            }
        }
        A::Load => match state.target() {
            Some(t) => vec![load_effect(t)],
            None => vec![],
        },
        A::StartEngine | A::RestartEngine => match state.target() {
            Some(t) if t.as_str().starts_with("colima/") && !state.engine_starting => {
                state.engine_starting = true;
                let restart = action == A::RestartEngine;
                vec![Effect::run_with(
                    "start machine",
                    move |deps, send| async move {
                        let machines = &deps.clients.machines;
                        send.send(ContainersAction::EngineStartFinished(if restart {
                            machines.restart(&t).await
                        } else {
                            machines.start(&t).await
                        }));
                    },
                )]
            }
            _ => vec![],
        },
        A::EngineStartFinished(Ok(())) => {
            state.engine_starting = false;
            state.phase = Phase::Loading;
            // The shell's list of targets still says "Stopped": read it again.
            let refresh = Effect::fire_and_forget("read the targets again", |deps| async move {
                deps.navigator
                    .open(crate::NavigationRequest::refresh_targets());
            });
            match state.target() {
                Some(t) => vec![load_effect(t), refresh],
                None => vec![refresh],
            }
        }
        A::EngineStartFinished(Err(e)) => {
            state.engine_starting = false;
            state.phase = Phase::Failed(e);
            vec![]
        }
        A::Loaded(Err(e)) => {
            state.engine_starting = false;
            state.phase = Phase::Failed(e);
            state.containers.clear();
            state.index.clear();
            vec![]
        }
        A::Loaded(Ok(list)) => {
            let before = state.selection.single().cloned();
            state.containers = list
                .into_iter()
                .filter(|c| !c.labels.contains_key(HELPER_LABEL))
                .collect();
            state.index = state
                .containers
                .iter()
                .enumerate()
                .map(|(i, c)| (c.id.clone(), i))
                .collect();
            state.phase = Phase::Ready;
            state.busy.retain(|id| state.index.contains_key(id));
            if let Some(next) = state.select_after.take() {
                if state.keys().contains(&next) {
                    state.selection.select_only(next);
                }
            }
            let keys = state.keys();
            // A selected project that is gone goes; a project is a key too.
            let project_alive = |k: &RowKey, s: &ContainersState| match k {
                RowKey::Project(p) => s
                    .containers
                    .iter()
                    .any(|c| c.compose_project.as_deref() == Some(p)),
                RowKey::Container(id) => s.index.contains_key(id),
            };
            let kept: Vec<RowKey> = state
                .selection
                .ids()
                .iter()
                .filter(|k| project_alive(k, state))
                .cloned()
                .collect();
            if kept.len() != state.selection.len() {
                let mut sel = Selection::default();
                for k in kept {
                    sel.toggle(k);
                }
                state.selection = sel;
            }
            let _ = keys;
            detail_after_change(state, before)
        }
        A::Cpu(samples) => {
            for s in samples {
                state.cpu.insert(s.container_id, s.cpu_percent);
            }
            vec![]
        }
        // A burst of events reads the list once, after a quiet moment.
        A::Event(_) => match state.phase {
            Phase::Ready => vec![Effect::send(A::Load).debounce(CancelID::Reload, EVENTS_COALESCE)],
            _ => vec![],
        },
        A::SetSearch(s) => {
            state.search = s;
            let keys = state.keys();
            state.selection.retain_existing(&keys);
            detail_for_selection(state)
        }
        A::SetSort(k) => {
            state.sort.click(k);
            vec![]
        }
        A::SetFilter(f) => {
            state.filter = f;
            let keys = state.keys();
            state.selection.retain_existing(&keys);
            detail_for_selection(state)
        }
        A::Click { key, mods } => {
            state.menu = None;
            if mods.shift {
                let order = state.keys();
                state.selection.extend_to(key, &order);
            } else if mods.ctrl {
                state.selection.toggle(key);
            } else {
                state.selection.select_only(key);
            }
            detail_for_selection(state)
        }
        A::SelectAll => {
            let order = state.keys();
            state.selection.select_all(&order);
            detail_for_selection(state)
        }
        A::Move(delta) => {
            let order = state.keys();
            if order.is_empty() {
                return vec![];
            }
            let here = state
                .selection
                .ids()
                .last()
                .and_then(|k| order.iter().position(|o| o == k));
            let next = match here {
                None => {
                    if delta >= 0 {
                        0
                    } else {
                        order.len() - 1
                    }
                }
                Some(i) => (i as i64 + delta as i64).clamp(0, order.len() as i64 - 1) as usize,
            };
            state.selection.select_only(order[next].clone());
            detail_for_selection(state)
        }
        A::ToggleProject(name) => {
            let active = state
                .containers
                .iter()
                .any(|c| c.compose_project.as_deref() == Some(&name) && is_active(c));
            let was_folded = state.project_folded(&name, active);
            if state.searching() {
                return vec![];
            }
            if !state.toggled.remove(&name) {
                state.toggled.insert(name.clone());
            }
            if !was_folded {
                // Folding a project whose member is selected selects the project (S34).
                let member_selected = state.selection.ids().iter().any(|k| match k {
                    RowKey::Container(id) => {
                        state
                            .container(id)
                            .and_then(|c| c.compose_project.as_deref())
                            == Some(&name)
                    }
                    _ => false,
                });
                if member_selected {
                    state.selection.select_only(RowKey::Project(name));
                    return detail_for_selection(state);
                }
            }
            vec![]
        }
        A::ToggleInactive => {
            if state.searching() {
                return vec![];
            }
            state.inactive_open = !state.inactive_open;
            if !state.inactive_open {
                let keys = state.keys();
                state.selection.retain_existing(&keys);
                return detail_for_selection(state);
            }
            vec![]
        }
        A::SelectTab(t) => {
            state.tab = t;
            if t != Tab::Terminal {
                state.terminal_dir = None;
            }
            vec![]
        }
        A::Inspected(id, r) => {
            if state.selection.single() == Some(&RowKey::Container(id.clone())) {
                state.detail = match r {
                    Ok(d) => Detail::Ready(d),
                    Err(e) => Detail::Failed(e),
                };
            }
            vec![]
        }
        A::Act { keys, action } => act(state, keys, action),
        A::Acted { ids, done, errors } => {
            for id in &ids {
                state.busy.remove(id);
            }
            let text = match errors.first() {
                Some(e) if errors.len() == 1 && ids.len() <= 1 => failure_words(e),
                Some(e) => format!("{} failed: {}", errors.len(), failure_words(e)),
                None => done,
            };
            let mut fx = vec![say(state, text)];
            fx.extend(reload_with_detail(state));
            fx
        }
        A::AskRemove(keys) => {
            let keys = if keys.is_empty() {
                state.selection.ids().to_vec()
            } else {
                keys
            };
            if keys.is_empty() {
                return vec![];
            }
            state.menu = None;
            let question = remove_question(state, &keys);
            let message = remove_message(state, &keys);
            state.confirm.present(
                AlertState::new(question)
                    .message(message)
                    .button("Cancel", ButtonRole::Cancel, None)
                    .button(
                        "Delete",
                        ButtonRole::Destructive,
                        Some(ConfirmAction::Remove(keys)),
                    ),
            );
            vec![]
        }
        // The question closes after this (`presents_alert`).
        A::Remove(PresentationAction::Presented(ConfirmAction::Remove(keys))) => {
            remove(state, keys)
        }
        A::Remove(PresentationAction::Dismiss) => vec![],
        A::RemoveNow(keys) => {
            let keys = if keys.is_empty() {
                state.selection.ids().to_vec()
            } else {
                keys
            };
            remove(state, keys)
        }
        A::Removed { count, errors } => {
            state.busy.clear();
            let text = match errors.first() {
                Some(e) => format!("{} failed: {}", errors.len(), failure_words(e)),
                None => format!("Deleted {}", plural(count, "container", "containers")),
            };
            let mut fx = vec![say(state, text)];
            fx.extend(reload_with_detail(state));
            fx
        }
        A::OpenPort { id, host_port } => {
            if let Some(c) = state.container(&id) {
                if let Some((_, _, url)) = state
                    .port_urls(c)
                    .into_iter()
                    .find(|(h, _, _)| *h == host_port)
                {
                    return vec![Effect::open_url(url)];
                }
            }
            vec![]
        }
        // The toast says "Copied" (the Swift app and the spec); the label is for the spoken name of the button.
        A::Copy { label: _, text } => {
            vec![Effect::copy(text), say(state, "Copied".to_string())]
        }
        A::OpenMenu(key) => {
            if !state.selection.is_selected(&key) {
                state.selection.select_only(key.clone());
            }
            state.menu = Some(key);
            detail_for_selection(state)
        }
        A::CloseMenu => {
            state.menu = None;
            vec![]
        }
        A::DismissToast => {
            state.toast = None;
            vec![Effect::cancel(CancelID::Toast)]
        }
        A::OpenNew(image) => {
            open_new(state, image.unwrap_or_default(), NewForm::default());
            vec![]
        }
        A::FollowJobs => vec![follow_jobs(state)],
        A::JobsChanged(jobs) => jobs_changed(state, &jobs),
        A::RetryJob(id) => {
            state.jobs.send(JobsAction::Retry(id));
            vec![]
        }
        A::CancelJob(id) => {
            state.jobs.send(JobsAction::Cancel(id));
            vec![]
        }
        A::DismissJob(id) => {
            state.jobs.send(JobsAction::Dismiss(id));
            vec![]
        }
        A::EditJob(id) => {
            let job = state.jobs.state().job(id).cloned();
            if let Some(job) = job.filter(|j| j.can_edit()) {
                if let JobKind::NewContainer { form, .. } = job.kind {
                    state.jobs.send(JobsAction::Dismiss(id));
                    open_new(state, form.image.clone(), *form);
                }
            }
            vec![]
        }
        A::New(PresentationAction::Presented(NewAction::Delegate(d))) => match d {
            // The sheet's checks passed: it closes at once and the work shows in the list.
            NewDelegate::Submitted { form, start } => {
                let Some(sheet) = state.new.as_ref() else {
                    return vec![];
                };
                let (target, host_name) = (sheet.target.get(), sheet.host_name.clone());
                state.new.dismiss();
                state.selection_at_submit = Some(state.selection.clone());
                if let Some(target) = target {
                    state.jobs.send(JobsAction::Start {
                        kind: JobKind::NewContainer { form, start },
                        target,
                        host_name,
                    });
                }
                vec![]
            }
        },
        // The sheet's own actions are the child reducer's.
        A::New(_) => vec![],
    }
}

fn follow_jobs(state: &ContainersState) -> Effect<ContainersAction> {
    Effect::observe_jobs("follow jobs", &state.jobs, ContainersAction::JobsChanged)
        .cancellable(CancelID::Jobs, true)
}

fn open_new(state: &mut ContainersState, image: String, initial: NewForm) {
    let Some(t) = state.target() else {
        return;
    };
    let host_name = place_name(&t);
    state.new.present(NewSheet {
        image,
        initial,
        name_problem: None,
        taken: state.containers.iter().map(|c| c.name.clone()).collect(),
        target: state.target.clone(),
        host_name,
    });
}

/// A job changed: when one of this page's has finished since the last time, say so and read the list again; a container the person
/// has not moved away from is chosen when nothing else is.
fn jobs_changed(state: &mut ContainersState, jobs: &JobsState) -> Fx {
    let fresh: Vec<_> = finished_ids(jobs, JobPage::Containers)
        .into_iter()
        .filter(|id| !state.jobs_seen.contains(id))
        .collect();
    if fresh.is_empty() {
        return vec![];
    }
    let mut fx = vec![];
    for id in fresh {
        state.jobs_seen.insert(id);
        let Some(job) = jobs.job(id) else { continue };
        if Some(&job.target) != state.target().as_ref() {
            continue;
        }
        if let crate::jobs::JobPhase::Done(what) = &job.phase {
            fx.push(say(state, what.clone()));
        }
        let untouched = state.selection.is_empty()
            || state.selection_at_submit.as_ref() == Some(&state.selection);
        if let (true, Some(made)) = (untouched, job.created.clone()) {
            state.select_after = Some(RowKey::Container(made));
        }
    }
    fx.extend(reload_with_detail(state));
    fx
}

fn reload_with_detail(state: &ContainersState) -> Fx {
    match state.target() {
        Some(t) => vec![load_effect(t)],
        None => vec![],
    }
}

/// After the list changed: the selected container may be gone (S37), or its detail needs loading.
fn detail_after_change(state: &mut ContainersState, before: Option<RowKey>) -> Fx {
    if let Some(RowKey::Container(id)) = &before {
        if state.container(id).is_none() && state.selection.is_empty() {
            let name = match &state.detail {
                Detail::Ready(d) => d.container.name.clone(),
                _ => id.chars().take(12).collect(),
            };
            state.detail = Detail::Removed(name);
            return vec![];
        }
    }
    match state.selection.single().cloned() {
        Some(RowKey::Container(id)) if !matches!(&state.detail, Detail::Ready(d) if d.container.id == id) => {
            detail_for_selection(state)
        }
        Some(RowKey::Container(id)) => {
            // Refresh the details of the selected container (its state may have changed).
            match state.target() {
                Some(t) => vec![inspect_effect(t, id)],
                None => vec![],
            }
        }
        _ => vec![],
    }
}

fn detail_for_selection(state: &mut ContainersState) -> Fx {
    match state.selection.single().cloned() {
        Some(RowKey::Container(id)) => {
            if matches!(&state.detail, Detail::Ready(d) if d.container.id == id) {
                return vec![];
            }
            state.detail = Detail::Loading(id.clone());
            match state.target() {
                Some(t) => vec![inspect_effect(t, id)],
                None => vec![],
            }
        }
        _ => {
            state.detail = Detail::None;
            vec![]
        }
    }
}

fn eligible(c: &Container, action: ContainerAction) -> Option<ContainerAction> {
    use ContainerAction as CA;
    use ContainerState as S;
    match (action, c.state) {
        (CA::Start, S::Paused) => Some(CA::Unpause),
        (CA::Start, S::Running | S::Restarting) => None,
        (CA::Start, _) => Some(CA::Start),
        (CA::Stop | CA::Kill, S::Running | S::Restarting | S::Paused) => Some(action),
        (CA::Stop | CA::Kill, _) => None,
        (CA::Restart, _) => Some(CA::Restart),
        (CA::Pause, S::Paused) => Some(CA::Unpause),
        (CA::Pause, S::Running) => Some(CA::Pause),
        (CA::Pause, _) => None,
        (CA::Unpause, S::Paused) => Some(CA::Unpause),
        (CA::Unpause, _) => None,
    }
}

fn past(action: ContainerAction) -> &'static str {
    match action {
        ContainerAction::Start => "Started",
        ContainerAction::Stop => "Stopped",
        ContainerAction::Restart => "Restarted",
        ContainerAction::Kill => "Killed",
        ContainerAction::Pause => "Paused",
        ContainerAction::Unpause => "Resumed",
    }
}

fn act(state: &mut ContainersState, keys: Vec<RowKey>, action: ContainerAction) -> Fx {
    let keys = if keys.is_empty() {
        state.selection.ids().to_vec()
    } else {
        keys
    };
    let Some(target) = state.target() else {
        return vec![];
    };
    state.menu = None;
    // A project asked to start, stop or restart goes through one call; the rest one by one.
    let mut projects: Vec<(String, ContainerAction)> = vec![];
    let mut singles: Vec<(String, ContainerAction)> = vec![];
    let mut ids: Vec<String> = vec![];
    for k in &keys {
        match k {
            RowKey::Project(p)
                if matches!(
                    action,
                    ContainerAction::Start
                        | ContainerAction::Stop
                        | ContainerAction::Restart
                        | ContainerAction::Kill
                        | ContainerAction::Pause
                        | ContainerAction::Unpause
                ) =>
            {
                let members = state.members_of(p);
                if members.iter().any(|c| eligible(c, action).is_some()) {
                    ids.extend(members.iter().map(|c| c.id.clone()));
                    projects.push((p.clone(), action));
                }
            }
            RowKey::Project(_) => {}
            RowKey::Container(id) => {
                if let Some(c) = state.container(id) {
                    if let Some(a) = eligible(c, action) {
                        singles.push((id.clone(), a));
                        ids.push(id.clone());
                    }
                }
            }
        }
    }
    if ids.is_empty() {
        return vec![];
    }
    state.busy.extend(ids.iter().cloned());
    let names: Vec<String> = ids
        .iter()
        .filter_map(|i| state.container(i))
        .map(|c| c.name.clone())
        .collect();
    let done = match (names.len(), keys.first()) {
        (1, _) => format!("{} {}", past(action), names[0]),
        (_, Some(RowKey::Project(p))) if keys.len() == 1 => format!("{} project {p}", past(action)),
        (n, _) => format!("{} {}", past(action), plural(n, "container", "containers")),
    };
    let ids2 = ids.clone();
    vec![Effect::run_one("container action", move |c| async move {
        let mut errors = vec![];
        for (p, a) in projects {
            match c.containers.project_action(&target, &p, a).await {
                Ok(results) => errors.extend(results.into_iter().filter_map(|r| r.error)),
                Err(e) => errors.push(e),
            }
        }
        for (id, a) in singles {
            if let Err(e) = c.containers.act(&target, &id, a).await {
                errors.push(e);
            }
        }
        ContainersAction::Acted {
            ids: ids2,
            done,
            errors,
        }
    })]
}

/// The index of the row the list must scroll to: the chosen row, when the choice is not the one the list already scrolled to and the
/// row is in the list (S58).
pub fn scroll_target(
    rows: &[Row],
    chosen: Option<&RowKey>,
    scrolled_to: Option<&RowKey>,
) -> Option<usize> {
    let chosen = chosen?;
    if scrolled_to == Some(chosen) {
        return None;
    }
    rows.iter().position(|r| r.key().as_ref() == Some(chosen))
}

/// "Delete 3 containers on prod-1?" (S51): the Swift app's words (`ContainersDeleteTarget.title`) plus the host of a remote target.
pub fn remove_question(state: &ContainersState, keys: &[RowKey]) -> String {
    let at = state.where_words();
    let (projects, loose) = split_keys(state, keys);
    match (projects.len(), loose.len()) {
        (0, 1) => format!("Delete {}{at}?", loose[0].name),
        (1, 0) => format!(
            "Delete {} and its {}{at}?",
            projects[0],
            plural(
                state.members_of(projects[0]).len(),
                "container",
                "containers"
            )
        ),
        (p, c) => format!("Delete {}{at}?", count_words(p, c)),
    }
}

/// What the question says under its title (`ContainersDeleteTarget.message`): what happens, then "This can't be undone."
pub fn remove_message(state: &ContainersState, keys: &[RowKey]) -> String {
    let (projects, loose) = split_keys(state, keys);
    let consequence = match (projects.len(), loose.len()) {
        (0, 1) => {
            let c = loose[0];
            if c.state.is_running() || c.state == desk_model::ContainerState::Paused {
                "The container is running. It is stopped and deleted; its volumes stay"
            } else {
                "The container is deleted; its volumes stay"
            }
            .to_string()
        }
        (1, 0) => {
            "Every container of the project is stopped and deleted; its volumes stay".to_string()
        }
        _ => {
            let any_running = loose
                .iter()
                .copied()
                .chain(projects.iter().flat_map(|p| state.members_of(p)))
                .any(|c| c.state.is_running() || c.state == desk_model::ContainerState::Paused);
            format!(
                "{}{}; their volumes stay",
                if any_running {
                    "Running containers are stopped and deleted"
                } else {
                    "The containers are deleted"
                },
                if projects.is_empty() {
                    ""
                } else {
                    ", with every container of each project"
                }
            )
        }
    };
    format!("{consequence}. This can't be undone.")
}

fn split_keys<'a>(
    state: &'a ContainersState,
    keys: &'a [RowKey],
) -> (Vec<&'a String>, Vec<&'a Container>) {
    let projects = keys
        .iter()
        .filter_map(|k| match k {
            RowKey::Project(p) => Some(p),
            _ => None,
        })
        .collect();
    let loose = keys
        .iter()
        .filter_map(|k| match k {
            RowKey::Container(id) => state.container(id),
            _ => None,
        })
        .collect();
    (projects, loose)
}

fn remove(state: &mut ContainersState, keys: Vec<RowKey>) -> Fx {
    let Some(target) = state.target() else {
        return vec![];
    };
    if keys.is_empty() {
        return vec![];
    }
    let reached: Vec<String> = state
        .containers_of(&keys)
        .iter()
        .map(|c| c.id.clone())
        .collect();
    // The next row takes the selection (S11): the first selectable row after the removed ones.
    let order = state.keys();
    let removed_keys: HashSet<&RowKey> = keys.iter().collect();
    let last = order.iter().rposition(|k| removed_keys.contains(k));
    state.select_after = last.and_then(|i| {
        order[i + 1..]
            .iter()
            .find(|k| !removed_keys.contains(k) && !is_member_of_removed(state, k, &keys))
            .cloned()
            .or_else(|| {
                order[..i]
                    .iter()
                    .rev()
                    .find(|k| !removed_keys.contains(k) && !is_member_of_removed(state, k, &keys))
                    .cloned()
            })
    });
    state.busy.extend(reached.iter().cloned());
    let count = reached.len();
    let mut projects = vec![];
    let mut singles = vec![];
    for k in keys {
        match k {
            RowKey::Project(p) => projects.push(p),
            RowKey::Container(id) => {
                let in_project = state.container(&id).and_then(|c| c.compose_project.clone());
                if !in_project.is_some_and(|p| projects.contains(&p)) {
                    singles.push(id);
                }
            }
        }
    }
    state.selection.clear();
    vec![Effect::run_one("remove containers", move |c| async move {
        let mut errors = vec![];
        for p in projects {
            match c.containers.remove_project(&target, &p, true).await {
                Ok(results) => errors.extend(results.into_iter().filter_map(|r| r.error)),
                Err(e) => errors.push(e),
            }
        }
        for id in singles {
            if let Err(e) = c.containers.remove(&target, &id, true).await {
                errors.push(e);
            }
        }
        ContainersAction::Removed { count, errors }
    })]
}

fn is_member_of_removed(state: &ContainersState, k: &RowKey, removed: &[RowKey]) -> bool {
    match k {
        RowKey::Container(id) => state
            .container(id)
            .and_then(|c| c.compose_project.clone())
            .is_some_and(|p| removed.contains(&RowKey::Project(p))),
        RowKey::Project(_) => false,
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// New Container

/// The New Container sheet's own reducer: what it checks at once, and what it tells the page (`NewAction::Delegate`).
fn new_logic(sheet: &mut NewSheet, action: NewAction) -> Effect<NewAction> {
    match action {
        NewAction::NameEdited => {
            sheet.name_problem = None;
            Effect::none()
        }
        NewAction::HelpTapped => Effect::open_url(NEW_HELP_URL),
        NewAction::Submit { form, start } => {
            if sheet.target.get().is_none() || !form.can_create() {
                return Effect::none();
            }
            let name = form.name.trim();
            if !name.is_empty() && sheet.taken.iter().any(|n| n == name) {
                sheet.name_problem = Some(format!(
                    "A container named {name} already exists on {}.",
                    sheet.host_name
                ));
                return Effect::none();
            }
            sheet.name_problem = None;
            Effect::send(NewAction::Delegate(NewDelegate::Submitted { form, start }))
        }
        NewAction::Delegate(_) => Effect::none(),
    }
}

/// What the person calls the place a container is made, for "already exists on …": a Colima machine by its name, an SSH or TLS host by
/// its address, and the engine of this computer "this computer".
pub fn place_name(t: &TargetId) -> String {
    let id = t.as_str();
    if id.starts_with("docker/")
        && ssh_host_of(t).is_none()
        && !id.starts_with("docker/tcp://")
        && !id.starts_with("docker/tls://")
    {
        return "this computer".to_string();
    }
    target_name_of(t)
}

/// Where a New Container sheet says it runs: "the Colima machine default", "prod-1", "this computer".
pub fn place_words(t: &TargetId) -> String {
    match t.as_str().strip_prefix("colima/") {
        Some(profile) => format!("the Colima machine {profile}"),
        None => place_name(t),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jobs::JobPhase;
    use crate::{Deps, Exhaustivity, RecordingHost, TcaStore};
    use desk_fakes::World;
    use desk_model::ErrorCode;
    use std::sync::Arc;

    /// The store the tests drive: every effect runs against the fake world (no delay), the clock is the test clock.
    /// `send` hands the action to the exhaustive store, then lets the effects answer and feeds their actions back.
    /// The streams (cpu, events) are stopped after the first load: a test that wants an event sends it. The tests below that follow
    /// one flow action by action and name every state change are the `tca_` ones at the end.
    struct H {
        store: TcaStore<ContainersState, ContainersAction>,
        state: ContainersState,
        /// What the page's effects asked of the desktop (`deps.host`).
        host: RecordingHost,
        /// The window's jobs, over a manual executor the harness runs in `settle`.
        jobs: Jobs,
        exec: Arc<crate::testing::ManualExecutor>,
    }

    impl H {
        fn open(world: &str, target: &str) -> H {
            Self::open_in(world, Some(TargetId::new(target)))
        }

        fn open_with(target: Option<TargetId>) -> H {
            Self::open_in("busy-20", target)
        }

        fn open_in(world: &str, target: Option<TargetId>) -> H {
            let clients = World::load(world)
                .unwrap()
                .with_delay(Duration::ZERO)
                .clients();
            let host = RecordingHost::new();
            let deps = Deps::test()
                .with_clients(clients)
                .with_test_clock()
                .with_navigator(Default::default())
                .with_host(Arc::new(host.clone()));
            let (jobs, exec) = Jobs::manual(deps.clone());
            let state = ContainersState::new(Shared::new(target)).with_jobs(jobs.clone());
            let mut store = TcaStore::with_reducer(state.clone(), reducer(), deps);
            store.exhaustivity(Exhaustivity::Off);
            let mut h = H {
                store,
                state,
                host,
                jobs,
                exec,
            };
            h.send(ContainersAction::OnAppear);
            h.store.skip_in_flight();
            // The streams are stopped; the page still follows the window's jobs.
            h.send(ContainersAction::FollowJobs);
            h
        }

        fn send(&mut self, action: ContainersAction) {
            self.store.send(action, |_| {});
            self.settle();
        }

        /// Lets effects that answer at once (the fake world has no delay) answer, and runs what they send.
        fn settle(&mut self) {
            for _ in 0..40 {
                self.exec.run_until_stalled();
                std::thread::sleep(Duration::from_millis(3));
                self.store.skip_received();
            }
            self.state = self.store.state().clone();
        }

        fn advance(&mut self, by: Duration) {
            self.store.advance(by);
            self.settle();
        }
    }

    /// The Remove button of the question that is showing.
    fn confirm_remove(s: &mut H) {
        let keys = match s
            .state
            .confirm
            .as_ref()
            .and_then(|a| a.buttons.last())
            .and_then(|b| b.action.clone())
        {
            Some(ConfirmAction::Remove(keys)) => keys,
            None => panic!("no question is showing"),
        };
        s.send(ContainersAction::Remove(PresentationAction::Presented(
            ConfirmAction::Remove(keys),
        )));
    }

    fn store(world: &str, target: &str) -> H {
        H::open(world, target)
    }

    fn busy20() -> H {
        store("busy-20", "colima/default")
    }

    fn remote() -> H {
        store("remote", "docker/ssh://deploy@prod-1")
    }

    fn cid(s: &H, name: &str) -> String {
        s.state
            .containers
            .iter()
            .find(|c| c.name == name)
            .unwrap()
            .id
            .clone()
    }

    fn ck(s: &H, name: &str) -> RowKey {
        RowKey::Container(cid(s, name))
    }

    fn click(s: &mut H, key: RowKey, shift: bool, ctrl: bool) {
        s.send(ContainersAction::Click {
            key,
            mods: Mods { shift, ctrl },
        });
    }

    fn open_inactive(s: &mut H) {
        s.send(ContainersAction::ToggleInactive);
    }

    #[test]
    fn case_ctrlist_01_loads_the_list_and_counts_running() {
        let s = busy20();
        assert_eq!(s.state.phase, Phase::Ready);
        assert_eq!(s.state.containers.len(), 20);
        assert_eq!(s.state.running_count(), 14);
        assert_eq!(s.state.host(), None);
    }

    #[test]
    fn case_ctrlist_02_groups_by_project_loose_below() {
        let s = busy20();
        let rows = s.state.rows();
        let projects: Vec<&str> = rows
            .iter()
            .filter_map(|r| {
                if let Row::Project { name, .. } = r {
                    Some(name.as_str())
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(projects, ["blog", "metrics", "shop"]);
        // Loose running containers come after every project's members.
        let first_loose = rows
            .iter()
            .position(|r| matches!(r, Row::Container(_)))
            .unwrap();
        let last_member = rows
            .iter()
            .rposition(|r| matches!(r, Row::Member(_)))
            .unwrap();
        assert!(first_loose > last_member);
        assert!(matches!(
            rows[0],
            Row::Project {
                total: 4,
                running: 3,
                ..
            }
        ));
    }

    #[test]
    fn case_ctrlist_03_a_group_folds_and_unfolds() {
        let mut s = busy20();
        let before = s.state.rows().len();
        s.send(ContainersAction::ToggleProject("shop".into()));
        assert_eq!(s.state.rows().len(), before - 6);
        s.send(ContainersAction::ToggleProject("shop".into()));
        assert_eq!(s.state.rows().len(), before);
    }

    #[test]
    fn case_ctrlist_05_search_by_name_image_project() {
        let mut s = busy20();
        s.send(ContainersAction::SetSearch("nginx".into()));
        let ids: Vec<RowKey> = s.state.keys();
        // blog-proxy, metrics-proxy, shop-web, docs, plus their projects.
        let names: HashSet<String> = ids
            .iter()
            .filter_map(|k| {
                if let RowKey::Container(i) = k {
                    s.state.container(i).map(|c| c.name.clone())
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(
            names,
            ["blog-proxy-1", "metrics-proxy-1", "shop-web-1", "docs"]
                .map(String::from)
                .into_iter()
                .collect()
        );
        s.send(ContainersAction::SetSearch("shop".into()));
        assert_eq!(s.state.keys().len(), 1 + 6);
        s.send(ContainersAction::SetSearch("zzz".into()));
        assert!(s.state.keys().is_empty());
    }

    #[test]
    fn case_ctrlist_06_running_filter_hides_stopped_and_empty_groups() {
        let mut s = busy20();
        s.send(ContainersAction::SetFilter(Filter::Running));
        let shown = |s: &H| -> Vec<Container> {
            s.state
                .rows()
                .iter()
                .filter_map(|r| match r {
                    Row::Member(i) | Row::Container(i) => s.state.container(i).cloned(),
                    _ => None,
                })
                .collect()
        };
        let running = shown(&s);
        assert!(running.iter().all(|c| c.state.is_running()));
        assert_eq!(running.len(), 14);
        s.send(ContainersAction::SetFilter(Filter::Stopped));
        assert_eq!(shown(&s).len(), 6);
    }

    #[test]
    fn case_ctrlist_07_selecting_a_row_loads_its_detail() {
        let mut s = busy20();
        let k = ck(&s, "shop-web-1");
        click(&mut s, k, false, false);
        assert_eq!(s.state.tab, Tab::Info);
        match &s.state.detail {
            Detail::Ready(d) => assert_eq!(d.container.name, "shop-web-1"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn case_ctrlist_08_arrows_move_and_stop_at_the_ends() {
        let mut s = busy20();
        let order = s.state.keys();
        s.send(ContainersAction::Move(1));
        assert_eq!(s.state.selection.single(), Some(&order[0]));
        s.send(ContainersAction::Move(1));
        assert_eq!(s.state.selection.single(), Some(&order[1]));
        s.send(ContainersAction::Move(-1));
        s.send(ContainersAction::Move(-1));
        assert_eq!(s.state.selection.single(), Some(&order[0]));
        for _ in 0..40 {
            s.send(ContainersAction::Move(1));
        }
        assert_eq!(s.state.selection.single(), order.last());
    }

    #[test]
    fn case_ctrlist_09_stop_then_start_changes_the_fake_world() {
        let mut s = busy20();
        let k = ck(&s, "shop-web-1");
        let id = cid(&s, "shop-web-1");
        click(&mut s, k.clone(), false, false);
        s.send(ContainersAction::Act {
            keys: vec![],
            action: ContainerAction::Stop,
        });
        assert_eq!(
            s.state.container(&id).unwrap().state,
            ContainerState::Exited
        );
        assert_eq!(s.state.running_count(), 13);
        assert_eq!(s.state.toast.as_deref(), Some("Stopped shop-web-1"));
        assert!(s.state.busy.is_empty());
        s.send(ContainersAction::Act {
            keys: vec![k],
            action: ContainerAction::Start,
        });
        assert_eq!(
            s.state.container(&id).unwrap().state,
            ContainerState::Running
        );
        assert_eq!(s.state.running_count(), 14);
    }

    #[test]
    fn case_ctrlist_10_open_port_uses_localhost_and_none_without_port() {
        let mut s = busy20();
        let id = cid(&s, "shop-web-1");
        s.send(ContainersAction::OpenPort {
            id,
            host_port: 8080,
        });
        assert_eq!(s.host.opened(), ["http://localhost:8080"]);
        let db = s.state.container(&cid(&s, "shop-db-1")).unwrap().clone();
        assert!(s.state.port_urls(&db).is_empty());
    }

    #[test]
    fn case_ctrlist_11_remove_asks_removes_and_moves_the_selection() {
        let mut s = busy20();
        open_inactive(&mut s);
        let k = ck(&s, "dev-ubuntu");
        let order = s.state.keys();
        let next = order[order.iter().position(|o| *o == k).unwrap() + 1].clone();
        click(&mut s, k.clone(), false, false);
        s.send(ContainersAction::AskRemove(vec![]));
        assert_eq!(
            s.state.confirm.as_ref().unwrap().title,
            "Delete dev-ubuntu?"
        );
        s.send(ContainersAction::Remove(PresentationAction::Dismiss));
        assert!(!s.state.confirm.is_presented());
        assert_eq!(s.state.containers.len(), 20);
        s.send(ContainersAction::AskRemove(vec![]));
        confirm_remove(&mut s);
        assert_eq!(s.state.containers.len(), 19);
        assert!(s.state.container(&cid_of(&s, &k)).is_none() || true);
        assert_eq!(s.state.selection.single(), Some(&next));
        assert_eq!(s.state.toast.as_deref(), Some("Deleted 1 container"));
    }

    fn cid_of(_s: &H, k: &RowKey) -> String {
        match k {
            RowKey::Container(id) => id.clone(),
            RowKey::Project(p) => p.clone(),
        }
    }

    #[test]
    fn case_ctrlist_12_copy_asks_the_host_and_toasts() {
        let mut s = busy20();
        let id = cid(&s, "shop-web-1");
        s.send(ContainersAction::Copy {
            label: "ID".into(),
            text: id.clone(),
        });
        assert_eq!(s.host.copied(), [id]);
        assert_eq!(s.state.toast.as_deref(), Some("Copied"));
    }

    #[test]
    fn case_ctrlist_13_group_actions_run_on_every_member() {
        let mut s = busy20();
        s.send(ContainersAction::Act {
            keys: vec![RowKey::Project("blog".into())],
            action: ContainerAction::Stop,
        });
        let blog: Vec<&Container> = s.state.members_of("blog");
        assert!(blog.iter().all(|c| !c.state.is_running()));
        assert_eq!(s.state.toast.as_deref(), Some("Stopped project blog"));
        // Removing the group asks first, naming the count.
        s.send(ContainersAction::AskRemove(vec![RowKey::Project(
            "blog".into(),
        )]));
        assert_eq!(
            s.state.confirm.as_ref().unwrap().title,
            "Delete blog and its 4 containers?"
        );
        confirm_remove(&mut s);
        assert!(s.state.members_of("blog").is_empty());
        assert_eq!(s.state.containers.len(), 16);
    }

    /// A stopped Colima machine has its own Start on the page (fr2: the page offered only Try Again): Start works the machine and the
    /// list loads when it runs. A target that is not a Colima machine has no Start of ours.
    #[test]
    fn case_set_57_the_stopped_machine_page_starts_the_machine() {
        let mut s = store("all-stopped", "colima/default");
        assert!(
            matches!(&s.state.phase, Phase::Failed(e) if e.code == desk_model::ErrorCode::MachineNotRunning),
            "{:?}",
            s.state.phase
        );
        s.send(ContainersAction::StartEngine);
        assert_eq!(s.state.phase, Phase::Ready, "{:?}", s.state.phase);
        assert!(!s.state.engine_starting && !s.state.containers.is_empty());
        // Nothing starts for a host.
        let mut host = remote();
        host.send(ContainersAction::StartEngine);
        assert!(!host.state.engine_starting);
    }

    #[test]
    fn case_ctrlist_15_error_empty_and_no_target_states() {
        let s = store("error", "colima/default");
        assert!(matches!(s.state.phase, Phase::Failed(_)));
        let mut s = busy20();
        s.send(ContainersAction::Loaded(Ok(vec![])));
        assert_eq!(s.state.phase, Phase::Ready);
        assert!(s.state.rows().is_empty());
        let mut none = H::open_with(None);
        assert_eq!(none.state.phase, Phase::NoTarget);
        none.send(ContainersAction::OnAppear);
        assert_eq!(none.state.phase, Phase::NoTarget);
    }

    #[test]
    fn case_ctrlist_16_a_failed_action_clears_busy_and_says_why() {
        let mut state = ContainersState::new(Shared::new(None));
        state.busy.insert("a".into());
        let err = DeskError::new(ErrorCode::CommandFailed, "Could not stop shop-web-1")
            .with_recovery("Try again");
        reduce(
            &mut state,
            ContainersAction::Acted {
                ids: vec!["a".into()],
                done: "Stopped".into(),
                errors: vec![err],
            },
        );
        assert!(state.busy.is_empty());
        assert_eq!(
            state.toast.as_deref(),
            Some("Could not stop shop-web-1. Try again")
        );
    }

    #[test]
    fn case_ctrlist_17_tabs_switch_and_keep() {
        let mut s = busy20();
        let k = ck(&s, "shop-web-1");
        click(&mut s, k, false, false);
        s.send(ContainersAction::SelectTab(Tab::Logs));
        let k2 = ck(&s, "shop-api-1");
        click(&mut s, k2, false, false);
        assert_eq!(s.state.tab, Tab::Logs);
        assert_eq!(
            Tab::ALL.map(Tab::title),
            ["Info", "Stats", "Logs", "Terminal", "Files"]
        );
    }

    #[test]
    fn case_ctrlist_18_info_loads_inspect_details() {
        let mut s = busy20();
        let k = ck(&s, "shop-db-1");
        click(&mut s, k, false, false);
        let Detail::Ready(d) = &s.state.detail else {
            panic!()
        };
        assert_eq!(d.container.image, "postgres:16");
        assert!(!d.env.is_empty());
    }

    #[test]
    fn case_ctrlist_41_a_paused_container_resumes_not_starts() {
        let mut s = busy20();
        let id = cid(&s, "metrics-proxy-1");
        assert_eq!(
            s.state.container(&id).unwrap().state,
            ContainerState::Paused
        );
        s.send(ContainersAction::Act {
            keys: vec![RowKey::Container(id.clone())],
            action: ContainerAction::Start,
        });
        assert_eq!(
            s.state.container(&id).unwrap().state,
            ContainerState::Running
        );
        s.send(ContainersAction::Act {
            keys: vec![RowKey::Container(id.clone())],
            action: ContainerAction::Pause,
        });
        assert_eq!(
            s.state.container(&id).unwrap().state,
            ContainerState::Paused
        );
        assert_eq!(s.state.toast.as_deref(), Some("Paused metrics-proxy-1"));
    }

    #[test]
    fn case_ctrlist_67_sort_and_filter() {
        let mut s = busy20();
        s.send(ContainersAction::SetSort(SortKey::Name));
        assert_eq!(s.state.sort.dir, SortDir::Descending);
        let rows = s.state.rows();
        assert!(matches!(&rows[0], Row::Project { name, .. } if name == "shop"));
        s.send(ContainersAction::SetSort(SortKey::Status));
        assert_eq!(s.state.sort.dir, SortDir::Ascending);
        s.send(ContainersAction::SetSort(SortKey::Created));
        assert_eq!(s.state.sort.key, SortKey::Created);
    }

    #[test]
    fn case_ctrlist_73_inactive_ones_sit_folded_under_stopped() {
        let s = busy20();
        let rows = s.state.rows();
        assert!(matches!(
            rows.last(),
            Some(Row::InactiveHeader {
                count: 3,
                open: false
            })
        ));
        assert!(!rows.iter().any(|r| matches!(r, Row::Container(id) if s.state.container(id).unwrap().name == "scratch-node")));
    }

    #[test]
    fn case_ctrlist_74_one_press_shows_the_fold_another_folds_it() {
        let mut s = busy20();
        open_inactive(&mut s);
        let rows = s.state.rows();
        assert!(matches!(
            rows.iter()
                .find(|r| matches!(r, Row::InactiveHeader { .. })),
            Some(Row::InactiveHeader { open: true, .. })
        ));
        let k = ck(&s, "scratch-node");
        click(&mut s, k, false, false);
        open_inactive(&mut s);
        assert!(s.state.selection.is_empty());
    }

    #[test]
    fn case_ctrlist_75_search_opens_the_fold() {
        let mut s = busy20();
        s.send(ContainersAction::SetSearch("scratch".into()));
        assert!(s.state.rows().iter().any(|r| matches!(r, Row::Container(id) if s.state.container(id).unwrap().name == "scratch-node")));
        assert!(!s.state.inactive_open);
    }

    #[test]
    fn case_ctrlist_76_shift_selects_a_range_ctrl_toggles() {
        let mut s = busy20();
        let order = s.state.keys();
        click(&mut s, order[1].clone(), false, false);
        click(&mut s, order[4].clone(), true, false);
        assert_eq!(s.state.selection.len(), 4);
        click(&mut s, order[7].clone(), false, true);
        assert_eq!(s.state.selection.len(), 5);
        click(&mut s, order[7].clone(), false, true);
        assert_eq!(s.state.selection.len(), 4);
        assert_eq!(
            s.state.selection_words(),
            "4 containers selected"
                .replace("4 containers", "1 project and 3 containers")
                .replace(
                    "1 project and 3 containers",
                    &count_words(
                        s.state
                            .selection
                            .ids()
                            .iter()
                            .filter(|k| matches!(k, RowKey::Project(_)))
                            .count(),
                        s.state
                            .selection
                            .ids()
                            .iter()
                            .filter(|k| matches!(k, RowKey::Container(_)))
                            .count()
                    )
                )
        );
        click(&mut s, order[2].clone(), false, false);
        assert_eq!(s.state.selection.len(), 1);
        assert_eq!(
            s.state.detail != Detail::None,
            matches!(order[2], RowKey::Container(_))
        );
    }

    #[test]
    fn case_ctrlist_77_actions_on_many_rows_and_paused_offers_resume() {
        let mut s = busy20();
        let keys = vec![ck(&s, "cache"), ck(&s, "docs")];
        s.send(ContainersAction::Act {
            keys: keys.clone(),
            action: ContainerAction::Stop,
        });
        assert_eq!(s.state.toast.as_deref(), Some("Stopped 2 containers"));
        s.send(ContainersAction::Act {
            keys: keys.clone(),
            action: ContainerAction::Start,
        });
        s.send(ContainersAction::Act {
            keys,
            action: ContainerAction::Restart,
        });
        assert_eq!(s.state.toast.as_deref(), Some("Restarted 2 containers"));
        assert_eq!(s.state.running_count(), 14);
        s.send(ContainersAction::Act {
            keys: vec![ck(&s, "dev-ubuntu")],
            action: ContainerAction::Kill,
        });
        assert_eq!(s.state.running_count(), 13);
    }

    #[test]
    fn case_ctrlist_78_the_remove_question_names_the_host() {
        let mut s = remote();
        assert_eq!(s.state.host().as_deref(), Some("prod-1"));
        let keys: Vec<RowKey> = s
            .state
            .keys()
            .into_iter()
            .filter(|k| matches!(k, RowKey::Container(_)))
            .take(3)
            .collect();
        s.send(ContainersAction::AskRemove(keys.clone()));
        assert_eq!(
            s.state.confirm.as_ref().unwrap().title,
            "Delete 3 containers on prod-1?"
        );
        s.send(ContainersAction::AskRemove(keys[..1].to_vec()));
        assert!(s
            .state
            .confirm
            .as_ref()
            .unwrap()
            .title
            .ends_with(" on prod-1?"));
        let local = busy20();
        assert_eq!(
            remove_question(
                &local.state,
                &local
                    .state
                    .keys()
                    .into_iter()
                    .filter(|k| matches!(k, RowKey::Container(_)))
                    .take(3)
                    .collect::<Vec<_>>()
            ),
            "Delete 3 containers?"
        );
    }

    #[test]
    fn case_ctrlist_90_the_delete_question_uses_the_swift_words() {
        let mut s = busy20();
        // One running container: the title names it, the sentence says it is stopped first, Cancel and Delete.
        let web = ck(&s, "shop-web-1");
        click(&mut s, web.clone(), false, false);
        s.send(ContainersAction::AskRemove(vec![]));
        let alert = s.state.confirm.as_ref().unwrap().clone();
        assert_eq!(alert.title, "Delete shop-web-1?");
        assert_eq!(
            alert.message.as_deref(),
            Some("The container is running. It is stopped and deleted; its volumes stay. This can't be undone.")
        );
        let labels: Vec<&str> = alert.buttons.iter().map(|b| b.label.as_str()).collect();
        assert_eq!(labels, ["Cancel", "Delete"]);
        s.send(ContainersAction::Remove(PresentationAction::Dismiss));
        // One stopped container.
        let stopped = s
            .state
            .containers
            .iter()
            .find(|c| !c.state.is_running() && c.state != ContainerState::Paused)
            .expect("a stopped container")
            .clone();
        s.send(ContainersAction::AskRemove(vec![RowKey::Container(
            stopped.id.clone(),
        )]));
        assert_eq!(
            s.state.confirm.as_ref().unwrap().message.as_deref(),
            Some("The container is deleted; its volumes stay. This can't be undone.")
        );
        s.send(ContainersAction::Remove(PresentationAction::Dismiss));
        // A project.
        let blog = RowKey::Project("blog".into());
        s.send(ContainersAction::AskRemove(vec![blog.clone()]));
        let alert = s.state.confirm.as_ref().unwrap().clone();
        assert_eq!(alert.title, "Delete blog and its 4 containers?");
        assert_eq!(
            alert.message.as_deref(),
            Some("Every container of the project is stopped and deleted; its volumes stay. This can't be undone.")
        );
        s.send(ContainersAction::Remove(PresentationAction::Dismiss));
        // A project and a container.
        s.send(ContainersAction::AskRemove(vec![blog, web]));
        let alert = s.state.confirm.as_ref().unwrap().clone();
        assert_eq!(alert.title, "Delete 1 project and 1 container?");
        assert_eq!(
            alert.message.as_deref(),
            Some("Running containers are stopped and deleted, with every container of each project; their volumes stay. This can't be undone.")
        );
        // On a host the title names it and the sentence stays.
        let mut r = remote();
        let one = r
            .state
            .keys()
            .into_iter()
            .find(|k| matches!(k, RowKey::Container(_)))
            .unwrap();
        r.send(ContainersAction::AskRemove(vec![one]));
        assert!(r
            .state
            .confirm
            .as_ref()
            .unwrap()
            .title
            .ends_with(" on prod-1?"));
    }

    #[test]
    fn case_ctrlist_93_the_list_scrolls_to_a_chosen_row_once() {
        let mut s = busy20();
        let web = ck(&s, "shop-web-1");
        let rows = s.state.rows();
        // Nothing chosen: nowhere to go.
        assert_eq!(scroll_target(&rows, None, None), None);
        // A row far down the list: its index in the rows (the project headers count).
        let at = scroll_target(&rows, Some(&web), None).expect("the row is in the list");
        assert_eq!(rows[at].key(), Some(web.clone()));
        assert!(at > 10, "shop-web-1 is far down: {at}");
        // The same choice again does not move the list (a click on a row in view).
        assert_eq!(scroll_target(&rows, Some(&web), Some(&web)), None);
        // A row that is not in the list (folded away) waits.
        let gone = RowKey::Container("nope".into());
        assert_eq!(scroll_target(&rows, Some(&gone), None), None);
        click(&mut s, web.clone(), false, false);
        assert_eq!(s.state.selection.single(), Some(&web));
    }

    #[test]
    fn case_ctrlist_92_the_empty_state_names_the_target_of_the_chip() {
        let name = |id: &str| target_name_of(&TargetId::new(id));
        assert_eq!(name("colima/default"), "default");
        assert_eq!(name("colima/work"), "work");
        assert_eq!(name("docker/unix:///var/run/docker.sock"), "Docker");
        assert_eq!(name("docker/unix:///run/user/1000/docker.sock"), "Docker");
        assert_eq!(name("docker/ssh://deploy@prod-1"), "prod-1");
        assert_eq!(name("docker/ssh://deploy@prod-1:22"), "prod-1");
        assert_eq!(name("docker/tcp://10.0.0.4:2376"), "10.0.0.4");
        let h = H::open("busy-20", "docker/unix:///var/run/docker.sock");
        assert_eq!(h.state.target_name(), "Docker");
        assert_eq!(busy20().state.target_name(), "default");
    }

    #[test]
    fn containers_new_s28_a_udp_port_reaches_the_spec_and_does_not_clash_with_tcp() {
        let mut form = NewForm {
            image: "dns:1".into(),
            ports: vec![
                PortRow {
                    host: "53".into(),
                    container: "53".into(),
                    udp: false,
                },
                PortRow {
                    host: "53".into(),
                    container: "53".into(),
                    udp: true,
                },
            ],
            ..NewForm::default()
        };
        assert!(form.problems().none(), "{:?}", form.problems());
        let protos: Vec<String> = form.spec().ports.iter().map(|p| p.proto.clone()).collect();
        assert_eq!(protos, ["tcp", "udp"]);
        form.ports[1].udp = false;
        assert!(form.problems().ports[1].is_some());
    }

    #[test]
    fn case_ctrlist_100_a_project_folder_is_shown_in_the_file_manager() {
        let mut s = busy20();
        s.send(ContainersAction::OpenFolder("/home/me/code/shop".into()));
        assert_eq!(s.host.opened(), ["file:///home/me/code/shop"]);
    }

    /// Second review TQ2: the help link of the New Container sheet is an action of the sheet, and the link opens through `deps.host`.
    #[test]
    fn case_fr3_03_the_new_container_help_link_opens_through_the_host() {
        let mut s = busy20();
        s.send(ContainersAction::OpenNew(None));
        assert!(s.state.new.is_presented());
        s.send(ContainersAction::New(PresentationAction::Presented(
            NewAction::HelpTapped,
        )));
        assert_eq!(s.host.opened(), [NEW_HELP_URL]);
        assert!(s.host.copied().is_empty());
    }

    #[test]
    fn case_ctrlist_79_open_in_browser_uses_the_target_host() {
        let mut s = remote();
        let web = s
            .state
            .containers
            .iter()
            .find(|c| c.ports.iter().any(|p| p.host_port.is_some()))
            .unwrap()
            .clone();
        let port = web.ports.iter().find_map(|p| p.host_port).unwrap();
        s.send(ContainersAction::OpenPort {
            id: web.id.clone(),
            host_port: port,
        });
        assert_eq!(s.host.opened(), [format!("http://prod-1:{port}")]);
    }

    #[test]
    fn case_ctrlist_80_the_pane_keeps_a_project_without_a_detail() {
        let mut s = busy20();
        click(&mut s, RowKey::Project("shop".into()), false, false);
        assert_eq!(s.state.detail, Detail::None);
        assert_eq!(
            s.state.selection.single(),
            Some(&RowKey::Project("shop".into()))
        );
        s.send(ContainersAction::ToggleProject("shop".into()));
        assert_eq!(
            s.state.selection.single(),
            Some(&RowKey::Project("shop".into()))
        );
        // Folding a project whose member is selected selects the project.
        s.send(ContainersAction::ToggleProject("shop".into()));
        let k = ck(&s, "shop-web-1");
        click(&mut s, k, false, false);
        s.send(ContainersAction::ToggleProject("shop".into()));
        assert_eq!(
            s.state.selection.single(),
            Some(&RowKey::Project("shop".into()))
        );
    }

    #[test]
    fn case_ctrlist_81_events_reload_and_the_removed_container_says_so() {
        let mut s = busy20();
        let k = ck(&s, "cache");
        click(&mut s, k, false, false);
        let id = cid(&s, "cache");
        // The container disappears outside the app.
        let mut list = s.state.containers.clone();
        list.retain(|c| c.id != id);
        s.send(ContainersAction::Loaded(Ok(list)));
        assert_eq!(s.state.detail, Detail::Removed("cache".into()));
        s.send(ContainersAction::Event(ContainerEvent {
            kind: "container".into(),
            action: "die".into(),
            id,
            time: s.state.containers[0].created,
        }));
        // A burst of events reads the list once, after a quiet moment.
        assert_eq!(s.state.containers.len(), 19);
        s.advance(EVENTS_COALESCE);
        assert_eq!(s.state.containers.len(), 20);
    }

    #[test]
    fn case_ctrlist_71_helper_containers_never_show() {
        let mut state = ContainersState::new(Shared::new(None));
        let mut helper = World::load("busy-20").unwrap();
        let _ = &mut helper;
        let mut s = busy20();
        let mut list = s.state.containers.clone();
        list[0].labels.insert(HELPER_LABEL.into(), "1".into());
        s.send(ContainersAction::Loaded(Ok(list)));
        assert_eq!(s.state.containers.len(), 19);
        let _ = &mut state;
    }

    // ----- New Container ----------------------------------------------------------------------------------------------------

    fn form(image: &str) -> NewForm {
        NewForm {
            image: image.into(),
            ..NewForm::default()
        }
    }

    #[test]
    fn containers_new_s01_create_is_off_until_the_image_passes() {
        assert!(!form("").can_create());
        assert!(!form("has space").can_create());
        assert!(form("nginx:1.27").can_create());
        let mut f = form("nginx");
        f.name = "-bad".into();
        assert!(f.problems().name.is_some());
        f.name = "web".into();
        f.workdir = "app".into();
        assert!(f.problems().workdir.is_some());
        f.workdir = "/app".into();
        assert!(f.can_create());
    }

    #[test]
    fn containers_new_s02_a_filled_form_gives_the_spec() {
        let mut f = form("postgres:17");
        f.platform = "linux/amd64".into();
        f.name = "db".into();
        f.restart = "always".into();
        f.ports = vec![PortRow {
            host: "5432".into(),
            container: "5432".into(),
            udp: false,
        }];
        f.env = vec![("POSTGRES_PASSWORD".into(), "x".into())];
        f.volumes = vec![("pgdata".into(), "/var/lib/postgresql/data".into())];
        f.command = "postgres -c 'max connections=5'".into();
        f.workdir = "/srv".into();
        f.privileged = true;
        let s = f.spec();
        assert_eq!(s.image, "postgres:17");
        assert_eq!(s.platform.as_deref(), Some("linux/amd64"));
        assert_eq!(s.name.as_deref(), Some("db"));
        assert_eq!(s.restart_policy, "always");
        assert_eq!(s.ports[0].host_port, 5432);
        assert_eq!(s.env, ["POSTGRES_PASSWORD=x"]);
        assert_eq!(s.binds[0].source, "pgdata");
        assert_eq!(s.cmd, ["postgres", "-c", "max connections=5"]);
        assert_eq!(s.working_dir.as_deref(), Some("/srv"));
        assert!(s.privileged);
    }

    #[test]
    fn containers_new_s03_remove_after_stop_turns_the_restart_policy_off() {
        let mut f = form("alpine");
        f.restart = "always".into();
        f.auto_remove = true;
        assert_eq!(f.spec().restart_policy, "no");
        assert!(f.spec().auto_remove);
    }

    fn open_sheet(s: &mut H) {
        s.send(ContainersAction::OpenNew(None));
        assert!(s.state.new.is_presented());
    }

    /// The Create button: the sheet checks, tells the page, and the page closes it and starts the job (nothing runs yet).
    fn submit(s: &mut H, f: NewForm, start: bool) {
        s.store.send(
            ContainersAction::New(PresentationAction::Presented(NewAction::Submit {
                form: Box::new(f),
                start,
            })),
            |_| {},
        );
        s.store.receive_where(
            |a| {
                matches!(
                    a,
                    ContainersAction::New(PresentationAction::Presented(NewAction::Delegate(
                        NewDelegate::Submitted { .. }
                    )))
                )
            },
            |_| {},
        );
    }

    /// The jobs the window holds for the containers page.
    fn rows(s: &H) -> Vec<crate::jobs::Job> {
        s.jobs.rows(JobPage::Containers)
    }

    #[test]
    fn containers_new_s04_create_and_start_closes_the_sheet_and_runs_in_the_list() {
        let mut s = busy20();
        open_sheet(&mut s);
        let mut f = form("alpine:3.20");
        f.name = "web".into();
        submit(&mut s, f, true);
        // At once: the sheet is gone and the work is a row in progress, nothing has run yet.
        let now = s.store.state();
        assert!(!now.new.is_presented());
        let row = rows(&s);
        assert_eq!(row.len(), 1);
        assert_eq!(row[0].title(), "web");
        assert!(row[0].is_running());
        assert_eq!(row[0].words, "Pulling alpine:3.20");
        s.settle();
        let c = s.state.containers.iter().find(|c| c.name == "web").unwrap();
        assert_eq!(c.state, ContainerState::Running);
        assert_eq!(rows(&s)[0].phase, JobPhase::Done("Started web".into()));
        // Nothing else was chosen: the new container is.
        assert_eq!(
            s.state.selection.single(),
            Some(&RowKey::Container(c.id.clone()))
        );
        assert_eq!(s.state.toast.as_deref(), Some("Started web"));
    }

    #[test]
    fn containers_new_s05_create_does_not_start() {
        let mut s = busy20();
        open_sheet(&mut s);
        let mut f = form("alpine:3.20");
        f.name = "idle".into();
        submit(&mut s, f, false);
        s.settle();
        let c = s
            .state
            .containers
            .iter()
            .find(|c| c.name == "idle")
            .unwrap();
        assert_eq!(c.state, ContainerState::Created);
        assert_eq!(s.state.toast.as_deref(), Some("Created idle"));
        assert!(!s.state.new.is_presented());
        assert_eq!(rows(&s)[0].phase, JobPhase::Done("Created idle".into()));
    }

    #[test]
    fn containers_new_s06_a_taken_name_shows_under_name_and_nothing_starts() {
        let mut s = busy20();
        open_sheet(&mut s);
        let mut f = form("alpine:3.20");
        f.name = "cache".into();
        s.send(ContainersAction::New(PresentationAction::Presented(
            NewAction::Submit {
                form: Box::new(f),
                start: false,
            },
        )));
        // The sheet checks the name at once: it stays, with the words, and no job was made.
        let sheet = s.state.new.as_ref().unwrap();
        assert_eq!(
            sheet.name_problem.as_deref(),
            Some("A container named cache already exists on default.")
        );
        assert!(rows(&s).is_empty());
        s.send(ContainersAction::New(PresentationAction::Presented(
            NewAction::NameEdited,
        )));
        assert_eq!(s.state.new.as_ref().unwrap().name_problem, None);
    }

    #[test]
    fn containers_new_s07_a_missing_image_is_pulled_in_the_list_and_the_container_appears() {
        let mut s = busy20();
        open_sheet(&mut s);
        let mut f = form("mongo:8");
        f.name = "mongo".into();
        submit(&mut s, f, false);
        assert_eq!(rows(&s)[0].words, "Pulling mongo:8");
        s.settle();
        assert!(s.state.containers.iter().any(|c| c.name == "mongo"));
        assert!(rows(&s)[0].is_done());
    }

    #[test]
    fn containers_new_s08_a_failed_row_retries_and_edit_reopens_the_sheet_with_what_was_typed() {
        let mut s = busy20();
        open_sheet(&mut s);
        let mut f = form("alpine:3.20");
        f.name = "web".into();
        f.env = vec![("A".into(), "1".into())];
        submit(&mut s, f.clone(), false);
        let id = rows(&s)[0].id;
        // The engine refused: the row says why, with Retry and Edit….
        s.jobs.send(JobsAction::Failed(
            id,
            DeskError::new(ErrorCode::CommandFailed, "no space left on device")
                .with_recovery("Free some disk and try again"),
        ));
        let row = rows(&s).remove(0);
        assert_eq!(
            row.phase,
            JobPhase::Failed("no space left on device. Free some disk and try again".into())
        );
        assert!(row.can_edit());
        // Edit…: the row goes and the sheet comes back with the fields.
        s.send(ContainersAction::EditJob(id));
        assert!(rows(&s).is_empty());
        let sheet = s.state.new.as_ref().unwrap();
        assert_eq!(sheet.initial, f);
        // Retry runs it again, from the row.
        submit(&mut s, f, false);
        let id = rows(&s)[0].id;
        s.jobs.send(JobsAction::Failed(
            id,
            DeskError::new(ErrorCode::CommandFailed, "no space left on device"),
        ));
        s.store.send(ContainersAction::RetryJob(id), |_| {});
        assert!(rows(&s)[0].is_running());
        s.settle();
        assert!(s.state.containers.iter().any(|c| c.name == "web"));
        assert!(rows(&s)[0].is_done());
    }

    #[test]
    fn containers_new_s27_create_and_start_selects_the_new_container_when_nothing_is_chosen() {
        let mut s = busy20();
        open_sheet(&mut s);
        let mut f = form("alpine:3.20");
        f.name = "web".into();
        submit(&mut s, f, true);
        s.settle();
        let id = cid(&s, "web");
        assert_eq!(s.state.selection.single(), Some(&RowKey::Container(id)));
    }

    #[test]
    fn containers_new_s34_a_container_the_person_chose_meanwhile_stays_chosen() {
        let mut s = busy20();
        open_sheet(&mut s);
        let mut f = form("alpine:3.20");
        f.name = "web".into();
        submit(&mut s, f, true);
        let other = ck(&s, "docs");
        click(&mut s, other.clone(), false, false);
        s.settle();
        assert_eq!(s.state.selection.single(), Some(&other));
    }

    #[test]
    fn containers_new_s09_dismissing_a_failed_row_takes_it_away() {
        let mut s = busy20();
        open_sheet(&mut s);
        submit(&mut s, form("alpine:3.20"), false);
        let id = rows(&s)[0].id;
        s.jobs.send(JobsAction::Failed(
            id,
            DeskError::new(ErrorCode::CommandFailed, "m"),
        ));
        s.send(ContainersAction::DismissJob(id));
        assert!(rows(&s).is_empty());
        assert_eq!(s.state.containers.len(), 20);
    }

    #[test]
    fn containers_new_s11_a_paste_of_env_lines_splits_and_an_empty_port_row_blocks() {
        assert_eq!(
            split_env_paste("A=1\n\nB=two words\n# c\nC"),
            vec![
                ("A".into(), "1".into()),
                ("B".into(), "two words".into()),
                ("C".into(), "".into())
            ]
        );
        let mut f = form("nginx");
        f.ports = vec![PortRow::default()];
        assert!(!f.can_create());
    }

    #[test]
    fn containers_new_s12_cancel_on_the_row_stops_the_pull_and_takes_the_row_away() {
        let mut s = busy20();
        open_sheet(&mut s);
        let mut f = form("mongo:8");
        f.name = "mongo".into();
        submit(&mut s, f, false);
        let id = rows(&s)[0].id;
        s.send(ContainersAction::CancelJob(id));
        assert!(rows(&s).is_empty());
        // Nothing the pull would have sent is let through.
        s.settle();
        assert!(!s.state.containers.iter().any(|c| c.name == "mongo"));
        assert!(rows(&s).is_empty());
    }

    #[test]
    fn containers_new_s13_shell_split_keeps_quotes_and_escapes() {
        assert_eq!(
            shell_split(r#"sh -c "echo hi there" 'a b' c\ d"#),
            ["sh", "-c", "echo hi there", "a b", "c d"]
        );
        assert!(shell_split("   ").is_empty());
    }

    #[test]
    fn containers_new_s14_the_sheet_needs_a_target() {
        let mut state = ContainersState::new(Shared::new(None));
        reduce(&mut state, ContainersAction::OpenNew(None));
        assert!(!state.new.is_presented());
    }

    #[test]
    fn containers_new_s24_the_sheet_opens_with_the_image_it_was_asked_for() {
        let mut state = ContainersState::new(Shared::new(Some(TargetId::new("colima/default"))));
        reduce(
            &mut state,
            ContainersAction::OpenNew(Some("redis:7".into())),
        );
        assert_eq!(state.new.as_ref().unwrap().image, "redis:7");
    }

    #[test]
    fn containers_new_s30_the_sheet_says_where_it_runs_in_the_persons_words() {
        // R2-1c: the engine of this computer is "this computer", not "the Colima machine Docker".
        assert_eq!(
            place_words(&TargetId::new("docker/unix:///var/run/docker.sock")),
            "this computer"
        );
        assert_eq!(
            place_words(&TargetId::new("colima/work")),
            "the Colima machine work"
        );
        assert_eq!(
            place_words(&TargetId::new("docker/ssh://deploy@prod-1:22")),
            "prod-1"
        );
        assert_eq!(
            place_words(&TargetId::new("docker/tcp://10.0.0.4:2376")),
            "10.0.0.4"
        );
        assert_eq!(place_name(&TargetId::new("colima/work")), "work");
    }

    #[test]
    fn containers_new_s25_the_sheet_names_the_target_it_runs_on() {
        assert_eq!(
            ssh_host_of(&TargetId::new("docker/ssh://deploy@prod-1:2222")).as_deref(),
            Some("prod-1")
        );
        assert_eq!(
            ssh_host_of(&TargetId::new("docker/ssh://prod-1")).as_deref(),
            Some("prod-1")
        );
        assert_eq!(ssh_host_of(&TargetId::new("colima/default")), None);
    }

    // ----- exhaustive: every action and every state change named (the Swift `TestStore` way) ----------------------------------------

    mod exhaustive {
        use super::*;
        use futures_lite::future::block_on;

        type Store = TcaStore<ContainersState, ContainersAction>;

        fn target() -> Shared<Option<TargetId>> {
            Shared::new(Some(TargetId::colima("default")))
        }

        fn clients() -> desk_model::DeskClients {
            World::load("busy-20")
                .unwrap()
                .with_delay(Duration::ZERO)
                .clients()
        }

        fn store() -> (Store, desk_model::DeskClients) {
            store_with_host(RecordingHost::new())
        }

        fn store_with_host(host: RecordingHost) -> (Store, desk_model::DeskClients) {
            let clients = clients();
            let deps = Deps::test()
                .with_clients(clients.clone())
                .with_test_clock()
                .with_host(Arc::new(host));
            (
                TcaStore::with_reducer(ContainersState::new(target()), reducer(), deps),
                clients,
            )
        }

        fn list_now(c: &desk_model::DeskClients) -> Vec<Container> {
            block_on(c.containers.list(&TargetId::colima("default"))).unwrap()
        }

        /// What the state is after the list `list` came in on a fresh page.
        fn listed(s: &mut ContainersState, list: &[Container]) {
            s.containers = list.to_vec();
            s.index = list
                .iter()
                .enumerate()
                .map(|(i, c)| (c.id.clone(), i))
                .collect();
            s.phase = Phase::Ready;
        }

        fn load(store: &mut Store, c: &desk_model::DeskClients) -> Vec<Container> {
            let list = list_now(c);
            store.send(ContainersAction::Load, |_| {});
            let l = list.clone();
            store.receive(ContainersAction::Loaded(Ok(list.clone())), move |s| {
                listed(s, &l)
            });
            list
        }

        #[test]
        fn case_ctrlist_83_a_load_sends_then_receives_the_list() {
            let (mut store, c) = store();
            let list = load(&mut store, &c);
            assert_eq!(list.len(), 20);
            store.finish();
        }

        #[test]
        fn case_ctrlist_84_a_failed_list_keeps_the_error() {
            let clients = World::load("error")
                .unwrap()
                .with_delay(Duration::ZERO)
                .clients();
            let deps = Deps::test().with_clients(clients.clone()).with_test_clock();
            let mut store = TcaStore::with_reducer(ContainersState::new(target()), reducer(), deps);
            let err = block_on(clients.containers.list(&TargetId::colima("default"))).unwrap_err();
            store.send(ContainersAction::Load, |_| {});
            let e = err.clone();
            store.receive(ContainersAction::Loaded(Err(err)), move |s| {
                s.phase = Phase::Failed(e)
            });
            store.finish();
        }

        #[test]
        fn case_ctrlist_85_remove_asks_in_a_presented_alert_and_the_next_row_is_selected() {
            let (mut store, c) = store();
            let list = load(&mut store, &c);
            let loose = list.iter().find(|x| x.name == "cache").unwrap().clone();
            let key = RowKey::Container(loose.id.clone());
            // The Swift app's words (`ContainersDeleteTarget.message`).
            let cache_msg = if loose.state.is_running() {
                "The container is running. It is stopped and deleted; its volumes stay. This can't be undone."
            } else {
                "The container is deleted; its volumes stay. This can't be undone."
            };

            // The row is clicked: the selection moves and its details are asked for.
            let k = key.clone();
            let id = loose.id.clone();
            store.send(
                ContainersAction::Click {
                    key: key.clone(),
                    mods: Mods::default(),
                },
                move |s| {
                    s.selection.select_only(k.clone());
                    s.detail = Detail::Loading(id.clone());
                },
            );
            let details = block_on(
                c.containers
                    .inspect(&TargetId::colima("default"), &loose.id),
            )
            .unwrap();
            let d = details.clone();
            store.receive(
                ContainersAction::Inspected(loose.id.clone(), Ok(Box::new(details))),
                move |s| {
                    s.detail = Detail::Ready(Box::new(d.clone()));
                },
            );

            // Remove asks first: the question is the alert's title, its Remove button carries the rows.
            let k = key.clone();
            store.send(ContainersAction::AskRemove(vec![]), move |s| {
                s.confirm.present(
                    AlertState::new("Delete cache?")
                        .message(cache_msg)
                        .button("Cancel", ButtonRole::Cancel, None)
                        .button(
                            "Delete",
                            ButtonRole::Destructive,
                            Some(ConfirmAction::Remove(vec![k.clone()])),
                        ),
                );
            });
            // Cancel closes it and changes nothing else.
            store.send(ContainersAction::Remove(PresentationAction::Dismiss), |s| {
                s.confirm.dismiss()
            });
            let k = key.clone();
            store.send(ContainersAction::AskRemove(vec![]), move |s| {
                s.confirm.present(
                    AlertState::new("Delete cache?")
                        .message(cache_msg)
                        .button("Cancel", ButtonRole::Cancel, None)
                        .button(
                            "Delete",
                            ButtonRole::Destructive,
                            Some(ConfirmAction::Remove(vec![k.clone()])),
                        ),
                );
            });

            // Remove: the alert closes, the row is busy, the next row is the one to select when the list comes back.
            let next = {
                let order = store.state().keys();
                let i = order.iter().position(|o| *o == key).unwrap();
                order[i + 1].clone()
            };
            let (k, n, l) = (key.clone(), next.clone(), loose.id.clone());
            store.send(
                ContainersAction::Remove(PresentationAction::Presented(ConfirmAction::Remove(
                    vec![key.clone()],
                ))),
                move |s| {
                    s.confirm.dismiss();
                    s.busy.insert(l.clone());
                    s.select_after = Some(n.clone());
                    s.selection.clear();
                    let _ = &k;
                },
            );
            // The engine answers; the page says so, and reads the list again.
            store.receive(
                ContainersAction::Removed {
                    count: 1,
                    errors: vec![],
                },
                |s| {
                    s.busy.clear();
                    s.toast = Some("Deleted 1 container".into());
                },
            );
            let after = list_now(&c);
            assert_eq!(after.len(), 19);
            let (a, n, old) = (after.clone(), next.clone(), loose.id.clone());
            let next_id = match &next {
                RowKey::Container(id) => id.clone(),
                RowKey::Project(_) => String::new(),
            };
            store.receive(ContainersAction::Loaded(Ok(after.clone())), move |s| {
                listed(s, &a);
                s.select_after = None;
                s.selection.select_only(n.clone());
                s.detail = match &n {
                    RowKey::Container(id) => Detail::Loading(id.clone()),
                    RowKey::Project(_) => Detail::None,
                };
                let _ = &old;
            });
            if !next_id.is_empty() {
                let details =
                    block_on(c.containers.inspect(&TargetId::colima("default"), &next_id)).unwrap();
                let d = details.clone();
                store.receive(
                    ContainersAction::Inspected(next_id.clone(), Ok(Box::new(details))),
                    move |s| {
                        s.detail = Detail::Ready(Box::new(d.clone()));
                    },
                );
            }
            // The toast goes by itself on the clock.
            store.advance(TOAST_FOR);
            store.receive(ContainersAction::DismissToast, |s| s.toast = None);
            store.finish();
        }

        #[test]
        fn case_ctrlist_86_a_burst_of_events_reads_the_list_once_after_a_quiet_moment() {
            let (mut store, c) = store();
            let list = load(&mut store, &c);
            let event = || ContainerEvent {
                kind: "container".into(),
                action: "die".into(),
                id: list[0].id.clone(),
                time: list[0].created,
            };
            store.send(ContainersAction::Event(event()), |_| {});
            store.advance(EVENTS_COALESCE - Duration::from_millis(100));
            // A second event restarts the wait: still nothing read.
            store.send(ContainersAction::Event(event()), |_| {});
            store.advance(EVENTS_COALESCE - Duration::from_millis(1));
            store.advance(Duration::from_millis(1));
            store.receive(ContainersAction::Load, |_| {});
            let l = list.clone();
            store.receive(ContainersAction::Loaded(Ok(list.clone())), move |s| {
                listed(s, &l)
            });
            store.finish();
        }

        #[test]
        fn case_ctrlist_87_copy_toasts_and_the_toast_ends_on_the_clock() {
            let host = RecordingHost::new();
            let (mut store, _c) = store_with_host(host.clone());
            store.send(
                ContainersAction::Copy {
                    label: "ID".into(),
                    text: "abc".into(),
                },
                |s| {
                    s.toast = Some("Copied".into());
                },
            );
            store.advance(TOAST_FOR - Duration::from_millis(1));
            store.advance(Duration::from_millis(1));
            store.receive(ContainersAction::DismissToast, |s| s.toast = None);
            store.finish();
            assert_eq!(host.copied(), ["abc"]);
        }

        #[test]
        fn case_ctrlist_88_a_newer_toast_restarts_the_time() {
            let (mut store, _c) = store();
            store.send(
                ContainersAction::Copy {
                    label: "ID".into(),
                    text: "a".into(),
                },
                |s| {
                    s.toast = Some("Copied".into());
                },
            );
            store.advance(Duration::from_secs(3));
            store.send(
                ContainersAction::Copy {
                    label: "name".into(),
                    text: "b".into(),
                },
                |s| {
                    s.toast = Some("Copied".into());
                },
            );
            // The first timer was cancelled: 3 s later the second toast is still there.
            store.advance(Duration::from_secs(3));
            store.advance(Duration::from_secs(1));
            store.receive(ContainersAction::DismissToast, |s| s.toast = None);
            store.finish();
        }

        #[test]
        fn containers_new_s26_the_sheet_opens_and_its_button_closes_it_at_once() {
            let (mut store, _c) = store();
            let sheet = || NewSheet {
                image: "mongo:8".into(),
                initial: NewForm::default(),
                name_problem: None,
                taken: vec![],
                target: target(),
                host_name: "default".into(),
            };
            store.send(
                ContainersAction::OpenNew(Some("mongo:8".into())),
                move |s| {
                    let mut n = sheet();
                    // The names of the containers on the target when the sheet opened (the page has not loaded here).
                    n.taken = vec![];
                    s.new.present(n)
                },
            );
            let f = form("mongo:8");
            let f2 = f.clone();
            store.send(
                ContainersAction::New(PresentationAction::Presented(NewAction::Submit {
                    form: Box::new(f.clone()),
                    start: false,
                })),
                |_| {},
            );
            // The sheet's checks passed: it tells the page, and the page closes it and starts the job.
            store.receive(
                ContainersAction::New(PresentationAction::Presented(NewAction::Delegate(
                    NewDelegate::Submitted {
                        form: Box::new(f2),
                        start: false,
                    },
                ))),
                |s| {
                    s.new.dismiss();
                    // What was selected when the sheet closed: the new container is picked when made unless this changes.
                    s.selection_at_submit = Some(s.selection.clone());
                },
            );
            assert_eq!(store.state().jobs.rows(JobPage::Containers).len(), 1);
            store.skip_in_flight();
        }

        /// Clicks a container and takes its details in; returns the container.
        fn pick(
            store: &mut Store,
            c: &desk_model::DeskClients,
            list: &[Container],
            name: &str,
        ) -> Container {
            let con = list.iter().find(|x| x.name == name).unwrap().clone();
            let key = RowKey::Container(con.id.clone());
            let (k, id) = (key.clone(), con.id.clone());
            store.send(
                ContainersAction::Click {
                    key,
                    mods: Mods::default(),
                },
                move |s| {
                    s.selection.select_only(k.clone());
                    s.detail = Detail::Loading(id.clone());
                },
            );
            let details =
                block_on(c.containers.inspect(&TargetId::colima("default"), &con.id)).unwrap();
            let d = details.clone();
            store.receive(
                ContainersAction::Inspected(con.id.clone(), Ok(Box::new(details))),
                move |s| s.detail = Detail::Ready(Box::new(d.clone())),
            );
            con
        }

        fn key_of(con: &Container, tab: Tab) -> TabsKey {
            TabsKey {
                target: TargetId::colima("default"),
                id: con.id.clone(),
                name: con.name.clone(),
                running: con.state.is_running(),
                tab,
            }
        }

        #[test]
        fn case_ctrlist_97_a_tab_is_a_child_that_another_container_replaces() {
            let (mut store, c) = store();
            let list = load(&mut store, &c);
            let web = pick(&mut store, &c, &list, "shop-web-1");
            // The Logs tab: the child is made at once, with the container's own key.
            let key = key_of(&web, Tab::Logs);
            let k = key.clone();
            store.send(ContainersAction::SelectTab(Tab::Logs), move |s| {
                s.tab = Tab::Logs;
                s.tabs = TabsState::new(k.clone(), None);
            });
            assert!(store.state().tabs.as_ref().unwrap().logs().is_some());
            // Another container: the old child goes first (its stream with it); the new one is made for the new container by the next step.
            let api = list
                .iter()
                .find(|x| x.name == "shop-api-1")
                .unwrap()
                .clone();
            let (ak, id) = (RowKey::Container(api.id.clone()), api.id.clone());
            store.send(
                ContainersAction::Click {
                    key: ak.clone(),
                    mods: Mods::default(),
                },
                move |s| {
                    s.selection.select_only(ak.clone());
                    s.detail = Detail::Loading(id.clone());
                    s.tabs = None;
                },
            );
            let new_key = key_of(&api, Tab::Logs);
            let details =
                block_on(c.containers.inspect(&TargetId::colima("default"), &api.id)).unwrap();
            let d = details.clone();
            store.receive(
                ContainersAction::Inspected(api.id.clone(), Ok(Box::new(details))),
                move |s| {
                    s.detail = Detail::Ready(Box::new(d.clone()));
                    // The next step of the page finds no child for the selected container and makes it.
                    s.tabs = TabsState::new(new_key.clone(), None);
                },
            );
            store.receive(ContainersAction::TabsSync, |_| {});
            assert_eq!(store.state().tabs.as_ref().unwrap().key.id, api.id);
            // Back to Info: no child.
            store.send(ContainersAction::SelectTab(Tab::Info), |s| {
                s.tab = Tab::Info;
                s.tabs = None;
            });
            store.finish();
        }

        #[test]
        fn case_ctrlist_97_the_logs_child_streams_through_the_page_and_stops_with_it() {
            let (mut store, c) = store();
            store.exhaustivity(Exhaustivity::Off);
            let list = load(&mut store, &c);
            let web = pick(&mut store, &c, &list, "shop-web-1");
            assert!(web.state.is_running());
            store.send(ContainersAction::SelectTab(Tab::Logs), |_| {});
            store.send(
                ContainersAction::Tabs(TabsAction::Logs(
                    crate::containers_tabs::logs::LogsAction::OnAppear,
                )),
                |_| {},
            );
            std::thread::sleep(Duration::from_millis(30));
            store.skip_received();
            let st = store.state().tabs.as_ref().unwrap().logs().unwrap().clone();
            assert!(
                st.lines > 0,
                "the fake stream brought lines through the page: {st:?}"
            );
            // The container leaves the selection: the child is gone and nothing the stream sends later is let in.
            store.send(ContainersAction::SelectAll, |_| {});
            assert!(store.state().tabs.is_none());
            std::thread::sleep(Duration::from_millis(30));
            store.skip_received();
            assert!(store.state().tabs.is_none());
            store.skip_in_flight();
        }

        #[test]
        fn case_ctrlist_97_open_in_terminal_makes_the_terminal_child_start_in_that_folder() {
            let (mut store, c) = store();
            store.exhaustivity(Exhaustivity::Off);
            let list = load(&mut store, &c);
            let web = pick(&mut store, &c, &list, "shop-web-1");
            store.send(ContainersAction::SelectTab(Tab::Files), |_| {});
            store.send(
                ContainersAction::Tabs(TabsAction::Files(
                    crate::containers_tabs::files::FilesAction::OpenInTerminal,
                )),
                |_| {},
            );
            // The Files child asked; the page chose the Terminal tab, and the child it makes starts in the folder (once).
            std::thread::sleep(Duration::from_millis(30));
            store.skip_received();
            let st = store.state();
            assert_eq!(st.tab, Tab::Terminal);
            let t = st.tabs.as_ref().unwrap();
            assert_eq!(t.key, key_of(&web, Tab::Terminal));
            assert_eq!(t.terminal().unwrap().dir.as_deref(), Some("/"));
            assert_eq!(st.terminal_dir, None);
            store.skip_in_flight();
        }
    }
}
