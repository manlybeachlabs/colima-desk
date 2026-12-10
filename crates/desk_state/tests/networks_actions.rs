//! Every action of the Networks page and of its Create sheet, sent or received by an exhaustive `TcaStore` test that says what changes
//! (`docs/test-cases-review-fixes-networks-volumes.md`). The Swift side is `Tests/FeatureNetworksTests`.
//!
//! The world is a fake (`busy-20`, `all-stopped`, `error`); what a test does not set in `Deps` panics when touched.

use desk_model::{DeskClients, DeskError, Network, NetworkCreateSpec, PruneResult, TargetId};
use desk_state::app::Page;
use desk_state::deps::Navigator;
use desk_state::images::EngineOffTap;
use desk_state::networks::{
    reducer, Action, CreateAction, CreateDelegate, CreateNetworkState, NetworkSort, NetworksState,
    Phase,
};
use desk_state::{
    ConstantDate, Deps, Exhaustivity, PresentationAction, Presents, Shared, TcaStore,
};
use futures_lite::future::block_on;
use std::sync::Arc;
use std::time::Duration;

const TOAST_FOR: Duration = desk_state::images::TOAST_FOR;
const EVENTS_QUIET: Duration = Duration::from_millis(400);

type Store = TcaStore<NetworksState, Action>;

fn world(name: &str) -> DeskClients {
    desk_fakes::World::load(name)
        .unwrap()
        .with_delay(Duration::ZERO)
        .clients()
}
fn target() -> TargetId {
    TargetId::colima("default")
}
fn deps(clients: &DeskClients, nav: &Navigator) -> Deps {
    Deps::test()
        .with_clients(clients.clone())
        .with_test_clock()
        .with_date(Arc::new(ConstantDate(
            std::time::UNIX_EPOCH + Duration::from_secs(1_796_115_600),
        )))
        .with_navigator(nav.clone())
}
/// A store on a fake world, from `state`.
fn store_from(name: &str, state: NetworksState) -> (Store, DeskClients, Navigator) {
    let clients = world(name);
    let nav = Navigator::new();
    let store = TcaStore::with_reducer(state, reducer(), deps(&clients, &nav));
    (store, clients, nav)
}
fn store_in(name: &str) -> (Store, DeskClients, Navigator) {
    store_from(name, NetworksState::new(Shared::new(Some(target()))))
}
/// A page that has read `list` already.
fn loaded_state(list: Vec<Network>) -> NetworksState {
    let mut s = NetworksState::new(Shared::new(Some(target())));
    s.phase = Phase::Loaded;
    s.networks = list;
    s
}
fn busy_list() -> Vec<Network> {
    block_on(world("busy-20").networks.list(&target())).unwrap()
}
/// The refresh of a page that has not read yet: Loading, then the list.
fn load(store: &mut Store, clients: &DeskClients) -> Vec<Network> {
    let list = block_on(clients.networks.list(&target())).unwrap();
    let expected = list.clone();
    store.send(Action::RefreshTapped, |s| s.phase = Phase::Loading);
    store.receive(Action::Loaded(Ok(list.clone())), move |s| {
        s.phase = Phase::Loaded;
        s.networks = expected;
    });
    list
}
fn named(list: &[Network], name: &str) -> Network {
    list.iter().find(|n| n.name == name).unwrap().clone()
}
fn sheet(a: CreateAction) -> Action {
    Action::Create(PresentationAction::Presented(a))
}
/// A page with the Create sheet open over `taken` names.
fn sheet_state(list: Vec<Network>) -> NetworksState {
    let taken = list.iter().map(|n| n.name.clone()).collect();
    let mut s = loaded_state(list);
    s.create = Presents::some(CreateNetworkState::new(target(), taken));
    s
}
fn failure() -> DeskError {
    DeskError::invalid_input("Boom")
}
fn names(s: &NetworksState) -> Vec<String> {
    s.visible().into_iter().map(|n| n.name).collect()
}
/// Waits (executor turns, no sleep on the test clock) for a fire-and-forget effect to end.
fn finish_ok(store: &mut Store) {
    store.finish();
}

// ---- the Create sheet: every CreateAction -----------------------------------------------------------------------------------------

/// Create sheet: typing a name sets it and drops an old failure
#[test]
fn networks_s100_create_name_changed_sets_the_name_and_drops_the_failure() {
    let mut start = sheet_state(busy_list());
    start.create.as_mut().unwrap().failure = Some(failure());
    let (mut store, _, _) = store_from("busy-20", start);
    store.send(sheet(CreateAction::NameChanged("app-net".into())), |s| {
        let c = s.create.as_mut().unwrap();
        c.name = "app-net".into();
        c.failure = None;
    });
    store.finish();
}

/// Create sheet: the driver picker sets the driver index
#[test]
fn networks_s101_create_driver_selected_sets_the_driver() {
    let (mut store, _, _) = store_from("busy-20", sheet_state(busy_list()));
    store.send(sheet(CreateAction::DriverSelected(1)), |s| {
        s.create.as_mut().unwrap().driver_index = 1
    });
    assert_eq!(store.state().create.as_ref().unwrap().driver(), "macvlan");
    store.send(sheet(CreateAction::DriverSelected(2)), |s| {
        s.create.as_mut().unwrap().driver_index = 2
    });
    assert_eq!(store.state().create.as_ref().unwrap().driver(), "ipvlan");
    store.finish();
}

/// Create sheet: Advanced opens and closes
#[test]
fn networks_s102_create_advanced_toggled_flips_the_section() {
    let (mut store, _, _) = store_from("busy-20", sheet_state(busy_list()));
    store.send(sheet(CreateAction::AdvancedToggled), |s| {
        s.create.as_mut().unwrap().shows_advanced = true
    });
    store.send(sheet(CreateAction::AdvancedToggled), |s| {
        s.create.as_mut().unwrap().shows_advanced = false
    });
    store.finish();
}

/// Create sheet: the IPv6 switch sets the flag both ways
#[test]
fn networks_s103_create_ipv6_changed_sets_the_flag() {
    let (mut store, _, _) = store_from("busy-20", sheet_state(busy_list()));
    store.send(sheet(CreateAction::Ipv6Changed(true)), |s| {
        s.create.as_mut().unwrap().ipv6 = true
    });
    store.send(sheet(CreateAction::Ipv6Changed(false)), |s| {
        s.create.as_mut().unwrap().ipv6 = false
    });
    store.finish();
}

