// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! Named states: each one is the state a person would reach, built by running real actions against the world's fake clients.

use desk_model::{DeskClients, DeskError, ErrorCode, TargetId};
use desk_state::connections::{reduce, ConnectionsAction as A, ConnectionsState, SheetTab, SSH_TEST};
use desk_state::testing::TestStore;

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
        n if n.contains('-') && !n.starts_with("kind") && !n.starts_with("eks") && !n.starts_with("gke") => {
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
    let mut s = TestStore::new(ConnectionsState::default(), reduce, clients.clone());
    if name == "loading" {
        return Some(s.state);
    }
    if name == "error" {
        s.send(A::Loaded(Err(DeskError::new(
            ErrorCode::CommandFailed,
            "The connections could not be read",
        )
        .with_recovery("Press Try Again"))));
        return Some(s.state);
    }
    s.send(A::Load);
    let sheet_kube = name.starts_with("add-kube") || name == "add-import" || name == "add-import-none";
    if sheet_kube {
        // Kubernetes contexts and Docker contexts already in the list cannot be ticked: draw the tab as on a fresh install.
        for n in ["eks-staging", "kind-dev", "gke-prod"] {
            s.send(A::RemovePressed(id_of(n)));
            s.send(A::RemoveConfirmed);
        }
    }
    s.state.banner = None;
    match name {
        "empty" => s.state.rows.clear(),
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
                "add-ssh-picked" => s.send(A::SshPicked(Some("nas".into()))),
                "add-ssh-typed" => s.send(A::SshTypedChanged("deploy@203.0.113.7:2222".into())),
                "add-ssh-bad-address" => s.send(A::SshTypedChanged("deploy@ host".into())),
                "add-ssh-tested" => {
                    s.send(A::SshPicked(Some("nas".into())));
                    s.send(A::TestPressed);
                }
                "add-ssh-added" => s.send(A::SshPicked(Some("prod-1".into()))),
                "add-ssh-timeout" => {
                    s.send(A::SshTypedChanged("deploy@nas-down".into()));
                    s.send(A::TestPressed);
                }
                other => {
                    s.send(A::SshPicked(Some("nas".into())));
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
                    s.send(A::Tested(SSH_TEST.into(), Err(e)));
                    if other == "add-ssh-terminal" {
                        s.send(A::OpenTerminalPressed);
                    }
                }
            }
        }
        n if n.starts_with("add-kube") => {
            s.send(A::AddPressed);
            s.send(A::TabChosen(SheetTab::Kubernetes));
            match n {
                "add-kube" => s.send(A::KubeTicked("kind-dev".into())),
                "add-kube-tested" => {
                    s.send(A::KubeTicked("eks-staging".into()));
                    s.send(A::KubeTicked("kind-dev".into()));
                    s.send(A::TestPressed);
                }
                "add-kube-expired" => {
                    s.send(A::KubeTicked("eks-staging".into()));
                    s.send(A::KubeTicked("gke-prod".into()));
                    s.send(A::TestPressed);
                }
                _ => {
                    s.send(A::KubePathChanged("/tmp/x".into()));
                    s.send(A::KubeReadPressed);
                }
            }
        }
        "add-import" => {
            s.send(A::AddPressed);
            s.send(A::TabChosen(SheetTab::Import));
            s.send(A::ImportTicked("lab-tcp".into()));
        }
        "add-import-none" => {
            s.send(A::AddPressed);
            s.send(A::TabChosen(SheetTab::Import));
            s.send(A::ImportTicked("lab-tcp".into()));
            if let Some(sh) = &mut s.state.sheet {
                sh.import.contexts = desk_state::connections::Fetch::Ready(vec![]);
                sh.import.ticked.clear();
            }
        }
        _ => {}
    }
    Some(s.state)
}
