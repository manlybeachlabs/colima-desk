// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The page registry. FROZEN: written once by the skeleton job; page jobs never edit this file (the switcher job, J1, owns it after Step 0).
//!
//! Every page has a folder `src/<page>/` with a `mod.rs` that exports the same three things, and nothing else is known to the app:
//!
//! ```ignore
//! pub fn view(env: &PageEnv, window: &mut Window, cx: &mut App) -> AnyView;   // the page; draws env.state's sheet or menu open
//! pub const DRIVER_IDS: &[&str];                                              // every test id the page puts on screen
//! pub const STATES: &[&str];                                                  // names `castle_render --state <name>` accepts
//! ```
//!
//! The page's effects are carried out by the page's own view with [`crate::runtime::EffectRunner`], so the app never changes when a
//! page adds an effect.

use crate::shell::ToolbarSlots;
use crate::{
    about, commands, connections, containers, first_run, images, machines, monitor, networks,
    overview, pods, services, settings, volumes, WorldInfo,
};
use crate::kube_pages::{configmaps, events, ingresses, nodes, secrets, workloads};
use desk_model::{DeskClients, TargetId};
use desk_state::shell::NoTarget;
use desk_state::Shared;
use gpui::{AnyView, App, Window};

/// A page of the app. The shell is not a page. The id strings are what `--page`, the test driver and the pictures use.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PageId {
    /// The summary of the connection: the first row and the page a window opens on (docs/spec-connections-ia.md ia-S45).
    Overview,
    Containers,
    Images,
    Volumes,
    Networks,
    Pods,
    Services,
    // R07: the other kinds of a cluster (docs/spec-kube-remote.md).
    Workloads,
    Ingresses,
    ConfigMaps,
    Secrets,
    Nodes,
    Events,
    Machines,
    Connections,
    Monitor,
    Commands,
    Settings,
    About,
    FirstRun,
}

/// The sidebar groups, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Docker,
    Kubernetes,
    Colima,
    General,
}

impl Group {
    pub const ALL: [Group; 4] = [
        Group::Docker,
        Group::Kubernetes,
        Group::Colima,
        Group::General,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Group::Docker => "Docker",
            Group::Kubernetes => "Kubernetes",
            Group::Colima => "Colima",
            Group::General => "General",
        }
    }
}

impl PageId {
    /// Every page, in sidebar order; the first-run page last (it has no sidebar item).
    pub const ALL: [PageId; 20] = [
        PageId::Overview,
        PageId::Containers,
        PageId::Images,
        PageId::Volumes,
        PageId::Networks,
        PageId::Pods,
        PageId::Services,
        PageId::Workloads,
        PageId::Ingresses,
        PageId::ConfigMaps,
        PageId::Secrets,
        PageId::Nodes,
        PageId::Events,
        PageId::Machines,
        PageId::Connections,
        PageId::Monitor,
        PageId::Commands,
        PageId::Settings,
        PageId::About,
        PageId::FirstRun,
    ];

    /// The id of `--page`, the folder name, `sidebar.<id>` and `page.<id>`.
    pub fn id(self) -> &'static str {
        match self {
            PageId::Overview => "overview",
            PageId::Containers => "containers",
            PageId::Images => "images",
            PageId::Volumes => "volumes",
            PageId::Networks => "networks",
            PageId::Pods => "pods",
            PageId::Services => "services",
            PageId::Workloads => "workloads",
            PageId::Ingresses => "ingresses",
            PageId::ConfigMaps => "configmaps",
            PageId::Secrets => "secrets",
            PageId::Nodes => "nodes",
            PageId::Events => "events",
            PageId::Machines => "machines",
            PageId::Connections => "connections",
            PageId::Monitor => "monitor",
            PageId::Commands => "commands",
            PageId::Settings => "settings",
            PageId::About => "about",
            PageId::FirstRun => "first_run",
        }
    }

    pub fn from_id(id: &str) -> Option<PageId> {
        PageId::ALL.into_iter().find(|p| p.id() == id)
    }

    /// The title the sidebar and the page head show.
    pub fn title(self) -> &'static str {
        match self {
            PageId::Overview => "Overview",
            PageId::Containers => "Containers",
            PageId::Images => "Images",
            PageId::Volumes => "Volumes",
            PageId::Networks => "Networks",
            PageId::Pods => "Pods",
            PageId::Services => "Services",
            PageId::Workloads => "Workloads",
            PageId::Ingresses => "Ingresses",
            PageId::ConfigMaps => "ConfigMaps",
            PageId::Secrets => "Secrets",
            PageId::Nodes => "Nodes",
            PageId::Events => "Events",
            PageId::Machines => "Machines",
            PageId::Connections => "Connections",
            PageId::Monitor => "Activity Monitor",
            PageId::Commands => "Commands",
            PageId::Settings => "Settings",
            PageId::About => "About",
            PageId::FirstRun => "First run",
        }
    }

    /// The sidebar group, `None` for a page that has no group: the first run (no sidebar item) and Connections (the switcher and Ctrl+0
    /// reach it; until the switcher lands it has one temporary row at the foot of the sidebar).
    pub fn group(self) -> Option<Group> {
        Some(match self {
            PageId::Containers | PageId::Images | PageId::Volumes | PageId::Networks => {
                Group::Docker
            }
            PageId::Pods
            | PageId::Services
            | PageId::Workloads
            | PageId::Ingresses
            | PageId::ConfigMaps
            | PageId::Secrets
            | PageId::Nodes
            | PageId::Events => Group::Kubernetes,
            PageId::Machines | PageId::Commands => Group::Colima,
            PageId::Monitor | PageId::Settings | PageId::About => Group::General,
            PageId::Overview | PageId::Connections | PageId::FirstRun => return None,
        })
    }

    /// The kit icon of the sidebar item.
    pub fn icon(self) -> &'static str {
        match self {
            PageId::Overview => "layout-grid",
            PageId::Containers => "box",
            PageId::Images => "layers",
            PageId::Volumes => "hard-drive",
            PageId::Networks => "network",
            PageId::Pods => "package",
            PageId::Services => "globe",
            PageId::Workloads => "layers",
            PageId::Ingresses => "globe",
            PageId::ConfigMaps => "file-text",
            PageId::Secrets => "key",
            PageId::Nodes => "server",
            PageId::Events => "bell",
            PageId::Machines => "server",
            PageId::Connections => "plug",
            PageId::Monitor => "chart-line",
            PageId::Commands => "terminal",
            PageId::Settings => "settings",
            PageId::About => "info",
            PageId::FirstRun => "rocket",
        }
    }

    /// Whether the page observes the shared target and reloads itself on `TargetChanged` (so the shell keeps its view when the target
    /// changes). The other pages are built again for the new target.
    pub fn follows_target(self) -> bool {
        matches!(
            self,
            PageId::Images
                | PageId::Volumes
                | PageId::Networks
                | PageId::Pods
                | PageId::Services
                | PageId::Workloads
                | PageId::Ingresses
                | PageId::ConfigMaps
                | PageId::Secrets
                | PageId::Nodes
                | PageId::Events
                | PageId::Commands
                | PageId::Machines
        )
    }

    /// The pages of one sidebar group, in order.
    pub fn in_group(group: Group) -> impl Iterator<Item = PageId> {
        PageId::ALL
            .into_iter()
            .filter(move |p| p.group() == Some(group))
    }
}