/// Create sheet: typing a subnet sets it and drops an old failure; a bad range keeps Create off (Swift S21)
#[test]
fn networks_s104_create_subnet_changed_sets_it_and_a_bad_range_keeps_create_off() {
    let mut start = sheet_state(busy_list());
    {
        let c = start.create.as_mut().unwrap();
        c.name = "app-net".into();
        c.failure = Some(failure());
    }
    let (mut store, _, _) = store_from("busy-20", start);
    store.send(
        sheet(CreateAction::SubnetChanged("172.30.0.0".into())),
        |s| {
            let c = s.create.as_mut().unwrap();
            c.subnet = "172.30.0.0".into();
            c.failure = None;
        },
    );
    let c = store.state().create.as_ref().unwrap();
    assert_eq!(
        c.subnet_problem().unwrap(),
        "Use an IPv4 range like 172.30.30.0/24"
    );
    assert!(!c.can_submit());
    // A bad range: Submit changes nothing and starts nothing.
    store.send(sheet(CreateAction::Submit), |_| {});
    store.send(
        sheet(CreateAction::SubnetChanged("172.30.30.0/24".into())),
        |s| s.create.as_mut().unwrap().subnet = "172.30.30.0/24".into(),
    );
    assert!(store.state().create.as_ref().unwrap().can_submit());
    store.finish();
}

/// Create sheet: Submit with an empty or taken name does nothing
#[test]
fn networks_s105_create_submit_with_a_bad_name_does_nothing() {
    let (mut store, _, _) = store_from("busy-20", sheet_state(busy_list()));
    store.send(sheet(CreateAction::Submit), |_| {});
    store.send(sheet(CreateAction::NameChanged("bridge".into())), |s| {
        s.create.as_mut().unwrap().name = "bridge".into()
    });
    assert_eq!(
        store.state().create.as_ref().unwrap().problem().unwrap(),
        "A network named bridge already exists"
    );
    store.send(sheet(CreateAction::Submit), |_| {});
    store.send(sheet(CreateAction::NameChanged("-bad".into())), |s| {
        s.create.as_mut().unwrap().name = "-bad".into()
    });
    store.send(sheet(CreateAction::Submit), |_| {});
    store.finish();
}

/// Create sheet: Submit creates the network, the sheet hands it to the page, which adds it, selects it and says so
#[test]
fn networks_s106_create_submit_adds_the_network_and_selects_it() {
    let (mut store, clients, _) = store_in("busy-20");
    let list = load(&mut store, &clients);
    let taken: Vec<String> = list.iter().map(|n| n.name.clone()).collect();
    // What the fake world makes of the same spec (same clock, same ids).
    let made = block_on(world("busy-20").networks.create(
        &target(),
        NetworkCreateSpec {
            name: "app-net".into(),
            driver: "macvlan".into(),
            ipv6: true,
            subnet: Some("172.31.0.0/24".into()),
        },
    ))
    .unwrap();
    store.send(Action::NewTapped, |s| {
        s.create
            .present(CreateNetworkState::new(target(), taken.clone()))
    });
    store.send(sheet(CreateAction::NameChanged("  app-net ".into())), |s| {
        s.create.as_mut().unwrap().name = "  app-net ".into()
    });
    store.send(sheet(CreateAction::DriverSelected(1)), |s| {
        s.create.as_mut().unwrap().driver_index = 1
    });
    store.send(sheet(CreateAction::AdvancedToggled), |s| {
        s.create.as_mut().unwrap().shows_advanced = true
    });
    store.send(sheet(CreateAction::Ipv6Changed(true)), |s| {
        s.create.as_mut().unwrap().ipv6 = true
    });
    store.send(
        sheet(CreateAction::SubnetChanged(" 172.31.0.0/24 ".into())),
        |s| s.create.as_mut().unwrap().subnet = " 172.31.0.0/24 ".into(),
    );
    store.send(sheet(CreateAction::Submit), |s| {
        s.create.as_mut().unwrap().is_creating = true
    });
    store.receive(sheet(CreateAction::CreateResponse(Ok(made.clone()))), |s| {
        s.create.as_mut().unwrap().is_creating = false
    });
    let m = made.clone();
    store.receive(
        sheet(CreateAction::Delegate(CreateDelegate::Created(
            made.clone(),
        ))),
        move |s| {
            s.networks.push(m.clone());
            s.selection = Some(m.id.clone());
            s.create = Presents::none();
            s.toast = Some("Created app-net".into());
        },
    );
    assert_eq!(made.driver, "macvlan");
    assert_eq!(made.subnet.as_deref(), Some("172.31.0.0/24"));
    assert_eq!(store.state().selected().unwrap().name, "app-net");
    store.advance(TOAST_FOR);
    store.receive(Action::ToastExpired, |s| s.toast = None);
    store.finish();
}

/// Create sheet: a failed create stays in the sheet with the error and can be retried after an edit
#[test]
fn networks_s107_create_response_error_keeps_the_sheet_with_the_failure() {
    // The error world fails every call; the page is preloaded.
    let mut start = sheet_state(busy_list());
    start.create.as_mut().unwrap().name = "app-net".into();
    let (mut store, clients, _) = store_from("error", start);
    let error = block_on(clients.networks.list(&target())).unwrap_err();
    store.send(sheet(CreateAction::Submit), |s| {
        s.create.as_mut().unwrap().is_creating = true
    });
    let e = error.clone();
    store.receive(
        sheet(CreateAction::CreateResponse(Err(error.clone()))),
        move |s| {
            let c = s.create.as_mut().unwrap();
            c.is_creating = false;
            c.failure = Some(e.clone());
        },
    );
    assert!(store.state().create.is_presented());
    assert!(store.state().create.as_ref().unwrap().failure.is_some());
    // Typing again drops the failure.
    store.send(sheet(CreateAction::NameChanged("app-net2".into())), |s| {
        let c = s.create.as_mut().unwrap();
        c.name = "app-net2".into();
        c.failure = None;
    });
    store.finish();
}

