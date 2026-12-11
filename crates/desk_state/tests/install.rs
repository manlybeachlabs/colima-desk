// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The install flow's reducer (`desk_state::install`), exhaustive on `TcaStore`: every change of state is stated, every action an effect
//! sends is received. The world is a fake one (`no-colima-*`): its steps only pretend, and a finished step changes what the next probe
//! finds. Nothing is ever installed. The case ids are in `docs/test-cases-install-colima.md`.

use desk_fakes::World;
use desk_model::*;
use desk_state::install::*;
use desk_state::{
    AlertState, ButtonRole, Deps, Navigator, PresentationAction, RecordingHost, TcaStore,
};
use std::sync::Arc;
use std::time::Duration;

type Store = TcaStore<InstallState, InstallAction>;
type A = InstallAction;

struct Rig {
    store: Store,
    world: World,
    host: RecordingHost,
    navigator: Navigator,
}

/// A store of the install flow for this computer (`host_name` `None`) or an SSH host, over the named fake world.
fn rig(world_name: &str, delay: Duration, host_name: Option<&str>) -> Rig {
    let world = World::load(world_name).unwrap().with_delay(delay);
    let host = RecordingHost::new();
    let navigator = Navigator::new();
    let deps = Deps::test()
        .with_clients(world.clone().clients())
        .with_test_clock()
        .with_host(Arc::new(host.clone()))
        .with_navigator(navigator.clone());
    let store = TcaStore::new(
        InstallState::new(host_name.map(String::from)),
        |s: &mut InstallState, a| reduce(s, a),
        deps,
    );
    Rig {
        store,
        world,
        host,
        navigator,
    }
}

fn local(world_name: &str) -> Rig {
    rig(world_name, Duration::ZERO, None)
}

fn plan_for(facts: &ProbeFacts, remote: Option<RemoteHost>) -> InstallPlan {
    plan(
        facts,
        &PlanContext {
            remote,
            versions: ReleaseVersions::default(),
            skip_krunkit: false,
        },
    )
}

/// What the state says once a probe of `facts` came back.
fn planned(s: &mut InstallState, facts: &ProbeFacts, remote: Option<RemoteHost>) {
    let p = plan_for(facts, remote.clone());
    s.remote = remote;
    s.facts = Some(facts.clone());
    s.stage = Stage::Plan;
    s.steps = p
        .steps
        .iter()
        .map(|x| {
            if x.already_there() {
                StepState::Done
            } else {
                StepState::Todo
            }
        })
        .collect();
    s.plan = Some(p);
}

fn is_probed(a: &A) -> bool {
    matches!(a, A::Probed(Ok(_)))
}

/// Appears and takes the probe's answer.
fn appear(r: &mut Rig) -> ProbeFacts {
    let facts = r.world.probe_facts();
    r.store.send(A::OnAppear, |s| s.stage = Stage::Probing);
    let f = facts.clone();
    r.store
        .receive_where(is_probed, move |s| planned(s, &f, None));
    facts
}

/// The lines a fake step prints (`desk_fakes::install`), and whether it shows a download bar.
fn lines_of(id: &str) -> (Vec<&'static str>, bool) {
    match id {
        "qemu" => (
            vec![
                "Reading package lists...",
                "Unpacking qemu-system-x86 (1:8.2.2+ds-0ubuntu1.4) ...",
                "Setting up qemu-utils (1:8.2.2+ds-0ubuntu1.4) ...",
                "Setting up qemu-system-x86 (1:8.2.2+ds-0ubuntu1.4) ...",
            ],
            false,
        ),
        "lima-colima" | "lima" | "colima" | "docker" => (
            vec![
                "  % Total    % Received  Time    Speed",
                "100 41.2M  100 41.2M  0:00:06  6.8M",
                "lima-2.3.1-Linux-x86_64.tar.gz: OK",
                "colima-Linux-x86_64: OK",
            ],
            true,
        ),
        "kvm" => (vec!["Added the account to the kvm group."], false),
        _ => (vec!["Installing...", "Done."], false),
    }
}

