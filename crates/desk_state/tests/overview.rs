//! The Overview page and the machine picker of part 2 (docs/test-cases-connections-ia.md CASE-IA-29 to CASE-IA-37; spec
//! docs/spec-connections-ia.md ia-S41 to ia-S67), on the fake worlds, with `TcaStore` over the page's and the shell's own reducers.

use desk_model::*;
use desk_state::deps::{ConstantDate, NavigationRequest};
use desk_state::overview::{self, CountKind, OverviewAction as A, OverviewKind, OverviewState};
use desk_state::shell::{
    self, ConnId, DockerTarget, PickerAction, PickerDelegate, ShellAction, ShellDelegate,
    ShellPage, ShellState, TargetsLoad,
};
use desk_state::{Deps, Exhaustivity, Navigator, PresentationAction, TcaStore};
use futures_lite::future::block_on;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

fn world(name: &str) -> desk_fakes::World {
    desk_fakes::World::load(name)
        .unwrap()
        .with_delay(Duration::ZERO)
}

fn deps(world: &desk_fakes::World, navigator: &Navigator) -> Deps {
    Deps::test()
        .with_clients(world.clients())
        .with_test_clock()
        .with_date(Arc::new(ConstantDate(
            SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000),
        )))
        .with_navigator(navigator.clone())
}

/// Overview of `target` on `world`, every read answered.
fn overview(world: &desk_fakes::World, target: &str) -> (TcaStore<OverviewState, A>, Navigator) {
    let navigator = Navigator::new();
    let mut store = TcaStore::with_reducer(
        OverviewState::new(Some(TargetId::new(target)), None),
        overview::reducer(),
        deps(world, &navigator),
    );
    store.exhaustivity(Exhaustivity::Off);
    store.send(A::OnAppear, |_| {});
    store.finish_reads();
    (store, navigator)
}

trait FinishReads {
    fn finish_reads(&mut self);
}