/// Create sheet: a create the engine refuses (a name that appeared meanwhile) shows its message
#[test]
fn networks_s108_create_response_error_from_a_name_taken_meanwhile() {
    // The sheet was opened before `bridge`... was known: it does not list it as taken, the engine says no.
    let mut start = loaded_state(busy_list());
    start.create = Presents::some(CreateNetworkState::new(target(), vec![]));
    start.create.as_mut().unwrap().name = "bridge".into();
    let (mut store, _, _) = store_from("busy-20", start);
    store.send(sheet(CreateAction::Submit), |s| {
        s.create.as_mut().unwrap().is_creating = true
    });
    let e = DeskError::invalid_input("A network named bridge exists");
    let ee = e.clone();
    store.receive(sheet(CreateAction::CreateResponse(Err(e))), move |s| {
        let c = s.create.as_mut().unwrap();
        c.is_creating = false;
        c.failure = Some(ee.clone());
    });
    assert_eq!(
        store
            .state()
            .create
            .as_ref()
            .unwrap()
            .failure
            .as_ref()
            .unwrap()
            .message,
        "A network named bridge exists"
    );
    // Changing the subnet also drops the failure and Create is allowed again.
    store.send(sheet(CreateAction::SubnetChanged("".into())), |s| {
        s.create.as_mut().unwrap().failure = None
    });
    store.finish();
}

/// Create sheet: Cancel tells the page, which closes the sheet without a toast
#[test]
fn networks_s109_create_cancel_closes_the_sheet() {
    let (mut store, _, _) = store_from("busy-20", sheet_state(busy_list()));
    store.send(sheet(CreateAction::Cancel), |_| {});
    store.receive(
        sheet(CreateAction::Delegate(CreateDelegate::Cancelled)),
        |s| s.create = Presents::none(),
    );
    assert!(store.state().toast.is_none());
    store.finish();
}

/// Create sheet: the delegate actions reach the page too when sent directly (Cancelled, Created)
#[test]
fn networks_s110_create_delegate_actions_are_handled_by_the_page() {
    let list = busy_list();
    let (mut store, _, _) = store_from("busy-20", sheet_state(list.clone()));
    store.send(
        sheet(CreateAction::Delegate(CreateDelegate::Cancelled)),
        |s| s.create = Presents::none(),
    );
    // A Created while the sheet was closed meanwhile is an issue the store reports; so open it again first.
    let (mut store2, _, _) = store_from("busy-20", sheet_state(list.clone()));
    let made = Network {
        name: "app-net".into(),
        ..named(&list, "shop_default")
    };
    let m = made.clone();
    store2.send(
        sheet(CreateAction::Delegate(CreateDelegate::Created(made))),
        move |s| {
            s.networks.push(m.clone());
            s.selection = Some(m.id.clone());
            s.create = Presents::none();
            s.toast = Some("Created app-net".into());
        },
    );
    store2.advance(TOAST_FOR);
    store2.receive(Action::ToastExpired, |s| s.toast = None);
    store.finish();
    store2.finish();
}

/// Create sheet: swiping it away dismisses it
#[test]
fn networks_s111_create_dismiss_closes_the_sheet() {
    let (mut store, _, _) = store_from("busy-20", sheet_state(busy_list()));
    store.send(Action::Create(PresentationAction::Dismiss), |s| {
        s.create = Presents::none()
    });
    store.finish();
}

/// Create sheet: Submit while a create is running does nothing (no second create)
#[test]
fn networks_s112_create_submit_while_creating_does_nothing() {
    let mut start = sheet_state(busy_list());
    {
        let c = start.create.as_mut().unwrap();
        c.name = "app-net".into();
        c.is_creating = true;
    }
    let (mut store, _, _) = store_from("busy-20", start);
    assert!(!store.state().create.as_ref().unwrap().can_submit());
    store.send(sheet(CreateAction::Submit), |_| {});
    store.finish();
}

// ---- opening, loading, events --------------------------------------------------------------------------------------------------------

/// Page: appearing loads the list and listens to events
#[test]
fn networks_s113_on_appear_loads_and_listens() {
    let (mut store, clients, _) = store_in("busy-20");
    let list = block_on(clients.networks.list(&target())).unwrap();
    store.send(Action::OnAppear, |s| s.phase = Phase::Loading);
    let expected = list.clone();
    store.receive(Action::Loaded(Ok(list)), move |s| {
        s.phase = Phase::Loaded;
        s.networks = expected;
    });
    assert_eq!(store.state().subtitle(), "4 networks");
    // The event stream is still open.
    store.skip_in_flight();
    store.finish();
}

/// Page: appearing with no machine stays idle and loads nothing
#[test]
fn networks_s114_on_appear_with_no_machine_stays_idle() {
    let clients = world("busy-20");
    let nav = Navigator::new();
    let mut store = TcaStore::with_reducer(
        NetworksState::new(Shared::new(None)),
        reducer(),
        deps(&clients, &nav),
    );
    store.send(Action::OnAppear, |_| {});
    assert_eq!(store.state().subtitle(), "Loading");
    // Only the watch on the shared target runs (it lives as long as the page).
    assert_eq!(store.in_flight(), ["target changed"]);
    store.skip_in_flight();
    store.finish();
}

/// Page: Refresh reads again without a Loading flash when the list is shown, and clears the notice
#[test]
fn networks_s115_refresh_does_not_flash_loading_and_clears_the_notice() {
    let mut start = loaded_state(busy_list());
    start.notice = Some(failure());
    let (mut store, clients, _) = store_from("busy-20", start);
    let list = block_on(clients.networks.list(&target())).unwrap();
    store.send(Action::RefreshTapped, |s| s.notice = None);
    store.receive(Action::Loaded(Ok(list)), |_| {});
    store.finish();
}

/// Page: a failed read says Unavailable and the list is kept for the retry
#[test]
fn networks_s116_loaded_error_marks_the_page_failed_and_retry_reads_again() {
    let (mut store, clients, _) = store_in("error");
    let error = block_on(clients.networks.list(&target())).unwrap_err();
    store.send(Action::RefreshTapped, |s| s.phase = Phase::Loading);
    let e = error.clone();
    store.receive(Action::Loaded(Err(error.clone())), move |s| {
        s.phase = Phase::Failed(e.clone())
    });
    assert_eq!(store.state().subtitle(), "Unavailable");
    store.send(Action::RefreshTapped, |s| s.phase = Phase::Loading);
    let e = error.clone();
    store.receive(Action::Loaded(Err(error)), move |s| {
        s.phase = Phase::Failed(e.clone())
    });
    store.finish();
}

