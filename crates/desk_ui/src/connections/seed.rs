// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! Named states: each one is the state a person would reach, built by running real actions against the world's fake clients.

use desk_model::{DeskClients, DeskError, ErrorCode, TargetId};
use desk_state::connections::{
    reducer, ConnectionsAction as A, ConnectionsState, SheetAction as SA, SheetTab, SSH_TEST,
};
use desk_state::{Deps, Store, ThreadSpawn};
use std::sync::Arc;
use std::time::Duration;

/// A real store over the page's reducer, run on threads: the state a person would reach by pressing, with the effects let to finish.
struct Rig(Store<ConnectionsState, A>);

impl Rig {
    fn new(clients: &DeskClients) -> Self {
        let deps = Deps::live(clients.clone());
        Rig(Store::new(
            ConnectionsState::default(),
            reducer(),
            deps,
            Arc::new(ThreadSpawn),
        ))
    }
    /// Sends an action and waits until its effects (and the actions they send) are done.
    fn send(&mut self, action: A) {
        self.0.send(action);
        let mut quiet = 0;
        for _ in 0..2000 {
            // Only this store's effects: the page's own, when it is already live, are not ours to wait for.
            if self.0.in_flight().is_empty() {
                quiet += 1;
                if quiet >= 5 {
                    break;
                }
            } else {
                quiet = 0;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    fn sh(&mut self, action: SA) {
        self.send(A::sheet(action));
    }
}

pub const STATES: &[&str] = &[
    "loading",
    "empty",
    "error",
    "unreachable",
    "token-expired",
    "no-match",
    "tag-prod",
    "banner",
    "remove-confirm",
    "edit",
    "add-ssh",
    "add-ssh-picked",
    "add-ssh-typed",
    "add-ssh-bad-address",
    "add-ssh-tested",
    "add-ssh-host-key",
    "add-ssh-terminal",
    "add-ssh-auth",
    "add-ssh-no-docker",
    "add-ssh-timeout",
    "add-ssh-added",
    "add-kube",
    "add-kube-tested",
    "add-kube-expired",
    "add-kube-bad-file",
    "add-import",
    "add-import-none",
];

fn id_of(name: &str) -> TargetId {
    match name {
        "prod-1" => TargetId::new("docker/ssh://deploy@prod-1"),
        n if n.contains('-')
            && !n.starts_with("kind")
            && !n.starts_with("eks")
            && !n.starts_with("gke") =>
        {
            TargetId::new(format!("docker/ssh://{n}"))
        }
        n => TargetId::new(format!("kube/{n}")),
    }
}

fn err(code: ErrorCode, message: &str, hint: &str) -> DeskError {
    DeskError::new(code, message).with_recovery(hint)
}

/// The state to draw for `name`, or `None` for the plain page (nothing seeded, the page loads by itself).
pub fn state_for(name: Option<&str>, clients: &DeskClients) -> Option<ConnectionsState> {
    let name = name?;
    let mut s = Rig::new(clients);
    if name == "loading" {
        return Some(s.0.state());
    }
    if name == "error" {
        s.send(A::Loaded(Err(DeskError::new(
            ErrorCode::CommandFailed,
            "The connections could not be read",
        )
        .with_recovery("Press Try Again"))));
        return Some(s.0.state());
    }
    s.send(A::Load);
    let sheet_kube =
        name.starts_with("add-kube") || name == "add-import" || name == "add-import-none";
    if sheet_kube {
        // Kubernetes contexts and Docker contexts already in the list cannot be ticked: draw the tab as on a fresh install.
        for n in ["eks-staging", "kind-dev", "gke-prod"] {
            s.send(A::RemovePressed(id_of(n)));
            s.send(A::confirm_remove(id_of(n)));
        }
    }
    s.send(A::DismissBanner);
    match name {
        "empty" => {
            for n in [
                "prod-1",
                "build-box",
                "staging-2",
                "lab-tls",
                "eks-staging",
                "kind-dev",
                "gke-prod",
            ] {
                s.send(A::RemovePressed(id_of(n)));
                s.send(A::confirm_remove(id_of(n)));
            }
        }
        "unreachable" => s.send(A::Select(id_of("staging-2"))),
        "token-expired" => s.send(A::Select(id_of("gke-prod"))),
        "no-match" => s.send(A::FilterChanged("zzz".into())),
        "tag-prod" => s.send(A::TagChosen(Some("prod".into()))),
        "banner" => s.send(A::Removed(Err(err(
            ErrorCode::Unsupported,
            "Removing is not available on prod-1",
            "Try again in a moment",
        )))),
        "remove-confirm" => s.send(A::RemovePressed(id_of("prod-1"))),
        "edit" => s.send(A::EditPressed(id_of("build-box"))),
        n if n.starts_with("add-ssh") => {
            s.send(A::AddPressed);
            match n {
                "add-ssh" => {}
                "add-ssh-picked" => s.sh(SA::SshPicked(Some("nas".into()))),
                "add-ssh-typed" => s.sh(SA::SshTypedChanged("deploy@203.0.113.7:2222".into())),
                "add-ssh-bad-address" => s.sh(SA::SshTypedChanged("deploy@ host".into())),
                "add-ssh-tested" => {
                    s.sh(SA::SshPicked(Some("nas".into())));
                    s.sh(SA::TestPressed);
                }
                "add-ssh-added" => s.sh(SA::SshPicked(Some("prod-1".into()))),
                "add-ssh-timeout" => {
                    s.sh(SA::SshTypedChanged("deploy@nas-down".into()));
                    s.sh(SA::TestPressed);
                }
                other => {
                    s.sh(SA::SshPicked(Some("nas".into())));
                    let e = match other {
                        "add-ssh-auth" => err(
                            ErrorCode::AuthFailed,
                            "nas refused the login for admin",
                            "Check the user name and that your key is loaded (ssh-add), then press Test",
                        ),
                        "add-ssh-no-docker" => err(
                            ErrorCode::DockerMissing,
                            "Docker is not installed on nas, or its socket was not found",
                            "Install Docker there, or fill in the Docker socket, then press Test",
                        ),
                        _ => err(
                            ErrorCode::HostKeyUnknown,
                            "The host key of nas is not known yet",
                            "Open a terminal and connect once to accept the key, then press Test",
                        ),
                    };
                    s.sh(SA::Tested(SSH_TEST.into(), Err(e)));
                    if other == "add-ssh-terminal" {
                        s.sh(SA::OpenTerminalPressed);
                    }
                }
            }
        }
        n if n.starts_with("add-kube") => {
            s.send(A::AddPressed);
            s.sh(SA::TabChosen(SheetTab::Kubernetes));
            match n {
                "add-kube" => s.sh(SA::KubeTicked("kind-dev".into())),
                "add-kube-tested" => {
                    s.sh(SA::KubeTicked("eks-staging".into()));
                    s.sh(SA::KubeTicked("kind-dev".into()));
                    s.sh(SA::TestPressed);
                }
                "add-kube-expired" => {
                    s.sh(SA::KubeTicked("eks-staging".into()));
                    s.sh(SA::KubeTicked("gke-prod".into()));
                    s.sh(SA::TestPressed);
                }
                _ => {
                    s.sh(SA::KubePathChanged("/tmp/x".into()));
                    s.sh(SA::KubeReadPressed);
                }
            }
        }
        "add-import" => {
            s.send(A::AddPressed);
            s.sh(SA::TabChosen(SheetTab::Import));
            s.sh(SA::ImportTicked("lab-tcp".into()));
        }
        "add-import-none" => {
            s.send(A::AddPressed);
            s.sh(SA::TabChosen(SheetTab::Import));
            s.sh(SA::ImportLoaded(Ok(vec![])));
        }
        _ => {}
    }
    Some(s.0.state())
}
