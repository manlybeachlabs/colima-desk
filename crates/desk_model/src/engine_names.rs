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

/// The machine whose socket this is: `~/.colima/default/docker.sock` is `default`, `<COLIMA_HOME>/work/docker.sock` is `work` (a socket
/// in a folder named `colima` or `.colima`, one folder per machine). `None` for any other path.
pub fn colima_machine_of_socket(path: &str) -> Option<String> {
    let path = path.strip_prefix("unix://").unwrap_or(path);
    let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    match parts.as_slice() {
        [.., home, machine, "docker.sock"]
            if matches!(*home, "colima" | ".colima") && !machine.is_empty() =>
        {
            Some((*machine).to_string())
        }
        _ => None,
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

/// What a Docker context that is not a Colima machine's is called by its name alone: `orbstack` is OrbStack, `desktop-linux` Docker
/// Desktop, `default` Docker, else the name itself ("kiri", "arcbox").
pub fn engine_of_context(name: &str) -> String {
    match kind_of_context(name) {
        Some(EngineKind::Colima) | None if name.is_empty() || name == "default" => {
            EngineKind::Docker.title().to_string()
        }
        Some(EngineKind::Colima) | None => name.to_string(),
        Some(kind) => kind.title().to_string(),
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

/// What to do to make an engine run, as a short imperative ("Open OrbStack", "Start Docker", "Start the machine").
fn action_words(kind: EngineKind, name: &str) -> String {
    match kind {
        EngineKind::OrbStack => "Open OrbStack".into(),
        EngineKind::DockerDesktop => "Open Docker Desktop".into(),
        EngineKind::RancherDesktop => "Open Rancher Desktop".into(),
        EngineKind::Podman => "Start Podman".into(),
        EngineKind::RootlessDocker => "Start rootless Docker".into(),
        EngineKind::Docker => "Start Docker".into(),
        EngineKind::Colima => "Start the machine".into(),
        EngineKind::Other => format!("Open {name}"),
    }
}

/// What to do when the engine is not running: one short sentence that ends at Check Again. Colima's machines say it with a button
/// instead.
pub fn hint(kind: EngineKind, name: &str) -> String {
    format!("{}, then Check Again", action_words(kind, name))
}

/// What a Docker socket path is called, when only the path is known (the transport's view): `~/.orbstack/run/docker.sock` is OrbStack,
/// `/var/run/docker.sock` is Docker, `~/.arcbox/run/docker.sock` is "arcbox" (the folder that holds it, without its dot).
pub fn engine_of_socket(path: &str) -> (EngineKind, String) {
    let path = path.strip_prefix("unix://").unwrap_or(path);
    match kind_of_socket(path) {
        Some(EngineKind::Docker) | None => {}
        Some(kind) => return (kind, kind.title().to_string()),
    }
    if is_system_socket(path) {
        return (EngineKind::Docker, "Docker".into());
    }
    // The folder that holds it, past the generic ones (`run`, `sockets`): `~/.arcbox/run/docker.sock` is arcbox.
    let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    let folders = &parts[..parts.len().saturating_sub(1)];
    for (i, folder) in folders.iter().enumerate().rev() {
        let bare = folder.trim_start_matches('.');
        let generic = matches!(
            bare,
            "run"
                | "sockets"
                | "home"
                | "Users"
                | "var"
                | "tmp"
                | "docker"
                | "sock"
                | "extra"
                | "data"
                | "private"
                | ""
        );
        let home_owner = i > 0 && matches!(folders[i - 1], "Users" | "home");
        if generic || home_owner {
            continue;
        }
        return (EngineKind::Other, bare.to_string());
    }
    (EngineKind::Docker, "Docker".into())
}

/// What a page says when the engine at `endpoint` does not answer, as a title and the line under it: "arcbox is not running" and "Open
/// arcbox, then Try Again". Never "the machine" for a target that is not a Colima machine (fr2 F1). `endpoint` is `unix:///path`, a
/// plain path, a target id (`docker/unix:///path`) or `tcp://host:port`. A Colima socket says it as a machine does.
pub fn not_running_words(endpoint: &str) -> (String, String) {
    let endpoint = endpoint.strip_prefix("docker/").unwrap_or(endpoint);
    if endpoint.contains("://") && !endpoint.starts_with("unix://") {
        return (
            "Docker is not answering".into(),
            "Check that the host is on and reachable, then Try Again".into(),
        );
    }
    let (kind, name) = engine_of_socket(endpoint);
    match kind {
        EngineKind::Colima => (
            "The machine is not running".into(),
            "Start the machine, then try again".into(),
        ),
        _ => (
            format!("{name} is not running"),
            format!("{}, then Try Again", action_words(kind, &name)),
        ),
    }
}

/// A Colima machine's Docker that does not answer while its socket is there (r07 H3, spec-containers-list.md containers-list-S64): Colima says
/// the machine runs, but Docker inside it died or hangs ("connection refused", a timeout). A missing socket is a stopped machine, not
/// this. Every page (Containers, Images, Volumes, Networks, Overview and the window's head) reads it through this one test.
pub fn docker_not_answering(error: &crate::DeskError) -> bool {
    error.code == crate::ErrorCode::DockerUnreachable
        && !error.message.ends_with("no such file")
        && error
            .message
            .strip_prefix("Cannot reach Docker at ")
            .and_then(|rest| rest.rsplit_once(": "))
            .is_some_and(|(path, _)| colima_machine_of_socket(path).is_some())
}

/// The words of [`docker_not_answering`]: the title, the line under it and the head's short note.
pub fn not_answering_words(machine: &str) -> (String, String) {
    (
        format!("Docker in {machine} is not answering"),
        format!("{machine} is running, but Docker inside it does not answer. Restart {machine} to start Docker again."),
    )
}

/// The head's and picker's short note for [`docker_not_answering`].
pub const NOT_ANSWERING_NOTE: &str = "Docker not answering";

/// The recovery line of "Cannot reach Docker at <endpoint>": it names what is not running and what to do (`not_running_words` in one
/// sentence), and says "the machine" only for a Colima socket.
pub fn unreachable_recovery(endpoint: &str) -> String {
    let (title, line) = not_running_words(endpoint);
    if title == "Docker is not answering" || title == "The machine is not running" {
        return line;
    }
    format!("{title}. {line}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sockets_are_named_by_what_listens_on_them() {
        let n = |p| engine_of_socket(p);
        assert_eq!(
            n("/var/run/docker.sock"),
            (EngineKind::Docker, "Docker".into())
        );
        assert_eq!(
            n("unix:///Users/me/.orbstack/run/docker.sock"),
            (EngineKind::OrbStack, "OrbStack".into())
        );
        assert_eq!(
            n("/Users/me/.arcbox/run/docker.sock"),
            (EngineKind::Other, "arcbox".into())
        );
        assert_eq!(
            n("/tmp/dk-x/extra/kiri/docker.sock"),
            (EngineKind::Other, "kiri".into())
        );
        assert_eq!(n("/home/me/.colima/work/docker.sock").0, EngineKind::Colima);
        // A socket straight in a home folder is not named after the person.
        assert_eq!(
            n("/home/me/docker.sock"),
            (EngineKind::Docker, "Docker".into())
        );
    }

    #[test]
    fn a_colima_socket_names_its_machine() {
        assert_eq!(
            colima_machine_of_socket("unix:///Users/me/.colima/default/docker.sock"),
            Some("default".into())
        );
        assert_eq!(
            colima_machine_of_socket("/tmp/dk-x/colima/work/docker.sock"),
            Some("work".into())
        );
        assert_eq!(
            colima_machine_of_socket("/Users/me/.kiri/run/docker.sock"),
            None
        );
        assert_eq!(colima_machine_of_socket("/var/run/docker.sock"), None);
    }

    #[test]
    fn case_ctrlist_101_a_colima_socket_that_refuses_is_docker_not_answering() {
        let e = |m: &str| crate::DeskError::new(crate::ErrorCode::DockerUnreachable, m);
        assert!(docker_not_answering(&e(
            "Cannot reach Docker at /Users/me/.colima/default/docker.sock: connection refused"
        )));
        assert!(docker_not_answering(&e(
            "Cannot reach Docker at /tmp/dk-x/colima/work/docker.sock: connect timed out"
        )));
        // A missing socket is a stopped machine; another engine's socket or a remote host is not a machine at all.
        assert!(!docker_not_answering(&e(
            "Cannot reach Docker at /Users/me/.colima/default/docker.sock: no such file"
        )));
        assert!(!docker_not_answering(&e(
            "Cannot reach Docker at /Users/me/.orbstack/run/docker.sock: connection refused"
        )));
        assert!(!docker_not_answering(&e(
            "Cannot reach Docker at tcp://h:2376: connection refused"
        )));
        assert!(!docker_not_answering(
            &crate::DeskError::machine_not_running("default")
        ));
        let (title, line) = not_answering_words("default");
        assert_eq!(title, "Docker in default is not answering");
        assert!(line.contains("Restart default"), "{line}");
        assert!(!title.contains('/'), "no socket path in the title");
    }

    #[test]
    fn only_a_colima_socket_says_machine() {
        assert_eq!(
            unreachable_recovery("/Users/me/.colima/default/docker.sock"),
            "Start the machine, then try again"
        );
        assert_eq!(
            unreachable_recovery("/Users/me/.arcbox/run/docker.sock"),
            "arcbox is not running. Open arcbox, then Try Again"
        );
        assert_eq!(
            unreachable_recovery("unix:///Users/me/.orbstack/run/docker.sock"),
            "OrbStack is not running. Open OrbStack, then Try Again"
        );
        assert_eq!(
            unreachable_recovery("/var/run/docker.sock"),
            "Docker is not running. Start Docker, then Try Again"
        );
        assert_eq!(
            unreachable_recovery("tcp://build-1:2376"),
            "Check that the host is on and reachable, then Try Again"
        );
        for p in [
            "/a/.arcbox/run/docker.sock",
            "/var/run/docker.sock",
            "tcp://h:1",
        ] {
            assert!(!unreachable_recovery(p).contains("machine"), "{p}");
        }
    }
}