/// Page: a background read that fails after a good one marks the page failed but keeps the rows
#[test]
fn networks_s117_loaded_error_after_a_list_keeps_the_rows() {
    let list = busy_list();
    let (mut store, _, _) = store_from("busy-20", loaded_state(list.clone()));
    let e = failure();
    let ee = e.clone();
    store.send(Action::Loaded(Err(e)), move |s| s.phase = Phase::Failed(ee));
    assert_eq!(store.state().networks, list);
    store.finish();
}

/// Page: a fresh list drops a selection that vanished
#[test]
fn networks_s118_loaded_ok_drops_a_selection_that_vanished() {
    let list = busy_list();
    let shop = named(&list, "shop_default");
    let mut start = loaded_state(list.clone());
    start.selection = Some(shop.id.clone());
    let (mut store, _, _) = store_from("busy-20", start);
    let rest: Vec<Network> = list.iter().filter(|n| n.id != shop.id).cloned().collect();
    let r = rest.clone();
    store.send(Action::Loaded(Ok(rest)), move |s| {
        s.networks = r;
        s.selection = None;
    });
    // A selection that still exists stays.
    let bridge = named(&list, "bridge");
    store.send(Action::RowTapped(bridge.id.clone()), |s| {
        s.selection = Some(bridge.id.clone())
    });
    let l = list.clone();
    store.send(Action::Loaded(Ok(list)), move |s| s.networks = l);
    assert_eq!(store.state().selection.as_deref(), Some(bridge.id.as_str()));
    store.finish();
}

/// Page: an event is quiet for 400 ms, then the list is read again; events inside the window make one read
#[test]
fn networks_s119_event_received_coalesces_into_one_reload() {
    let (mut store, clients, _) = store_from("busy-20", loaded_state(busy_list()));
    let list = block_on(clients.networks.list(&target())).unwrap();
    store.send(Action::EventReceived, |_| {});
    store.advance(Duration::from_millis(300));
    store.send(Action::EventReceived, |_| {});
    store.advance(Duration::from_millis(300));
    // 600 ms after the first event, 300 after the second: nothing yet.
    store.advance(Duration::from_millis(100));
    store.receive(Action::EventsReloadDue, |_| {});
    store.receive(Action::Loaded(Ok(list)), |_| {});
    store.advance(EVENTS_QUIET);
    store.finish();
}

/// Page: the reload after an event does nothing before the first list or without a machine
#[test]
fn networks_s120_events_reload_due_needs_a_loaded_list_and_a_machine() {
    let (mut store, _, _) = store_in("busy-20");
    store.send(Action::EventsReloadDue, |_| {});
    store.finish();
    let clients = world("busy-20");
    let nav = Navigator::new();
    let mut state = loaded_state(vec![]);
    state.target = Shared::new(None);
    let mut store = TcaStore::with_reducer(state, reducer(), deps(&clients, &nav));
    store.send(Action::EventsReloadDue, |_| {});
    store.finish();
}

/// Page: events reload the loaded list and keep the Loaded phase (no Loading flash)
#[test]
fn networks_s121_events_reload_due_reads_the_list_again() {
    let (mut store, clients, _) = store_from("busy-20", loaded_state(busy_list()));
    // The world gained a network behind the page's back.
    let made = block_on(
        clients
            .networks
            .create(&target(), NetworkCreateSpec::new("late-net")),
    )
    .unwrap();
    let list = block_on(clients.networks.list(&target())).unwrap();
    store.send(Action::EventsReloadDue, |_| {});
    let l = list.clone();
    store.receive(Action::Loaded(Ok(list)), move |s| s.networks = l);
    assert!(store.state().networks.iter().any(|n| n.id == made.id));
    assert!(store.state().is_loaded());
    store.finish();
}

/// Page: a machine change clears the page, closes the sheet and reads the new machine
#[test]
fn networks_s122_target_changed_clears_the_page_and_reads_the_new_machine() {
    let list = busy_list();
    let shop = named(&list, "shop_default");
    let mut start = sheet_state(list);
    start.selection = Some(shop.id);
    let (mut store, clients, _) = store_from("busy-20", start);
    // `work` is stopped: reading it fails, the page says so.
    let work = TargetId::colima("work");
    let error = block_on(clients.networks.list(&work)).unwrap_err();
    store.state().target.set(Some(work.clone()));
    store.send(Action::TargetChanged(Some(work)), |s| {
        s.networks.clear();
        s.phase = Phase::Loading;
        s.selection = None;
        s.create = Presents::none();
    });
    let e = error.clone();
    store.receive(Action::Loaded(Err(error)), move |s| {
        s.phase = Phase::Failed(e.clone())
    });
    store.skip_in_flight();
    store.finish();
}

/// Page: no machine any more empties the page and stops the event stream
#[test]
fn networks_s123_target_changed_to_none_empties_the_page_and_stops_listening() {
    let (mut store, clients, _) = store_in("busy-20");
    let list = block_on(clients.networks.list(&target())).unwrap();
    store.send(Action::OnAppear, |s| s.phase = Phase::Loading);
    let l = list.clone();
    store.receive(Action::Loaded(Ok(list)), move |s| {
        s.phase = Phase::Loaded;
        s.networks = l;
    });
    // The page watches the shared target: setting it is enough, the page receives the change itself.
    store.state().target.set(None);
    store.receive(Action::TargetChanged(None), |s| {
        s.networks.clear();
        s.phase = Phase::Idle;
    });
    // The events effect was cancelled: only the watch on the shared target is left (it lives as long as the page).
    assert_eq!(store.in_flight(), ["target changed"]);
    store.skip_in_flight();
    store.finish();
}

// ---- the engine is off ------------------------------------------------------------------------------------------------------------------