/// Receives what step `i` (running) prints: its lines and its download bar.
fn stream(r: &mut Rig, i: usize, id: &str) {
    let (lines, bar) = lines_of(id);
    let total = lines.len();
    for (n, line) in lines.into_iter().enumerate() {
        let l = line.to_string();
        r.store
            .receive(A::StepOutput(i, l.clone()), move |s| s.output.push(l));
        if bar {
            let p = ((n + 1) as f32 / total as f32) * 0.9;
            r.store.receive(A::StepProgress(i, p), move |s| {
                s.steps[i] = StepState::Running { progress: Some(p) }
            });
        }
    }
}

/// Receives the end of step `i`; `next` is the step that starts (or none: the host is read again).
fn finished_ok(r: &mut Rig, i: usize, next: Option<usize>) {
    r.store.receive(A::StepFinished(i, Ok(())), move |s| {
        s.steps[i] = StepState::Done;
        if let Some(j) = next {
            s.steps[j] = StepState::Running { progress: None };
        }
    });
}

/// The indexes of the steps the button runs.
fn runnable(p: &InstallPlan) -> Vec<usize> {
    (0..p.steps.len())
        .filter(|&i| p.steps[i].runnable() && !p.steps[i].already_there())
        .collect()
}

/// Receives the host read again after the last step: Colima is there and the page is Done.
fn verified_done(r: &mut Rig, p: &InstallPlan) {
    let world = r.world.clone();
    let kvm_added = p.steps.iter().any(|s| s.id == "kvm");
    r.store.receive_where(
        |a| matches!(a, A::Verified(Ok(_))),
        move |s| {
            let after = world.probe_facts();
            s.finished = Some(Finished {
                version: after.colima_version.clone().unwrap(),
                kvm_added,
                path_line: None,
            });
            s.facts = Some(after);
            s.stage = Stage::Done;
        },
    );
    r.store.receive(A::Delegate(Delegate::Installed), |_| {});
}

/// Presses Install Colima and follows every step to Done. Returns the plan.
fn install_to_done(r: &mut Rig) -> InstallPlan {
    let facts = appear(r);
    let p = plan_for(&facts, None);
    let order = runnable(&p);
    let first = order[0];
    r.store.send(A::InstallTapped, move |s| {
        s.stage = Stage::Running;
        s.steps[first] = StepState::Running { progress: None };
    });
    for (n, &i) in order.iter().enumerate() {
        stream(r, i, &p.steps[i].id);
        finished_ok(r, i, order.get(n + 1).copied());
    }
    verified_done(r, &p);
    p
}

// ---- install-S20: Check Again -----------------------------------------------------------------------------------------------------

#[test]
fn install_s20_check_again_probes_again_and_plans_again() {
    let mut r = local("no-colima-apt-linux");
    let facts = appear(&mut r);
    // The host is read again and the plan made again over what is found now.
    r.store.send(A::CheckAgain, |s| s.stage = Stage::Probing);
    let f = facts.clone();
    r.store
        .receive_where(is_probed, move |s| planned(s, &f, None));
    r.store.finish();
}

// ---- install-S08: the probe that fails ----------------------------------------------------------------------------------------------

#[test]
fn install_s08_a_probe_that_fails_says_why_and_try_again_probes_again() {
    let mut r = local("no-colima-apt-linux");
    r.store.send(A::OnAppear, |s| s.stage = Stage::Probing);
    let facts = r.world.probe_facts();
    let f = facts.clone();
    r.store
        .receive_where(is_probed, move |s| planned(s, &f, None));
    // A probe that could not read the host says why in words and keeps the person on the page.
    let why = DeskError::new(ErrorCode::HostUnreachable, "nas did not answer.")
        .with_recovery("Check the network, then try again.");
    let e = why.clone();
    r.store.send(A::Probed(Err(why)), move |s| {
        s.stage = Stage::ProbeFailed(e)
    });
    // Try Again is Check Again.
    r.store.send(A::CheckAgain, |s| s.stage = Stage::Probing);
    let f = facts.clone();
    r.store
        .receive_where(is_probed, move |s| planned(s, &f, None));
    r.store.finish();
}

