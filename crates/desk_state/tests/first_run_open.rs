//! First run opens the app on the engine that runs (owner round 4, job fr1). The jump can come before the shell has read its list of
//! targets; the shell keeps the target and chooses it when the list is there, so the connection switcher shows the engine.

use desk_model::TargetId;
use desk_state::app::{root_reducer, Page, RootAction, RootState};
use desk_state::deps::NavigationRequest;
use desk_state::shell::{ShellAction, ShellPage, TargetsLoad};
use desk_state::{Deps, Exhaustivity, TcaStore};
use std::time::Duration;

fn store(world: &str) -> TcaStore<RootState, RootAction> {
    let clients = desk_fakes::World::load(world)
        .unwrap()
        .with_delay(Duration::ZERO)
        .clients();
    let deps = Deps::test()
        .with_clients(clients)
        .with_test_clock()
        .with_navigator(Default::default());
    let mut s = TcaStore::with_reducer(RootState::default(), root_reducer(), deps);
    s.exhaustivity(Exhaustivity::Off);
    s
}

#[test]
fn case_fr1_23_a_jump_before_the_targets_are_read_is_kept_and_chosen_when_they_are() {
    let kiri = TargetId::new("docker/unix:///Users/name/.kiri/run/docker.sock");
    let mut s = store("engines-kiri");
    s.send(RootAction::Shell(ShellAction::Load), |_| {});
    // First run is quicker than the list.
    assert!(matches!(s.state().shell.load, TargetsLoad::Loading));
    s.send(
        RootAction::Shell(ShellAction::Navigate(
            NavigationRequest::page(Page::Containers).with_target(kiri.clone()),
        )),
        |_| {},
    );
    assert_eq!(s.state().shell.page, ShellPage::Containers);
    assert_eq!(s.state().shell.pending_target, Some(kiri.clone()));
    s.receive_where(
        |a| matches!(a, RootAction::Shell(ShellAction::Loaded(_))),
        |_| {},
    );
    assert_eq!(s.state().shell.target_id(), Some(kiri));
    assert_eq!(s.state().shell.pending_target, None);
    s.skip_received();
    s.skip_in_flight();
}