/// Engine off: Check again reads again; Start starts the machine in place and then reads the list
#[test]
fn networks_s124_engine_off_start_starts_the_machine_and_reads_again() {
    let (mut store, clients, _) = store_in("all-stopped");
    let error = block_on(clients.networks.list(&target())).unwrap_err();
    store.send(Action::RefreshTapped, |s| s.phase = Phase::Loading);
    let e = error.clone();
    store.receive(Action::Loaded(Err(error.clone())), move |s| {
        s.phase = Phase::Failed(e.clone())
    });
    // Check again: still stopped.
    store.send(Action::EngineOff(EngineOffTap::CheckAgain), |s| {
        s.phase = Phase::Loading
    });
    let e = error.clone();
    store.receive(Action::Loaded(Err(error)), move |s| {
        s.phase = Phase::Failed(e.clone())
    });
    // Start.
    store.send(Action::EngineOff(EngineOffTap::Start), |s| {
        s.engine_starting = true
    });
    store.receive(Action::EngineStartFinished(Ok(())), |s| {
        s.engine_starting = false;
        s.phase = Phase::Loading;
    });
    let list = block_on(clients.networks.list(&target())).unwrap();
    assert_eq!(list.len(), 4);
    let l = list.clone();
    store.receive(Action::Loaded(Ok(list)), move |s| {
        s.phase = Phase::Loaded;
        s.networks = l;
    });
    store.finish();
}

/// Engine off: Open Machines jumps to the Machines page
#[test]
fn networks_s125_engine_off_open_machines_jumps_to_the_machines_page() {
    let (mut store, _, nav) = store_in("busy-20");
    store.send(Action::EngineOff(EngineOffTap::OpenMachines), |_| {});
    store.finish();
    let opened = nav.opened();
    assert_eq!(opened.len(), 1);
    assert_eq!(opened[0].page, Page::Machines);
    assert_eq!(opened[0].selection, None);
}

/// Engine off: Start without a machine does nothing
#[test]
fn networks_s126_engine_off_start_without_a_machine_does_nothing() {
    let clients = world("all-stopped");
    let nav = Navigator::new();
    let mut store = TcaStore::with_reducer(
        NetworksState::new(Shared::new(None)),
        reducer(),
        deps(&clients, &nav),
    );
    store.send(Action::EngineOff(EngineOffTap::Start), |_| {});
    store.send(Action::EngineOff(EngineOffTap::CheckAgain), |_| {});
    store.finish();
}

/// Engine off: a start that fails says Unavailable and leaves the starting state
#[test]
fn networks_s127_engine_start_finished_error_marks_the_page_failed() {
    let mut start = NetworksState::new(Shared::new(Some(target())));
    start.engine_starting = true;
    let (mut store, _, _) = store_from("busy-20", start);
    let e = DeskError::invalid_input("The machine did not start");
    let ee = e.clone();
    store.send(Action::EngineStartFinished(Err(e)), move |s| {
        s.engine_starting = false;
        s.phase = Phase::Failed(ee)
    });
    assert_eq!(store.state().subtitle(), "Unavailable");
    store.finish();
}

/// Engine off: a start that the engine refuses ends in the failed page, not in the starting state
#[test]
fn networks_s128_engine_off_start_on_a_world_that_fails() {
    let (mut store, clients, _) = store_in("error");
    let error = block_on(clients.machines.start(&target())).unwrap_err();
    store.send(Action::EngineOff(EngineOffTap::Start), |s| {
        s.engine_starting = true
    });
    let e = error.clone();
    store.receive(Action::EngineStartFinished(Err(error)), move |s| {
        s.engine_starting = false;
        s.phase = Phase::Failed(e.clone())
    });
    store.finish();
}

// ---- the list: filter, sort, selection, fold ---------------------------------------------------------------------------------------

/// Filter: matches the name, the driver and the subnet; Clear shows all again
#[test]
fn networks_s129_filter_changed_matches_name_driver_and_subnet() {
    let (mut store, _, _) = store_from("busy-20", loaded_state(busy_list()));
    store.send(Action::FilterChanged("SHOP".into()), |s| {
        s.filter = "SHOP".into()
    });
    assert_eq!(names(store.state()), vec!["shop_default"]);
    store.send(Action::FilterChanged(" 172.17 ".into()), |s| {
        s.filter = " 172.17 ".into()
    });
    assert_eq!(names(store.state()), vec!["bridge"]);
    store.send(Action::FilterChanged("null".into()), |s| {
        s.filter = "null".into()
    });
    assert_eq!(names(store.state()), vec!["none"]);
    store.send(Action::ClearFilterTapped, |s| s.filter.clear());
    assert_eq!(store.state().visible().len(), 4);
    store.finish();
}

/// Filter: nothing matches shows no rows; blanks do not filter
#[test]
fn networks_s130_filter_with_no_match_shows_no_rows_and_blanks_are_ignored() {
    let (mut store, _, _) = store_from("busy-20", loaded_state(busy_list()));
    store.send(Action::FilterChanged("zzz".into()), |s| {
        s.filter = "zzz".into()
    });
    assert!(store.state().visible().is_empty());
    assert!(store.state().is_filtering());
    store.send(Action::FilterChanged("   ".into()), |s| {
        s.filter = "   ".into()
    });
    assert!(!store.state().is_filtering());
    assert_eq!(store.state().visible().len(), 4);
    store.finish();
}

/// Sort: a new field starts at its own direction, the same field flips it (Swift S28)
#[test]
fn networks_s131_sort_tapped_picks_the_field_and_flips_the_direction() {
    let (mut store, _, _) = store_from("busy-20", loaded_state(busy_list()));
    assert_eq!(
        names(store.state()),
        vec!["bridge", "host", "none", "shop_default"]
    );
    store.send(Action::SortTapped(NetworkSort::Name), |s| {
        s.ascending = false
    });
    assert_eq!(
        names(store.state()),
        vec!["shop_default", "none", "host", "bridge"]
    );
    store.send(Action::SortTapped(NetworkSort::Name), |s| {
        s.ascending = true
    });
    store.send(Action::SortTapped(NetworkSort::Driver), |s| {
        s.sort = NetworkSort::Driver;
        s.ascending = false;
    });
    // Drivers: bridge, bridge, host, null; descending, ties by name reversed.
    assert_eq!(
        names(store.state()),
        vec!["none", "host", "shop_default", "bridge"]
    );
    store.send(Action::SortTapped(NetworkSort::Driver), |s| {
        s.ascending = true
    });
    store.send(Action::SortTapped(NetworkSort::Created), |s| {
        s.sort = NetworkSort::Created;
        s.ascending = false;
    });
    store.send(Action::SortTapped(NetworkSort::Name), |s| {
        s.sort = NetworkSort::Name;
        s.ascending = true;
    });
    store.finish();
}