/// What the app hands to a page when it builds its view.
#[derive(Clone)]
pub struct PageEnv {
    /// Every client trait, answered by the fake world (or later the live engine). Effects run against these.
    pub clients: DeskClients,
    pub world: WorldInfo,
    /// The target the page acts on when it was built (a snapshot); `None` while none is chosen. A page that follows the target reads
    /// [`PageEnv::target_handle`] instead.
    pub target: Option<TargetId>,
    /// The shell's one `@Shared(.selectedMachine)`: every page puts a clone of this handle in its state
    /// (`XState::new(env.target_handle.clone())`), reads it with `.get()` and observes it with `Effect::observe_shared`. A page for
    /// which [`PageId::follows_target`] is true is built once and gets `TargetChanged`; any other page is built again by the shell
    /// when the target changes.
    pub target_handle: Shared<Option<TargetId>>,
    /// Why there is no target while `target` is `None` (the targets are loading, the machines could not be read, there are none, or
    /// Colima is not installed); `None` while one is chosen. A Docker page draws the screen that says it (`NoTarget::screen`).
    pub no_target: Option<NoTarget>,
    /// A named state to draw (`--state`): a sheet or a menu open, a banner showing. One of the page's `STATES`.
    pub state: Option<String>,
    /// The handle a page uses to fill the toolbar row: its round buttons, its subtitle and its search field (`ToolbarSlots`).
    /// Added after the contract was frozen; a page that never touches it keeps the row with the title and the target chip only.
    pub toolbar: ToolbarSlots,
    /// The window's background jobs (`desk_state::jobs`): what a sheet's main button starts runs there, so it goes on while another
    /// page is open. A page puts a clone in its state (`XState::new(..).with_jobs(env.jobs.clone())`) and draws the rows of its own page.
    pub jobs: desk_state::Jobs,
}

/// The fixed entry point of a page, as the registry holds it.
#[derive(Clone, Copy)]
pub struct PageEntry {
    pub id: PageId,
    pub view: fn(&PageEnv, &mut Window, &mut App) -> AnyView,
    pub driver_ids: &'static [&'static str],
    pub states: &'static [&'static str],
}

macro_rules! entry_of {
    ($id:expr, $m:ident) => {
        PageEntry {
            id: $id,
            view: $m::view,
            driver_ids: $m::DRIVER_IDS,
            states: $m::STATES,
        }
    };
}

/// The entry point of a page.
pub fn entry(id: PageId) -> PageEntry {
    match id {
        PageId::Overview => entry_of!(id, overview),
        PageId::Containers => entry_of!(id, containers),
        PageId::Images => entry_of!(id, images),
        PageId::Volumes => entry_of!(id, volumes),
        PageId::Networks => entry_of!(id, networks),
        PageId::Pods => entry_of!(id, pods),
        PageId::Services => entry_of!(id, services),
        PageId::Workloads => entry_of!(id, workloads),
        PageId::Ingresses => entry_of!(id, ingresses),
        PageId::ConfigMaps => entry_of!(id, configmaps),
        PageId::Secrets => entry_of!(id, secrets),
        PageId::Nodes => entry_of!(id, nodes),
        PageId::Events => entry_of!(id, events),
        PageId::Machines => entry_of!(id, machines),
        PageId::Connections => entry_of!(id, connections),
        PageId::Monitor => entry_of!(id, monitor),
        PageId::Commands => entry_of!(id, commands),
        PageId::Settings => entry_of!(id, settings),
        PageId::About => entry_of!(id, about),
        PageId::FirstRun => entry_of!(id, first_run),
    }
}
