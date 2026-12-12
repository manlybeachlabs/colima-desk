// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! What each engine on this computer is called (owner round 4, R4-2). A Docker context name and a socket path are what the person has
//! on their disk (`default`, `orbstack`, `kiri`, `~/.arcbox/run/docker.sock`); the first run says what they are: OrbStack, Docker
//! Desktop, Rancher Desktop, Podman, Colima · work, or, for one we do not know, the context's own name ("kiri", "arcbox").
//! Pure text: nothing here touches the disk (the link a socket path points to is read by `System::resolve_socket` and passed in).

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EngineKind {
    Docker,
    RootlessDocker,
    Podman,
    Colima,
    OrbStack,
    DockerDesktop,
    RancherDesktop,
    /// An engine we have no name for: its Docker context's name stands for it.
    Other,
}

impl EngineKind {
    /// The kind's own name ("Docker" for the system socket and for an unknown plain Docker).
    pub fn title(self) -> &'static str {
        match self {
            EngineKind::Docker => "Docker",
            EngineKind::RootlessDocker => "Rootless Docker",
            EngineKind::Podman => "Podman",
            EngineKind::Colima => "Colima",
            EngineKind::OrbStack => "OrbStack",
            EngineKind::DockerDesktop => "Docker Desktop",
            EngineKind::RancherDesktop => "Rancher Desktop",
            EngineKind::Other => "Docker",
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            EngineKind::Docker => "docker",
            EngineKind::RootlessDocker => "rootless-docker",
            EngineKind::Podman => "podman",
            EngineKind::Colima => "colima",
            EngineKind::OrbStack => "orbstack",
            EngineKind::DockerDesktop => "docker-desktop",
            EngineKind::RancherDesktop => "rancher-desktop",
            EngineKind::Other => "other",
        }
    }
    /// The kit icon.
    pub fn icon(self) -> &'static str {
        match self {
            EngineKind::Colima => "server",
            _ => "box",
        }
    }
    /// The place in the list: Docker first, then the apps, then Colima's machines.
    pub fn order(self) -> u8 {
        match self {
            EngineKind::Docker => 0,
            EngineKind::RootlessDocker => 1,
            EngineKind::Podman => 2,
            EngineKind::OrbStack => 3,
            EngineKind::DockerDesktop => 4,
            EngineKind::RancherDesktop => 5,
            EngineKind::Other => 6,
            EngineKind::Colima => 7,
        }
    }
}

/// What kind of engine listens on a Unix socket path (`/var/run/docker.sock`, `/run/user/1000/docker.sock`, `/run/podman/podman.sock`).
/// `None` for a path that says nothing about it.
pub fn kind_of_socket(path: &str) -> Option<EngineKind> {
    let p = path.to_ascii_lowercase();
    if p.contains("orbstack") {
        Some(EngineKind::OrbStack)
    } else if p.contains("rancher") || p.contains("/.rd/") {
        Some(EngineKind::RancherDesktop)
    } else if p.contains("podman") {
        Some(EngineKind::Podman)
    } else if p.contains("colima") || p.contains("/.lima/") {
        Some(EngineKind::Colima)
    } else if p.contains("/.docker/desktop/") || p.ends_with("/.docker/run/docker.sock") {
        Some(EngineKind::DockerDesktop)
    } else if p.starts_with("/run/user/") || p.contains("/.docker/run/") {
        Some(EngineKind::RootlessDocker)
    } else if p.contains("docker") {
        Some(EngineKind::Docker)
    } else {
        None
    }
}

/// The kind from a Docker context's name (`desktop-linux`, `orbstack`, `rancher-desktop`, `colima-work`), when the name says it.
pub fn kind_of_context(name: &str) -> Option<EngineKind> {
    let n = name.to_ascii_lowercase();
    if n.contains("orbstack") {
        Some(EngineKind::OrbStack)
    } else if n == "desktop-linux" || n == "docker-desktop" || n == "desktop" {
        Some(EngineKind::DockerDesktop)
    } else if n.contains("rancher") {
        Some(EngineKind::RancherDesktop)
    } else if n.contains("podman") {
        Some(EngineKind::Podman)
    } else if n == "colima" || n.starts_with("colima-") {
        Some(EngineKind::Colima)
    } else {
        None
    }
}

