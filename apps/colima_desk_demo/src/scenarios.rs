// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The scenarios of the demo app: each one a fake world of `desk_fakes` (the Mac one, or its Linux twin), the page the window opens on,
//! and the words the Scenarios window and menu show. Nothing here reaches a real engine.

use desk_ui::PageId;

/// Where the demo runs: the Mac offers the Mac worlds, Linux the Linux ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Host {
    Mac,
    Linux,
}

impl Host {
    pub fn current() -> Self {
        if std::env::consts::OS == "macos" {
            Host::Mac
        } else {
            Host::Linux
        }
    }
}

/// The groups of the Scenarios window and menu, in their order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Everyday,
    Engines,
    Install,
    Connections,
    Migrate,
    Problems,
}

impl Group {
    pub const ALL: [Group; 6] = [
        Group::Everyday,
        Group::Engines,
        Group::Install,
        Group::Connections,
        Group::Migrate,
        Group::Problems,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Group::Everyday => "Everyday",
            Group::Engines => "First run with other Docker engines",
            Group::Install => "First run without Colima",
            Group::Connections => "Connections",
            Group::Migrate => "Move from Docker Desktop",
            Group::Problems => "When things go wrong",
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Scenario {
    /// The name `--scenario` takes.
    pub id: &'static str,
    pub group: Group,
    pub title: &'static str,
    /// One sentence: what the computer looks like in this scenario.
    pub about: &'static str,
    /// The world on a Mac (`None`: not offered there).
    pub mac: Option<&'static str>,
    /// The world on Linux (`None`: not offered there).
    pub linux: Option<&'static str>,
    pub page: PageId,
    /// The target the window starts on, when it is not the world's first.
    pub target: Option<&'static str>,
}

impl Scenario {
    pub fn world(&self, host: Host) -> Option<&'static str> {
        match host {
            Host::Mac => self.mac,
            Host::Linux => self.linux,
        }
    }
}

const fn s(
    id: &'static str,
    group: Group,
    title: &'static str,
    about: &'static str,
    mac: Option<&'static str>,
    linux: Option<&'static str>,
    page: PageId,
) -> Scenario {
    Scenario {
        id,
        group,
        title,
        about,
        mac,
        linux,
        page,
        target: None,
    }
}

use Group::*;
use PageId::{
    Connections as ConnectionsPage, Containers, FirstRun, Machines, Overview, Pods, Workloads,
};

/// Every scenario, in the order the window and the menu list them.
pub const SCENARIOS: &[Scenario] = &[
    s("busy", Everyday, "A busy day",
      "One machine running 20 containers in three Compose projects, with images, volumes and networks; a second machine is stopped.",
      Some("busy-20"), Some("busy-20-linux"), Containers),
    s("two-running", Everyday, "Two machines running",
      "default with the busy day's containers, and work running too with five containers of its own.",
      Some("two-running"), Some("two-running-linux"), Containers),
    s("compose", Everyday, "Three Compose projects",
      "One machine with the projects blog, metrics and shop.",
      Some("compose-3"), Some("compose-3-linux"), Containers),
    s("kubernetes", Everyday, "Kubernetes on",
      "One machine with Kubernetes: ten pods and six services.",
      Some("k8s-on"), Some("k8s-on-linux"), Pods),
    // R07 (docs/spec-kube-remote.md): a remote cluster as big as a real team's, on Pods, Workloads and its Overview.
    Scenario {
        target: Some("kube/sbase-dev"),
        ..s("big-cluster", Everyday, "A big remote cluster",
            "sbase-dev: 1550 pods in 53 namespaces on 8 nodes, some failing; workloads, ingresses, config maps, secrets and events.",
            Some("k8s-big"), Some("k8s-big-linux"), Pods)
    },
    Scenario {
        target: Some("kube/sbase-dev"),
        ..s("big-cluster-workloads", Everyday, "A big cluster's workloads",
            "The same cluster on Workloads: Deployments with Scale and Restart, StatefulSets, DaemonSets, Jobs and CronJobs.",
            Some("k8s-big"), Some("k8s-big-linux"), Workloads)
    },
    Scenario {
        target: Some("kube/sbase-dev"),
        ..s("big-cluster-health", Everyday, "A big cluster's health",
            "The same cluster on its Overview: nodes ready, what they use, failing pods, workloads not ready and recent warnings.",
            Some("k8s-big"), Some("k8s-big-linux"), Overview)
    },
    s("many", Everyday, "200 containers",
      "One machine with 12 Compose projects of 14 services and 32 loose containers.",
      Some("busy-200"), Some("busy-200-linux"), Containers),
    s("all-stopped", Everyday, "Everything stopped",
      "The busy day with every machine and container stopped.",
      Some("all-stopped"), Some("all-stopped-linux"), Containers),
    s("no-machines", Everyday, "Colima, no machines",
      "Colima is installed but has no machine yet.",
      Some("empty"), Some("empty-linux"), Machines),
    s("engines-one-running", Engines, "Several engines, kiri running",
      "Docker contexts arcbox, colima (the current one), kiri and orbstack; only kiri runs, Colima's default machine is stopped.",
      Some("engines-picker"), Some("engines-picker-linux"), FirstRun),
    s("engines-no-colima-context", Engines, "Several engines, no Colima context",
      "Docker contexts default, arcbox, kiri and orbstack; kiri runs, Colima's default machine is stopped.",
      Some("engines-kiri"), Some("engines-kiri-linux"), FirstRun),
    s("engines-none-running", Engines, "Several engines, nothing running",
      "The same engines with none of them running.",
      Some("engines-stopped"), Some("engines-stopped-linux"), FirstRun),
    s("first-machine", Engines, "Colima installed, no machine yet",
      "A first start where Colima is there and nothing else: the first machine is made here.",
      Some("empty"), Some("empty-linux"), FirstRun),
    s("no-colima", Install, "Colima not installed",
      "Nothing to run containers with yet.",
      Some("no-colima"), Some("no-colima-linux"), FirstRun),
    s("no-colima-brew", Install, "Not installed, Homebrew is there",
      "macOS 15 on Apple silicon with Homebrew; Colima is missing.",
      Some("no-colima-brew"), None, FirstRun),
    s("no-colima-nobrew", Install, "Not installed, no Homebrew",
      "macOS 15 on Apple silicon without Homebrew.",
      Some("no-colima-nobrew"), None, FirstRun),
    s("colima-too-old-mac", Install, "Colima too old",
      "Homebrew with Colima 0.5.6, which is too old.",
      Some("no-colima-old-macos"), None, FirstRun),
    s("apt", Install, "Ubuntu with apt",
      "QEMU, Lima and Colima are missing; sudo works.",
      None, Some("no-colima-apt-linux"), FirstRun),
    s("dnf", Install, "Fedora with dnf, network drops once",
      "The first download of Lima and Colima fails; trying again works.",
      None, Some("no-colima-dnf-linux"), FirstRun),
    s("pacman", Install, "Arch with pacman",
      "Arch Linux with pacman and yay.",
      None, Some("no-colima-pacman-linux"), FirstRun),
    s("zypper", Install, "openSUSE with zypper",
      "openSUSE Leap 15.6.",
      None, Some("no-colima-zypper-linux"), FirstRun),
    s("nix", Install, "NixOS",
      "NixOS 24.11 with nix.",
      None, Some("no-colima-nix-linux"), FirstRun),
    s("brew-linux", Install, "Homebrew on Linux",
      "Alpine with Homebrew and no other package manager.",
      None, Some("no-colima-brew-linux"), FirstRun),
    s("no-package-manager", Install, "No package manager",
      "Alpine with no package manager Colima Desk knows.",
      None, Some("no-colima-none-linux"), FirstRun),
    s("no-sudo", Install, "No sudo",
      "Ubuntu where you cannot use sudo and there is no pkexec.",
      None, Some("no-colima-nosudo-linux"), FirstRun),
    s("offline", Install, "Offline",
      "Ubuntu that cannot reach github.com.",
      None, Some("no-colima-offline-linux"), FirstRun),
    s("colima-too-old-linux", Install, "Colima too old",
      "Linuxbrew with Colima 0.5.6, which is too old.",
      None, Some("no-colima-old-linux"), FirstRun),
    s("no-lima", Install, "Colima without Lima",
      "Ubuntu where Colima is there but Lima is not.",
      None, Some("no-colima-no-lima-linux"), FirstRun),
    Scenario {
        target: Some("docker/ssh://deploy@nas"),
        ..s("remote-sudo", Install, "Remote host asks for a sudo password",
            "The SSH host nas (Fedora 41, dnf) has no Colima, and sudo there asks for a password.",
            None, Some("no-colima-remote-sudo-linux"), Machines)
    },
    s("remote", Connections, "SSH hosts and clusters",
      "The busy day plus SSH hosts, a TCP/TLS host and Kubernetes clusters.",
      Some("remote"), Some("remote-linux"), ConnectionsPage),
    s("many-connections", Connections, "54 connections",
      "46 SSH and TLS hosts, 5 clusters in 9 tags, 3 unreachable, 3 favourites.",
      None, Some("busy-54-linux"), ConnectionsPage),
    // The Connection Manager's own (docs/spec-connections-ia.md ia-S40): each starts on the manager.
    s("first-run-empty", Connections, "First run on an empty computer",
      "Nothing to run containers with: the Connection Manager offers its three ways in.",
      Some("no-colima"), Some("no-colima-linux"), FirstRun),
    s("docker-desktop-only", Connections, "Docker Desktop, no Colima",
      "Docker Desktop runs and Colima is not installed: the manager finds Docker Desktop and offers to add it.",
      Some("desktop-only"), Some("desktop-only-linux"), Overview),
    s("orbstack-and-colima", Connections, "OrbStack and two Colima machines",
      "OrbStack runs beside Colima's default (running) and work (stopped).",
      Some("orbstack-colima"), Some("orbstack-colima-linux"), Overview),
    s("remote-sign-in", Connections, "A remote host and a cluster to sign in to",
      "SSH hosts and clusters; gke-prod's sign-in has expired and its row has Sign in.",
      Some("remote"), Some("remote-linux"), ConnectionsPage),
    // A cluster whose sign-in expired, on its Overview: Sign in waits for the browser (the fake takes two seconds), then the cluster
    // shows (ia-S61..S64).
    Scenario {
        target: Some("kube/gke-prod"),
        ..s("cluster-sign-in", Connections, "A cluster to sign in to",
            "gke-prod's sign-in has expired: its window says Sign in needed and offers Sign in.",
            Some("remote"), Some("remote-linux"), Overview)
    },
    // The Overview's migration card on Linux (ia-S55..S60): Review and copy… opens the sheet.
    s("migration", Migrate, "Docker Desktop to copy",
      "Docker Desktop runs with 3 images, 2 volumes and 3 containers that default does not have; the Overview offers to copy them.",
      None, Some("migrate-linux"), Overview),
    s("migration-skipped", Migrate, "Some already on Colima",
      "Docker Desktop's set where three images and the container cache are already on default, so they are skipped.",
      None, Some("migrate-skipped-linux"), Overview),
    s("migration-low-disk", Migrate, "Not enough disk room",
      "Docker Desktop has more to copy than default has room for: the sheet says so and Copy stays off.",
      None, Some("migrate-low-disk-linux"), Overview),
    s("migrate", Migrate, "Docker Desktop running",
      "4 images, 2 volumes and 3 containers to copy. Open File > Migrate from Docker Desktop…",
      Some("migrate"), None, Containers),
    s("migrate-not-running", Migrate, "Docker Desktop not running",
      "Docker Desktop is installed but not running.",
      Some("migrate-not-running"), None, Containers),
    s("migrate-fail-one", Migrate, "One copy fails",
      "Docker Desktop running; the first copy of a volume fails.",
      Some("migrate-fail-one"), None, Containers),
    s("error", Problems, "Every call fails",
      "The busy day where every call to the engines fails.",
      Some("error"), Some("error-linux"), Containers),
];

/// The scenario the demo starts on when none is asked for.
pub const DEFAULT: &str = "busy";

/// The scenarios offered on `host`, in order.
pub fn offered(host: Host) -> Vec<&'static Scenario> {
    SCENARIOS
        .iter()
        .filter(|s| s.world(host).is_some())
        .collect()
}