// ---- install-S21: nothing runs until the primary button --------------------------------------------------------------------------------

#[test]
fn install_s21_nothing_runs_until_the_primary_button() {
    let mut r = local("no-colima-apt-linux");
    appear(&mut r);
    assert!(r.store.in_flight().is_empty());
    assert!(r.store.state().output.is_empty());
    assert!(r.host.requests().is_empty());
    assert!(r.navigator.opened().is_empty());
    assert!(r
        .store
        .state()
        .steps
        .iter()
        .all(|s| matches!(s, StepState::Todo | StepState::Done)));
    // Toggling the Krunkit choice or the output area runs nothing either.
    r.store.send(A::ShowOutputToggled, |s| s.show_output = true);
    r.store.finish();
}

// ---- install-S05 / S06: the steps tick and end in Done ------------------------------------------------------------------------------------

#[test]
fn install_s05_the_steps_tick_one_by_one_and_end_in_done() {
    let mut r = local("no-colima-apt-linux");
    let p = install_to_done(&mut r);
    let state = r.store.state();
    assert_eq!(state.stage, Stage::Done);
    assert!(state.steps.iter().all(|s| *s == StepState::Done));
    assert_eq!(state.steps.len(), p.steps.len());
    assert_eq!(state.finished.as_ref().unwrap().version, "0.10.3");
    r.store.finish();
}

#[test]
fn install_s06_done_shows_the_version_and_create_a_machine_asks_for_the_sheet() {
    let mut r = local("no-colima-apt-linux");
    install_to_done(&mut r);
    // Create a Machine… reads the targets again (Machines needs a target now) and tells the parent to open the New Machine sheet.
    r.store.send(A::CreateMachineTapped, |_| {});
    r.store
        .receive(A::Delegate(Delegate::CreateMachine), |_| {});
    let asked = r.navigator.opened();
    assert_eq!(asked.len(), 1);
    assert!(asked[0].reload_targets);
    r.store.finish();
}

#[test]
fn install_s06_the_kvm_and_path_notes_come_after_success() {
    let mut r = local("no-colima-dnf-linux");
    let facts = appear(&mut r);
    // The Fedora world has the kvm step. The host was read again: Colima is there, the account joined the kvm group, and ~/.local/bin is not on the PATH of a fish shell.
    let mut after = facts.clone();
    after.colima_version = Some("0.10.3".into());
    after.local_bin_on_path = false;
    after.shell = "/usr/bin/fish".into();
    let a = after.clone();
    r.store.send(A::Verified(Ok(Box::new(after))), move |s| {
        s.finished = Some(Finished {
            version: "0.10.3".into(),
            kvm_added: true,
            path_line: Some("fish_add_path ~/.local/bin".into()),
        });
        s.facts = Some(a);
        s.stage = Stage::Done;
    });
    r.store.receive(A::Delegate(Delegate::Installed), |_| {});
    // The path line copies, and "Copied" clears after two seconds.
    r.store
        .send(A::CopyPathLineTapped, |s| s.copied = Some(Copied::PathLine));
    assert_eq!(
        r.host.copied(),
        vec!["fish_add_path ~/.local/bin".to_string()]
    );
    r.store.advance(Duration::from_secs(2));
    r.store.receive(A::CopiedCleared, |s| s.copied = None);
    assert_eq!(
        path_line("/bin/bash"),
        "export PATH=\"$HOME/.local/bin:$PATH\""
    );
    r.store.finish();
}

// ---- install-S05: a failed step stays failed, Retry runs from it --------------------------------------------------------------------------

