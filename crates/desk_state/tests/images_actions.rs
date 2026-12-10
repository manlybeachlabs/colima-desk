// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! Exhaustive reducer tests of the Images page: every variant of `Action`, `FilesAction`, `PullAction`, `PullDelegate`,
//! `ImportAction`, `ImportDelegate`, `EngineOffTap` and `Delegate` is sent or received by at least one test, each with the exact state
//! change stated (`TcaStore` with exhaustivity on). Fake worlds only. Case ids are in `docs/test-cases-review-fixes-images.md`.

use desk_model::*;
use desk_state::app::Page;
use desk_state::images::*;
use desk_state::{Deps, Navigator, PresentationAction, Shared, TcaStore};
use futures_lite::future::block_on;
use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};

type Store = TcaStore<ImagesState, Action>;

fn target() -> TargetId {
    TargetId::colima("default")
}

fn world(name: &str) -> DeskClients {
    desk_fakes::World::load(name)
        .unwrap()
        .with_delay(Duration::ZERO)
        .clients()
}

/// The date of the fake world: 2026-12-01 09:00 UTC.
fn now() -> Timestamp {
    Timestamp::from(UNIX_EPOCH + Duration::from_secs(1_796_115_600))
}

fn deps(clients: &DeskClients, nav: &Navigator) -> Deps {
    Deps::test()
        .with_clients(clients.clone())
        .with_test_clock()
        .with_date(Arc::new(desk_state::ConstantDate(
            UNIX_EPOCH + Duration::from_secs(1_796_115_600),
        )))
        .with_navigator(nav.clone())
}

fn images_of(clients: &DeskClients) -> Vec<ContainerImage> {
    block_on(clients.images.list(&target())).unwrap()
}

/// A store on world `name`; `prep` shapes the starting state (the page is `Idle`, nothing loaded, unless `prep` says otherwise).
fn rig_with(
    name: &str,
    prep: impl FnOnce(&mut ImagesState, &DeskClients),
) -> (Store, DeskClients, Navigator) {
    let clients = world(name);
    let nav = Navigator::default();
    let mut state = ImagesState::new(Shared::new(Some(target())));
    prep(&mut state, &clients);
    let store = TcaStore::with_reducer(state, reducer(), deps(&clients, &nav));
    (store, clients, nav)
}

fn rig(name: &str) -> (Store, DeskClients, Navigator) {
    rig_with(name, |_, _| {})
}

/// The page after its first read, the way the user sees it.
fn load_into(s: &mut ImagesState, c: &DeskClients) {
    s.phase = Phase::Loaded;
    s.now = now();
    // (the `error` world has no list: its page stays empty)
    s.images = block_on(c.images.list(&target())).unwrap_or_default();
}

fn rig_loaded(name: &str) -> (Store, DeskClients, Navigator) {
    rig_with(name, load_into)
}

fn dangling_row(images: &[ContainerImage]) -> ImageRow {
    ImageRow::rows_for(images)
        .into_iter()
        .find(|r| r.image.is_dangling())
        .expect("busy-20 has one dangling image")
}

fn row_of(images: &[ContainerImage], reference: &str) -> ImageRow {
    ImageRow::rows_for(images)
        .into_iter()
        .find(|r| r.reference.as_deref() == Some(reference))
        .unwrap_or_else(|| panic!("busy-20 has {reference}"))
}

fn files_action(a: FilesAction) -> Action {
    Action::Files(a)
}
fn pull_action(a: PullAction) -> Action {
    Action::Pull(PresentationAction::Presented(a))
}
fn import_action(a: ImportAction) -> Action {
    Action::Importing(PresentationAction::Presented(a))
}

fn failing(message: &str, code: ErrorCode) -> DeskError {
    DeskError::new(code, message)
}

/// A page with the Files tab open on a scratch container, at `path`.
fn with_files(s: &mut ImagesState, path: &str) {
    s.files = Some(FilesState {
        container: Some("scratch-test".into()),
        path: path.into(),
        entries: vec![],
        truncated: false,
        loading: false,
        error: None,
    });
}

fn listing(clients: &DeskClients, path: &str) -> Vec<FileEntry> {
    block_on(clients.archive.listing(&target(), "scratch-test", path))
        .unwrap()
        .entries
}

// ---------------------------------------------------------------------------------------------------------------------------------
// FilesAction (the Files tab, all five)
// ---------------------------------------------------------------------------------------------------------------------------------

#[test]
fn images_s100_files_container_ready_ok_reads_the_root_and_the_listing_arrives() {
    let (mut store, clients, _) = rig_with("busy-20", |s, c| {
        load_into(s, c);
        s.files = Some(FilesState::new());
        s.detail_tab = DetailTab::Files;
    });
    let entries = listing(&clients, "/");
    assert!(!entries.is_empty());
    store.send(
        files_action(FilesAction::ContainerReady(Ok("scratch-test".into()))),
        |s| s.files.as_mut().unwrap().container = Some("scratch-test".into()),
    );
    let shown = entries.clone();
    store.receive(
        files_action(FilesAction::Listed("/".into(), Ok((entries, false)))),
        move |s| {
            let f = s.files.as_mut().unwrap();
            f.loading = false;
            f.entries = shown;
        },
    );
    store.finish();
}

#[test]
fn images_s101_files_container_ready_err_stops_loading_and_shows_the_message() {
    let (mut store, _, _) = rig_with("busy-20", |s, c| {
        load_into(s, c);
        s.files = Some(FilesState::new());
        s.detail_tab = DetailTab::Files;
    });
    let error = failing(
        "Cannot create the scratch container",
        ErrorCode::CommandFailed,
    );
    store.send(files_action(FilesAction::ContainerReady(Err(error))), |s| {
        let f = s.files.as_mut().unwrap();
        f.loading = false;
        f.error = Some("Cannot create the scratch container".into());
    });
    store.finish();
}

#[test]
fn images_s102_files_listed_ok_sets_the_listing() {
    let (mut store, clients, _) = rig_with("busy-20", |s, c| {
        load_into(s, c);
        with_files(s, "/");
        s.files.as_mut().unwrap().loading = true;
        s.detail_tab = DetailTab::Files;
    });
    let entries = listing(&clients, "/etc");
    assert_eq!(entries.len(), 2);
    let shown = entries.clone();
    store.send(
        files_action(FilesAction::Listed("/etc".into(), Ok((entries, true)))),
        move |s| {
            let f = s.files.as_mut().unwrap();
            f.loading = false;
            f.path = "/etc".into();
            f.entries = shown;
            f.truncated = true;
        },
    );
    store.finish();
}

#[test]
fn images_s103_files_listed_err_keeps_the_folder_and_shows_the_message() {
    let (mut store, _, _) = rig_with("busy-20", |s, c| {
        load_into(s, c);
        with_files(s, "/app");
        s.files.as_mut().unwrap().loading = true;
        s.detail_tab = DetailTab::Files;
    });
    let error = failing("No folder /nope in the container", ErrorCode::InvalidInput);
    store.send(
        files_action(FilesAction::Listed("/nope".into(), Err(error))),
        |s| {
            let f = s.files.as_mut().unwrap();
            f.loading = false;
            f.error = Some("No folder /nope in the container".into());
        },
    );
    store.finish();
}

#[test]
fn images_s104_files_open_folder_lists_that_folder() {
    let (mut store, clients, _) = rig_with("busy-20", |s, c| {
        load_into(s, c);
        with_files(s, "/");
        s.files.as_mut().unwrap().error = Some("old".into());
        s.detail_tab = DetailTab::Files;
    });
    store.send(files_action(FilesAction::OpenFolder("/app".into())), |s| {
        let f = s.files.as_mut().unwrap();
        f.loading = true;
        f.error = None;
    });
    let entries = listing(&clients, "/app");
    assert_eq!(entries.len(), 2);
    let shown = entries.clone();
    store.receive(
        files_action(FilesAction::Listed("/app".into(), Ok((entries, false)))),
        move |s| {
            let f = s.files.as_mut().unwrap();
            f.loading = false;
            f.path = "/app".into();
            f.entries = shown;
        },
    );
    store.finish();
}

#[test]
fn images_s105_files_up_goes_to_the_parent_and_at_the_root_does_nothing() {
    let (mut store, clients, _) = rig_with("busy-20", |s, c| {
        load_into(s, c);
        with_files(s, "/var/log");
        s.detail_tab = DetailTab::Files;
    });
    store.send(files_action(FilesAction::Up), |s| {
        s.files.as_mut().unwrap().loading = true
    });
    let entries = listing(&clients, "/var");
    let shown = entries.clone();
    store.receive(
        files_action(FilesAction::Listed("/var".into(), Ok((entries, false)))),
        move |s| {
            let f = s.files.as_mut().unwrap();
            f.loading = false;
            f.path = "/var".into();
            f.entries = shown;
        },
    );
    store.send(files_action(FilesAction::Up), |s| {
        s.files.as_mut().unwrap().loading = true
    });
    let entries = listing(&clients, "/");
    let shown = entries.clone();
    store.receive(
        files_action(FilesAction::Listed("/".into(), Ok((entries, false)))),
        move |s| {
            let f = s.files.as_mut().unwrap();
            f.loading = false;
            f.path = "/".into();
            f.entries = shown;
        },
    );
    // At the root there is no parent: no read, no change.
    store.send(files_action(FilesAction::Up), |_| {});
    store.finish();
}