/// Selection: a row opens its detail, the same row closes it, Close detail clears it
#[test]
fn networks_s132_row_tapped_toggles_the_selection_and_close_detail_clears_it() {
    let list = busy_list();
    let (mut store, _, _) = store_from("busy-20", loaded_state(list.clone()));
    let (shop, bridge) = (named(&list, "shop_default"), named(&list, "bridge"));
    store.send(Action::RowTapped(shop.id.clone()), |s| {
        s.selection = Some(shop.id.clone())
    });
    store.send(Action::RowTapped(bridge.id.clone()), |s| {
        s.selection = Some(bridge.id.clone())
    });
    store.send(Action::RowTapped(bridge.id.clone()), |s| s.selection = None);
    store.send(Action::RowTapped(shop.id.clone()), |s| {
        s.selection = Some(shop.id.clone())
    });
    store.send(Action::CloseDetail, |s| s.selection = None);
    store.send(Action::CloseDetail, |_| {});
    store.finish();
}

/// Escape: closes a dialog first, then the sheet, then the detail
#[test]
fn networks_s133_escape_pressed_closes_the_front_most_thing_first() {
    let list = busy_list();
    let shop = named(&list, "shop_default");
    let mut start = sheet_state(list);
    start.selection = Some(shop.id.clone());
    start.confirming_prune = true;
    start.blocked_delete = Some(shop.id.clone());
    start.confirming_delete = Some(shop.id.clone());
    let (mut store, _, _) = store_from("busy-20", start);
    store.send(Action::EscapePressed, |s| {
        s.confirming_prune = false;
        s.blocked_delete = None;
        s.confirming_delete = None;
    });
    store.send(Action::EscapePressed, |s| s.create = Presents::none());
    store.send(Action::EscapePressed, |s| s.selection = None);
    store.send(Action::EscapePressed, |_| {});
    store.finish();
}

/// Fold: unused networks sit under a fold that opens and closes; selecting inside it keeps it open and closing it closes the detail
#[test]
fn networks_s134_inactive_fold_toggled_opens_closes_and_closes_a_detail_inside() {
    let (mut store, clients, _) = store_in("busy-20");
    let unused = block_on(
        clients
            .networks
            .create(&target(), NetworkCreateSpec::new("idle-net")),
    )
    .unwrap();
    let list = load(&mut store, &clients);
    assert_eq!(store.state().unused().len(), 1);
    assert!(!store.state().inactive_shown());
    store.send(Action::InactiveFoldToggled, |s| s.inactive_open = true);
    assert!(store.state().inactive_shown());
    store.send(Action::InactiveFoldToggled, |s| s.inactive_open = false);
    // Selecting a row in the fold shows the fold; toggling then closes the detail.
    store.send(Action::RowTapped(unused.id.clone()), |s| {
        s.selection = Some(unused.id.clone())
    });
    assert!(store.state().inactive_shown());
    store.send(Action::InactiveFoldToggled, |_| {});
    store.receive(Action::CloseDetail, |s| s.selection = None);
    // Filtering shows the fold and the toggle does nothing.
    store.send(Action::FilterChanged("idle".into()), |s| {
        s.filter = "idle".into()
    });
    store.send(Action::InactiveFoldToggled, |_| {});
    assert_eq!(list.len(), 5);
    store.finish();
}

/// New network: opens the sheet with the names in use, only after the list is read
#[test]
fn networks_s135_new_tapped_opens_the_sheet_with_the_taken_names_once_loaded() {
    let (mut store, clients, _) = store_in("busy-20");
    store.send(Action::NewTapped, |_| {});
    let list = load(&mut store, &clients);
    let taken: Vec<String> = list.iter().map(|n| n.name.clone()).collect();
    store.send(Action::NewTapped, |s| {
        s.create
            .present(CreateNetworkState::new(target(), taken.clone()))
    });
    assert_eq!(
        store.state().create.as_ref().unwrap().taken_names,
        vec!["bridge", "host", "none", "shop_default"]
    );
    store.finish();
}

/// New network: without a machine nothing opens
#[test]
fn networks_s136_new_tapped_without_a_machine_does_nothing() {
    let clients = world("busy-20");
    let nav = Navigator::new();
    let mut state = loaded_state(busy_list());
    state.target = Shared::new(None);
    let mut store = TcaStore::with_reducer(state, reducer(), deps(&clients, &nav));
    store.send(Action::NewTapped, |_| {});
    store.finish();
}

// ---- delete -----------------------------------------------------------------------------------------------------------------------------

/// Delete: a built-in, an unknown id and a network in use never reach the confirmation; an unused one asks, Cancel closes
#[test]
fn networks_s137_delete_tapped_asks_only_for_an_unused_network() {
    let (mut store, clients, _) = store_in("busy-20");
    let unused = block_on(
        clients
            .networks
            .create(&target(), NetworkCreateSpec::new("idle-net")),
    )
    .unwrap();
    let list = load(&mut store, &clients);
    store.send(Action::DeleteTapped("nope".into()), |_| {});
    let bridge = named(&list, "bridge");
    store.send(Action::DeleteTapped(bridge.id), |_| {});
    let shop = named(&list, "shop_default");
    store.send(Action::DeleteTapped(shop.id.clone()), |s| {
        s.blocked_delete = Some(shop.id.clone())
    });
    store.send(Action::BlockedDismissed, |s| s.blocked_delete = None);
    store.send(Action::DeleteTapped(unused.id.clone()), |s| {
        s.confirming_delete = Some(unused.id.clone())
    });
    assert_eq!(store.state().deleting().unwrap().name, "idle-net");
    store.send(Action::DeleteCancelled, |s| s.confirming_delete = None);
    // Confirming with nothing to confirm does nothing.
    store.send(Action::DeleteConfirmed, |_| {});
    store.finish();
}

/// Delete selected (Delete key / menu): nothing selected does nothing, a selection asks as the row would
#[test]
fn networks_s138_delete_selected_tapped_asks_about_the_selection() {
    let (mut store, clients, _) = store_in("busy-20");
    let unused = block_on(
        clients
            .networks
            .create(&target(), NetworkCreateSpec::new("idle-net")),
    )
    .unwrap();
    load(&mut store, &clients);
    store.send(Action::DeleteSelectedTapped, |_| {});
    store.send(Action::RowTapped(unused.id.clone()), |s| {
        s.selection = Some(unused.id.clone())
    });
    store.send(Action::DeleteSelectedTapped, |_| {});
    store.receive(Action::DeleteTapped(unused.id.clone()), |s| {
        s.confirming_delete = Some(unused.id.clone())
    });
    store.finish();
}