impl FinishReads for TcaStore<OverviewState, A> {
    fn finish_reads(&mut self) {
        for _ in 0..20 {
            self.skip_received();
            if self.in_flight().iter().all(|l| *l == "overview: toast") {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        self.skip_received();
    }
}

fn target_of(world: &desk_fakes::World, name: &str) -> TargetId {
    block_on(world.clients().connections.list())
        .unwrap()
        .into_iter()
        .find(|t| t.connection.name == name)
        .unwrap_or_else(|| panic!("{name}"))
        .connection
        .id()
}

/// CASE-IA-29 (ia-S45 to S49): Colima's Overview says the machine, its size and Docker, the counts and the running containers; the
/// docker command line names the context.
#[test]
fn case_ia_29_colima_overview_summarises_the_machine() {
    let w = world("orbstack-colima-linux");
    let (store, _) = overview(&w, "colima/default");
    let s = store.state();
    assert_eq!(s.kind(), Some(OverviewKind::Colima));
    assert_eq!(s.headline(), "Machine default is running");
    let facts = s.facts().join(" · ");
    assert!(
        facts.starts_with("4 CPU · 8 GB memory · 100 GB disk · Docker "),
        "{facts}"
    );
    assert!(facts.ends_with("Kubernetes off"), "{facts}");
    let counts: Vec<(CountKind, String)> =
        s.counts().into_iter().map(|c| (c.kind, c.value)).collect();
    assert_eq!(
        counts,
        [
            (CountKind::Containers, "14 of 20".to_string()),
            (CountKind::Images, "12".to_string()),
            (CountKind::Volumes, "6".to_string()),
        ]
    );
    let running = s.running();
    assert_eq!(running.len(), overview::RUNNING_SHOWN);
    let mut names: Vec<String> = running.iter().map(|r| r.name.to_lowercase()).collect();
    let sorted = {
        let mut n = names.clone();
        n.sort();
        n
    };
    assert_eq!(names, sorted, "by name");
    names.dedup();
    assert_eq!(
        s.docker_line(),
        Some(("docker commands use default.".to_string(), false))
    );
}

/// CASE-IA-30 (ia-S46, S47, S48): Stop and Start go through the machines client and tell the shell; a count and a running container
/// open their page (the container selected).
#[test]
fn case_ia_30_start_stop_and_the_jumps() {
    let w = world("orbstack-colima-linux");
    let (mut store, nav) = overview(&w, "colima/default");
    let first = store.state().running()[0].clone();
    store.send(A::StopTapped, |s| {
        s.busy = Some(overview::MachineBusy::Stopping)
    });
    assert_eq!(store.state().headline(), "Machine default is stopping…");
    store.receive(A::MachineDone(Ok(())), |s| s.busy = None);
    store.finish_reads();
    assert_eq!(store.state().headline(), "Machine default is stopped");
    assert!(
        store.state().counts().is_empty(),
        "no counts while it is off"
    );
    assert!(nav.opened().contains(&NavigationRequest::refresh_targets()));
    store.send(A::StartTapped, |_| {});
    store.receive(A::MachineDone(Ok(())), |_| {});
    store.finish_reads();
    assert_eq!(store.state().headline(), "Machine default is running");
    store.send(A::ContainerTapped(first.id.clone()), |_| {});
    store.send(A::CountTapped(CountKind::Images), |_| {});
    store.finish_reads();
    let opened = nav.opened();
    assert!(opened
        .contains(&NavigationRequest::page(desk_state::Page::Containers).with_selection(first.id)));
    assert!(opened.contains(&NavigationRequest::page(desk_state::Page::Images)));
}

/// CASE-IA-31 (ia-S51, S53): a local engine says its name, socket and Docker; a cluster its context, version and pod counts.
#[test]
fn case_ia_31_local_engine_and_cluster_overviews() {
    let w = world("orbstack-colima-linux");
    let orb = target_of(&w, "orbstack");
    let (store, _) = overview(&w, orb.as_str());
    let s = store.state();
    assert_eq!(s.kind(), Some(OverviewKind::Local));
    assert_eq!(s.headline(), "OrbStack is running");
    let facts = s.facts().join(" · ");
    assert!(
        facts.starts_with("~/.orbstack/run/docker.sock · Docker 27.5"),
        "{facts}"
    );
    assert_eq!(
        s.docker_line(),
        None,
        "no docker CLI line for a local engine"
    );
    assert_eq!(s.counts()[0].kind, CountKind::Containers);

    let w = world("remote-linux");
    let eks = target_of(&w, "eks-staging");
    let (store, _) = overview(&w, eks.as_str());
    let s = store.state();
    assert_eq!(s.kind(), Some(OverviewKind::Cluster));
    assert!(!s.needs_sign_in());
    let facts = s.facts().join(" · ");
    assert!(facts.contains("context eks-staging"), "{facts}");
    let kinds: Vec<CountKind> = s.counts().into_iter().map(|c| c.kind).collect();
    assert_eq!(kinds, [CountKind::Namespaces, CountKind::Pods]);
}

/// CASE-IA-32 (ia-S55 to S57): the migration card shows on Colima when Docker Desktop has data; Review and copy asks the shell for the
/// sheet; closing it is kept in the settings and it does not come back.
#[test]
fn case_ia_32_the_migration_card() {
    let w = world("migrate");
    let (mut store, nav) = overview(&w, "colima/default");
    let s = store.state();
    assert!(s.shows_migrate());
    let found = s.migrate.clone().unwrap();
    assert_eq!(
        found.title(),
        "Copy your containers, images and volumes from Docker Desktop to Colima"
    );
    // Three of Docker Desktop's four images are on default already: only what is left counts (ia-S55).
    assert_eq!((found.images, found.volumes, found.containers), (1, 2, 3));
    assert!(
        found
            .line()
            .starts_with("1 image, 2 volumes and 3 containers ("),
        "{}",
        found.line()
    );
    assert!(found.line().ends_with("Docker Desktop keeps everything."));
    store.send(A::MigrateOpenTapped, |_| {});
    store.finish_reads();
    assert!(nav.opened().iter().any(|r| r.open_migrate));
    store.send(A::MigrateDismissTapped, |s| {
        s.migrate_dismissed = Some(true)
    });
    store.finish_reads();
    assert!(!store.state().shows_migrate());
    let settings = block_on(w.clients().settings.load()).unwrap();
    assert!(settings.migrate_card_dismissed);
    // A new Overview (a restart) reads the setting: no card.
    let (store, _) = overview(&w, "colima/default");
    assert!(!store.state().shows_migrate());
    // No Docker Desktop: no card.
    let (store, _) = overview(&world("busy-20-linux"), "colima/default");
    assert!(!store.state().shows_migrate());
}

/// CASE-IA-33b (ia-S61 to S63): a cluster that needs its sign-in shows only the card; Sign in waits, then the cluster's data shows and
/// the shell is told to read the list again.
#[test]
fn case_ia_35_a_cluster_that_needs_sign_in_shows_only_the_card() {
    let w = world("remote-linux");
    let gke = target_of(&w, "gke-prod");
    let (mut store, nav) = overview(&w, gke.as_str());
    assert!(store.state().needs_sign_in());
    assert!(store.state().counts().is_empty());
    assert!(store.state().pods.is_none());
    assert!(store.state().headline().ends_with("Sign in needed"));
    store.send(
        A::SignIn(PresentationAction::Presented(
            desk_state::sign_in::SignInAction::StartTapped,
        )),
        |_| {},
    );
    assert!(store.state().sign_in.as_ref().unwrap().waiting());
    store.finish_reads();
    assert!(!store.state().needs_sign_in());
    assert!(
        store.state().pods.is_some(),
        "the cluster shows once signed in"
    );
    assert!(nav.opened().contains(&NavigationRequest::refresh_targets()));
}

/// CASE-IA-36 (ia-S43, S49): "Use for docker commands" on Overview switches the context only; picking a machine in the picker changes
/// the window's machine only, never the context.
#[test]
fn case_ia_36_the_docker_context_and_the_scope_are_apart() {
    let w = world("orbstack-colima-linux");
    let (mut store, _) = overview(&w, "colima/default");
    store.send(
        A::DockerRead(Some(DockerTarget::Colima("work".into()))),
        |_| {},
    );
    assert_eq!(
        store.state().docker_line(),
        Some(("docker commands use work.".to_string(), true))
    );
    store.send(A::UseForDockerTapped, |_| {});
    store.receive(A::DockerSwitched(Ok("default".into())), |_| {});
    assert_eq!(store.state().target, Some(TargetId::colima("default")));
    let current = block_on(w.clients().system.docker_contexts())
        .unwrap()
        .into_iter()
        .find(|c| c.is_current)
        .unwrap();
    assert_eq!(current.name, "colima");

    // The picker: choose work; the context stays colima (default), the window's connection stays.
    let s = ShellState {
        load: TargetsLoad::Loaded,
        targets: block_on(w.clients().connections.list()).unwrap(),
        ..Default::default()
    };
    s.target.set(s.window_choice());
    let nav = Navigator::new();
    let mut shell_store = TcaStore::with_reducer(s, shell::reducer(), deps(&w, &nav));
    shell_store.exhaustivity(Exhaustivity::Off);
    shell_store.send(ShellAction::PickerTapped, |_| {});
    shell_store.send(
        ShellAction::Picker(PresentationAction::Presented(PickerAction::Picked(
            TargetId::colima("work"),
        ))),
        |_| {},
    );
    shell_store.receive(
        ShellAction::Picker(PresentationAction::Presented(PickerAction::Delegate(
            PickerDelegate::Picked(TargetId::colima("work")),
        ))),
        |_| {},
    );
    shell_store.skip_received();
    assert_eq!(
        shell_store.state().target_id(),
        Some(TargetId::colima("work"))
    );
    assert_eq!(shell_store.state().current_conn(), ConnId::Computer);
    let current = block_on(w.clients().system.docker_contexts())
        .unwrap()
        .into_iter()
        .find(|c| c.is_current)
        .unwrap();
    assert_eq!(current.name, "colima", "the picker never moves docker");
}

/// CASE-IA-37 (ia-S45, ia-S56, ia-S65): Overview is in every window's sidebar and fits every kind; the Migrate ask opens the sheet; leaving
/// the first run for another connection moves this window to Overview.
#[test]
fn case_ia_37_overview_fits_every_window_and_the_first_run_moves_on() {
    let w = world("orbstack-colima-linux");
    let targets = block_on(w.clients().connections.list()).unwrap();
    let orb = target_of(&w, "orbstack");
    for conn in [ConnId::Computer, ConnId::Target(orb.clone())] {
        let s = ShellState {
            load: TargetsLoad::Loaded,
            targets: targets.clone(),
            ..Default::default()
        }
        .locked_to(conn);
        assert!(s.page_fits(ShellPage::Overview));
    }
    assert_eq!(ShellPage::from_id("overview"), Some(ShellPage::Overview));
    let s = ShellState {
        load: TargetsLoad::Loaded,
        targets,
        page: ShellPage::FirstRun,
        ..Default::default()
    };
    s.target.set(s.window_choice());
    let nav = Navigator::new();
    let mut store = TcaStore::with_reducer(s, shell::reducer(), deps(&w, &nav));
    store.exhaustivity(Exhaustivity::Off);
    store.send(
        ShellAction::Navigate(
            NavigationRequest::page(desk_state::Page::Containers).with_target(orb.clone()),
        ),
        |s| s.page = ShellPage::Overview,
    );
    store.receive(
        ShellAction::Delegate(ShellDelegate::OpenConnection {
            conn: ConnId::Target(orb),
            page: Some(ShellPage::Containers),
        }),
        |_| {},
    );
    store.send(
        ShellAction::Navigate(NavigationRequest::open_migrate()),
        |_| {},
    );
    store.receive(ShellAction::Delegate(ShellDelegate::OpenMigrate), |_| {});
    assert_eq!(store.state().current_conn(), ConnId::Computer);
}

/// CASE-IA-43 (ia-S59, ia-S60): a copy bigger than the machine's free room is said and Copy is off, turning a kind off can make it fit;
/// after a copy the machine's names are read back, and what is missing is named.
#[test]
fn case_ia_43_the_disk_check_and_the_check_after_the_copy() {
    use desk_state::migrate::{MigrateState, MigrationRun, Phase};
    let w = world("migrate-low-disk-linux");
    let clients = w.clients();
    let (inventory, names) = block_on(async {
        let socket = match clients.migration.find().await {
            DockerDesktopStatus::Running { socket } => socket,
            other => panic!("{other:?}"),
        };
        (
            clients.migration.inventory(&socket).await.unwrap(),
            clients.migration.target_names("default").await.unwrap(),
        )
    });
    assert_eq!(names.free_bytes, Some(200 << 20));
    let mut state = MigrateState {
        phase: Phase::Ready,
        socket: Some("s".into()),
        inventory: Some(inventory),
        machines: vec!["default".into()],
        machine: Some("default".into()),
        target_names: names.clone(),
        ..MigrateState::default()
    };
    let short = state.disk_short().expect("the copy does not fit");
    assert!(
        short.starts_with("Not enough room on default: the copy needs "),
        "{short}"
    );
    assert!(short.contains("209.7 MB free"), "{short}");
    assert!(!state.can_copy());
    assert!(state.request().is_none());
    // Volumes alone (57 MB) fit.
    state.kinds = [MigrationKind::Volumes].into_iter().collect();
    assert!(state.disk_short().is_none());
    assert!(state.can_copy());
    // Unknown room: nothing is said.
    state.kinds = MigrationKind::ALL.into_iter().collect();
    state.target_names.free_bytes = None;
    assert!(state.disk_short().is_none());

    // The check: every item copied, one volume not found on the machine.
    let request = state.request().unwrap();
    let mut run = MigrationRun::new(&request);
    while !run.is_finished() {
        run.item_finished(Ok(()));
    }
    let mut after = names;
    for item in &run.items {
        match &item.source {
            MigrationSource::Image(i) => after.image_tags.extend(i.tags.iter().cloned()),
            MigrationSource::Volume(v) if v.name != "uploads" => {
                after.volumes.insert(v.name.clone());
            }
            MigrationSource::Container(c) => {
                after.containers.insert(c.name.clone());
            }
            _ => {}
        }
    }
    let (found, missing) = run.check(&after);
    assert_eq!(missing, vec!["uploads".to_string()]);
    assert_eq!(found, run.items.len() - 1);
    assert_eq!(
        desk_state::migrate::words::checked("default", found, run.items.len(), &missing),
        format!(
            "Checked: {found} of {} items are on default. Not found: uploads.",
            run.items.len()
        )
    );
}

/// Runs a copy of `kinds` from the world's Docker Desktop into default in a jobs store of its own, to its end.
fn copy_into_default(w: &desk_fakes::World, kinds: &[MigrationKind]) -> desk_state::JobsState {
    copy_into_default_jobs(w, kinds).1
}

/// The same, with the jobs store.
fn copy_into_default_jobs(
    w: &desk_fakes::World,
    kinds: &[MigrationKind],
) -> (desk_state::Jobs, desk_state::JobsState) {
    use desk_state::migrate::{MigrateState, Phase};
    use desk_state::{JobKind, Jobs, JobsAction};
    let clients = w.clients();
    let socket = match block_on(clients.migration.find()) {
        DockerDesktopStatus::Running { socket } => socket,
        other => panic!("{other:?}"),
    };
    let state = MigrateState {
        phase: Phase::Ready,
        inventory: Some(block_on(clients.migration.inventory(&socket)).unwrap()),
        socket: Some(socket),
        machine: Some("default".into()),
        machines: vec!["default".into()],
        target_names: block_on(clients.migration.target_names("default")).unwrap(),
        kinds: kinds.iter().copied().collect(),
        ..MigrateState::default()
    };
    let (jobs, exec) = Jobs::manual(Deps::test().with_clients(clients).with_test_clock());
    jobs.send(JobsAction::Start {
        kind: JobKind::Migrate {
            request: Box::new(state.request().unwrap()),
        },
        target: TargetId::colima("default"),
        host_name: "default".into(),
    });
    for _ in 0..600 {
        exec.run_until_stalled();
        if jobs.state().running_total() == 0 {
            let state = jobs.state();
            return (jobs, state);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the copy did not end");
}

/// CASE-IA-44 (ia-S55, ia-S60): the card counts what the machine lacks; a copy that ends makes Overview read again: the counts grow, and
/// the card shows only what is left, or hides, and stays hidden on the next read.
#[test]
fn case_ia_44_after_a_copy_the_counts_refresh_and_the_card_shows_what_is_left() {
    // The images only: the card keeps the volumes and the containers.
    let w = world("migrate-linux");
    let (mut store, _) = overview(&w, "colima/default");
    let found = store.state().migrate.clone().unwrap();
    assert_eq!((found.images, found.volumes, found.containers), (3, 2, 3));
    let images_before = store.state().images.unwrap();
    let jobs = copy_into_default(&w, &[MigrationKind::Images]);
    store.send(A::JobsChanged(jobs.clone()), |_| {});
    store.finish_reads();
    let s = store.state();
    assert_eq!(
        s.images,
        Some(images_before + 3),
        "the counts were read again"
    );
    let found = s.migrate.clone().unwrap();
    assert_eq!((found.images, found.volumes, found.containers), (0, 2, 3));
    assert!(
        found.line().starts_with("2 volumes and 3 containers ("),
        "{}",
        found.line()
    );
    // The same jobs again: nothing new ended, nothing is read.
    store.send(A::JobsChanged(jobs), |_| {});
    assert!(
        !store.in_flight().contains(&"overview: read"),
        "{:?}",
        store.in_flight()
    );

    // Everything: the card hides, and a later read (Refresh, a new Overview) does not bring it back.
    let w = world("migrate-linux");
    let (mut store, _) = overview(&w, "colima/default");
    assert!(store.state().shows_migrate());
    let volumes_before = store.state().volumes.unwrap();
    let jobs = copy_into_default(&w, &MigrationKind::ALL);
    store.send(A::JobsChanged(jobs), |_| {});
    store.finish_reads();
    let s = store.state();
    assert_eq!(s.volumes, Some(volumes_before + 2));
    assert_eq!(s.migrate, None);
    assert!(!s.shows_migrate());
    store.send(A::RefreshTapped, |_| {});
    store.finish_reads();
    assert!(!store.state().shows_migrate());
    let (store, _) = overview(&w, "colima/default");
    assert!(!store.state().shows_migrate());

    // A copy that ended before the page came is not news: the page does not read twice when it first hears from the jobs.
    let w = world("migrate-linux");
    let (jobs, ended) = copy_into_default_jobs(&w, &[MigrationKind::Images]);
    let navigator = Navigator::new();
    let mut store = TcaStore::with_reducer(
        OverviewState::new(Some(TargetId::colima("default")), None).with_jobs(jobs),
        overview::reducer(),
        deps(&w, &navigator),
    );
    store.exhaustivity(Exhaustivity::Off);
    store.send(A::OnAppear, |_| {});
    store.finish_reads();
    assert!(store.state().jobs_seen.contains(&ended.jobs[0].id));
    store.send(A::JobsChanged(ended), |_| {});
    assert!(!store.in_flight().contains(&"overview: read"));
}

/// The fake world's Migrate client, but its names carry no room and the room is its own read (as the live client does it).
struct RoomApart {
    inner: Arc<dyn desk_model::clients::Migration>,
    free: Option<i64>,
}

#[async_trait::async_trait]
impl desk_model::clients::Migration for RoomApart {
    async fn find(&self) -> DockerDesktopStatus {
        self.inner.find().await
    }
    async fn inventory(&self, socket: &str) -> DeskResult<MigrationInventory> {
        self.inner.inventory(socket).await
    }
    async fn target_names(&self, machine: &str) -> DeskResult<MigrationTargetNames> {
        let mut names = self.inner.target_names(machine).await?;
        names.free_bytes = None;
        Ok(names)
    }
    async fn free_bytes(&self, _machine: &str) -> Option<i64> {
        self.free
    }
}

/// CASE-IA-45 (ia-S59): the sheet asks the client for the machine's room when the names lack it (the live client), so the disk check
/// works in the live app; an unknown room says nothing and Copy stays on.
#[test]
fn case_ia_45_the_sheet_asks_for_the_room_when_the_names_lack_it() {
    use desk_state::migrate::{reduce, MigrateAction, MigrateState, Phase};
    for (free, short) in [(Some(10_i64 << 20), true), (None, false)] {
        let w = world("migrate-linux");
        let mut clients = w.clients();
        clients.migration = Arc::new(RoomApart {
            inner: clients.migration.clone(),
            free,
        });
        let mut store = TcaStore::new(
            MigrateState::default(),
            reduce,
            Deps::test().with_clients(clients),
        );
        store.exhaustivity(Exhaustivity::Off);
        store.send(MigrateAction::OnAppear, |_| {});
        for _ in 0..50 {
            store.skip_received();
            if store.state().phase == Phase::Ready {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let s = store.state();
        assert_eq!(s.phase, Phase::Ready);
        assert_eq!(s.target_names.free_bytes, free);
        assert_eq!(s.disk_short().is_some(), short, "{free:?}");
        assert_eq!(s.can_copy(), !short);
    }
}

/// The Migrate sheet over `w`, starting on `prefer`, read to its end.
fn sheet_of(
    w: &desk_fakes::World,
    prefer: Option<&str>,
) -> TcaStore<desk_state::migrate::MigrateState, desk_state::migrate::MigrateAction> {
    use desk_state::migrate::{reduce, MigrateAction, MigrateState};
    let mut store = TcaStore::new(
        MigrateState::preferring(prefer.map(str::to_string)),
        reduce,
        Deps::test().with_clients(w.clients()),
    );
    store.exhaustivity(Exhaustivity::Off);
    store.send(MigrateAction::OnAppear, |_| {});
    settle_sheet(&mut store);
    store
}

fn settle_sheet(
    store: &mut TcaStore<desk_state::migrate::MigrateState, desk_state::migrate::MigrateAction>,
) {
    use desk_state::migrate::Phase;
    for _ in 0..100 {
        store.skip_received();
        if !matches!(store.state().phase, Phase::Finding | Phase::Reading) {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// CASE-IA-46 (ia-S68): OrbStack is a source of the card and the sheet: its name in the words, the copy from it, how to go back; with
/// Docker Desktop too, the card counts Docker Desktop first and the sheet offers the choice.
#[test]
fn case_ia_46_orbstack_is_a_source_of_the_card_and_the_sheet() {
    use desk_state::migrate::{words, MigrateAction, MigrationRun, Phase};
    // OrbStack alone.
    let w = world("migrate-orbstack-linux");
    let (mut store, nav) = overview(&w, "colima/default");
    let found = store.state().migrate.clone().expect("the card shows");
    assert_eq!(
        found.title(),
        "Copy your containers, images and volumes from OrbStack to Colima"
    );
    // One of OrbStack's two images is on default already: not counted.
    assert_eq!((found.images, found.volumes, found.containers), (1, 1, 1));
    assert!(
        found.line().ends_with("OrbStack keeps everything."),
        "{}",
        found.line()
    );
    store.send(A::MigrateOpenTapped, |_| {});
    store.finish_reads();
    let asked = nav.opened().into_iter().find(|r| r.open_migrate).unwrap();
    assert_eq!(asked.migrate_source.as_deref(), Some("OrbStack"));
    let sheet = sheet_of(&w, asked.migrate_source.as_deref());
    let s = sheet.state();
    assert_eq!(s.phase, Phase::Ready);
    assert_eq!(s.source_name(), "OrbStack");
    assert!(s.source_choices().is_empty(), "one source: no choice");
    assert_eq!(words::title(s.source_name()), "Migrate from OrbStack");
    let request = s.request().unwrap();
    assert_eq!(
        (request.source.as_str(), request.context.as_str()),
        ("OrbStack", "orbstack")
    );
    assert_eq!((request.items.len(), request.skipped.len()), (3, 1));
    let run = MigrationRun::new(&request);
    assert_eq!(
        words::go_back(&run.source, &run.context),
        "To go back, run docker context use orbstack. OrbStack still has everything."
    );
    // The copy from OrbStack's socket lands on default; then the card hides.
    let jobs = copy_from(&w, request);
    assert_eq!(jobs.jobs[0].title(), "Migrate from OrbStack");
    store.send(A::JobsChanged(jobs), |_| {});
    store.finish_reads();
    assert!(!store.state().shows_migrate());

    // Docker Desktop and OrbStack: the card counts Docker Desktop's; the sheet offers both, Docker Desktop first, and switches.
    let w = world("migrate-both-linux");
    let (store, nav) = overview(&w, "colima/default");
    assert_eq!(
        store.state().migrate.as_ref().unwrap().source,
        "Docker Desktop"
    );
    let mut store = store;
    store.send(A::MigrateOpenTapped, |_| {});
    store.finish_reads();
    assert!(nav
        .opened()
        .iter()
        .any(|r| r.open_migrate && r.migrate_source.is_none()));
    let mut sheet = sheet_of(&w, None);
    assert_eq!(
        sheet.state().source_choices(),
        ["Docker Desktop", "OrbStack"]
    );
    assert_eq!(sheet.state().source_name(), "Docker Desktop");
    assert_eq!(sheet.state().inventory.as_ref().unwrap().images.len(), 3);
    sheet.send(MigrateAction::SourceSelected("OrbStack".into()), |_| {});
    settle_sheet(&mut sheet);
    let s = sheet.state();
    assert_eq!(s.phase, Phase::Ready);
    assert_eq!(s.source_name(), "OrbStack");
    assert_eq!(s.inventory.as_ref().unwrap().images.len(), 2);
    assert_eq!(s.request().unwrap().context, "orbstack");
}

/// Runs a copy of `request` in a jobs store of its own, to its end.
fn copy_from(
    w: &desk_fakes::World,
    request: desk_state::migrate::MigrationRequest,
) -> desk_state::JobsState {
    use desk_state::{JobKind, Jobs, JobsAction};
    let (jobs, exec) = Jobs::manual(Deps::test().with_clients(w.clients()).with_test_clock());
    jobs.send(JobsAction::Start {
        kind: JobKind::Migrate {
            request: Box::new(request),
        },
        target: TargetId::colima("default"),
        host_name: "default".into(),
    });
    for _ in 0..600 {
        exec.run_until_stalled();
        if jobs.state().running_total() == 0 {
            return jobs.state();
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the copy did not end");
}

/// CASE-IA-49 (ia-S47): a running Colima machine with Kubernetes on counts its pods after the Docker counts, and the count opens Pods;
/// a machine with Kubernetes off has no pods count.
#[test]
fn case_ia_49_a_colima_machine_with_kubernetes_counts_its_pods() {
    let w = world("k8s-on-linux");
    let (mut store, nav) = overview(&w, "colima/default");
    let counts = store.state().counts();
    let kinds: Vec<CountKind> = counts.iter().map(|c| c.kind).collect();
    assert_eq!(
        kinds,
        [
            CountKind::Containers,
            CountKind::Images,
            CountKind::Volumes,
            CountKind::Pods
        ]
    );
    let pods = counts.last().unwrap();
    assert_eq!(
        (pods.value.as_str(), pods.label.as_str()),
        ("7 of 10", "pods running")
    );
    store.send(A::CountTapped(CountKind::Pods), |_| {});
    store.finish_reads();
    assert!(nav
        .opened()
        .iter()
        .any(|r| r.page == desk_state::app::Page::Kubernetes));
    // The machine stops: its pods are dropped with it.
    let mut stopped = store.state().machine.clone().unwrap();
    stopped.status = MachineStatus::Stopped;
    store.send(A::MachineLoaded(Some(stopped)), |s| s.pods = None);
    // Kubernetes off: the Docker counts only.
    let (store, _) = overview(&world("busy-20-linux"), "colima/default");
    assert!(!store
        .state()
        .counts()
        .iter()
        .any(|c| c.kind == CountKind::Pods));
}

/// CASE-IA-50 (ia-S59): ten images on one 1 GB base, 4 GB free: the sizes add up to 11 GB, but the shared base counts once, so the
/// sheet warns and Copy stays on; below the least room Copy is off.
#[test]
fn case_ia_50_the_sheet_warns_when_shared_layers_may_fit() {
    use desk_state::migrate::{MigrateState, Phase};
    let inventory = MigrationInventory {
        images: (0..10)
            .map(|n| MigrationImage {
                id: format!("sha256:{n}"),
                tags: vec![format!("app{n}:1")],
                size: 1100 << 20,
                shared: 1000 << 20,
            })
            .collect(),
        ..Default::default()
    };
    let mut state = MigrateState {
        phase: Phase::Ready,
        socket: Some("s".into()),
        inventory: Some(inventory),
        machines: vec!["default".into()],
        machine: Some("default".into()),
        target_names: MigrationTargetNames {
            free_bytes: Some(4096 << 20),
            ..Default::default()
        },
        ..MigrateState::default()
    };
    assert_eq!(state.disk_short(), None);
    let tight = state.disk_tight().expect("a warning");
    assert!(tight.starts_with("The copy may need up to "), "{tight}");
    assert!(tight.ends_with("Images that share layers take less room."));
    assert!(state.can_copy());
    // Less than the least room: Copy is off.
    state.target_names.free_bytes = Some(1024 << 20);
    assert!(state.disk_short().is_some());
    assert_eq!(state.disk_tight(), None);
    assert!(!state.can_copy());
    // Room for everything: nothing is said.
    state.target_names.free_bytes = Some(20_000 << 20);
    assert_eq!((state.disk_short(), state.disk_tight()), (None, None));
}

/// CASE-IA-51 (ia-S45, ia-S58): the first run's end lands this window on Overview; with an engine of another connection chosen, that
/// connection's window opens on Overview.
#[test]
fn case_ia_51_the_first_run_ends_on_overview() {
    let w = world("orbstack-colima-linux");
    let targets = block_on(w.clients().connections.list()).unwrap();
    let orb = target_of(&w, "orbstack");
    let first_run = || {
        let s = ShellState {
            load: TargetsLoad::Loaded,
            targets: targets.clone(),
            page: ShellPage::FirstRun,
            ..Default::default()
        };
        s.target.set(s.window_choice());
        s
    };
    let nav = Navigator::new();
    let mut store = TcaStore::with_reducer(first_run(), shell::reducer(), deps(&w, &nav));
    store.exhaustivity(Exhaustivity::Off);
    store.send(ShellAction::Navigate(NavigationRequest::overview()), |s| {
        s.page = ShellPage::Overview
    });
    let mut store = TcaStore::with_reducer(first_run(), shell::reducer(), deps(&w, &nav));
    store.exhaustivity(Exhaustivity::Off);
    store.send(
        ShellAction::Navigate(NavigationRequest::overview().with_target(orb.clone())),
        |s| s.page = ShellPage::Overview,
    );
    store.receive(
        ShellAction::Delegate(ShellDelegate::OpenConnection {
            conn: ConnId::Target(orb),
            page: Some(ShellPage::Overview),
        }),
        |_| {},
    );
}

/// CASE-CTRLIST-102 (containers-list-S64, r07 H3): Docker in a running machine that refuses: the headline says so, the counts and the
/// running list go, the socket path is only the quiet line, and an answer brings the counts back.
#[test]
fn case_ctrlist_102_overview_says_docker_in_the_machine_is_not_answering() {
    let w = world("busy-20");
    let (mut store, _) = overview(&w, "colima/default");
    assert_eq!(store.state().headline(), "Machine default is running");
    assert!(!store.state().counts().is_empty());
    let refused = DeskError::new(
        ErrorCode::DockerUnreachable,
        "Cannot reach Docker at /tmp/dk-x/colima/default/docker.sock: connection refused",
    );
    store.send(A::ContainersLoaded(Err(refused.clone())), |_| {});
    let s = store.state();
    assert_eq!(s.headline(), "Docker in default is not answering");
    assert!(s.counts().is_empty(), "{:?}", s.counts());
    assert!(s.containers.is_none() && s.images.is_none() && s.volumes.is_none());
    assert_eq!(s.error.as_deref(), Some(refused.message.as_str()));
    // Docker answers again: the counts come back.
    store.send(A::ContainersLoaded(Ok(vec![])), |_| {});
    assert_eq!(store.state().headline(), "Machine default is running");
    assert!(store.state().engine_down.is_none());
}

/// CASE-CTRLIST-103 (containers-list-S65, r07 H4): until Colima's list answers, the head says "Reading default…", not a bare name;
/// a stopped machine's Docker error is left unsaid (the head says it is stopped).
#[test]
fn case_ctrlist_103_overview_says_reading_until_colima_answers() {
    let navigator = Navigator::new();
    let w = world("busy-20");
    let mut store = TcaStore::with_reducer(
        OverviewState::new(Some(TargetId::new("colima/default")), None),
        overview::reducer(),
        deps(&w, &navigator),
    );
    store.exhaustivity(Exhaustivity::Off);
    assert_eq!(store.state().headline(), "Reading default…");
    store.send(
        A::ContainersLoaded(Err(DeskError::machine_not_running("default"))),
        |_| {},
    );
    assert!(store.state().error.is_none());
    store.send(A::MachineLoaded(None), |_| {});
    assert_eq!(store.state().headline(), "Machine default");
}

/// CASE-CTRLIST-103 (containers-list-S65, r07 H4): Docker answering before `colima list` shows the counts and a running machine at once.
#[test]
fn case_ctrlist_103_the_counts_show_before_colima_answers() {
    let navigator = Navigator::new();
    let w = world("busy-20");
    let mut store = TcaStore::with_reducer(
        OverviewState::new(Some(TargetId::new("colima/default")), None),
        overview::reducer(),
        deps(&w, &navigator),
    );
    store.exhaustivity(Exhaustivity::Off);
    store.send(A::ContainersLoaded(Ok(vec![])), |_| {});
    assert_eq!(store.state().headline(), "Machine default is running");
    assert_eq!(store.state().counts()[0].value, "0 of 0");
}

/// Docker of the world, whose events stream the test holds and whose answers the test can turn off (Docker went away).
struct Breakable {
    inner: Arc<dyn Containers>,
    down: Arc<std::sync::atomic::AtomicBool>,
    events: async_channel::Receiver<DeskResult<ContainerEvent>>,
}

impl Breakable {
    fn refused(&self) -> DeskResult<()> {
        if self.down.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(DeskError::new(
                ErrorCode::DockerUnreachable,
                "Cannot reach Docker at /tmp/dk-x/colima/default/docker.sock: connection refused",
            ));
        }
        Ok(())
    }
}

#[async_trait::async_trait]
impl Containers for Breakable {
    async fn list(&self, t: &TargetId) -> DeskResult<Vec<Container>> {
        self.refused()?;
        self.inner.list(t).await
    }
    async fn inspect(&self, t: &TargetId, id: &str) -> DeskResult<ContainerDetails> {
        self.inner.inspect(t, id).await
    }
    async fn act(&self, t: &TargetId, id: &str, a: ContainerAction) -> DeskResult<()> {
        self.inner.act(t, id, a).await
    }
    async fn kill_signal(&self, t: &TargetId, id: &str, s: &str) -> DeskResult<()> {
        self.inner.kill_signal(t, id, s).await
    }
    async fn project_action(
        &self,
        t: &TargetId,
        p: &str,
        a: ContainerAction,
    ) -> DeskResult<Vec<ProjectMemberResult>> {
        self.inner.project_action(t, p, a).await
    }
    async fn remove_project(
        &self,
        t: &TargetId,
        p: &str,
        f: bool,
    ) -> DeskResult<Vec<ProjectMemberResult>> {
        self.inner.remove_project(t, p, f).await
    }
    async fn remove(&self, t: &TargetId, id: &str, f: bool) -> DeskResult<()> {
        self.inner.remove(t, id, f).await
    }
    async fn events(&self, _t: &TargetId) -> DeskResult<EventStream<ContainerEvent>> {
        self.refused()?;
        Ok(self.events.clone())
    }
    async fn create(
        &self,
        t: &TargetId,
        s: ContainerCreateSpec,
    ) -> DeskResult<EventStream<ContainerCreateStep>> {
        self.inner.create(t, s).await
    }
    async fn exposed_ports(&self, t: &TargetId, image: &str) -> DeskResult<Vec<PortMapping>> {
        self.inner.exposed_ports(t, image).await
    }
}

/// Settles the reads and the timers of the page (the events' quiet time is on the test clock).
fn settle(store: &mut TcaStore<OverviewState, A>) {
    for _ in 0..4 {
        store.finish_reads();
        store.advance(overview::EVENTS_QUIET);
    }
    store.finish_reads();
}

/// CASE-CTRLIST-105 (containers-list-S66, rc1 self-test F): Overview on show follows Docker's events. A broken stream reads Docker
/// again and a refused Docker turns the head into "Docker in default is not answering" with no counts and no running list; Restart
/// brings the counts back; a container event reads the counts again.
#[test]
fn case_ctrlist_105_overview_learns_docker_stopped_answering_from_its_events() {
    let w = world("busy-20");
    let mut clients = w.clients();
    let down = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (tx, rx) = async_channel::unbounded();
    clients.containers = Arc::new(Breakable {
        inner: clients.containers.clone(),
        down: down.clone(),
        events: rx,
    });
    let navigator = Navigator::new();
    let mut store = TcaStore::with_reducer(
        OverviewState::new(Some(TargetId::new("colima/default")), None),
        overview::reducer(),
        deps(&w, &navigator).with_clients(clients),
    );
    store.exhaustivity(Exhaustivity::Off);
    store.send(A::OnAppear, |_| {});
    settle(&mut store);
    assert_eq!(store.state().headline(), "Machine default is running");
    assert!(
        store.state().following,
        "the page follows Docker's events once Docker answers"
    );
    let before = store.state().counts();
    assert!(!before.is_empty() && !store.state().running().is_empty());

    // An event while Docker answers: the counts are read again (a container stopped in the world).
    let first = store.state().running()[0].id.clone();
    block_on(w.clients().containers.act(
        &TargetId::new("colima/default"),
        &first,
        ContainerAction::Stop,
    ))
    .unwrap();
    tx.send_blocking(Ok(ContainerEvent {
        kind: "container".into(),
        action: "stop".into(),
        id: first.clone(),
        time: Timestamp::from(SystemTime::now()),
    }))
    .unwrap();
    settle(&mut store);
    assert_ne!(
        store.state().counts()[0].value,
        before[0].value,
        "a container event reads the counts again"
    );

    // Docker goes away: its stream breaks, the page reads again and says so.
    down.store(true, std::sync::atomic::Ordering::SeqCst);
    tx.send_blocking(Err(DeskError::new(
        ErrorCode::DockerUnreachable,
        "the stream broke",
    )))
    .unwrap();
    settle(&mut store);
    let s = store.state();
    assert_eq!(s.headline(), "Docker in default is not answering");
    assert!(s.counts().is_empty(), "{:?}", s.counts());
    assert!(s.running().is_empty() && !s.shows_migrate());
    assert!(!s.following);

    // Restart: Docker answers again, everything comes back and the page follows the events again.
    down.store(false, std::sync::atomic::Ordering::SeqCst);
    store.send(A::RestartTapped, |_| {});
    settle(&mut store);
    let s = store.state();
    assert_eq!(s.headline(), "Machine default is running");
    // (a restart of the fake machine leaves its containers stopped: the list is there, and empty of running ones)
    assert!(
        s.engine_down.is_none() && !s.counts().is_empty() && s.containers.is_some(),
        "{:?}",
        s.counts()
    );
    assert!(s.following);
}

/// CASE-KRM-30 (kube-remote-S31, rc1 self-test E): a cluster whose connection test answered but whose lists fail is not said to answer:
/// the headline says it cannot be read and no counts show; an answer brings "answers" and the counts back.
#[test]
fn case_krm_30_a_cluster_whose_lists_fail_is_not_said_to_answer() {
    let w = world("remote-linux");
    let eks = target_of(&w, "eks-staging");
    let (mut store, _) = overview(&w, eks.as_str());
    assert_eq!(store.state().headline(), "eks-staging answers");
    let missing = DeskError::new(
        ErrorCode::TargetNotFound,
        "The kubeconfig has no context named eks-staging",
    );
    store.send(A::KubeLoaded(Err(missing)), |_| {});
    let s = store.state();
    assert_eq!(s.headline(), "eks-staging cannot be read");
    assert!(s.kube_failed && s.counts().is_empty(), "{:?}", s.counts());
    assert!(s
        .error
        .as_deref()
        .unwrap_or_default()
        .contains("no context named eks-staging"));
    store.send(A::KubeLoaded(Ok((3, vec![]))), |_| {});
    let s = store.state();
    assert_eq!(s.headline(), "eks-staging answers");
    assert_eq!(s.counts().len(), 2);
}