#[test]
fn install_s05_a_step_that_fails_stays_failed_and_retry_runs_from_it() {
    // The Fedora world's Lima and Colima download fails once ("github.com could not be reached.").
    let mut r = local("no-colima-dnf-linux");
    let facts = appear(&mut r);
    let p = plan_for(&facts, None);
    let order = runnable(&p);
    let failing = p.steps.iter().position(|s| s.id == "lima-colima").unwrap();
    r.store.send(A::InstallTapped, {
        let first = order[0];
        move |s| {
            s.stage = Stage::Running;
            s.steps[first] = StepState::Running { progress: None };
        }
    });
    // Everything before the failing step finishes.
    let at = order.iter().position(|&i| i == failing).unwrap();
    for (n, &i) in order[..at].iter().enumerate() {
        stream(&mut r, i, &p.steps[i].id);
        finished_ok(&mut r, i, order.get(n + 1).copied());
    }
    // The download starts, prints, and fails.
    let first_line = lines_of("lima-colima").0[0].to_string();
    r.store
        .receive(A::StepOutput(failing, first_line.clone()), {
            let l = first_line;
            move |s| s.output.push(l)
        });
    let p0 = (1.0_f32 / 4.0) * 0.9;
    r.store.receive(A::StepProgress(failing, p0), move |s| {
        s.steps[failing] = StepState::Running { progress: Some(p0) }
    });
    let curl = "curl: (6) Could not resolve host: github.com".to_string();
    r.store
        .receive(A::StepOutput(failing, curl.clone()), move |s| {
            s.output.push(curl)
        });
    let words = "github.com could not be reached. Check the network, then press Retry.".to_string();
    r.store.receive_where(
        move |a| matches!(a, A::StepFinished(i, Err(_)) if *i == failing),
        move |s| {
            s.steps[failing] = StepState::Failed(words);
            s.stage = Stage::Failed { step: failing };
        },
    );
    // The steps before it stay done; Retry from Step N runs from the failed one and goes on to Done.
    r.store.send(A::RetryTapped, move |s| {
        s.steps[failing] = StepState::Running { progress: None };
        s.stage = Stage::Running;
    });
    for (n, &i) in order[at..].iter().enumerate() {
        stream(&mut r, i, &p.steps[i].id);
        finished_ok(&mut r, i, order.get(at + n + 1).copied());
    }
    verified_done(&mut r, &p);
    assert_eq!(r.store.state().stage, Stage::Done);
    r.store.finish();
}

// ---- install-S10: Cancel ----------------------------------------------------------------------------------------------------------------------

#[test]
fn install_s10_cancel_stops_the_running_step_and_offers_retry() {
    // A step that takes a moment per line, so the stop lands in the middle of it.
    let mut r = rig("no-colima-apt-linux", Duration::from_millis(120), None);
    let facts = r.world.probe_facts();
    r.store.send(A::OnAppear, |s| s.stage = Stage::Probing);
    let f = facts.clone();
    r.store
        .receive_where(is_probed, move |s| planned(s, &f, None));
    let first = runnable(&plan_for(&facts, None))[0];
    r.store.send(A::InstallTapped, move |s| {
        s.stage = Stage::Running;
        s.steps[first] = StepState::Running { progress: None };
    });
    r.store.send(A::CancelTapped, |s| s.cancelling = true);
    // The stop lands while the step waits for its first line: it ends "Stopped" and Retry is offered.
    r.store.receive_where(
        move |a| matches!(a, A::StepFinished(i, Err(_)) if *i == first),
        move |s| {
            s.steps[first] = StepState::Failed("Stopped. Nothing was moved into ~/.local.".into());
            s.stage = Stage::Failed { step: first };
            s.cancelling = false;
        },
    );
    // Cancel on the failed page goes back to a fresh look at the host.
    r.store.send(A::CancelTapped, |s| {
        s.stage = Stage::Probing;
        s.output.clear();
    });
    let f = facts.clone();
    r.store
        .receive_where(is_probed, move |s| planned(s, &f, None));
    r.store.finish();
}

// ---- install-S09: Copy Commands -------------------------------------------------------------------------------------------------------------