/// Delete: Delete removes the network, the selection and says so; the toast goes after its time
#[test]
fn networks_s139_delete_confirmed_removes_the_network_and_clears_the_selection() {
    let (mut store, clients, _) = store_in("busy-20");
    let unused = block_on(
        clients
            .networks
            .create(&target(), NetworkCreateSpec::new("idle-net")),
    )
    .unwrap();
    load(&mut store, &clients);
    store.send(Action::RowTapped(unused.id.clone()), |s| {
        s.selection = Some(unused.id.clone())
    });
    store.send(Action::DeleteTapped(unused.id.clone()), |s| {
        s.confirming_delete = Some(unused.id.clone())
    });
    store.send(Action::DeleteConfirmed, |s| {
        s.confirming_delete = None;
        s.is_working = true;
    });
    let id = unused.id.clone();
    store.receive(Action::DeleteResponse(unused.id.clone(), None), move |s| {
        s.is_working = false;
        s.networks.retain(|n| n.id != id);
        s.selection = None;
        s.toast = Some("Deleted idle-net".into());
    });
    store.advance(TOAST_FOR);
    store.receive(Action::ToastExpired, |s| s.toast = None);
    store.finish();
}

/// Delete: a failed removal shows a notice that stays until dismissed, and keeps the row
#[test]
fn networks_s140_delete_response_error_shows_a_notice_until_dismissed() {
    let (mut store, clients, _) = store_in("busy-20");
    let unused = block_on(
        clients
            .networks
            .create(&target(), NetworkCreateSpec::new("idle-net")),
    )
    .unwrap();
    load(&mut store, &clients);
    // Someone removed it meanwhile: the engine says there is no such network.
    block_on(clients.networks.remove(&target(), &unused.id)).unwrap();
    let error = block_on(clients.networks.remove(&target(), &unused.id)).unwrap_err();
    store.send(Action::DeleteTapped(unused.id.clone()), |s| {
        s.confirming_delete = Some(unused.id.clone())
    });
    store.send(Action::DeleteConfirmed, |s| {
        s.confirming_delete = None;
        s.is_working = true;
    });
    let e = error.clone();
    store.receive(
        Action::DeleteResponse(unused.id.clone(), Some(error)),
        move |s| {
            s.is_working = false;
            s.notice = Some(e.clone());
        },
    );
    assert!(store.state().networks.iter().any(|n| n.id == unused.id));
    store.send(Action::DismissNotice, |s| s.notice = None);
    store.send(Action::DismissNotice, |_| {});
    store.finish();
}

/// Delete: a response for a network the page no longer lists says "network"
#[test]
fn networks_s141_delete_response_for_an_unknown_network_still_toasts() {
    let (mut store, _, _) = store_from("busy-20", loaded_state(busy_list()));
    store.send(Action::DeleteResponse("gone".into(), None), |s| {
        s.toast = Some("Deleted network".into())
    });
    store.advance(TOAST_FOR);
    store.receive(Action::ToastExpired, |s| s.toast = None);
    store.finish();
}

/// Blocked: the dialog's "Show container" closes it and opens the Containers page on the first container by name
#[test]
fn networks_s142_blocked_show_container_opens_the_containers_page_on_the_first_container() {
    let list = busy_list();
    let shop = named(&list, "shop_default");
    let (mut store, clients, nav) = store_from("busy-20", loaded_state(list));
    // Without a blocked network nothing happens.
    store.send(Action::BlockedShowContainerTapped, |_| {});
    store.send(Action::DeleteTapped(shop.id.clone()), |s| {
        s.blocked_delete = Some(shop.id.clone())
    });
    store.send(Action::BlockedShowContainerTapped, |s| {
        s.blocked_delete = None
    });
    let mut sorted = shop.containers.clone();
    sorted.sort();
    let first = sorted[0].clone();
    store.receive(Action::OpenContainerTapped(first.clone()), |_| {});
    let id = block_on(clients.containers.list(&target()))
        .unwrap()
        .into_iter()
        .find(|c| c.name == first)
        .map(|c| c.id)
        .unwrap();
    store.receive(Action::ContainerFound(id.clone()), |_| {});
    store.finish();
    let opened = nav.opened();
    assert_eq!(opened.len(), 1);
    assert_eq!(opened[0].page, Page::Containers);
    assert_eq!(opened[0].selection.as_deref(), Some(id.as_str()));
}

/// Containers jump: a name no container has is passed on as it is
#[test]
fn networks_s143_open_container_tapped_with_an_unknown_name_uses_the_name() {
    let (mut store, _, nav) = store_from("busy-20", loaded_state(busy_list()));
    store.send(Action::OpenContainerTapped("ghost-1".into()), |_| {});
    store.receive(Action::ContainerFound("ghost-1".into()), |_| {});
    store.finish();
    assert_eq!(nav.opened()[0].selection.as_deref(), Some("ghost-1"));
}

/// Containers jump: without a machine nothing is looked up
#[test]
fn networks_s144_open_container_tapped_without_a_machine_does_nothing() {
    let clients = world("busy-20");
    let nav = Navigator::new();
    let mut state = loaded_state(busy_list());
    state.target = Shared::new(None);
    let mut store = TcaStore::with_reducer(state, reducer(), deps(&clients, &nav));
    store.send(Action::OpenContainerTapped("shop-db-1".into()), |_| {});
    store.finish();
    assert!(nav.opened().is_empty());
}

/// Containers jump: a found container opens the Containers page selected
#[test]
fn networks_s145_container_found_opens_the_containers_page() {
    let (mut store, _, nav) = store_in("busy-20");
    store.send(Action::ContainerFound("abc123".into()), |_| {});
    store.finish();
    let opened = nav.opened();
    assert_eq!(opened.len(), 1);
    assert_eq!(opened[0].page, Page::Containers);
    assert_eq!(opened[0].selection.as_deref(), Some("abc123"));
}

// ---- prune ------------------------------------------------------------------------------------------------------------------------------