/// The scenario called `id` on `host`.
pub fn find(id: &str, host: Host) -> Option<&'static Scenario> {
    offered(host).into_iter().find(|s| s.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn case_demo_01_every_scenario_loads_its_world_on_both_hosts() {
        for host in [Host::Mac, Host::Linux] {
            for s in offered(host) {
                let world = s.world(host).unwrap();
                desk_fakes::World::load(world)
                    .unwrap_or_else(|e| panic!("{} on {host:?}: {e}", s.id));
            }
        }
    }

    #[test]
    fn case_demo_02_ids_are_unique_and_every_group_has_a_scenario_on_some_host() {
        let mut seen = std::collections::HashSet::new();
        for s in SCENARIOS {
            assert!(seen.insert(s.id), "{} twice", s.id);
            assert!(s.about.ends_with('.') || s.about.ends_with('…'), "{}", s.id);
        }
        for g in Group::ALL {
            assert!(SCENARIOS.iter().any(|s| s.group == g), "{g:?} is empty");
        }
        assert!(find(DEFAULT, Host::Mac).is_some());
        assert!(find(DEFAULT, Host::Linux).is_some());
    }

    #[test]
    fn case_demo_03_each_host_gets_only_its_own_worlds() {
        for s in offered(Host::Linux) {
            let w = s.world(Host::Linux).unwrap();
            assert!(w.ends_with("-linux"), "{} gives {w} on Linux", s.id);
        }
        for s in offered(Host::Mac) {
            let w = s.world(Host::Mac).unwrap();
            assert!(!w.ends_with("-linux"), "{} gives {w} on a Mac", s.id);
        }
        assert!(find("migrate", Host::Linux).is_none());
        assert!(find("migration", Host::Mac).is_none());
        assert!(find("apt", Host::Mac).is_none());
    }

    /// CASE-DEMO-07 (demo-S11): the migration scenarios on Linux and the cluster sign-in open on Overview; the part 1 scenarios that open a
    /// connection's window open there too.
    #[test]
    fn case_demo_07_migration_and_sign_in_scenarios_open_on_overview() {
        for id in [
            "migration",
            "migration-skipped",
            "migration-low-disk",
            "cluster-sign-in",
        ] {
            let s = find(id, Host::Linux).unwrap_or_else(|| panic!("{id}"));
            assert_eq!(s.page, Overview, "{id}");
        }
        assert_eq!(
            find("cluster-sign-in", Host::Linux).unwrap().target,
            Some("kube/gke-prod")
        );
        for id in ["docker-desktop-only", "orbstack-and-colima"] {
            assert_eq!(find(id, Host::Linux).unwrap().page, Overview, "{id}");
        }
    }

    /// CASE-DEMO-06 (demo-S09): the Connection Manager's four scenarios are offered on both systems, each on a world of its own kind.
    #[test]
    fn case_demo_06_the_connection_manager_scenarios_are_offered_on_both_hosts() {
        for host in [Host::Mac, Host::Linux] {
            for (id, world) in [
                ("first-run-empty", "no-colima"),
                ("docker-desktop-only", "desktop-only"),
                ("orbstack-and-colima", "orbstack-colima"),
                ("remote-sign-in", "remote"),
            ] {
                let s = find(id, host).unwrap_or_else(|| panic!("{id} on {host:?}"));
                assert!(
                    s.world(host).unwrap().starts_with(world),
                    "{id} on {host:?}"
                );
            }
        }
    }
}
