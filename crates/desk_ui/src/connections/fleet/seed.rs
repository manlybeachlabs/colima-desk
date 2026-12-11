// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! Named states of the fleet feature for the pictures (`--state fleet-…`): each is reached by running the feature's own reducer over the
//! fake world's list, with the effects left unrun (a run's events are fed to its job by hand, so a "running" picture stays still).

use desk_model::{ConnectionStatus, DeskError, ErrorCode, Reachability, Timestamp};
use desk_state::compose::PresentationAction;
use desk_state::fleet::{
    reducer, ChooseAction, ChooseSheet, FleetAction as A, FleetEvent, FleetState, OpKind,
    RestartBy, TargetState, DOWN_GRACE,
};
use desk_state::jobs::{Jobs, JobsAction};
use desk_state::{binding, Deps, Reducer};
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
    "fleet-details",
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

/// The fleet state of `name`, or none for a name that is not one of [`STATES`]. `rows` is the list the page already loaded (the page's
/// own seed waited for it), so nothing here waits on a client: a picture's state is never made by blocking the window's thread.
pub fn state_for(name: Option<&str>, rows: Vec<ConnectionStatus>) -> Option<FleetState> {
    let name = name.filter(|n| STATES.contains(n))?;
    // The run is a job of the app: a store of its own over a manual executor that never runs, fed by hand below.
    let jobs = Jobs::manual(Deps::test()).0;
    let mut rig = Rig {
        state: FleetState::default().with_jobs(jobs),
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

/// The events of a prune on the four hosts, up to where the named picture stops. The run's row is the picture (Details, for
/// `fleet-details`, opens the sheet over it).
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
    let job = rig.state.jobs.state().jobs[0].id;
    let ev = |rig: &mut Rig, i: &desk_model::TargetId, s: TargetState| {
        rig.state
            .jobs
            .send(JobsAction::Fleet(job, FleetEvent::State(i.clone(), s)));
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
        "fleet-done" | "fleet-failed" | "fleet-details" => {
            ev(rig, &prod, done("Removed 4 images, freed 1.2 GB"));
            ev(rig, &build, done("Removed 2 images, freed 340 MB"));
            ev(rig, &lab, done("Nothing to remove"));
            ev(
                rig,
                &stg,
                if name != "fleet-done" {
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
                    if name != "fleet-done" {
                        TargetState::Failed(DeskError::new(
                            ErrorCode::Timeout,
                            "Connection timed out after 10 s",
                        ))
                    } else {
                        done("Removed 1 image, freed 88 MB")
                    },
                ),
            ];
            rig.state.jobs.send(JobsAction::FleetDone(job, results));
            // Details opens the per-target sheet of the run that failed.
            if name == "fleet-details" {
                rig.send(A::DetailsTapped(job));
            }
        }
        "fleet-cancelled" => {
            ev(rig, &prod, done("Removed 4 images, freed 1.2 GB"));
            ev(rig, &build, TargetState::Running(None));
            rig.send(A::CancelTapped(job));
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Second review TQ5: a fleet picture state is made from the rows the page already loaded; it never waits on a client.
    #[test]
    fn case_fr3_01_a_fleet_state_is_made_from_the_rows_it_is_given() {
        let world = desk_fakes::World::load("remote").unwrap();
        let rows = futures_lite::future::block_on(world.clients().connections.list()).unwrap();
        assert!(!rows.is_empty());
        let seeded = state_for(Some("fleet-select"), rows.clone()).unwrap();
        // The fleet leaves the Colima machines out; every other row of the list is there.
        assert!(!seeded.rows.is_empty() && seeded.rows.len() <= rows.len());
        assert_eq!(seeded.selected.len(), 3);
        // A name that is not a fleet state is not seeded, whatever the rows.
        assert!(state_for(Some("list"), rows).is_none());
    }
}