/// The machine of a Colima context name: `colima` is `default`, `colima-work` is `work`.
pub fn colima_machine_of_context(name: &str) -> Option<String> {
    if name == "colima" {
        Some("default".into())
    } else {
        name.strip_prefix("colima-").map(str::to_string)
    }
}

/// The Docker context Colima writes for a machine.
pub fn colima_context_of(machine: &str) -> String {
    if machine == "default" {
        "colima".into()
    } else {
        format!("colima-{machine}")
    }
}

/// A path with the person's home folder as `~` (`/Users/me/.kiri/run/docker.sock` is `~/.kiri/run/docker.sock`).
pub fn home_short(path: &str) -> String {
    let path = path.strip_prefix("unix://").unwrap_or(path);
    for root in ["/Users/", "/home/"] {
        if let Some(rest) = path.strip_prefix(root) {
            if let Some((_, tail)) = rest.split_once('/') {
                return format!("~/{tail}");
            }
        }
    }
    path.to_string()
}

/// Is this the system's own Docker socket path?
pub fn is_system_socket(path: &str) -> bool {
    matches!(path, "/var/run/docker.sock" | "/run/docker.sock")
}

/// How one engine is shown: its name and the line under it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Naming {
    pub kind: EngineKind,
    pub name: String,
    pub detail: String,
}

/// Names an engine from its Docker context and socket path. `link` is where the socket path points when it is a link
/// (`/var/run/docker.sock` is one on a Mac that has Docker Desktop or OrbStack).
pub fn name_engine(context: &str, path: &str, link: Option<&str>) -> Naming {
    let socket = home_short(path);
    // What the context's name says wins, then the socket, then the link behind it.
    let by_context = kind_of_context(context);
    let by_path = kind_of_socket(path).filter(|k| *k != EngineKind::Docker);
    let by_link = link
        .and_then(kind_of_socket)
        .filter(|k| *k != EngineKind::Docker);
    if let Some(kind) = by_context.or(by_path) {
        let name = match kind {
            EngineKind::Colima => match colima_machine_of_context(context) {
                Some(m) => format!("Colima · {m}"),
                None => "Colima".to_string(),
            },
            k => k.title().to_string(),
        };
        return Naming {
            kind,
            name,
            detail: socket,
        };
    }
    // The `default` context is the system socket (a run may point it elsewhere with DESK_SYSTEM_DOCKER_SOCKET).
    if context == "default" {
        return match (link, by_link) {
            (Some(target), Some(kind)) => Naming {
                kind,
                name: kind.title().to_string(),
                detail: format!("{socket} points to {}", home_short(target)),
            },
            (Some(target), None) => Naming {
                kind: EngineKind::Docker,
                name: "System Docker socket".into(),
                detail: format!("{socket} points to {}", home_short(target)),
            },
            // Not a link: the Docker service of this computer.
            (None, _) => Naming {
                kind: EngineKind::Docker,
                name: "Docker".into(),
                detail: format!("System Docker socket · {socket}"),
            },
        };
    }
    if let Some(kind) = kind_of_socket(path) {
        if context == "default" || context.is_empty() {
            let name = match kind {
                EngineKind::RootlessDocker => "Rootless Docker",
                _ => kind.title(),
            };
            return Naming {
                kind,
                name: name.to_string(),
                detail: socket,
            };
        }
    }
    // An engine of ours to name by its context: "kiri", "arcbox".
    let name = if context.is_empty() || context == "default" {
        EngineKind::Docker.title().to_string()
    } else {
        context.to_string()
    };
    Naming {
        kind: EngineKind::Other,
        name,
        detail: socket,
    }
}

/// What to do when the engine is not running: one short sentence that ends at Check Again. Colima's machines say it with a button
/// instead.
pub fn hint(kind: EngineKind, name: &str) -> String {
    match kind {
        EngineKind::OrbStack => "Open OrbStack, then Check Again".into(),
        EngineKind::DockerDesktop => "Open Docker Desktop, then Check Again".into(),
        EngineKind::RancherDesktop => "Open Rancher Desktop, then Check Again".into(),
        EngineKind::Podman => "Start Podman, then Check Again".into(),
        EngineKind::RootlessDocker => "Start rootless Docker, then Check Again".into(),
        EngineKind::Docker => "Start Docker, then Check Again".into(),
        EngineKind::Colima => "Start the machine, then Check Again".into(),
        EngineKind::Other => format!("Open {name}, then Check Again"),
    }
}