#[test]
fn images_s106_files_refresh_reads_the_same_folder_again() {
    let (mut store, clients, _) = rig_with("busy-20", |s, c| {
        load_into(s, c);
        with_files(s, "/etc");
        s.files.as_mut().unwrap().error = Some("stale".into());
        s.detail_tab = DetailTab::Files;
    });
    store.send(files_action(FilesAction::Refresh), |s| {
        let f = s.files.as_mut().unwrap();
        f.loading = true;
        f.error = None;
    });
    let entries = listing(&clients, "/etc");
    let shown = entries.clone();
    store.receive(
        files_action(FilesAction::Listed("/etc".into(), Ok((entries, false)))),
        move |s| {
            let f = s.files.as_mut().unwrap();
            f.loading = false;
            f.entries = shown;
        },
    );
    store.finish();
}

#[test]
fn images_s107_files_container_that_arrives_after_the_tab_closed_changes_nothing() {
    // The tab closed before the scratch container was made: the late container is removed, the page does not change and no
    // action comes back.
    let (mut store, _, _) = rig_loaded("busy-20");
    store.send(
        files_action(FilesAction::ContainerReady(Ok("scratch-late".into()))),
        |_| {},
    );
    // Other files actions with no tab open are dropped.
    store.send(files_action(FilesAction::Refresh), |_| {});
    store.send(
        files_action(FilesAction::Listed("/".into(), Ok((vec![], false)))),
        |_| {},
    );
    store.finish();
}

#[test]
fn images_s108_files_tab_makes_the_scratch_container_and_leaving_removes_it() {
    let (mut store, clients, _) = rig_loaded("busy-20");
    let images = images_of(&clients);
    let row = dangling_row(&images);
    let id = row.id();
    store.send(Action::RowTapped(id.clone()), |s| s.selection = Some(id));
    store.send(Action::DetailTabSelected(DetailTab::Files), |s| {
        s.detail_tab = DetailTab::Files;
        s.files = Some(FilesState::new());
    });
    // A dangling image is made into a container by its id; the fake names it after the reference.
    let scratch = block_on(clients.images.create_scratch(&target(), &row.image.id)).unwrap();
    let made = scratch.clone();
    store.receive(
        files_action(FilesAction::ContainerReady(Ok(scratch.clone()))),
        move |s| s.files.as_mut().unwrap().container = Some(made),
    );
    let entries = block_on(clients.archive.listing(&target(), &scratch, "/"))
        .unwrap()
        .entries;
    let shown = entries.clone();
    store.receive(
        files_action(FilesAction::Listed("/".into(), Ok((entries, false)))),
        move |s| {
            let f = s.files.as_mut().unwrap();
            f.loading = false;
            f.entries = shown;
        },
    );
    // Leaving the tab removes the temporary container, and the page is told.
    store.send(Action::DetailTabSelected(DetailTab::Info), |s| {
        s.detail_tab = DetailTab::Info;
        s.files = None;
    });
    store.receive(Action::ScratchRemoved, |_| {});
    store.finish();
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Loading, events, the engine-off page
// ---------------------------------------------------------------------------------------------------------------------------------

#[test]
fn images_s110_on_appear_loads_the_list_and_opens_the_event_stream() {
    let (mut store, clients, _) = rig("busy-20");
    let images = images_of(&clients);
    store.send(Action::OnAppear, |s| s.phase = Phase::Loading);
    store.receive(Action::Loaded(Ok(images.clone()), now()), move |s| {
        s.now = now();
        s.phase = Phase::Loaded;
        s.images = images;
    });
    // The docker event stream stays open for the life of the page and the fake world is quiet.
    store.skip_in_flight();
}

#[test]
fn images_s111_on_appear_without_a_target_loads_nothing() {
    let (mut store, _, _) = rig_with("busy-20", |s, _| {
        s.target = Shared::new(None);
    });
    store.send(Action::OnAppear, |_| {});
    // Nothing is read; the only effect is the watch on the shared target, which lives as long as the page (cancelled when it goes).
    assert_eq!(store.in_flight(), ["target changed"]);
    store.skip_in_flight();
    store.finish();
}

#[test]
fn images_s112_target_changed_clears_the_page_closes_files_and_reads_again() {
    let (mut store, clients, _) = rig_with("busy-20", |s, c| {
        load_into(s, c);
        let dangling = dangling_row(&s.images);
        s.selection = Some(dangling.id());
        s.users = vec![User {
            id: "c1".into(),
            name: "web".into(),
        }];
        s.detail_tab = DetailTab::Files;
        with_files(s, "/etc");
    });
    let images = images_of(&clients);
    store.send(Action::TargetChanged(Some(target())), |s| {
        s.images.clear();
        s.phase = Phase::Loading;
        s.selection = None;
        s.users.clear();
        s.files = None;
        s.detail_tab = DetailTab::Info;
    });
    store.receive(Action::ScratchRemoved, |_| {});
    store.receive(Action::Loaded(Ok(images.clone()), now()), move |s| {
        s.now = now();
        s.phase = Phase::Loaded;
        s.images = images;
    });
    store.skip_in_flight();
}

#[test]
fn images_s113_target_changed_to_none_empties_the_page() {
    let (mut store, _, _) = rig_with("busy-20", |s, c| {
        load_into(s, c);
        s.selection = Some(dangling_row(&s.images).id());
        s.detail_tab = DetailTab::Terminal;
        s.target = Shared::new(None);
    });
    store.send(Action::TargetChanged(None), |s| {
        s.images.clear();
        s.phase = Phase::Idle;
        s.selection = None;
        s.detail_tab = DetailTab::Info;
    });
    store.finish();
}

#[test]
fn images_s114_refresh_keeps_the_list_on_screen_and_replaces_it() {
    let (mut store, clients, _) = rig_loaded("busy-20");
    let gone = dangling_row(&images_of(&clients)).image.id;
    block_on(clients.images.remove(&target(), &gone, false)).unwrap();
    let fresh = images_of(&clients);
    assert_eq!(fresh.len(), 11);
    // Loaded already: no spinner state, the list stays until the answer comes.
    store.send(Action::RefreshTapped, |_| {});
    store.receive(Action::Loaded(Ok(fresh.clone()), now()), move |s| {
        s.images = fresh;
    });
    store.finish();
}

#[test]
fn images_s115_loaded_ok_drops_a_selection_that_is_gone_and_closes_files() {
    let (mut store, clients, _) = rig_with("busy-20", |s, c| {
        load_into(s, c);
        s.selection = Some(dangling_row(&s.images).id());
        s.detail_tab = DetailTab::Files;
        with_files(s, "/");
    });
    let mut fresh = images_of(&clients);
    fresh.retain(|i| !i.is_dangling());
    let shown = fresh.clone();
    store.send(Action::Loaded(Ok(fresh), now()), move |s| {
        s.images = shown;
        s.selection = None;
        s.files = None;
    });
    store.receive(Action::ScratchRemoved, |_| {});
    store.finish();
}

#[test]
fn images_s116_loaded_err_fails_the_page_with_the_error() {
    let (mut store, clients, _) = rig("error");
    let error = block_on(clients.images.list(&target())).unwrap_err();
    let shown = error.clone();
    store.send(Action::Loaded(Err(error), now()), move |s| {
        s.now = now();
        s.phase = Phase::Failed(shown);
    });
    store.finish();
}

#[test]
fn images_s117_event_received_reloads_once_after_the_quiet_time() {
    let (mut store, clients, _) = rig_loaded("busy-20");
    let gone = dangling_row(&images_of(&clients)).image.id;
    block_on(clients.images.remove(&target(), &gone, false)).unwrap();
    let fresh = images_of(&clients);
    // Two events close together are one reload, 400 ms after the last.
    store.send(Action::EventReceived, |_| {});
    store.advance(Duration::from_millis(300));
    store.send(Action::EventReceived, |_| {});
    store.advance(Duration::from_millis(399));
    store.advance(Duration::from_millis(1));
    store.receive(Action::EventsReloadDue, |_| {});
    store.receive(Action::Loaded(Ok(fresh.clone()), now()), move |s| {
        s.images = fresh;
    });
    store.finish();
}

#[test]
fn images_s118_events_reload_due_before_the_first_read_does_nothing() {
    let (mut store, _, _) = rig("busy-20");
    store.send(Action::EventsReloadDue, |_| {});
    store.finish();
}

#[test]
fn images_s119_engine_off_start_starts_the_machine_then_reads_the_list() {
    let (mut store, clients, _) = rig_with("all-stopped", |s, c| {
        let error = block_on(c.images.list(&target())).unwrap_err();
        assert!(is_engine_off(&error));
        s.phase = Phase::Failed(error);
    });
    store.send(Action::EngineOff(EngineOffTap::Start), |s| {
        s.engine_starting = true
    });
    store.receive(Action::EngineStartFinished(Ok(())), |s| {
        s.engine_starting = false;
        s.phase = Phase::Loading;
    });
    let images = images_of(&clients);
    store.receive(Action::Loaded(Ok(images.clone()), now()), move |s| {
        s.now = now();
        s.phase = Phase::Loaded;
        s.images = images;
    });
    store.skip_in_flight();
}

#[test]
fn images_s120_engine_off_start_without_a_target_does_nothing() {
    let (mut store, _, _) = rig_with("all-stopped", |s, _| s.target = Shared::new(None));
    store.send(Action::EngineOff(EngineOffTap::Start), |_| {});
    store.finish();
}

#[test]
fn images_s121_engine_start_finished_err_fails_the_page() {
    let (mut store, _, _) = rig_with("all-stopped", |s, _| s.engine_starting = true);
    let error = failing("Colima could not start", ErrorCode::CommandFailed);
    let shown = error.clone();
    store.send(Action::EngineStartFinished(Err(error)), move |s| {
        s.engine_starting = false;
        s.phase = Phase::Failed(shown);
    });
    store.finish();
}

#[test]
fn images_s122_engine_off_check_again_reads_the_list_again() {
    let (mut store, clients, _) = rig_with("all-stopped", |s, c| {
        s.phase = Phase::Failed(block_on(c.images.list(&target())).unwrap_err());
    });
    let error = block_on(clients.images.list(&target())).unwrap_err();
    store.send(Action::EngineOff(EngineOffTap::CheckAgain), |s| {
        s.phase = Phase::Loading
    });
    let shown = error.clone();
    store.receive(Action::Loaded(Err(error), now()), move |s| {
        s.now = now();
        s.phase = Phase::Failed(shown);
    });
    store.finish();
}

#[test]
fn images_s123_engine_off_open_machines_opens_the_machines_page() {
    let (mut store, _, nav) = rig("all-stopped");
    store.send(Action::EngineOff(EngineOffTap::OpenMachines), |_| {});
    store.finish();
    let opened = nav.opened();
    assert_eq!(opened.len(), 1);
    assert_eq!(opened[0].page, Page::Machines);
    assert_eq!(opened[0].selection, None);
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Search, sort, selection, folds, tabs
// ---------------------------------------------------------------------------------------------------------------------------------

#[test]
fn images_s124_search_changed_sets_the_text_and_filters_the_rows() {
    let (mut store, _, _) = rig_loaded("busy-20");
    store.send(Action::SearchChanged("post".into()), |s| {
        s.search = "post".into()
    });
    let rows = store.state().rows();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].reference.as_deref(), Some("postgres:16"));
    store.finish();
}

