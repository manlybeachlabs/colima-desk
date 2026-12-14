//! First run opens the app on the engine that runs (owner round 4, job fr1). The jump can come before the shell has read its list of
//! targets; the shell keeps the target and chooses it when the list is there, so the connection switcher shows the engine. With a
//! window per connection (docs/spec-connections-ia.md) the jump opens that engine's own window.

use desk_model::TargetId;
use desk_state::app::{root_reducer, Page, RootAction, RootState};
use desk_state::deps::NavigationRequest;
use desk_state::shell::{ConnId, ShellAction, ShellDelegate, ShellPage, TargetsLoad};
use desk_state::{Deps, Exhaustivity, TcaStore};
use std::time::Duration;

fn store(world: &str) -> TcaStore<RootState, RootAction> {
    with_root(world, RootState::default())
}

fn store_on(world: &str, target: TargetId) -> TcaStore<RootState, RootAction> {
    with_root(world, RootState::default().starting_on(Some(target)))
}

fn with_root(world: &str, root: RootState) -> TcaStore<RootState, RootAction> {
    let clients = desk_fakes::World::load(world)
        .unwrap()
        .with_delay(Duration::ZERO)
        .clients();
    let deps = Deps::test()
        .with_clients(clients)
        .with_test_clock()
        .with_navigator(Default::default());
    let mut s = TcaStore::with_reducer(root, root_reducer(), deps);
    s.exhaustivity(Exhaustivity::Off);
    s
}

#[test]
fn case_fr1_23_a_jump_before_the_targets_are_read_is_kept_and_chosen_when_they_are() {
    let kiri = TargetId::new("docker/unix:///Users/name/.kiri/run/docker.sock");
    // From Colima's window (the first run is there), the jump to kiri asks for kiri's own window, even before the list is read
    // (ia-S06, ia-S07): this window stays Colima's.
    let mut s = store("engines-kiri");
    s.send(RootAction::Shell(ShellAction::Load), |_| {});
    assert!(matches!(s.state().shell.load, TargetsLoad::Loading));
    s.send(
        RootAction::Shell(ShellAction::Navigate(
            NavigationRequest::page(Page::Containers).with_target(kiri.clone()),
        )),
        |_| {},
    );
    s.receive(
        RootAction::Shell(ShellAction::Delegate(ShellDelegate::OpenConnection {
            conn: ConnId::Target(kiri.clone()),
            page: Some(ShellPage::Containers),
        })),
        |_| {},
    );
    assert_eq!(s.state().shell.pending_target, None);
    s.skip_received();
    s.skip_in_flight();
    // kiri's window, opened before its list is read, is on kiri when the list is in.
    let mut s = store_on("engines-kiri", kiri.clone());
    s.send(RootAction::OnAppear, |_| {});
    s.skip_received();
    assert_eq!(s.state().shell.target_id(), Some(kiri));
    assert_eq!(s.state().shell.toast, None);
    s.skip_in_flight();
}
