// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! Named states of the fleet feature for the pictures (`--state fleet-…`): each is reached by running the feature's own reducer over the
//! fake world's list, with the effects left unrun (a run's events are fed in by hand, so a "running" picture stays still).

use desk_model::{DeskClients, DeskError, ErrorCode, Reachability, Timestamp};
use desk_state::compose::PresentationAction;
use desk_state::fleet::{
    reducer, ChooseAction, ChooseSheet, ContainerSelector, FleetAction as A, FleetEvent,
    FleetState, OpKind, RestartBy, TargetState, DOWN_GRACE,
};
use desk_state::{binding, Reducer};
use std::time::Duration;

pub const STATES: &[&str] = &[
    "fleet-select",
    "fleet-run-prune",
    "fleet-run-pull",
    "fleet-run-restart",
    "fleet-prod-ask",
    "fleet-progress",
    "fleet-failed",
    "fleet-done",
    "fleet-cancelled",
    "fleet-banner-down",
    "fleet-banner-back",
];

struct Rig {
    state: FleetState,
}

impl Rig {
    fn send(&mut self, action: A) {
        // The effects a reducer returns are the store's to run; a picture does not run them.
        let _ = reducer().reduce(&mut self.state, action);
    }
    fn choose(&mut self, a: ChooseAction) {
        self.send(A::Choose(PresentationAction::Presented(a)));
    }
}

fn id_of(state: &FleetState, name: &str) -> desk_model::TargetId {
    state
        .rows
        .iter()
        .find(|r| r.connection.name == name)
        .unwrap_or_else(|| panic!("no connection {name} in the world"))
        .connection
        .id()
}

fn unreachable_since(since: Timestamp) -> Reachability {
    Reachability::Unreachable {
        error: DeskError::new(ErrorCode::Timeout, "Connection timed out after 10 s")
            .with_recovery("Check that the host is on and reachable, then press Test"),
        since,
    }
}

/// The fleet state of `name`, or none for a name that is not one of [`STATES`].
pub fn state_for(name: Option<&str>, clients: &DeskClients) -> Option<FleetState> {
    let name = name.filter(|n| STATES.contains(n))?;
    let rows = futures_lite::future::block_on(clients.connections.list()).unwrap_or_default();
    let mut rig = Rig {
        state: FleetState::default(),
    };
    rig.send(A::Polled(Ok(rows), Duration::ZERO));
    let four = ["prod-1", "build-box", "lab-tls", "staging-2"];
    let ids = |rig: &Rig, names: &[&str]| -> Vec<_> {
        names.iter().map(|n| id_of(&rig.state, n)).collect()
    };
    match name {
        "fleet-select" => {
            let sel = ids(&rig, &["prod-1", "build-box", "lab-tls"]);
            rig.send(A::SelectionSet(sel));
        }
        "fleet-banner-down" => {
            // staging-2 as a favourite that has not answered for a minute.
            let mut rows = rig.state.rows.clone();
            for r in &mut rows {
                if r.connection.name == "staging-2" {
                    r.connection.favourite = true;
                    r.reachability = unreachable_since(Timestamp::UNIX_EPOCH);
                }
            }
            rig.send(A::Polled(Ok(rows.clone()), Duration::ZERO));
            rig.send(A::Polled(Ok(rows), DOWN_GRACE));
        }
        "fleet-banner-back" => {
            let mut down = rig.state.rows.clone();
            for r in &mut down {
                if r.connection.name == "prod-1" {
                    r.reachability = unreachable_since(Timestamp::UNIX_EPOCH);
                }
            }
            let up = rig.state.rows.clone();
            rig.send(A::Polled(Ok(down.clone()), Duration::ZERO));
            rig.send(A::Polled(Ok(down), DOWN_GRACE));
            rig.send(A::Polled(Ok(up), DOWN_GRACE + Duration::from_secs(15)));
        }
        _ => {
            let sel = ids(&rig, &four);
            rig.send(A::SelectionSet(sel));
            rig.send(A::RunOnPressed);
            match name {
                "fleet-run-pull" => {
                    rig.choose(ChooseAction::Binding(binding!(
                        ChooseSheet,
                        kind,
                        OpKind::PullImage
                    )));
                    rig.choose(ChooseAction::Binding(binding!(
                        ChooseSheet,
                        reference,
                        "nginx:1.27".to_string()
                    )));
                }
                "fleet-run-restart" => {
                    rig.choose(ChooseAction::Binding(binding!(
                        ChooseSheet,
                        kind,
                        OpKind::RestartContainers
                    )));
                    rig.choose(ChooseAction::Binding(binding!(
                        ChooseSheet,
                        restart_by,
                        RestartBy::Names
                    )));
                    rig.choose(ChooseAction::Binding(binding!(
                        ChooseSheet,
                        names,
                        "web, db".to_string()
                    )));
                }
                "fleet-run-prune" => {}
                _ => {
                    rig.choose(ChooseAction::RunTapped);
                    if name != "fleet-prod-ask" {
                        progress(&mut rig, name);
                    }
                }
            }
        }
    }
    Some(rig.state)
}

/// The events of a prune on the four hosts, up to where the named picture stops.
fn progress(rig: &mut Rig, name: &str) {
    // The question for prod-1 is answered first (it is tagged prod).
    rig.send(A::confirm_run());
    let id = |n: &str| id_of(&rig.state, n);
    let (prod, build, lab, stg) = (
        id("prod-1"),
        id("build-box"),
        id("lab-tls"),
        id("staging-2"),
    );
    let ev = |rig: &mut Rig, i: &desk_model::TargetId, s: TargetState| {
        rig.send(A::RunEvent(FleetEvent::State(i.clone(), s)));
    };
    let done = |text: &str| TargetState::Done(text.to_string());
    let timeout = TargetState::Failed(
        DeskError::new(ErrorCode::Timeout, "Connection timed out after 10 s")
            .with_recovery("Check that the host is on and reachable, then press Test"),
    );
    match name {
        "fleet-progress" => {
            // Three at a time: prod-1 done, two running, staging-2 waits its turn.
            ev(rig, &prod, done("Removed 4 images, freed 1.2 GB"));
            ev(rig, &build, TargetState::Running(None));
            ev(rig, &lab, TargetState::Running(None));
        }
        "fleet-done" | "fleet-failed" => {
            ev(rig, &prod, done("Removed 4 images, freed 1.2 GB"));
            ev(rig, &build, done("Removed 2 images, freed 340 MB"));
            ev(rig, &lab, done("Nothing to remove"));
            ev(
                rig,
                &stg,
                if name == "fleet-failed" {
                    timeout
                } else {
                    done("Removed 1 image, freed 88 MB")
                },
            );
            let results = vec![
                (prod, done("Removed 4 images, freed 1.2 GB")),
                (build, done("Removed 2 images, freed 340 MB")),
                (lab, done("Nothing to remove")),
                (
                    stg,
                    if name == "fleet-failed" {
                        TargetState::Failed(DeskError::new(
                            ErrorCode::Timeout,
                            "Connection timed out after 10 s",
                        ))
                    } else {
                        done("Removed 1 image, freed 88 MB")
                    },
                ),
            ];
            rig.send(A::RunFinished(results));
        }
        "fleet-cancelled" => {
            ev(rig, &prod, done("Removed 4 images, freed 1.2 GB"));
            ev(rig, &build, TargetState::Running(None));
            rig.send(A::progress(desk_state::fleet::ProgressAction::CancelTapped));
        }
        _ => {}
    }
    let _ = ContainerSelector::Names(vec![]);
}