#[test]
fn images_s125_clear_search_tapped_empties_the_text() {
    let (mut store, _, _) = rig_with("busy-20", |s, c| {
        load_into(s, c);
        s.search = "post".into();
    });
    store.send(Action::ClearSearchTapped, |s| s.search.clear());
    assert_eq!(store.state().rows().len(), 12);
    store.finish();
}

#[test]
fn images_s126_sort_tapped_picks_a_field_and_the_same_field_flips_it() {
    let (mut store, _, _) = rig_loaded("busy-20");
    // Names start A to Z; sizes, dates and use start with the biggest, newest or most used.
    store.send(Action::SortTapped(SortField::Size), |s| {
        s.sort = SortField::Size;
        s.ascending = false;
    });
    store.send(Action::SortTapped(SortField::Size), |s| s.ascending = true);
    store.send(Action::SortTapped(SortField::Created), |s| {
        s.sort = SortField::Created;
        s.ascending = false;
    });
    store.send(Action::SortTapped(SortField::InUse), |s| {
        s.sort = SortField::InUse;
        s.ascending = false;
    });
    store.send(Action::SortTapped(SortField::Repository), |s| {
        s.sort = SortField::Repository;
        s.ascending = true;
    });
    store.send(Action::SortTapped(SortField::Repository), |s| {
        s.ascending = false
    });
    store.finish();
}

#[test]
fn images_s127_row_tapped_selects_a_row_and_a_second_tap_deselects_it() {
    let (mut store, clients, _) = rig_loaded("busy-20");
    let id = dangling_row(&images_of(&clients)).id();
    store.send(Action::RowTapped(id.clone()), |s| {
        s.selection = Some(id.clone())
    });
    // The unused image has no containers: nothing to look up.
    store.send(Action::RowTapped(id), |s| s.selection = None);
    store.finish();
}

#[test]
fn images_s128_row_tapped_on_an_image_in_use_loads_the_containers_that_use_it() {
    let (mut store, clients, _) = rig_loaded("busy-20");
    let row = row_of(&images_of(&clients), "nginx:1.27");
    let id = row.id();
    let selected = id.clone();
    store.send(Action::RowTapped(id.clone()), move |s| {
        s.selection = Some(selected)
    });
    let users: Vec<User> = block_on(clients.containers.list(&target()))
        .unwrap()
        .into_iter()
        .filter(|c| c.image == "nginx:1.27")
        .map(|c| User {
            id: c.id,
            name: c.name,
        })
        .collect();
    assert_eq!(users.len(), 4);
    let shown = users.clone();
    store.receive(Action::UsersLoaded(id, users), move |s| s.users = shown);
    // Another row: the tab goes back to Info only when the Files tab was open, the users are cleared and read again.
    let other = row_of(&images_of(&clients), "redis:7");
    let other_id = other.id();
    let selected = other_id.clone();
    store.send(Action::RowTapped(other_id.clone()), move |s| {
        s.selection = Some(selected);
        s.users.clear();
    });
    let redis_users: Vec<User> = block_on(clients.containers.list(&target()))
        .unwrap()
        .into_iter()
        .filter(|c| c.image == "redis:7")
        .map(|c| User {
            id: c.id,
            name: c.name,
        })
        .collect();
    assert_eq!(redis_users.len(), 2);
    let shown = redis_users.clone();
    store.receive(Action::UsersLoaded(other_id, redis_users), move |s| {
        s.users = shown
    });
    store.finish();
}

#[test]
fn images_s129_users_loaded_for_another_row_is_ignored() {
    let (mut store, clients, _) = rig_with("busy-20", |s, c| {
        load_into(s, c);
        s.selection = Some(row_of(&s.images, "nginx:1.27").id());
    });
    let other = row_of(&images_of(&clients), "redis:7").id();
    store.send(
        Action::UsersLoaded(
            other,
            vec![User {
                id: "x".into(),
                name: "x".into(),
            }],
        ),
        |_| {},
    );
    store.finish();
}

#[test]
fn images_s130_show_user_tapped_opens_that_container_on_the_containers_page() {
    let (mut store, _, nav) = rig_loaded("busy-20");
    store.send(Action::ShowUserTapped("cf80ed7abcd2".into()), |_| {});
    store.finish();
    let opened = nav.opened();
    assert_eq!(opened.len(), 1);
    assert_eq!(opened[0].page, Page::Containers);
    assert_eq!(opened[0].selection.as_deref(), Some("cf80ed7abcd2"));
}

#[test]
fn images_s131_run_tapped_asks_the_shell_to_open_new_container_with_the_image() {
    let (mut store, _, nav) = rig_loaded("busy-20");
    store.send(Action::RunTapped("nginx:1.27".into()), |_| {});
    store.receive(Action::Delegate(Delegate::Run("nginx:1.27".into())), |_| {});
    store.finish();
    let opened = nav.opened();
    assert_eq!(opened.len(), 1);
    assert_eq!(opened[0].page, Page::Containers);
    assert_eq!(opened[0].selection.as_deref(), Some("new?image=nginx:1.27"));
}

#[test]
fn images_s132_escape_closes_the_topmost_layer_first_then_the_selection() {
    let (mut store, clients, _) = rig_with("busy-20", |s, c| {
        load_into(s, c);
        s.selection = Some(dangling_row(&s.images).id());
        s.detail_tab = DetailTab::Files;
        with_files(s, "/");
        s.users = vec![User {
            id: "u".into(),
            name: "u".into(),
        }];
        s.dialog = Some(Dialog::Prune);
        s.pull.present(PullState::new(target(), "redis"));
        s.importing.present(ImportState {
            target: target(),
            file: "/tmp/a.tar".into(),
            phase: ImportPhase::Choosing,
        });
    });
    let _ = clients;
    store.send(Action::EscapePressed, |s| s.dialog = None);
    store.send(Action::EscapePressed, |s| s.pull.dismiss());
    store.send(Action::EscapePressed, |s| s.importing.dismiss());
    store.send(Action::EscapePressed, |s| {
        s.selection = None;
        s.detail_tab = DetailTab::Info;
        s.users.clear();
        s.files = None;
    });
    store.receive(Action::ScratchRemoved, |_| {});
    store.finish();
}

#[test]
fn images_s133_escape_keeps_the_pull_sheet_while_it_pulls_and_clears_the_selection_behind() {
    let (mut store, _, _) = rig_with("busy-20", |s, c| {
        load_into(s, c);
        s.selection = Some(dangling_row(&s.images).id());
        let mut pull = PullState::new(target(), "redis:8");
        pull.phase = PullPhase::Pulling;
        s.pull.present(pull);
    });
    store.send(Action::EscapePressed, |s| s.selection = None);
    assert!(store.state().pull.is_presented());
    store.finish();
}