#[test]
fn install_s09_copy_commands_puts_the_text_on_the_clipboard_and_says_copied_for_two_seconds() {
    let mut r = local("no-colima-apt-linux");
    let facts = appear(&mut r);
    let p = plan_for(&facts, None);
    r.store
        .send(A::CopyCommandsTapped, |s| s.copied = Some(Copied::Commands));
    // Exactly what the button runs.
    assert_eq!(r.host.copied(), vec![p.commands_text()]);
    // One step's own command.
    let step = p.steps.iter().position(|s| s.runnable()).unwrap();
    r.store.send(A::CopyStepTapped(step), move |s| {
        s.copied = Some(Copied::Step(step))
    });
    assert_eq!(r.host.copied()[1], p.steps[step].command);
    // "Copied" lasts two seconds and goes by itself.
    r.store.advance(Duration::from_secs(1));
    assert!(r.store.state().copied.is_some());
    r.store.advance(Duration::from_secs(1));
    r.store.receive(A::CopiedCleared, |s| s.copied = None);
    r.store.finish();
}

// ---- install-S04: on a host, the administrator step is asked first, twice for a prod host ------------------------------------------------

fn host_probe(r: &mut Rig, prod: bool) -> (ProbeFacts, RemoteHost) {
    let facts = r.world.probe_facts();
    let remote = RemoteHost {
        name: "nas".into(),
        destination: "deploy@nas".into(),
        port: None,
        prod,
    };
    let (f, h) = (facts.clone(), remote.clone());
    r.store.send(
        A::Probed(Ok(Box::new(Probed {
            target: None,
            remote: Some(remote.clone()),
            facts: facts.clone(),
            versions: ReleaseVersions::default(),
        }))),
        move |s| {
            planned(s, &f, Some(h));
        },
    );
    (facts, remote)
}

fn question(plan: &InstallPlan, host: &str, prod: bool) -> AlertState<AlertAction> {
    let (_, step) = plan.first_admin().expect("an administrator step");
    let title = if prod {
        format!("{host} is tagged prod. {}", step.ask)
    } else {
        step.ask.clone()
    };
    AlertState::new(title)
        .message(step.command.clone())
        .button("Cancel", ButtonRole::Cancel, None)
        .button("Install", ButtonRole::Default, Some(AlertAction::Confirm))
}

#[test]
fn install_s04_the_alert_names_the_host_and_asks_twice_for_a_prod_host() {
    let mut r = local("no-colima-apt-linux");
    let (facts, remote) = host_probe(&mut r, true);
    let p = plan_for(&facts, Some(remote));
    let first = runnable(&p)[0];
    // The first question names the host and the command that runs as root.
    let q = question(&p, "nas", false);
    r.store.send(A::InstallTapped, move |s| s.alert.present(q));
    let asked = r.store.state().alert.as_ref().unwrap().title.clone();
    assert!(asked.contains("nas"), "{asked}");
    // Confirming once on a prod host asks again, with the word "prod".
    let q2 = question(&p, "nas", true);
    r.store.send(
        A::Alert(PresentationAction::Presented(AlertAction::Confirm)),
        move |s| {
            s.alert.dismiss();
            s.confirmed_once = true;
            s.alert.present(q2);
        },
    );
    assert!(r
        .store
        .state()
        .alert
        .as_ref()
        .unwrap()
        .title
        .starts_with("nas is tagged prod."));
    // Cancel in the second question runs nothing.
    r.store.send(A::Alert(PresentationAction::Dismiss), |s| {
        s.alert.dismiss();
        s.confirmed_once = false;
    });
    assert!(r.store.in_flight().is_empty());
    assert!(r
        .store
        .state()
        .steps
        .iter()
        .all(|s| !matches!(s, StepState::Running { .. })));
    // A host that is not prod asks once and then runs.
    let mut r = local("no-colima-apt-linux");
    let (facts, remote) = host_probe(&mut r, false);
    let p = plan_for(&facts, Some(remote));
    let q = question(&p, "nas", false);
    r.store.send(A::InstallTapped, move |s| s.alert.present(q));
    r.store.send(
        A::Alert(PresentationAction::Presented(AlertAction::Confirm)),
        move |s| {
            s.alert.dismiss();
            s.stage = Stage::Running;
            s.steps[first] = StepState::Running { progress: None };
        },
    );
    r.store.skip_received();
    r.store.skip_in_flight();
}