/// Prune: asks first, only once the list is read; Cancel closes it
#[test]
fn networks_s146_prune_tapped_asks_once_loaded_and_cancel_closes() {
    let (mut store, clients, _) = store_in("busy-20");
    store.send(Action::PruneTapped, |_| {});
    load(&mut store, &clients);
    assert!(!store.state().can_prune(), "busy-20 has no unused network");
    store.send(Action::PruneTapped, |s| s.confirming_prune = true);
    store.send(Action::PruneCancelled, |s| s.confirming_prune = false);
    store.send(Action::PruneCancelled, |_| {});
    store.finish();
}

/// Prune: removes the unused networks, drops a selection that went, says how many; nothing to remove says so
#[test]
fn networks_s147_prune_response_ok_removes_what_the_engine_removed() {
    let (mut store, clients, _) = store_in("busy-20");
    let a = block_on(
        clients
            .networks
            .create(&target(), NetworkCreateSpec::new("idle-a")),
    )
    .unwrap();
    block_on(
        clients
            .networks
            .create(&target(), NetworkCreateSpec::new("idle-b")),
    )
    .unwrap();
    load(&mut store, &clients);
    assert!(store.state().can_prune());
    store.send(Action::RowTapped(a.id.clone()), |s| {
        s.selection = Some(a.id.clone())
    });
    store.send(Action::PruneTapped, |s| s.confirming_prune = true);
    store.send(Action::PruneConfirmed, |s| {
        s.confirming_prune = false;
        s.is_working = true;
    });
    let result = PruneResult {
        deleted: vec!["idle-a".into(), "idle-b".into()],
        reclaimed_bytes: 0,
    };
    store.receive(Action::PruneResponse(Ok(result)), |s| {
        s.is_working = false;
        s.networks.retain(|n| !n.name.starts_with("idle-"));
        s.selection = None;
        s.toast = Some("Removed 2 networks".into());
    });
    store.advance(TOAST_FOR);
    store.receive(Action::ToastExpired, |s| s.toast = None);
    // Nothing left to remove.
    store.send(Action::PruneConfirmed, |s| s.is_working = true);
    store.receive(
        Action::PruneResponse(Ok(PruneResult {
            deleted: vec![],
            reclaimed_bytes: 0,
        })),
        |s| {
            s.is_working = false;
            s.toast = Some("No unused networks".into());
        },
    );
    store.advance(TOAST_FOR);
    store.receive(Action::ToastExpired, |s| s.toast = None);
    store.finish();
}

/// Prune: a failed prune shows a notice and stops working
#[test]
fn networks_s148_prune_response_error_shows_a_notice() {
    let mut start = loaded_state(busy_list());
    start.confirming_prune = true;
    let (mut store, clients, _) = store_from("error", start);
    let error = block_on(clients.networks.prune(&target())).unwrap_err();
    store.send(Action::PruneConfirmed, |s| {
        s.confirming_prune = false;
        s.is_working = true;
    });
    let e = error.clone();
    store.receive(Action::PruneResponse(Err(error)), move |s| {
        s.is_working = false;
        s.notice = Some(e.clone());
    });
    store.send(Action::DismissNotice, |s| s.notice = None);
    store.finish();
}

/// Prune: without a machine nothing runs
#[test]
fn networks_s149_prune_confirmed_without_a_machine_does_nothing() {
    let clients = world("busy-20");
    let nav = Navigator::new();
    let mut state = loaded_state(busy_list());
    state.target = Shared::new(None);
    state.confirming_prune = true;
    let mut store = TcaStore::with_reducer(state, reducer(), deps(&clients, &nav));
    store.send(Action::PruneConfirmed, |_| {});
    store.finish();
}

// ---- small things -----------------------------------------------------------------------------------------------------------------------

/// Copy ID: the id goes to the clipboard through `deps.host` (not from the view); with nothing selected nothing is asked
#[test]
fn networks_s150_copy_id_tapped_asks_the_host_for_the_selected_networks_id() {
    let (mut store, _, _) = store_from("busy-20", loaded_state(busy_list()));
    store.send(Action::CopyIdTapped, |_| {});
    store.finish();
    let host = desk_state::RecordingHost::new();
    let list = busy_list();
    let mut state = loaded_state(list.clone());
    state.selection = Some(list[0].id.clone());
    let (clients, nav) = (world("busy-20"), Navigator::new());
    let deps = deps(&clients, &nav).with_host(Arc::new(host.clone()));
    let mut store = TcaStore::with_reducer(state, reducer(), deps);
    store.send(Action::CopyIdTapped, |_| {});
    store.finish();
    assert_eq!(host.copied(), vec![list[0].id.clone()]);
}

/// Search field: focus is kept in the state both ways
#[test]
fn networks_s151_set_search_focused_keeps_the_focus() {
    let (mut store, _, _) = store_in("busy-20");
    store.send(Action::SetSearchFocused(true), |s| s.search_focused = true);
    store.send(Action::SetSearchFocused(false), |s| {
        s.search_focused = false
    });
    store.finish();
}

/// Toast: a second toast restarts the timer, the first one's expiry does not clear it early
#[test]
fn networks_s152_toast_expired_after_a_second_toast_waits_the_full_time() {
    let (mut store, _, _) = store_from("busy-20", loaded_state(busy_list()));
    store.send(Action::DeleteResponse("a".into(), None), |s| {
        s.toast = Some("Deleted network".into())
    });
    store.advance(Duration::from_secs(1));
    store.send(Action::DeleteResponse("b".into(), None), |_| {});
    store.advance(TOAST_FOR - Duration::from_secs(1));
    assert!(
        store.state().toast.is_some(),
        "the first timer was cancelled"
    );
    store.advance(Duration::from_secs(1));
    store.receive(Action::ToastExpired, |s| s.toast = None);
    store.finish();
}

/// Everything at once off, then on: a long preamble may be skipped but the action under test is still exact
#[test]
fn networks_s153_exhaustivity_off_for_the_preamble_and_on_for_the_action() {
    let (mut store, clients, _) = store_in("busy-20");
    store.exhaustivity(Exhaustivity::Off);
    store.send(Action::OnAppear, |_| {});
    store.skip_received();
    assert!(store.state().is_loaded());
    store.skip_in_flight();
    store.exhaustivity(Exhaustivity::On);
    let list = block_on(clients.networks.list(&target())).unwrap();
    let shop = named(&list, "shop_default");
    store.send(Action::RowTapped(shop.id.clone()), |s| {
        s.selection = Some(shop.id.clone())
    });
    finish_ok(&mut store);
}