#[test]
fn images_s134_inactive_fold_toggles_and_folding_closes_the_detail_of_an_unused_image() {
    let (mut store, clients, _) = rig_loaded("busy-20");
    let dangling = dangling_row(&images_of(&clients)).id();
    store.send(Action::InactiveFoldToggled, |s| s.inactive_open = true);
    let selected = dangling.clone();
    store.send(Action::RowTapped(dangling), move |s| {
        s.selection = Some(selected)
    });
    // Folding hides the selected unused image: the detail closes, there is no ghost selection.
    store.send(Action::InactiveFoldToggled, |s| {
        s.inactive_open = false;
        s.selection = None;
    });
    // While a search is on, the fold is open by itself and the toggle does nothing.
    store.send(Action::SearchChanged("a".into()), |s| s.search = "a".into());
    store.send(Action::InactiveFoldToggled, |_| {});
    store.finish();
}

#[test]
fn images_s135_detail_tab_selected_switches_tabs_and_the_same_tab_does_nothing() {
    let (mut store, clients, _) = rig_loaded("busy-20");
    let id = dangling_row(&images_of(&clients)).id();
    let selected = id.clone();
    store.send(Action::RowTapped(id), move |s| s.selection = Some(selected));
    store.send(Action::DetailTabSelected(DetailTab::Terminal), |s| {
        s.detail_tab = DetailTab::Terminal
    });
    store.send(Action::DetailTabSelected(DetailTab::Terminal), |_| {});
    store.send(Action::DetailTabSelected(DetailTab::Info), |s| {
        s.detail_tab = DetailTab::Info
    });
    store.finish();
}

#[test]
fn images_s136_set_search_focused_follows_the_field() {
    let (mut store, _, _) = rig_loaded("busy-20");
    store.send(Action::SetSearchFocused(true), |s| s.search_focused = true);
    store.send(Action::SetSearchFocused(false), |s| {
        s.search_focused = false
    });
    store.finish();
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Delete, prune, toast
// ---------------------------------------------------------------------------------------------------------------------------------

#[test]
fn images_s137_delete_tapped_asks_for_an_unused_image_and_blocks_one_in_use() {
    let (mut store, clients, _) = rig_loaded("busy-20");
    let images = images_of(&clients);
    let unused = dangling_row(&images);
    let used = row_of(&images, "nginx:1.27");
    let shown = unused.clone();
    store.send(Action::DeleteTapped(unused.id()), move |s| {
        s.dialog = Some(Dialog::Delete(shown))
    });
    let shown = used.clone();
    store.send(Action::DeleteTapped(used.id()), move |s| {
        s.dialog = Some(Dialog::Blocked(shown))
    });
    // A row that is not there changes nothing.
    store.send(Action::DeleteTapped("sha256:nope|nope:1".into()), |_| {});
    store.finish();
}

#[test]
fn images_s138_delete_selected_tapped_asks_about_the_selected_row_and_without_one_does_nothing() {
    let (mut store, clients, _) = rig_loaded("busy-20");
    store.send(Action::DeleteSelectedTapped, |_| {});
    let row = dangling_row(&images_of(&clients));
    let id = row.id();
    let selected = id.clone();
    store.send(Action::RowTapped(id.clone()), move |s| {
        s.selection = Some(selected)
    });
    store.send(Action::DeleteSelectedTapped, |_| {});
    store.receive(Action::DeleteTapped(id), move |s| {
        s.dialog = Some(Dialog::Delete(row))
    });
    store.finish();
}

#[test]
fn images_s139_delete_confirmed_removes_the_image_closes_the_detail_and_toasts_then_the_toast_goes()
{
    let (mut store, clients, _) = rig_with("busy-20", |s, c| {
        load_into(s, c);
        let row = dangling_row(&s.images);
        s.selection = Some(row.id());
        s.dialog = Some(Dialog::Delete(row));
        s.users = vec![User {
            id: "u".into(),
            name: "u".into(),
        }];
    });
    let row = dangling_row(&images_of(&clients));
    store.send(Action::DeleteConfirmed, |s| {
        s.dialog = None;
        s.is_working = true;
    });
    let image_id = row.image.id.clone();
    let name = row.display_name();
    store.receive(Action::DeleteResponse(row.clone(), None), move |s| {
        s.is_working = false;
        s.images.retain(|i| i.id != image_id);
        s.selection = None;
        s.users.clear();
        s.toast = Some(format!("Deleted {name}"));
    });
    assert_eq!(images_of(&clients).len(), 11);
    store.advance(TOAST_FOR);
    store.receive(Action::ToastCleared, |s| s.toast = None);
    store.finish();
}

#[test]
fn images_s140_delete_that_fails_toasts_the_reason_and_keeps_the_list() {
    let (mut store, clients, _) = rig_with("busy-20", |s, c| {
        load_into(s, c);
        // The dialog is forced onto an image in use, as if the container started while it was open.
        s.dialog = Some(Dialog::Delete(row_of(&s.images, "nginx:1.27")));
    });
    let row = row_of(&images_of(&clients), "nginx:1.27");
    let error = block_on(
        world("busy-20")
            .images
            .remove(&target(), "nginx:1.27", false),
    )
    .unwrap_err();
    assert_eq!(error.message, "Image nginx:1.27 is used by 4 containers");
    store.send(Action::DeleteConfirmed, |s| {
        s.dialog = None;
        s.is_working = true;
    });
    store.receive(Action::DeleteResponse(row, Some(error)), |s| {
        s.is_working = false;
        s.toast =
            Some("Could not delete nginx:1.27: Image nginx:1.27 is used by 4 containers".into());
    });
    store.advance(TOAST_FOR);
    store.receive(Action::ToastCleared, |s| s.toast = None);
    store.finish();
}

#[test]
fn images_s141_delete_response_for_one_tag_of_several_keeps_the_image() {
    let (mut store, clients, _) = rig_with("busy-20", |s, c| {
        load_into(s, c);
        let alpine = s
            .images
            .iter_mut()
            .find(|i| i.tags == ["alpine:3.20"])
            .unwrap();
        alpine.tags.push("alpine:latest".into());
        s.selection = Some(row_of(&s.images, "alpine:3.20").id());
    });
    let row = row_of(&store.state().images, "alpine:3.20");
    let _ = clients;
    store.send(Action::DeleteResponse(row, None), |s| {
        let alpine = s
            .images
            .iter_mut()
            .find(|i| i.id.starts_with("sha256:bf3b9b2af6b2"))
            .unwrap();
        alpine.tags = vec!["alpine:latest".into()];
        s.selection = None;
        s.toast = Some("Deleted alpine:3.20".into());
    });
    store.advance(TOAST_FOR);
    store.receive(Action::ToastCleared, |s| s.toast = None);
    store.finish();
}

#[test]
fn images_s142_delete_confirmed_prune_confirmed_and_show_containers_without_their_dialog_do_nothing(
) {
    let (mut store, _, nav) = rig_loaded("busy-20");
    store.send(Action::DeleteConfirmed, |_| {});
    store.send(Action::PruneConfirmed, |_| {});
    store.send(Action::BlockedShowContainersTapped, |_| {});
    store.finish();
    assert!(nav.opened().is_empty());
}

#[test]
fn images_s143_blocked_show_containers_opens_the_first_container_that_uses_the_image() {
    let (mut store, clients, nav) = rig_loaded("busy-20");
    let row = row_of(&images_of(&clients), "nginx:1.27");
    let shown = row.clone();
    store.send(Action::DeleteTapped(row.id()), move |s| {
        s.dialog = Some(Dialog::Blocked(shown))
    });
    store.send(Action::BlockedShowContainersTapped, |s| s.dialog = None);
    store.finish();
    let first = block_on(clients.containers.list(&target()))
        .unwrap()
        .into_iter()
        .find(|c| c.image == "nginx:1.27")
        .unwrap();
    let opened = nav.opened();
    assert_eq!(opened.len(), 1);
    assert_eq!(opened[0].page, Page::Containers);
    assert_eq!(opened[0].selection.as_deref(), Some(first.id.as_str()));
}

#[test]
fn images_s144_dialog_dismissed_closes_the_dialog() {
    let (mut store, _, _) = rig_with("busy-20", |s, c| {
        load_into(s, c);
        s.dialog = Some(Dialog::Prune);
    });
    store.send(Action::DialogDismissed, |s| s.dialog = None);
    store.finish();
}

#[test]
fn images_s145_prune_tapped_asks_and_resets_also_tagged() {
    let (mut store, _, _) = rig_with("busy-20", |s, c| {
        load_into(s, c);
        s.prune_also_tagged = true;
    });
    store.send(Action::PruneTapped, |s| {
        s.prune_also_tagged = false;
        s.dialog = Some(Dialog::Prune);
    });
    store.finish();
}

#[test]
fn images_s146_prune_tapped_with_nothing_unused_toasts_and_the_toast_goes() {
    let (mut store, _, _) = rig_with("busy-20", |s, c| {
        load_into(s, c);
        s.images.retain(|i| i.containers > 0);
    });
    store.send(Action::PruneTapped, |s| {
        s.toast = Some("No unused images to prune".into())
    });
    store.advance(TOAST_FOR);
    store.receive(Action::ToastCleared, |s| s.toast = None);
    store.finish();
}

#[test]
fn images_s147_prune_tapped_before_the_list_is_read_toasts_too() {
    let (mut store, _, _) = rig("busy-20");
    store.send(Action::PruneTapped, |s| {
        s.toast = Some("No unused images to prune".into())
    });
    store.advance(TOAST_FOR);
    store.receive(Action::ToastCleared, |s| s.toast = None);
    store.finish();
}

#[test]
fn images_s148_prune_also_tagged_changed_sets_the_switch() {
    let (mut store, _, _) = rig_loaded("busy-20");
    store.send(Action::PruneAlsoTaggedChanged(true), |s| {
        s.prune_also_tagged = true
    });
    store.send(Action::PruneAlsoTaggedChanged(false), |s| {
        s.prune_also_tagged = false
    });
    store.finish();
}

/// A world where an unused tagged image sits beside the dangling one (a pulled `redis:8`).
fn world_with_unused_tagged() -> (Store, DeskClients, Vec<String>) {
    let (store, clients, _) = rig_with("busy-20", |s, c| {
        let rx = block_on(c.images.pull(&target(), "redis:8")).unwrap();
        while block_on(rx.recv()).is_ok() {}
        load_into(s, c);
    });
    let unused: Vec<String> = images_of(&clients)
        .iter()
        .filter(|i| i.containers == 0)
        .map(|i| i.id.clone())
        .collect();
    assert_eq!(unused.len(), 2);
    (store, clients, unused)
}

#[test]
fn images_s149_prune_confirmed_removes_only_dangling_images_unless_also_tagged_is_on() {
    let (mut store, clients, unused) = world_with_unused_tagged();
    let images = images_of(&clients);
    let dangling = dangling_row(&images).image;
    store.send(Action::PruneTapped, |s| s.dialog = Some(Dialog::Prune));
    store.send(Action::PruneConfirmed, |s| {
        s.dialog = None;
        s.is_working = true;
    });
    let result = PruneResult {
        deleted: vec![dangling.id.clone()],
        reclaimed_bytes: dangling.size_bytes,
    };
    assert!(unused.contains(&dangling.id));
    let gone = dangling.id.clone();
    store.receive(Action::PruneResponse(Ok(result)), move |s| {
        s.is_working = false;
        s.images.retain(|i| i.id != gone);
        s.prune_note = Some(PruneNote {
            reclaimed_bytes: dangling.size_bytes,
            removed: 1,
        });
    });
    // redis:8 is unused but tagged: still there.
    assert!(images_of(&clients).iter().any(|i| i.tags == ["redis:8"]));
    store.finish();
}

#[test]
fn images_s150_prune_confirmed_also_tagged_removes_every_unused_image_and_the_note_dismisses() {
    let (mut store, clients, unused) = world_with_unused_tagged();
    let images = images_of(&clients);
    let reclaimed: i64 = images
        .iter()
        .filter(|i| unused.contains(&i.id))
        .map(|i| i.size_bytes)
        .sum();
    store.send(Action::PruneTapped, |s| s.dialog = Some(Dialog::Prune));
    store.send(Action::PruneAlsoTaggedChanged(true), |s| {
        s.prune_also_tagged = true
    });
    store.send(Action::PruneConfirmed, |s| {
        s.dialog = None;
        s.is_working = true;
    });
    let result = PruneResult {
        deleted: unused.clone(),
        reclaimed_bytes: reclaimed,
    };
    store.receive(Action::PruneResponse(Ok(result)), move |s| {
        s.is_working = false;
        s.images.retain(|i| !unused.contains(&i.id));
        s.prune_note = Some(PruneNote {
            reclaimed_bytes: reclaimed,
            removed: 2,
        });
    });
    assert_eq!(images_of(&clients).len(), 11);
    store.send(Action::DismissPruneNote, |s| s.prune_note = None);
    store.finish();
}

#[test]
fn images_s151_prune_response_ok_closes_the_detail_of_a_pruned_selection() {
    let (mut store, clients, _) = rig_with("busy-20", |s, c| {
        load_into(s, c);
        s.selection = Some(dangling_row(&s.images).id());
        s.users = vec![User {
            id: "u".into(),
            name: "u".into(),
        }];
        s.detail_tab = DetailTab::Files;
        with_files(s, "/");
        s.is_working = true;
    });
    let dangling = dangling_row(&images_of(&clients)).image;
    let result = PruneResult {
        deleted: vec![dangling.id.clone()],
        reclaimed_bytes: dangling.size_bytes,
    };
    store.send(Action::PruneResponse(Ok(result)), move |s| {
        s.is_working = false;
        s.images.retain(|i| i.id != dangling.id);
        s.prune_note = Some(PruneNote {
            reclaimed_bytes: dangling.size_bytes,
            removed: 1,
        });
        s.selection = None;
        s.users.clear();
        s.files = None;
    });
    store.receive(Action::ScratchRemoved, |_| {});
    store.finish();
}

#[test]
fn images_s152_prune_response_err_toasts_the_reason() {
    let (mut store, _, _) = rig_with("busy-20", |s, c| {
        load_into(s, c);
        s.is_working = true;
    });
    let error = failing(
        "Cannot connect to the Docker daemon",
        ErrorCode::DockerUnreachable,
    );
    store.send(Action::PruneResponse(Err(error)), |s| {
        s.is_working = false;
        s.toast = Some("Could not prune: Cannot connect to the Docker daemon".into());
    });
    store.advance(TOAST_FOR);
    store.receive(Action::ToastCleared, |s| s.toast = None);
    store.finish();
}

#[test]
fn images_s153_dismiss_prune_note_and_toast_cleared_clear_their_notes() {
    let (mut store, _, _) = rig_with("busy-20", |s, c| {
        load_into(s, c);
        s.prune_note = Some(PruneNote {
            reclaimed_bytes: 1,
            removed: 1,
        });
        s.toast = Some("Deleted x".into());
    });
    store.send(Action::DismissPruneNote, |s| s.prune_note = None);
    store.send(Action::ToastCleared, |s| s.toast = None);
    store.finish();
}

// ---------------------------------------------------------------------------------------------------------------------------------
// The Pull sheet
// ---------------------------------------------------------------------------------------------------------------------------------

fn pull_rig(reference: &str) -> (Store, DeskClients, Navigator) {
    let reference = reference.to_string();
    rig_with("busy-20", move |s, c| {
        load_into(s, c);
        s.pull.present(PullState::new(target(), &reference));
    })
}

fn pull_rig_in(
    world_name: &str,
    reference: &str,
    prep: impl FnOnce(&mut PullState),
) -> (Store, DeskClients, Navigator) {
    let reference = reference.to_string();
    rig_with(world_name, move |s, c| {
        load_into(s, c);
        let mut pull = PullState::new(target(), &reference);
        prep(&mut pull);
        s.pull.present(pull);
    })
}

fn hub(name: &str) -> HubImage {
    HubImage {
        name: name.into(),
        description: format!("{name} on Docker Hub"),
        stars: 1,
        official: false,
    }
}

fn pulling(pull: &mut PullState) {
    pull.phase = PullPhase::Pulling;
    pull.overall = "Contacting the registry".into();
}

#[test]
fn images_s154_pull_tapped_presents_the_sheet_only_when_the_list_is_read_and_a_target_is_set() {
    let (mut store, _, _) = rig("busy-20");
    // Not read yet: nothing opens.
    store.send(Action::PullTapped, |_| {});
    store.finish();
    let (mut store, _, _) = rig_with("busy-20", |s, c| {
        load_into(s, c);
        s.target = Shared::new(None);
    });
    store.send(Action::PullTapped, |_| {});
    store.finish();
    let (mut store, _, _) = rig_loaded("busy-20");
    store.send(Action::PullTapped, |s| {
        s.pull.present(PullState::new(target(), ""))
    });
    store.finish();
}

#[test]
fn images_s155_pull_dismiss_closes_the_sheet_and_cancels_its_lookup() {
    let (mut store, _, _) = pull_rig("");
    store.send(
        pull_action(PullAction::ReferenceChanged("postgres".into())),
        |s| {
            let p = s.pull.as_mut().unwrap();
            p.reference = "postgres".into();
            p.is_searching = true;
        },
    );
    store.send(Action::Pull(PresentationAction::Dismiss), |s| {
        s.pull.dismiss()
    });
    // The 300 ms lookup of the dismissed sheet was cancelled: nothing comes after the delay.
    store.advance(Duration::from_millis(300));
    store.finish();
}

#[test]
fn images_s156_pull_reference_changed_empty_short_or_spaced_clears_results_and_cancels_the_lookup()
{
    let (mut store, _, _) = pull_rig_in("busy-20", "post", |p| {
        p.results = vec![hub("postgres")];
        p.tags = vec!["latest".into()];
        p.is_searching = true;
        p.hub_notice = Some("Offline".into());
    });
    let cleared = |s: &mut ImagesState, reference: &str| {
        let p = s.pull.as_mut().unwrap();
        p.reference = reference.into();
        p.results.clear();
        p.tags.clear();
        p.is_searching = false;
        p.hub_notice = None;
    };
    store.send(pull_action(PullAction::ReferenceChanged("".into())), |s| {
        cleared(s, "")
    });
    store.send(pull_action(PullAction::ReferenceChanged("p".into())), |s| {
        cleared(s, "p")
    });
    store.send(
        pull_action(PullAction::ReferenceChanged("two words".into())),
        |s| cleared(s, "two words"),
    );
    store.finish();
}

#[test]
fn images_s157_pull_reference_changed_searches_the_hub_after_300_ms_and_reads_the_tags() {
    let (mut store, clients, _) = pull_rig("");
    store.send(
        pull_action(PullAction::ReferenceChanged("postgres".into())),
        |s| {
            let p = s.pull.as_mut().unwrap();
            p.reference = "postgres".into();
            p.is_searching = true;
        },
    );
    let found = block_on(clients.images.search("postgres", SEARCH_LIMIT)).unwrap();
    assert!(found.iter().any(|h| h.name == "postgres"));
    let tags: Vec<String> = block_on(clients.images.tags("postgres"))
        .unwrap()
        .into_iter()
        .map(|t| t.name)
        .collect();
    assert_eq!(tags, ["latest", "1.27", "1.27-alpine", "1.26"]);
    // Waits for the typing to stop: nothing before 300 ms.
    store.advance(Duration::from_millis(299));
    store.advance(Duration::from_millis(1));
    let shown = found.clone();
    store.receive(
        pull_action(PullAction::SearchResponse("postgres".into(), found)),
        move |s| {
            let p = s.pull.as_mut().unwrap();
            p.results = shown;
            p.is_searching = false;
        },
    );
    let shown = tags.clone();
    store.receive(
        pull_action(PullAction::TagsResponse("postgres".into(), tags)),
        move |s| s.pull.as_mut().unwrap().tags = shown,
    );
    store.finish();
}

#[test]
fn images_s158_pull_search_response_and_tags_response_for_an_old_query_are_ignored() {
    let (mut store, _, _) = pull_rig_in("busy-20", "redis", |p| p.is_searching = true);
    store.send(
        pull_action(PullAction::SearchResponse(
            "postgres".into(),
            vec![hub("postgres")],
        )),
        |_| {},
    );
    store.send(
        pull_action(PullAction::TagsResponse(
            "postgres".into(),
            vec!["17".into()],
        )),
        |_| {},
    );
    // The current query is taken.
    store.send(
        pull_action(PullAction::SearchResponse(
            "redis".into(),
            vec![hub("redis")],
        )),
        |s| {
            let p = s.pull.as_mut().unwrap();
            p.results = vec![hub("redis")];
            p.is_searching = false;
        },
    );
    store.send(
        pull_action(PullAction::TagsResponse("redis".into(), vec!["8".into()])),
        |s| s.pull.as_mut().unwrap().tags = vec!["8".into()],
    );
    store.finish();
}

#[test]
fn images_s159_pull_search_failed_says_the_hub_cannot_be_reached_and_names_a_rate_limit() {
    let (mut store, clients, _) = pull_rig_in("error", "", |_| {});
    store.send(
        pull_action(PullAction::ReferenceChanged("postgres".into())),
        |s| {
            let p = s.pull.as_mut().unwrap();
            p.reference = "postgres".into();
            p.is_searching = true;
        },
    );
    let error = block_on(clients.images.search("postgres", SEARCH_LIMIT)).unwrap_err();
    store.advance(Duration::from_millis(300));
    store.receive(
        pull_action(PullAction::SearchFailed("postgres".into(), error)),
        |s| {
            let p = s.pull.as_mut().unwrap();
            p.is_searching = false;
            p.hub_notice = Some(
                "Offline: Docker Hub cannot be reached. Type a full image name to pull.".into(),
            );
        },
    );
    store.finish();
}

#[test]
fn images_s160_pull_search_failed_with_a_rate_limit_and_for_an_old_query() {
    let (mut store, _, _) = pull_rig_in("busy-20", "postgres", |p| {
        p.results = vec![hub("postgres")];
        p.tags = vec!["latest".into()];
        p.is_searching = true;
    });
    let limited = failing(
        "toomanyrequests: Docker Hub is limiting requests",
        ErrorCode::CommandFailed,
    );
    // An answer for what was typed before is ignored.
    store.send(
        pull_action(PullAction::SearchFailed("redis".into(), limited.clone())),
        |_| {},
    );
    store.send(
        pull_action(PullAction::SearchFailed("postgres".into(), limited)),
        |s| {
            let p = s.pull.as_mut().unwrap();
            p.results.clear();
            p.tags.clear();
            p.is_searching = false;
            p.hub_notice =
                Some("Docker Hub is limiting requests. Type a full image name to pull.".into());
        },
    );
    store.finish();
}

#[test]
fn images_s161_pull_result_tapped_takes_the_name_and_reads_its_tags() {
    let (mut store, clients, _) = pull_rig_in("busy-20", "ngi", |p| {
        p.results = vec![hub("nginx"), hub("bitnami/nginx")];
        p.is_searching = true;
    });
    store.send(pull_action(PullAction::ResultTapped(hub("nginx"))), |s| {
        let p = s.pull.as_mut().unwrap();
        p.reference = "nginx".into();
        p.results.clear();
        p.is_searching = false;
    });
    let tags: Vec<String> = block_on(clients.images.tags("nginx"))
        .unwrap()
        .into_iter()
        .map(|t| t.name)
        .collect();
    let shown = tags.clone();
    store.receive(
        pull_action(PullAction::TagsResponse("nginx".into(), tags)),
        move |s| s.pull.as_mut().unwrap().tags = shown,
    );
    store.finish();
}

#[test]
fn images_s162_pull_tag_picked_replaces_the_tag_of_the_reference() {
    let (mut store, _, _) = pull_rig_in("busy-20", "nginx", |p| p.tags = vec!["1.27".into()]);
    store.send(pull_action(PullAction::TagPicked("1.27".into())), |s| {
        s.pull.as_mut().unwrap().reference = "nginx:1.27".into()
    });
    store.send(pull_action(PullAction::TagPicked("1.26".into())), |s| {
        s.pull.as_mut().unwrap().reference = "nginx:1.26".into()
    });
    store.finish();
    // A registry port is not a tag.
    let (mut store, _, _) = pull_rig("localhost:5000/app");
    store.send(pull_action(PullAction::TagPicked("1.0".into())), |s| {
        s.pull.as_mut().unwrap().reference = "localhost:5000/app:1.0".into()
    });
    store.finish();
}

#[test]
fn images_s163_pull_tapped_with_a_bad_reference_or_a_pull_that_is_over_does_nothing() {
    let (mut store, _, _) = pull_rig("Bad Name");
    store.send(pull_action(PullAction::PullTapped), |_| {});
    store.send(pull_action(PullAction::RetryTapped), |_| {});
    store.finish();
    let (mut store, _, _) = pull_rig_in("busy-20", "redis:8", |p| {
        p.phase = PullPhase::Done("redis:8".into())
    });
    store.send(pull_action(PullAction::PullTapped), |_| {});
    store.send(pull_action(PullAction::RetryTapped), |_| {});
    store.finish();
}

#[test]
fn images_s164_pull_tapped_streams_every_layer_to_done_and_the_list_reloads() {
    let (mut store, clients, _) = pull_rig("redis:8");
    // What the registry says, in order, from a world of its own.
    let script: Vec<PullProgress> = {
        let rx = block_on(world("busy-20").images.pull(&target(), "redis:8")).unwrap();
        let mut items = vec![];
        while let Ok(item) = block_on(rx.recv()) {
            items.push(item.unwrap());
        }
        items
    };
    assert_eq!(script.len(), 21);
    store.send(pull_action(PullAction::PullTapped), |s| {
        let p = s.pull.as_mut().unwrap();
        p.phase = PullPhase::Pulling;
        p.overall = "Contacting the registry".into();
    });
    let mut layers: Vec<Layer> = vec![];
    let mut overall = "Contacting the registry".to_string();
    for item in script {
        match &item.layer {
            Some(id) => match layers.iter_mut().find(|l| &l.id == id) {
                Some(l) => {
                    l.status = item.status.clone();
                    l.current = item.current_bytes.or(l.current);
                    l.total = item.total_bytes.or(l.total);
                }
                None => layers.push(Layer {
                    id: id.clone(),
                    status: item.status.clone(),
                    current: item.current_bytes,
                    total: item.total_bytes,
                }),
            },
            None => overall = item.status.clone(),
        }
        let (now_layers, now_overall) = (layers.clone(), overall.clone());
        store.receive(pull_action(PullAction::Progress(item)), move |s| {
            let p = s.pull.as_mut().unwrap();
            p.layers = now_layers;
            p.overall = now_overall;
        });
    }
    assert_eq!(layers.len(), 3);
    assert!(layers
        .iter()
        .all(|l| l.status == "Pull complete" && l.is_done()));
    assert_eq!(overall, "Status: Downloaded newer image for redis:8");
    store.receive(pull_action(PullAction::Finished(None)), |s| {
        let p = s.pull.as_mut().unwrap();
        p.phase = PullPhase::Done("redis:8".into());
        p.pulled = Some("redis:8".into());
    });
    store.receive(
        pull_action(PullAction::Delegate(PullDelegate::Pulled("redis:8".into()))),
        |_| {},
    );
    let images = images_of(&clients);
    assert!(images.iter().any(|i| i.tags == ["redis:8"]));
    let shown = images.clone();
    store.receive(Action::Loaded(Ok(images), now()), move |s| s.images = shown);
    // The user closes the finished sheet.
    store.send(pull_action(PullAction::CloseTapped), |_| {});
    store.receive(
        pull_action(PullAction::Delegate(PullDelegate::Close)),
        |s| s.pull.dismiss(),
    );
    store.finish();
}

#[test]
fn images_s165_pull_of_a_missing_image_fails_with_the_plain_sentence_and_keeps_the_reference() {
    let (mut store, clients, _) = pull_rig("acme/does-not-exist");
    store.send(pull_action(PullAction::PullTapped), |s| {
        let p = s.pull.as_mut().unwrap();
        p.phase = PullPhase::Pulling;
        p.overall = "Contacting the registry".into();
    });
    let error = match block_on(clients.images.pull(&target(), "acme/does-not-exist")) {
        Ok(rx) => block_on(rx.recv()).unwrap().unwrap_err(),
        Err(e) => e,
    };
    assert_eq!(
        error.message,
        "pull access denied for acme/does-not-exist, repository does not exist"
    );
    let details = error.message.clone();
    store.receive(pull_action(PullAction::Finished(Some(error))), move |s| {
        s.pull.as_mut().unwrap().phase = PullPhase::Failed(PullFailure {
            title: "Can't find acme/does-not-exist".into(),
            hint: "Check the name, or sign in with docker login for a private image.".into(),
            details,
        });
    });
    // Retry from the failed sheet starts again from a clean form of layers and fails the same way.
    store.send(pull_action(PullAction::RetryTapped), |s| {
        let p = s.pull.as_mut().unwrap();
        p.phase = PullPhase::Pulling;
        p.overall = "Contacting the registry".into();
    });
    let error = match block_on(clients.images.pull(&target(), "acme/does-not-exist")) {
        Ok(rx) => block_on(rx.recv()).unwrap().unwrap_err(),
        Err(e) => e,
    };
    let details = error.message.clone();
    store.receive(pull_action(PullAction::Finished(Some(error))), move |s| {
        s.pull.as_mut().unwrap().phase = PullPhase::Failed(PullFailure {
            title: "Can't find acme/does-not-exist".into(),
            hint: "Check the name, or sign in with docker login for a private image.".into(),
            details,
        });
    });
    assert_eq!(
        store.state().pull.as_ref().unwrap().reference,
        "acme/does-not-exist"
    );
    store.finish();
}

#[test]
fn images_s166_pull_that_cannot_reach_the_registry_says_so() {
    let (mut store, _, _) = pull_rig_in("busy-20", "redis:8", pulling);
    let error = failing(
        "dial tcp: lookup registry-1.docker.io: no such host",
        ErrorCode::CommandFailed,
    );
    let details = error.message.clone();
    store.send(pull_action(PullAction::Finished(Some(error))), move |s| {
        s.pull.as_mut().unwrap().phase = PullPhase::Failed(PullFailure {
            title: "Can't reach the registry for redis".into(),
            hint: "Check your internet connection and try again.".into(),
            details,
        });
    });
    store.finish();
}

#[test]
fn images_s167_pull_progress_outside_a_pull_is_ignored() {
    let (mut store, _, _) = pull_rig("redis:8");
    store.send(
        pull_action(PullAction::Progress(PullProgress::status("late"))),
        |_| {},
    );
    store.finish();
}

#[test]
fn images_s168_pull_progress_adds_a_layer_updates_it_and_keeps_the_bytes_it_had() {
    let (mut store, _, _) = pull_rig_in("busy-20", "redis:8", pulling);
    let layer = |status: &str, current, total| PullProgress {
        layer: Some("a1".into()),
        status: status.into(),
        current_bytes: current,
        total_bytes: total,
    };
    store.send(
        pull_action(PullAction::Progress(layer("Pulling fs layer", None, None))),
        |s| {
            s.pull.as_mut().unwrap().layers = vec![Layer {
                id: "a1".into(),
                status: "Pulling fs layer".into(),
                current: None,
                total: None,
            }]
        },
    );
    store.send(
        pull_action(PullAction::Progress(layer(
            "Downloading",
            Some(4_000_000),
            Some(8_000_000),
        ))),
        |s| {
            let l = &mut s.pull.as_mut().unwrap().layers[0];
            l.status = "Downloading".into();
            l.current = Some(4_000_000);
            l.total = Some(8_000_000);
        },
    );
    // A message without bytes changes the words only.
    store.send(
        pull_action(PullAction::Progress(layer(
            "Verifying Checksum",
            None,
            None,
        ))),
        |s| s.pull.as_mut().unwrap().layers[0].status = "Verifying Checksum".into(),
    );
    store.send(
        pull_action(PullAction::Progress(PullProgress {
            layer: Some("b2".into()),
            status: "Waiting".into(),
            current_bytes: None,
            total_bytes: None,
        })),
        |s| {
            s.pull.as_mut().unwrap().layers.push(Layer {
                id: "b2".into(),
                status: "Waiting".into(),
                current: None,
                total: None,
            })
        },
    );
    // A message with no layer is the overall line.
    store.send(
        pull_action(PullAction::Progress(PullProgress::status(
            "Digest: sha256:abc",
        ))),
        |s| s.pull.as_mut().unwrap().overall = "Digest: sha256:abc".into(),
    );
    store.finish();
}

#[test]
fn images_s169_pull_finished_without_a_tag_means_latest_and_the_page_reloads() {
    let (mut store, clients, _) = pull_rig_in("busy-20", "redis", pulling);
    store.send(pull_action(PullAction::Finished(None)), |s| {
        let p = s.pull.as_mut().unwrap();
        p.phase = PullPhase::Done("redis:latest".into());
        p.pulled = Some("redis:latest".into());
    });
    store.receive(
        pull_action(PullAction::Delegate(PullDelegate::Pulled(
            "redis:latest".into(),
        ))),
        |_| {},
    );
    let images = images_of(&clients);
    let shown = images.clone();
    store.receive(Action::Loaded(Ok(images), now()), move |s| s.images = shown);
    store.finish();
}

#[test]
fn images_s170_pull_finished_outside_a_pull_or_cancelled_changes_nothing() {
    let (mut store, _, _) = pull_rig("redis:8");
    store.send(pull_action(PullAction::Finished(None)), |_| {});
    store.send(
        pull_action(PullAction::Finished(Some(failing(
            "late",
            ErrorCode::CommandFailed,
        )))),
        |_| {},
    );
    store.finish();
    let (mut store, _, _) = pull_rig_in("busy-20", "redis:8", pulling);
    store.send(
        pull_action(PullAction::Finished(Some(DeskError::cancelled(
            "Pull of redis:8 was cancelled",
        )))),
        |_| {},
    );
    store.finish();
}

#[test]
fn images_s171_pull_cancel_tapped_returns_to_the_form_and_a_cancel_outside_a_pull_does_nothing() {
    let (mut store, _, _) = pull_rig_in("busy-20", "redis:8", |p| {
        pulling(p);
        p.layers = vec![Layer {
            id: "a1".into(),
            status: "Downloading".into(),
            current: Some(1),
            total: Some(2),
        }];
    });
    store.send(pull_action(PullAction::CancelTapped), |s| {
        let p = s.pull.as_mut().unwrap();
        p.phase = PullPhase::Form;
        p.layers.clear();
        p.overall.clear();
    });
    store.send(pull_action(PullAction::CancelTapped), |_| {});
    store.finish();
}

#[test]
fn images_s172_pull_close_tapped_closes_an_idle_sheet_and_not_one_that_pulls() {
    let (mut store, _, _) = pull_rig_in("busy-20", "redis:8", pulling);
    store.send(pull_action(PullAction::CloseTapped), |_| {});
    store.finish();
    let (mut store, _, _) = pull_rig("redis:8");
    store.send(pull_action(PullAction::CloseTapped), |_| {});
    store.receive(
        pull_action(PullAction::Delegate(PullDelegate::Close)),
        |s| s.pull.dismiss(),
    );
    store.finish();
}

#[test]
fn images_s173_pull_delegate_pulled_reloads_the_list_quietly() {
    let (mut store, clients, _) = pull_rig_in("busy-20", "redis:8", |p| {
        p.phase = PullPhase::Done("redis:8".into())
    });
    let rx = block_on(clients.images.pull(&target(), "redis:8")).unwrap();
    while block_on(rx.recv()).is_ok() {}
    let images = images_of(&clients);
    store.send(
        pull_action(PullAction::Delegate(PullDelegate::Pulled("redis:8".into()))),
        |_| {},
    );
    let shown = images.clone();
    store.receive(Action::Loaded(Ok(images), now()), move |s| s.images = shown);
    store.finish();
}

#[test]
fn images_s174_pull_delegate_close_dismisses_the_sheet() {
    let (mut store, _, _) = pull_rig("redis:8");
    store.send(
        pull_action(PullAction::Delegate(PullDelegate::Close)),
        |s| s.pull.dismiss(),
    );
    store.finish();
}

// ---------------------------------------------------------------------------------------------------------------------------------
// The Import sheet
// ---------------------------------------------------------------------------------------------------------------------------------

fn import_state(file: &str, phase: ImportPhase) -> ImportState {
    ImportState {
        target: target(),
        file: file.into(),
        phase,
    }
}

/// What the fake daemon says while it loads `file`, from a world of its own.
fn load_script(file: &str) -> (Vec<UploadProgress>, Option<DeskError>) {
    let rx = block_on(
        world("busy-20")
            .images
            .load(&target(), std::path::Path::new(file)),
    )
    .unwrap();
    let mut items = vec![];
    let mut error = None;
    while let Ok(item) = block_on(rx.recv()) {
        match item {
            Ok(p) => items.push(p),
            Err(e) => error = Some(e),
        }
    }
    (items, error)
}

#[test]
fn images_s175_import_tapped_opens_the_path_field_only_when_the_list_is_read() {
    let (mut store, _, _) = rig("busy-20");
    store.send(Action::ImportTapped, |_| {});
    store.finish();
    let (mut store, _, _) = rig_with("busy-20", |s, c| {
        load_into(s, c);
        s.target = Shared::new(None);
    });
    store.send(Action::ImportTapped, |_| {});
    store.finish();
    let (mut store, _, _) = rig_with("busy-20", |s, c| {
        load_into(s, c);
        s.importing
            .present(import_state("/tmp/a.tar", ImportPhase::Choosing));
    });
    store.send(Action::ImportTapped, |_| {});
    store.finish();
    let (mut store, _, _) = rig_loaded("busy-20");
    store.send(Action::ImportTapped, |s| {
        s.import_path = Some(String::new())
    });
    store.finish();
}

#[test]
fn images_s176_import_path_changed_types_into_the_field_and_cancelled_closes_it() {
    let (mut store, _, _) = rig_loaded("busy-20");
    // No field open: the text goes nowhere.
    store.send(Action::ImportPathChanged("/tmp/a.tar".into()), |_| {});
    store.send(Action::ImportTapped, |s| {
        s.import_path = Some(String::new())
    });
    store.send(Action::ImportPathChanged("/tmp/a.tar".into()), |s| {
        s.import_path = Some("/tmp/a.tar".into())
    });
    store.send(Action::ImportCancelled, |s| s.import_path = None);
    store.finish();
}

#[test]
fn images_s177_import_file_chosen_without_a_file_closes_the_path_field() {
    let (mut store, _, _) = rig_with("busy-20", |s, c| {
        load_into(s, c);
        s.import_path = Some("/tmp".into());
    });
    store.send(Action::ImportFileChosen(None), |s| s.import_path = None);
    store.finish();
}

#[test]
fn images_s178_import_loads_an_archive_to_done_and_the_list_reloads() {
    let file = "/nonexistent-fx5/busybox.tar";
    let (mut store, clients, _) = rig_with("busy-20", |s, c| {
        load_into(s, c);
        s.import_path = Some(file.into());
    });
    let (script, error) = load_script(file);
    assert!(error.is_none());
    assert_eq!(script.len(), 6);
    store.send(Action::ImportFileChosen(Some(file.into())), move |s| {
        s.import_path = None;
        s.importing
            .present(import_state(file, ImportPhase::Choosing));
    });
    store.receive(import_action(ImportAction::Start), |s| {
        s.importing.as_mut().unwrap().phase = ImportPhase::Sending { sent: 0, total: 0 }
    });
    for item in script {
        let phase = match &item.made {
            Some(made) => ImportPhase::Done(made.clone()),
            None => ImportPhase::Sending {
                sent: item.sent_bytes,
                total: item.total_bytes,
            },
        };
        store.receive(import_action(ImportAction::Progress(item)), move |s| {
            s.importing.as_mut().unwrap().phase = phase
        });
    }
    assert_eq!(
        store.state().importing.as_ref().unwrap().phase,
        ImportPhase::Done(vec!["busybox:latest".into()])
    );
    // The stream ended: the sheet says it loaded and the page reads the list again.
    store.receive(import_action(ImportAction::Finished(None)), |_| {});
    store.receive(
        import_action(ImportAction::Delegate(ImportDelegate::Loaded)),
        |_| {},
    );
    let images = images_of(&clients);
    assert!(images.iter().any(|i| i.tags == ["busybox:latest"]));
    let shown = images.clone();
    store.receive(Action::Loaded(Ok(images), now()), move |s| s.images = shown);
    // Close from the done sheet.
    store.send(import_action(ImportAction::CloseTapped), |_| {});
    store.receive(
        import_action(ImportAction::Delegate(ImportDelegate::Close)),
        |s| s.importing.dismiss(),
    );
    store.finish();
}

#[test]
fn images_s179_import_of_a_file_that_is_not_an_archive_says_why() {
    let file = "/nonexistent-fx5/notes.txt";
    let (mut store, _, _) = rig_loaded("busy-20");
    let (script, error) = load_script(file);
    let error = error.expect("a text file is not an archive");
    assert_eq!(
        error.message,
        "Docker could not load this file: unexpected EOF"
    );
    assert_eq!(script.len(), 5);
    store.send(Action::ImportTapped, |s| {
        s.import_path = Some(String::new())
    });
    store.send(Action::ImportFileChosen(Some(file.into())), move |s| {
        s.import_path = None;
        s.importing
            .present(import_state(file, ImportPhase::Choosing));
    });
    store.receive(import_action(ImportAction::Start), |s| {
        s.importing.as_mut().unwrap().phase = ImportPhase::Sending { sent: 0, total: 0 }
    });
    for item in script {
        let phase = ImportPhase::Sending {
            sent: item.sent_bytes,
            total: item.total_bytes,
        };
        store.receive(import_action(ImportAction::Progress(item)), move |s| {
            s.importing.as_mut().unwrap().phase = phase
        });
    }
    store.receive(import_action(ImportAction::Finished(Some(error))), |s| {
        s.importing.as_mut().unwrap().phase =
            ImportPhase::Failed("Docker could not load this file: unexpected EOF".into())
    });
    store.finish();
}

#[test]
fn images_s180_import_choose_another_closes_the_sheet_and_opens_the_path_field_again() {
    let (mut store, _, _) = rig_with("busy-20", |s, c| {
        load_into(s, c);
        s.importing.present(import_state(
            "/tmp/a.txt",
            ImportPhase::Failed("Docker could not load this file: unexpected EOF".into()),
        ));
    });
    store.send(import_action(ImportAction::ChooseAnotherTapped), |_| {});
    store.receive(
        import_action(ImportAction::Delegate(ImportDelegate::ChooseAnother)),
        |s| s.importing.dismiss(),
    );
    store.receive(Action::ImportTapped, |s| {
        s.import_path = Some(String::new())
    });
    store.finish();
}

#[test]
fn images_s181_import_dismiss_closes_the_sheet() {
    let (mut store, _, _) = rig_with("busy-20", |s, c| {
        load_into(s, c);
        s.importing.present(import_state(
            "/tmp/a.tar",
            ImportPhase::Sending { sent: 1, total: 4 },
        ));
    });
    store.send(Action::Importing(PresentationAction::Dismiss), |s| {
        s.importing.dismiss()
    });
    store.finish();
}

#[test]
fn images_s182_import_delegate_loaded_reloads_and_a_progress_message_in_a_failed_sheet_is_kept_out()
{
    let (mut store, clients, _) = rig_with("busy-20", |s, c| {
        load_into(s, c);
        s.importing.present(import_state(
            "/tmp/a.tar",
            ImportPhase::Failed("Docker could not load this file: unexpected EOF".into()),
        ));
    });
    // A late progress message does not bring a failed sheet back to sending.
    store.send(
        import_action(ImportAction::Progress(UploadProgress {
            sent_bytes: 1,
            total_bytes: 2,
            made: None,
        })),
        |_| {},
    );
    store.send(
        import_action(ImportAction::Delegate(ImportDelegate::Loaded)),
        |_| {},
    );
    let images = images_of(&clients);
    let shown = images.clone();
    store.receive(Action::Loaded(Ok(images), now()), move |s| s.images = shown);
    store.finish();
}

#[test]
fn images_s183_import_finished_without_a_made_list_still_says_done() {
    let (mut store, clients, _) = rig_with("busy-20", |s, c| {
        load_into(s, c);
        s.importing.present(import_state(
            "/tmp/a.tar",
            ImportPhase::Sending { sent: 5, total: 5 },
        ));
    });
    store.send(import_action(ImportAction::Finished(None)), |s| {
        s.importing.as_mut().unwrap().phase = ImportPhase::Done(vec![])
    });
    store.receive(
        import_action(ImportAction::Delegate(ImportDelegate::Loaded)),
        |_| {},
    );
    let images = images_of(&clients);
    let shown = images.clone();
    store.receive(Action::Loaded(Ok(images), now()), move |s| s.images = shown);
    store.finish();
}
