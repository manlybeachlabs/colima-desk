//! Every action of the Volumes page, of its New Volume sheet and of its Files child, sent or received by an exhaustive `TcaStore` test
//! that says what changes (`docs/test-cases-review-fixes-networks-volumes.md`). The Swift side is `Tests/FeatureVolumesTests`.
//!
//! The world is a fake (`busy-20`, `all-stopped`, `error`). A `Spy` wraps its volumes client to see which helper containers were closed
//! and to hand an import a stream the test feeds by hand; what a test does not set in `Deps` panics when touched.

use async_channel::{Receiver, Sender};
use async_trait::async_trait;
use desk_model::{
    DeskClients, DeskError, DeskResult, EventStream, PruneResult, TargetId, UploadProgress, Volume,
    Volumes,
};
use desk_state::app::Page;
use desk_state::deps::Navigator;
use desk_state::images::{fmt, EngineOffTap, FilesAction, FilesState};
use desk_state::testing::ManualExecutor;
use desk_state::volumes::{
    reducer, Action, DetailTab, Dialog, NewVolumeAction, NewVolumeDelegate, NewVolumeState, Stage,
    Status, VolumeSort, VolumesState,
};
use desk_state::{
    ConstantDate, Deps, Exhaustivity, Jobs, PresentationAction, Presents, Shared, TcaStore,
};
use futures_lite::future::block_on;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, UNIX_EPOCH};

const TOAST_FOR: Duration = desk_state::images::TOAST_FOR;
const EVENTS_QUIET: Duration = Duration::from_millis(400);

type Store = TcaStore<VolumesState, Action>;

fn target() -> TargetId {
    TargetId::colima("default")
}

/// The volumes client of a fake world, seen: closed helpers are written down, an import may be fed by the test.
struct Spy {
    inner: Arc<dyn Volumes>,
    closed: Arc<Mutex<Vec<String>>>,
    import: Mutex<Option<Receiver<DeskResult<UploadProgress>>>>,
}

#[async_trait]
impl Volumes for Spy {
    async fn list(&self, target: &TargetId) -> DeskResult<Vec<Volume>> {
        self.inner.list(target).await
    }
    async fn create(&self, target: &TargetId, name: &str) -> DeskResult<Volume> {
        self.inner.create(target, name).await
    }
    async fn remove(&self, target: &TargetId, name: &str, force: bool) -> DeskResult<()> {
        self.inner.remove(target, name, force).await
    }
    async fn prune(&self, target: &TargetId) -> DeskResult<PruneResult> {
        self.inner.prune(target).await
    }
    async fn open_helper(&self, target: &TargetId, volume: &str) -> DeskResult<String> {
        self.inner.open_helper(target, volume).await
    }
    async fn close_helper(&self, target: &TargetId, id: &str) {
        self.closed.lock().unwrap().push(id.to_string());
        self.inner.close_helper(target, id).await
    }
    async fn import_archive(
        &self,
        target: &TargetId,
        name: &str,
        file: &Path,
    ) -> DeskResult<EventStream<UploadProgress>> {
        if let Some(rx) = self.import.lock().unwrap().take() {
            return Ok(rx);
        }
        self.inner.import_archive(target, name, file).await
    }
}

struct Rig {
    store: Store,
    clients: DeskClients,
    nav: Navigator,
    closed: Arc<Mutex<Vec<String>>>,
    /// The feed of the import when the rig was made with one.
    feed: Option<Sender<DeskResult<UploadProgress>>>,
    /// What the page asked of the desktop (a copy to the clipboard).
    host: desk_state::RecordingHost,
    /// The app's jobs the page follows, over a manual executor: `exec.run_until_stalled()` runs the work.
    jobs: Jobs,
    exec: Arc<ManualExecutor>,
}
impl Rig {
    fn closed(&self) -> Vec<String> {
        self.closed.lock().unwrap().clone()
    }
}

fn rig_with(world: &str, state: VolumesState, fed_import: bool) -> Rig {
    let base = desk_fakes::World::load(world)
        .unwrap()
        .with_delay(Duration::ZERO)
        .clients();
    let closed: Arc<Mutex<Vec<String>>> = Arc::default();
    let (feed, rx) = if fed_import {
        let (tx, rx) = async_channel::unbounded();
        (Some(tx), Some(rx))
    } else {
        (None, None)
    };
    let clients = DeskClients {
        volumes: Arc::new(Spy {
            inner: base.volumes.clone(),
            closed: closed.clone(),
            import: Mutex::new(rx),
        }),
        ..base
    };
    let nav = Navigator::new();
    let host = desk_state::RecordingHost::new();
    let deps = Deps::test()
        .with_clients(clients.clone())
        .with_test_clock()
        .with_date(Arc::new(ConstantDate(
            UNIX_EPOCH + Duration::from_secs(1_796_115_600),
        )))
        .with_navigator(nav.clone())
        .with_host(Arc::new(host.clone()));
    let (jobs, exec) = Jobs::manual(deps.clone());
    Rig {
        host,
        jobs: jobs.clone(),
        exec,
        store: TcaStore::with_reducer(state.with_jobs(jobs), reducer(), deps),
        clients,
        nav,
        closed,
        feed,
    }
}
fn rig(world: &str) -> Rig {
    rig_from(world, VolumesState::new(Shared::new(Some(target()))))
}
fn rig_from(world: &str, state: VolumesState) -> Rig {
    rig_with(world, state, false)
}

fn sorted(mut list: Vec<Volume>) -> Vec<Volume> {
    list.sort_by_key(|v| v.name.to_lowercase());
    list
}
fn busy_list() -> Vec<Volume> {
    sorted(
        block_on(
            desk_fakes::World::load("busy-20")
                .unwrap()
                .clients()
                .volumes
                .list(&target()),
        )
        .unwrap(),
    )
}
/// A page that has read `list` already.
fn loaded_state(list: Vec<Volume>) -> VolumesState {
    let mut s = VolumesState::new(Shared::new(Some(target())));
    s.status = Status::Loaded;
    s.volumes = sorted(list);
    s
}
fn sheet_state(list: Vec<Volume>) -> VolumesState {
    let existing = list.iter().map(|v| v.name.clone()).collect();
    let mut s = loaded_state(list);
    s.create = Presents::some(NewVolumeState::new(target(), existing));
    s
}
fn sheet(a: NewVolumeAction) -> Action {
    Action::Create(PresentationAction::Presented(a))
}
fn named(list: &[Volume], name: &str) -> Volume {
    list.iter().find(|v| v.name == name).unwrap().clone()
}
fn names(s: &VolumesState) -> Vec<String> {
    s.visible().into_iter().map(|v| v.name).collect()
}
fn no_machine(mut s: VolumesState) -> VolumesState {
    s.target = Shared::new(None);
    s
}
/// The refresh of a page that has not read yet: Loading, then the list.
fn load(r: &mut Rig) -> Vec<Volume> {
    let raw = block_on(r.clients.volumes.list(&target())).unwrap();
    let list = sorted(raw.clone());
    r.store
        .send(Action::RetryTapped, |s| s.status = Status::Loading);
    r.store.receive(Action::Loaded(Ok(raw)), {
        let list = list.clone();
        move |s| {
            s.status = Status::Loaded;
            s.volumes = list;
        }
    });
    list
}
/// Selects `name`, opens its Files tab and reads `/volume`; returns the helper id and the entries.
fn open_files(r: &mut Rig, name: &str) -> (String, Vec<desk_model::FileEntry>) {
    let id = block_on(r.clients.volumes.open_helper(&target(), name)).unwrap();
    let entries = block_on(r.clients.archive.listing(&target(), &id, "/volume"))
        .unwrap()
        .entries;
    r.store.send(Action::RowTapped(name.into()), |s| {
        s.selection = Some(name.into())
    });
    r.store
        .send(Action::DetailTabSelected(DetailTab::Files), |s| {
            s.detail_tab = DetailTab::Files;
            s.files = Some(FilesState {
                path: "/volume".into(),
                loading: true,
                ..Default::default()
            });
        });
    r.store.receive(
        Action::HelperOpened {
            volume: name.into(),
            id: id.clone(),
        },
        {
            let id = id.clone();
            move |s| s.helper = Some(id)
        },
    );
    r.store.receive(
        Action::Files(FilesAction::ContainerReady(Ok(id.clone()))),
        {
            let id = id.clone();
            move |s| s.files.as_mut().unwrap().container = Some(id)
        },
    );
    r.store.receive(
        Action::Files(FilesAction::Listed(
            "/volume".into(),
            Ok((entries.clone(), false)),
        )),
        {
            let entries = entries.clone();
            move |s| {
                let f = s.files.as_mut().unwrap();
                f.loading = false;
                f.entries = entries;
            }
        },
    );
    (id, entries)
}

// ---- the New Volume sheet: every NewVolumeAction, and the rows it starts in the list -----------------------------------------------
//
// The sheet checks the name; its main button closes it at once and the page hands the work to the app's jobs (`desk_state::jobs`).
// The row stands above the list: "Creating…" or "Importing notes.tar… 2.1 MB of 4.0 MB" (Cancel), then done, or failed with the
// reason and Retry and Edit…. `r.exec` runs the jobs' work; `JobsChanged` is what the page's observer sends when a job ends.

/// The rows the page shows for itself now.
fn rows(r: &Rig) -> Vec<desk_state::Job> {
    r.store.state().job_rows()
}

/// Runs the jobs' work until `done` holds (the fake world's streams are made on a thread of their own).
fn drive(r: &Rig, done: impl Fn(&[desk_state::Job]) -> bool) {
    for _ in 0..400 {
        r.exec.run_until_stalled();
        if done(&rows(r)) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// New Volume: typing a name sets it and the name is checked while typing
#[test]
fn volumes_s100_new_volume_name_changed_sets_the_name_and_checks_it() {
    let mut r = rig_from("busy-20", sheet_state(busy_list()));
    r.store
        .send(sheet(NewVolumeAction::NameChanged("scratch".into())), |s| {
            s.create.as_mut().unwrap().name = "scratch".into();
        });
    let c = r.store.state().create.as_ref().unwrap();
    assert_eq!(
        c.problem().unwrap(),
        "A volume named scratch already exists"
    );
    assert!(!c.can_create());
    r.store
        .send(sheet(NewVolumeAction::NameChanged("a".into())), |s| {
            s.create.as_mut().unwrap().name = "a".into()
        });
    assert_eq!(
        r.store.state().create.as_ref().unwrap().problem().unwrap(),
        "Use at least two characters"
    );
    r.store.send(
        sheet(NewVolumeAction::NameChanged("notes-data".into())),
        |s| s.create.as_mut().unwrap().name = "notes-data".into(),
    );
    assert!(r.store.state().create.as_ref().unwrap().can_create());
    r.store.finish();
}

/// New Volume: Create with a name that has a problem does nothing: no row, the sheet stays with its words
#[test]
fn volumes_s101_new_volume_create_tapped_with_a_bad_name_does_nothing() {
    let mut r = rig_from("busy-20", sheet_state(busy_list()));
    for bad in ["scratch", "x", "-x", "has space"] {
        r.store
            .send(sheet(NewVolumeAction::NameChanged(bad.into())), |s| {
                s.create.as_mut().unwrap().name = bad.into()
            });
        r.store.send(sheet(NewVolumeAction::CreateTapped), |_| {});
    }
    assert!(rows(&r).is_empty() && r.store.state().create.is_presented());
    r.store.finish();
}

/// New Volume: Create closes the sheet at once; the row runs in the list, ends done, and the page reads the list, chooses the new
/// volume and says so
#[test]
fn volumes_s102_new_volume_create_closes_the_sheet_and_the_row_runs_in_the_list() {
    let mut r = rig("busy-20");
    let list = load(&mut r);
    let existing: Vec<String> = list.iter().map(|v| v.name.clone()).collect();
    r.store.send(Action::NewVolumeTapped, |s| {
        s.create
            .present(NewVolumeState::new(target(), existing.clone()))
    });
    r.store.send(
        sheet(NewVolumeAction::NameChanged("notes-data".into())),
        |s| s.create.as_mut().unwrap().name = "notes-data".into(),
    );
    r.store.send(sheet(NewVolumeAction::CreateTapped), |_| {});
    r.store.receive(
        sheet(NewVolumeAction::Delegate(NewVolumeDelegate::Submitted {
            name: "notes-data".into(),
            import: None,
        })),
        |s| s.create = Presents::none(),
    );
    // The sheet is gone and the work has not run: the row says "Creating…".
    let row = rows(&r).remove(0);
    assert!(row.is_running());
    assert_eq!(
        (row.title().as_str(), row.line().as_str()),
        ("notes-data", "Creating…")
    );
    assert!(!row.can_cancel() && !row.can_edit());
    // The work runs: the row is done.
    r.exec.run_until_stalled();
    let row = rows(&r).remove(0);
    assert_eq!(row.line(), "Created notes-data");
    // The page hears it: a toast, the list is read again, the new volume is chosen.
    let id = row.id;
    r.store.send(Action::JobsChanged(r.jobs.state()), move |s| {
        s.jobs_seen.insert(id);
        s.toast = Some("Created notes-data".into());
        s.select_after = Some("notes-data".into());
    });
    let raw = block_on(r.clients.volumes.list(&target())).unwrap();
    let after = sorted(raw.clone());
    r.store.receive(Action::Loaded(Ok(raw)), move |s| {
        s.status = Status::Loaded;
        s.volumes = after;
        s.select_after = None;
        s.selection = Some("notes-data".into());
    });
    let at = r
        .store
        .state()
        .volumes
        .iter()
        .position(|v| v.name == "notes-data")
        .unwrap();
    assert_eq!(r.store.state().volumes[at - 1].name, "metrics_prom-data");
    r.store.advance(TOAST_FOR);
    r.store.receive(Action::ToastCleared, |s| s.toast = None);
    // The row goes by itself a few seconds after it is done.
    r.store.finish();
}

/// New Volume: Create is allowed with an empty name; Docker picks one, and the row says which
#[test]
fn volumes_s103_new_volume_create_with_an_empty_name_lets_docker_pick_one() {
    let mut r = rig_from("busy-20", sheet_state(busy_list()));
    assert!(r.store.state().create.as_ref().unwrap().can_create());
    r.store.send(sheet(NewVolumeAction::CreateTapped), |_| {});
    r.store.receive(
        sheet(NewVolumeAction::Delegate(NewVolumeDelegate::Submitted {
            name: String::new(),
            import: None,
        })),
        |s| s.create = Presents::none(),
    );
    assert_eq!(rows(&r)[0].title(), "New volume");
    r.exec.run_until_stalled();
    let line = rows(&r)[0].line();
    let picked = line.strip_prefix("Created ").unwrap();
    assert_eq!(picked.len(), 64, "{line}");
    r.store.finish();
}

/// A failed create is a failed row with the engine's words, Retry and Edit…; Retry runs it again; Edit… opens the sheet with the name typed
#[test]
fn volumes_s104_new_volume_create_failed_is_a_row_with_retry_and_edit() {
    let mut start = sheet_state(busy_list());
    start.create.as_mut().unwrap().name = "notes-data".into();
    let mut r = rig_from("error", start);
    let error = block_on(r.clients.volumes.create(&target(), "notes-data")).unwrap_err();
    r.store.send(sheet(NewVolumeAction::CreateTapped), |_| {});
    r.store.receive(
        sheet(NewVolumeAction::Delegate(NewVolumeDelegate::Submitted {
            name: "notes-data".into(),
            import: None,
        })),
        |s| s.create = Presents::none(),
    );
    r.exec.run_until_stalled();
    let row = rows(&r).remove(0);
    assert!(row.is_failed() && row.can_edit());
    assert_eq!(row.line(), desk_state::jobs::failure_words(&error));
    // Retry: the row runs again, and fails again on this world.
    r.store.send(Action::RetryJob(row.id), |_| {});
    assert!(rows(&r)[0].is_running());
    r.exec.run_until_stalled();
    assert!(rows(&r)[0].is_failed());
    // Edit…: the sheet again with the name that was typed, and the row is gone.
    let existing: Vec<String> = busy_list().iter().map(|v| v.name.clone()).collect();
    r.store.send(Action::EditJob(row.id), move |s| {
        s.create
            .present(NewVolumeState::new(target(), existing.clone()).with_name("notes-data"))
    });
    assert!(rows(&r).is_empty());
    assert_eq!(r.store.state().create.as_ref().unwrap().name, "notes-data");
    r.store.finish();
}

/// A failed row goes with Dismiss; a cancelled job leaves no failed row
#[test]
fn volumes_s105_dismiss_takes_a_failed_row_away_and_a_cancel_shows_no_failure() {
    let mut r = rig_from("error", loaded_state(busy_list()));
    r.jobs.send(desk_state::JobsAction::Start {
        kind: desk_state::JobKind::NewVolume {
            name: "notes-data".into(),
        },
        target: target(),
        host_name: "default".into(),
    });
    r.exec.run_until_stalled();
    let id = rows(&r)[0].id;
    assert!(rows(&r)[0].is_failed());
    r.store.send(Action::DismissJob(id), |_| {});
    assert!(rows(&r).is_empty());
    // A cancel error is not a failure: the row is simply gone.
    r.jobs.send(desk_state::JobsAction::Start {
        kind: desk_state::JobKind::NewVolume {
            name: "again".into(),
        },
        target: target(),
        host_name: "default".into(),
    });
    let id = rows(&r)[0].id;
    r.jobs.send(desk_state::JobsAction::Failed(
        id,
        DeskError::cancelled("Cancelled"),
    ));
    assert!(rows(&r).is_empty());
    r.store.finish();
}

/// New Volume: Cancel tells the page, which closes the sheet without a toast
#[test]
fn volumes_s106_new_volume_cancel_tapped_closes_the_sheet() {
    let mut r = rig_from("busy-20", sheet_state(busy_list()));
    r.store.send(sheet(NewVolumeAction::CancelTapped), |_| {});
    r.store.receive(
        sheet(NewVolumeAction::Delegate(NewVolumeDelegate::Cancelled)),
        |s| s.create = Presents::none(),
    );
    assert!(r.store.state().toast.is_none() && rows(&r).is_empty());
    r.store.finish();
}

/// New Volume: swiping the sheet away dismisses it
#[test]
fn volumes_s107_create_dismiss_closes_the_sheet() {
    let mut r = rig_from("busy-20", sheet_state(busy_list()));
    r.store
        .send(Action::Create(PresentationAction::Dismiss), |s| {
            s.create = Presents::none()
        });
    r.store.finish();
}

/// New Volume: Import from File asks for a path (only with a good name); a path is typed; no file closes the field
#[test]
fn volumes_s108_new_volume_import_tapped_asks_for_a_file_path() {
    let mut start = sheet_state(busy_list());
    start.create.as_mut().unwrap().name = "scratch".into();
    let mut r = rig_from("busy-20", start);
    // The name is taken: Import does nothing.
    r.store.send(sheet(NewVolumeAction::ImportTapped), |_| {});
    r.store.send(
        sheet(NewVolumeAction::NameChanged("from-tar".into())),
        |s| s.create.as_mut().unwrap().name = "from-tar".into(),
    );
    r.store.send(sheet(NewVolumeAction::ImportTapped), |s| {
        s.create.as_mut().unwrap().choosing_file = true
    });
    r.store.send(
        sheet(NewVolumeAction::FilePathChanged("/tmp/notes.tar".into())),
        |s| s.create.as_mut().unwrap().file_path = "/tmp/notes.tar".into(),
    );
    // No file chosen: the field closes and the path stays typed.
    r.store
        .send(sheet(NewVolumeAction::ImportFileChosen(None)), |s| {
            s.create.as_mut().unwrap().choosing_file = false
        });
    r.store.finish();
}

/// New Volume: choosing a file with a name that has a problem does nothing
#[test]
fn volumes_s109_new_volume_import_file_chosen_with_a_bad_name_does_nothing() {
    let mut start = sheet_state(busy_list());
    {
        let c = start.create.as_mut().unwrap();
        c.name = "scratch".into();
        c.choosing_file = true;
    }
    let mut r = rig_from("busy-20", start);
    r.store.send(
        sheet(NewVolumeAction::ImportFileChosen(Some(
            "/tmp/notes.tar".into(),
        ))),
        |_| {},
    );
    assert!(r.store.state().create.as_ref().unwrap().choosing_file);
    assert!(rows(&r).is_empty());
    r.store.finish();
}

/// New Volume: an import closes the sheet at once; its row shows the progress in the list (Swift S27) and ends done
#[test]
fn volumes_s110_new_volume_import_shows_its_progress_in_the_list() {
    let mut start = sheet_state(busy_list());
    {
        let c = start.create.as_mut().unwrap();
        c.name = "from-tar".into();
        c.choosing_file = true;
    }
    let mut r = rig_with("busy-20", start, true);
    let feed = r.feed.clone().unwrap();
    let file: PathBuf = "/tmp/desk-no-such-dir/notes.tar".into();
    r.store.send(
        sheet(NewVolumeAction::ImportFileChosen(Some(file.clone()))),
        |s| s.create.as_mut().unwrap().choosing_file = false,
    );
    r.store.receive(
        sheet(NewVolumeAction::Delegate(NewVolumeDelegate::Submitted {
            name: "from-tar".into(),
            import: Some(file.clone()),
        })),
        |s| s.create = Presents::none(),
    );
    let row = rows(&r).remove(0);
    assert_eq!(row.line(), "Importing notes.tar…");
    assert!(row.can_cancel());
    let total = 4 << 20;
    for step in 0..=4i64 {
        let p = UploadProgress {
            sent_bytes: total * step / 4,
            total_bytes: total,
            made: None,
        };
        feed.send_blocking(Ok(p)).unwrap();
        r.exec.run_until_stalled();
        assert_eq!(
            rows(&r)[0].line(),
            format!(
                "Importing notes.tar… {} of {}",
                fmt::disk(total * step / 4),
                fmt::disk(total)
            )
        );
    }
    assert_eq!(rows(&r)[0].fraction, Some(1.0));
    // The end of the stream: done, and the page hears it.
    feed.close();
    r.exec.run_until_stalled();
    assert_eq!(rows(&r)[0].line(), "Imported notes.tar into from-tar");
    r.store.finish();
}

/// New Volume: an archive Docker cannot unpack is a failed row with its recovery hint; Edit… and a good file work
#[test]
fn volumes_s112_new_volume_import_failure_is_a_row_with_the_hint() {
    let mut start = sheet_state(busy_list());
    start.create.as_mut().unwrap().name = "from-tar".into();
    let mut r = rig_from("busy-20", start);
    let file: PathBuf = "/tmp/desk-no-such-dir/notes.txt".into();
    r.store.send(
        sheet(NewVolumeAction::ImportFileChosen(Some(file.clone()))),
        |_| {},
    );
    r.store.receive(
        sheet(NewVolumeAction::Delegate(NewVolumeDelegate::Submitted {
            name: "from-tar".into(),
            import: Some(file.clone()),
        })),
        |s| s.create = Presents::none(),
    );
    drive(&r, |rows| rows.iter().any(|j| j.is_failed()));
    let row = rows(&r).remove(0);
    assert!(row.is_failed());
    assert!(row.line().contains("could not unpack"), "{}", row.line());
    assert!(
        row.line().ends_with("Choose a .tar archive"),
        "{}",
        row.line()
    );
    assert!(row.can_edit());
    r.store.finish();
}

/// New Volume: Cancel on a running import row stops it (the stream is dropped) and the row goes
#[test]
fn volumes_s113_cancel_on_a_running_import_row_stops_it() {
    let mut start = sheet_state(busy_list());
    start.create.as_mut().unwrap().name = "from-tar".into();
    let mut r = rig_with("busy-20", start, true);
    let feed = r.feed.clone().unwrap();
    let file: PathBuf = "/tmp/from-tar.tar".into();
    r.store.send(
        sheet(NewVolumeAction::ImportFileChosen(Some(file.clone()))),
        |_| {},
    );
    r.store.receive(
        sheet(NewVolumeAction::Delegate(NewVolumeDelegate::Submitted {
            name: "from-tar".into(),
            import: Some(file),
        })),
        |s| s.create = Presents::none(),
    );
    feed.send_blocking(Ok(UploadProgress {
        sent_bytes: 10,
        total_bytes: 100,
        made: None,
    }))
    .unwrap();
    r.exec.run_until_stalled();
    assert!(
        rows(&r)[0].line().starts_with("Importing from-tar")
            || rows(&r)[0].line().starts_with("Importing")
    );
    let id = rows(&r)[0].id;
    r.store.send(Action::CancelJob(id), |_| {});
    assert!(rows(&r).is_empty());
    r.exec.run_until_stalled();
    assert!(
        feed.is_closed(),
        "the import stream was dropped with the work"
    );
    r.store.finish();
}

/// New Volume: an error in the middle of an import is the failure of its row
#[test]
fn volumes_s114_new_volume_import_stream_error_is_the_failure() {
    let mut start = sheet_state(busy_list());
    start.create.as_mut().unwrap().name = "from-tar".into();
    let mut r = rig_with("busy-20", start, true);
    let feed = r.feed.clone().unwrap();
    let file: PathBuf = "/tmp/from-tar.tar".into();
    r.store.send(
        sheet(NewVolumeAction::ImportFileChosen(Some(file.clone()))),
        |_| {},
    );
    r.store.receive(
        sheet(NewVolumeAction::Delegate(NewVolumeDelegate::Submitted {
            name: "from-tar".into(),
            import: Some(file),
        })),
        |s| s.create = Presents::none(),
    );
    feed.send_blocking(Err(DeskError::invalid_input("The upload broke")))
        .unwrap();
    r.exec.run_until_stalled();
    let row = rows(&r).remove(0);
    assert!(row.is_failed());
    assert_eq!(row.line(), "The upload broke");
    r.store.finish();
}

/// The page ignores a finished job of another machine (no toast, no reload) and keeps that row out of its list
#[test]
fn volumes_s115_the_page_ignores_finished_jobs_of_another_target() {
    let mut r = rig_from("busy-20", loaded_state(busy_list()));
    r.jobs.send(desk_state::JobsAction::Start {
        kind: desk_state::JobKind::NewVolume {
            name: "elsewhere".into(),
        },
        target: TargetId::colima("other"),
        host_name: "other".into(),
    });
    let id = r.jobs.state().jobs[0].id;
    r.jobs.send(desk_state::JobsAction::Succeeded(
        id,
        "Created elsewhere".into(),
    ));
    assert!(
        rows(&r).is_empty(),
        "the other machine's row is not in this list"
    );
    r.store.send(Action::JobsChanged(r.jobs.state()), move |s| {
        s.jobs_seen.insert(id);
    });
    r.store.finish();
}

/// New Volume: opens with the names in use once the list is read; not before, not without a machine
#[test]
fn volumes_s116_new_volume_tapped_opens_the_sheet_once_loaded() {
    let mut r = rig("busy-20");
    r.store.send(Action::NewVolumeTapped, |_| {});
    let list = load(&mut r);
    r.store.send(Action::NewVolumeTapped, {
        let existing: Vec<String> = list.iter().map(|v| v.name.clone()).collect();
        move |s| s.create.present(NewVolumeState::new(target(), existing))
    });
    assert_eq!(r.store.state().create.as_ref().unwrap().existing.len(), 6);
    r.store.finish();
    let mut r = rig_from("busy-20", no_machine(loaded_state(busy_list())));
    r.store.send(Action::NewVolumeTapped, |_| {});
    r.store.finish();
}

// ---- opening, loading, events --------------------------------------------------------------------------------------------------------

/// Page: appearing loads the list in name order and listens to events
#[test]
fn volumes_s117_on_appear_loads_and_listens() {
    let mut r = rig("busy-20");
    let raw = block_on(r.clients.volumes.list(&target())).unwrap();
    let list = sorted(raw.clone());
    r.store
        .send(Action::OnAppear, |s| s.status = Status::Loading);
    r.store.receive(Action::Loaded(Ok(raw)), move |s| {
        s.status = Status::Loaded;
        s.volumes = list;
    });
    assert!(r.store.state().subtitle().starts_with("6 volumes · "));
    r.store.skip_in_flight();
    r.store.finish();
}

/// Page: appearing without a machine loads nothing
#[test]
fn volumes_s118_on_appear_without_a_machine_stays_idle() {
    let mut r = rig_from("busy-20", no_machine(VolumesState::new(Shared::new(None))));
    r.store.send(Action::OnAppear, |_| {});
    assert_eq!(r.store.state().subtitle(), "Loading");
    // Only the watches on the shared target and on the app's jobs run (they live as long as the page).
    assert_eq!(r.store.in_flight(), ["target changed", "follow jobs"]);
    r.store.skip_in_flight();
    r.store.finish();
}

/// Page: a failed read says Unavailable; the retry reads again; a background failure keeps the rows
#[test]
fn volumes_s119_loaded_error_marks_the_page_failed_and_retry_reads_again() {
    let mut r = rig("error");
    let error = block_on(r.clients.volumes.list(&target())).unwrap_err();
    r.store
        .send(Action::RetryTapped, |s| s.status = Status::Loading);
    let e = error.clone();
    r.store
        .receive(Action::Loaded(Err(error.clone())), move |s| {
            s.status = Status::Failed(e)
        });
    assert_eq!(r.store.state().subtitle(), "Unavailable");
    r.store
        .send(Action::RetryTapped, |s| s.status = Status::Loading);
    let e = error.clone();
    r.store.receive(Action::Loaded(Err(error)), move |s| {
        s.status = Status::Failed(e)
    });
    r.store.finish();

    let list = busy_list();
    let mut r = rig_from("busy-20", loaded_state(list.clone()));
    let e = DeskError::invalid_input("Boom");
    let ee = e.clone();
    r.store.send(Action::Loaded(Err(e)), move |s| {
        s.status = Status::Failed(ee)
    });
    assert_eq!(r.store.state().volumes, list);
    r.store.finish();
}

/// Page: Retry on a loaded page reads again without a Loading flash
#[test]
fn volumes_s120_retry_tapped_on_a_loaded_page_does_not_flash_loading() {
    let mut r = rig_from("busy-20", loaded_state(busy_list()));
    let raw = block_on(r.clients.volumes.list(&target())).unwrap();
    r.store.send(Action::RetryTapped, |_| {});
    r.store.receive(Action::Loaded(Ok(raw)), |_| {});
    r.store.finish();
}

/// Page: a fresh list is sorted by name; a selection that vanished goes and its helper is closed
#[test]
fn volumes_s121_loaded_ok_sorts_and_drops_a_vanished_selection_with_its_files() {
    let mut r = rig("busy-20");
    load(&mut r);
    let (id, _) = open_files(&mut r, "scratch");
    let rest: Vec<Volume> = busy_list()
        .into_iter()
        .filter(|v| v.name != "scratch")
        .rev()
        .collect();
    let expected = sorted(rest.clone());
    r.store.send(Action::Loaded(Ok(rest)), move |s| {
        s.volumes = expected;
        s.selection = None;
        s.files = None;
        s.helper = None;
    });
    r.store.finish();
    assert_eq!(r.closed(), vec![id]);
    // A selection that still exists stays.
    r.store
        .send(Action::RowTapped("blog_mysql-data".into()), |s| {
            s.selection = Some("blog_mysql-data".into());
            s.detail_tab = DetailTab::Info;
        });
    r.store
        .send(Action::Loaded(Ok(busy_list())), |s| s.volumes = busy_list());
    assert_eq!(
        r.store.state().selection.as_deref(),
        Some("blog_mysql-data")
    );
    r.store.finish();
}

/// Page: events are quiet for 400 ms then the list is read again, once for a burst
#[test]
fn volumes_s122_event_received_coalesces_into_one_reload() {
    let mut r = rig_from("busy-20", loaded_state(busy_list()));
    let raw = block_on(r.clients.volumes.list(&target())).unwrap();
    r.store.send(Action::EventReceived, |_| {});
    r.store.advance(Duration::from_millis(300));
    r.store.send(Action::EventReceived, |_| {});
    r.store.advance(Duration::from_millis(300));
    r.store.advance(Duration::from_millis(100));
    r.store.receive(Action::EventsReloadDue, |_| {});
    r.store.receive(Action::Loaded(Ok(raw)), |_| {});
    r.store.advance(EVENTS_QUIET);
    r.store.finish();
}

/// Page: the reload after an event does nothing before the first list or without a machine
#[test]
fn volumes_s123_events_reload_due_needs_a_loaded_list_and_a_machine() {
    let mut r = rig("busy-20");
    r.store.send(Action::EventsReloadDue, |_| {});
    r.store.finish();
    let mut r = rig_from("busy-20", no_machine(loaded_state(vec![])));
    r.store.send(Action::EventsReloadDue, |_| {});
    r.store.finish();
}

/// Page: the reload reads what the world holds now, with no Loading flash
#[test]
fn volumes_s124_events_reload_due_reads_the_list_again() {
    let mut r = rig_from("busy-20", loaded_state(busy_list()));
    block_on(r.clients.volumes.create(&target(), "late-vol")).unwrap();
    let raw = block_on(r.clients.volumes.list(&target())).unwrap();
    let list = sorted(raw.clone());
    r.store.send(Action::EventsReloadDue, |_| {});
    r.store
        .receive(Action::Loaded(Ok(raw)), move |s| s.volumes = list);
    assert!(r.store.state().volumes.iter().any(|v| v.name == "late-vol"));
    r.store.finish();
}

/// Page: a machine change clears the page, closes the sheet, dialog and files, and reads the new machine
#[test]
fn volumes_s125_target_changed_clears_the_page_and_closes_the_files() {
    let mut r = rig("busy-20");
    load(&mut r);
    let (id, _) = open_files(&mut r, "scratch");
    r.store.send(Action::NewVolumeTapped, {
        let existing: Vec<String> = busy_list().iter().map(|v| v.name.clone()).collect();
        move |s| s.create.present(NewVolumeState::new(target(), existing))
    });
    let work = TargetId::colima("work");
    let error = block_on(r.clients.volumes.list(&work)).unwrap_err();
    r.store.state().target.set(Some(work.clone()));
    r.store.send(Action::TargetChanged(Some(work)), |s| {
        s.selection = None;
        s.create = Presents::none();
        s.dialog = None;
        s.volumes.clear();
        s.status = Status::Loading;
        s.detail_tab = DetailTab::Info;
        s.files = None;
        s.helper = None;
    });
    let e = error.clone();
    r.store.receive(Action::Loaded(Err(error)), move |s| {
        s.status = Status::Failed(e)
    });
    r.store.skip_in_flight();
    r.store.finish();
    // The helper of the old machine is closed on the old machine.
    assert_eq!(r.closed(), vec![id]);
}

/// Page: no machine any more empties the page and stops the event stream
#[test]
fn volumes_s126_target_changed_to_none_empties_the_page_and_stops_listening() {
    let mut r = rig("busy-20");
    let raw = block_on(r.clients.volumes.list(&target())).unwrap();
    let list = sorted(raw.clone());
    r.store
        .send(Action::OnAppear, |s| s.status = Status::Loading);
    r.store.receive(Action::Loaded(Ok(raw)), move |s| {
        s.status = Status::Loaded;
        s.volumes = list;
    });
    // The page watches the shared target: setting it is enough, the page receives the change itself.
    r.store.state().target.set(None);
    r.store.receive(Action::TargetChanged(None), |s| {
        s.volumes.clear();
        s.status = Status::Idle;
    });
    assert_eq!(r.store.in_flight(), ["target changed", "follow jobs"]);
    r.store.skip_in_flight();
    r.store.finish();
}

// ---- the engine is off ------------------------------------------------------------------------------------------------------------------

/// Engine off: Check again reads again; Start starts the machine in place, then reads the list
#[test]
fn volumes_s127_engine_off_start_starts_the_machine_and_reads_again() {
    let mut r = rig("all-stopped");
    let error = block_on(r.clients.volumes.list(&target())).unwrap_err();
    r.store
        .send(Action::RetryTapped, |s| s.status = Status::Loading);
    let e = error.clone();
    r.store
        .receive(Action::Loaded(Err(error.clone())), move |s| {
            s.status = Status::Failed(e)
        });
    r.store
        .send(Action::EngineOff(EngineOffTap::CheckAgain), |s| {
            s.status = Status::Loading
        });
    let e = error.clone();
    r.store.receive(Action::Loaded(Err(error)), move |s| {
        s.status = Status::Failed(e)
    });
    r.store.send(Action::EngineOff(EngineOffTap::Start), |s| {
        s.engine_starting = true
    });
    r.store.receive(Action::EngineStartFinished(Ok(())), |s| {
        s.engine_starting = false;
        s.status = Status::Loading;
    });
    let raw = block_on(r.clients.volumes.list(&target())).unwrap();
    let list = sorted(raw.clone());
    r.store.receive(Action::Loaded(Ok(raw)), move |s| {
        s.status = Status::Loaded;
        s.volumes = list;
    });
    r.store.finish();
}

/// Engine off: Open Machines jumps to the Machines page
#[test]
fn volumes_s128_engine_off_open_machines_jumps_to_the_machines_page() {
    let mut r = rig("busy-20");
    r.store
        .send(Action::EngineOff(EngineOffTap::OpenMachines), |_| {});
    r.store.finish();
    let opened = r.nav.opened();
    assert_eq!(opened.len(), 1);
    assert_eq!(opened[0].page, Page::Machines);
}

/// Engine off: Start and Check again without a machine do nothing
#[test]
fn volumes_s129_engine_off_without_a_machine_does_nothing() {
    let mut r = rig_from(
        "all-stopped",
        no_machine(VolumesState::new(Shared::new(None))),
    );
    r.store.send(Action::EngineOff(EngineOffTap::Start), |_| {});
    r.store
        .send(Action::EngineOff(EngineOffTap::CheckAgain), |_| {});
    r.store.finish();
}

/// Engine off: a start that fails says Unavailable and leaves the starting state
#[test]
fn volumes_s130_engine_start_finished_error_marks_the_page_failed() {
    let mut start = VolumesState::new(Shared::new(Some(target())));
    start.engine_starting = true;
    let mut r = rig_from("busy-20", start);
    let e = DeskError::invalid_input("The machine did not start");
    let ee = e.clone();
    r.store.send(Action::EngineStartFinished(Err(e)), move |s| {
        s.engine_starting = false;
        s.status = Status::Failed(ee);
    });
    assert_eq!(r.store.state().subtitle(), "Unavailable");
    r.store.finish();
    // And a start the world refuses.
    let mut r = rig("error");
    let error = block_on(r.clients.machines.start(&target())).unwrap_err();
    r.store.send(Action::EngineOff(EngineOffTap::Start), |s| {
        s.engine_starting = true
    });
    let e = error.clone();
    r.store
        .receive(Action::EngineStartFinished(Err(error)), move |s| {
            s.engine_starting = false;
            s.status = Status::Failed(e);
        });
    r.store.finish();
}

// ---- the list: search, sort, selection, fold --------------------------------------------------------------------------------------

/// Search: matches the name only, ignores case and blanks around; Clear shows all again
#[test]
fn volumes_s131_query_changed_filters_by_name_and_clear_shows_all() {
    let mut r = rig_from("busy-20", loaded_state(busy_list()));
    r.store.send(Action::QueryChanged(" SHOP ".into()), |s| {
        s.query = " SHOP ".into()
    });
    assert_eq!(
        names(r.store.state()),
        vec!["shop_db-data", "shop_redis-data"]
    );
    r.store.send(Action::QueryChanged("zzz".into()), |s| {
        s.query = "zzz".into()
    });
    assert!(r.store.state().visible().is_empty());
    r.store.send(Action::QueryChanged("local".into()), |s| {
        s.query = "local".into()
    });
    assert!(
        r.store.state().visible().is_empty(),
        "the driver is not searched"
    );
    r.store.send(Action::ClearQueryTapped, |s| s.query.clear());
    assert_eq!(r.store.state().visible().len(), 6);
    r.store.finish();
}

/// Sort: a new field starts at its own direction, the same field flips it (Swift S26)
#[test]
fn volumes_s132_sort_tapped_picks_the_field_and_flips_the_direction() {
    let mut r = rig_from("busy-20", loaded_state(busy_list()));
    assert_eq!(r.store.state().visible()[0].name, "blog_mysql-data");
    r.store.send(Action::SortTapped(VolumeSort::Name), |s| {
        s.ascending = false
    });
    assert_eq!(r.store.state().visible()[0].name, "shop_redis-data");
    r.store.send(Action::SortTapped(VolumeSort::Size), |s| {
        s.sort = VolumeSort::Size;
        s.ascending = false;
    });
    assert_eq!(r.store.state().visible()[0].name, "metrics_prom-data");
    r.store
        .send(Action::SortTapped(VolumeSort::Size), |s| s.ascending = true);
    assert_eq!(r.store.state().visible()[0].name, "scratch");
    r.store.send(Action::SortTapped(VolumeSort::Created), |s| {
        s.sort = VolumeSort::Created;
        s.ascending = false;
    });
    r.store.send(Action::SortTapped(VolumeSort::Name), |s| {
        s.sort = VolumeSort::Name;
        s.ascending = true;
    });
    r.store.finish();
}

/// Selection: a row opens its detail on Info; the same row again keeps it; Close detail clears it
#[test]
fn volumes_s133_row_tapped_selects_and_close_detail_clears() {
    let mut r = rig_from("busy-20", loaded_state(busy_list()));
    r.store.send(Action::RowTapped("scratch".into()), |s| {
        s.selection = Some("scratch".into())
    });
    r.store.send(Action::RowTapped("scratch".into()), |_| {});
    r.store.send(Action::RowTapped("shop_db-data".into()), |s| {
        s.selection = Some("shop_db-data".into())
    });
    r.store
        .send(Action::CloseDetailTapped, |s| s.selection = None);
    r.store.send(Action::CloseDetailTapped, |_| {});
    r.store.finish();
}

/// Escape: closes a dialog first, then the sheet, then the detail
#[test]
fn volumes_s134_escape_pressed_closes_the_front_most_thing_first() {
    let mut start = sheet_state(busy_list());
    start.selection = Some("scratch".into());
    start.dialog = Some(Dialog::ConfirmDelete("scratch".into()));
    let mut r = rig_from("busy-20", start);
    r.store.send(Action::EscapePressed, |s| s.dialog = None);
    r.store
        .send(Action::EscapePressed, |s| s.create = Presents::none());
    r.store.send(Action::EscapePressed, |_| {});
    r.store
        .receive(Action::CloseDetailTapped, |s| s.selection = None);
    r.store.send(Action::EscapePressed, |_| {});
    r.store.receive(Action::CloseDetailTapped, |_| {});
    r.store.finish();
}

/// Fold: unused volumes sit under a fold; selecting one opens it; closing the fold closes its detail; searching shows it
#[test]
fn volumes_s135_inactive_fold_toggled_opens_closes_and_closes_a_detail_inside() {
    let mut r = rig_from("busy-20", loaded_state(busy_list()));
    assert!(!r.store.state().inactive_shown());
    r.store
        .send(Action::InactiveFoldToggled, |s| s.inactive_open = true);
    assert!(r.store.state().inactive_shown());
    r.store
        .send(Action::InactiveFoldToggled, |s| s.inactive_open = false);
    r.store.send(Action::RowTapped("scratch".into()), |s| {
        s.selection = Some("scratch".into())
    });
    assert!(r.store.state().inactive_shown());
    r.store.send(Action::InactiveFoldToggled, |_| {});
    r.store
        .receive(Action::CloseDetailTapped, |s| s.selection = None);
    r.store.send(Action::QueryChanged("scr".into()), |s| {
        s.query = "scr".into()
    });
    r.store.send(Action::InactiveFoldToggled, |_| {});
    r.store.finish();
}

// ---- the detail: Info and Files -----------------------------------------------------------------------------------------------------

/// Files: the tab opens a helper on the volume, reads /volume, and leaving the tab closes the helper (Swift S29)
#[test]
fn volumes_s136_files_tab_opens_a_helper_reads_the_volume_and_closes_it_on_leaving() {
    let mut r = rig("busy-20");
    load(&mut r);
    let (id, entries) = open_files(&mut r, "scratch");
    assert_eq!(r.store.state().files.as_ref().unwrap().path, "/volume");
    assert_eq!(
        r.store.state().files.as_ref().unwrap().sorted()[0].name,
        "data",
        "folders first"
    );
    assert!(!entries.is_empty());
    // A second tap on Files changes nothing.
    r.store
        .send(Action::DetailTabSelected(DetailTab::Files), |_| {});
    r.store
        .send(Action::DetailTabSelected(DetailTab::Info), |s| {
            s.detail_tab = DetailTab::Info;
            s.files = None;
            s.helper = None;
        });
    r.store.finish();
    assert_eq!(r.closed(), vec![id]);
}

/// Files: opening a folder, going up and refreshing read the container's listing (child actions OpenFolder, Up, Refresh, Listed)
#[test]
fn volumes_s137_files_open_folder_up_and_refresh_list_the_folder() {
    let mut r = rig("busy-20");
    load(&mut r);
    let (id, root_entries) = open_files(&mut r, "scratch");
    let data = block_on(r.clients.archive.listing(&target(), &id, "/volume/data"))
        .unwrap()
        .entries;
    r.store.send(
        Action::Files(FilesAction::OpenFolder("/volume/data".into())),
        |s| s.files.as_mut().unwrap().loading = true,
    );
    r.store.receive(
        Action::Files(FilesAction::Listed(
            "/volume/data".into(),
            Ok((data.clone(), false)),
        )),
        {
            let data = data.clone();
            move |s| {
                let f = s.files.as_mut().unwrap();
                f.loading = false;
                f.path = "/volume/data".into();
                f.entries = data;
            }
        },
    );
    r.store.send(Action::Files(FilesAction::Refresh), |s| {
        s.files.as_mut().unwrap().loading = true
    });
    r.store.receive(
        Action::Files(FilesAction::Listed(
            "/volume/data".into(),
            Ok((data.clone(), false)),
        )),
        |s| s.files.as_mut().unwrap().loading = false,
    );
    r.store.send(Action::Files(FilesAction::Up), |s| {
        s.files.as_mut().unwrap().loading = true
    });
    r.store.receive(
        Action::Files(FilesAction::Listed(
            "/volume".into(),
            Ok((root_entries.clone(), false)),
        )),
        {
            let root_entries = root_entries.clone();
            move |s| {
                let f = s.files.as_mut().unwrap();
                f.loading = false;
                f.path = "/volume".into();
                f.entries = root_entries;
            }
        },
    );
    r.store
        .send(Action::DetailTabSelected(DetailTab::Info), |s| {
            s.detail_tab = DetailTab::Info;
            s.files = None;
            s.helper = None;
        });
    r.store.finish();
}

/// Files: a folder that cannot be read shows the error and keeps the path; a container that is not ready shows it too
#[test]
fn volumes_s138_files_errors_are_shown_in_the_browser() {
    let mut r = rig("busy-20");
    load(&mut r);
    let (_, entries) = open_files(&mut r, "scratch");
    let error = block_on(
        r.clients
            .archive
            .listing(&target(), "helper-x", "/volume/none"),
    )
    .unwrap_err();
    r.store.send(
        Action::Files(FilesAction::OpenFolder("/volume/none".into())),
        |s| s.files.as_mut().unwrap().loading = true,
    );
    let message = error.message.clone();
    r.store.receive(
        Action::Files(FilesAction::Listed("/volume/none".into(), Err(error))),
        move |s| {
            let f = s.files.as_mut().unwrap();
            f.loading = false;
            f.error = Some(message);
        },
    );
    assert_eq!(r.store.state().files.as_ref().unwrap().path, "/volume");
    assert_eq!(r.store.state().files.as_ref().unwrap().entries, entries);
    // The error goes with the next read.
    r.store.send(Action::Files(FilesAction::Refresh), |s| {
        let f = s.files.as_mut().unwrap();
        f.loading = true;
        f.error = None;
    });
    r.store.receive(
        Action::Files(FilesAction::Listed("/volume".into(), Ok((entries, false)))),
        |s| s.files.as_mut().unwrap().loading = false,
    );
    // A container that never got ready.
    r.store.send(
        Action::Files(FilesAction::ContainerReady(Err(DeskError::invalid_input(
            "No helper",
        )))),
        |s| {
            let f = s.files.as_mut().unwrap();
            f.loading = false;
            f.error = Some("No helper".into());
        },
    );
    r.store
        .send(Action::DetailTabSelected(DetailTab::Info), |s| {
            s.detail_tab = DetailTab::Info;
            s.files = None;
            s.helper = None;
        });
    r.store.finish();
}

/// Files: an action for the browser with no browser open is ignored
#[test]
fn volumes_s139_files_action_without_the_files_tab_does_nothing() {
    let mut r = rig_from("busy-20", loaded_state(busy_list()));
    r.store.send(Action::Files(FilesAction::Refresh), |_| {});
    r.store.send(Action::Files(FilesAction::Up), |_| {});
    r.store.send(
        Action::Files(FilesAction::OpenFolder("/volume".into())),
        |_| {},
    );
    r.store.finish();
}

/// Files: a helper that cannot be made goes back to Info with a toast
#[test]
fn volumes_s140_helper_failed_goes_back_to_info_with_a_toast() {
    let mut start = loaded_state(busy_list());
    start.selection = Some("scratch".into());
    let mut r = rig_from("error", start);
    let error = block_on(r.clients.volumes.open_helper(&target(), "scratch")).unwrap_err();
    r.store
        .send(Action::DetailTabSelected(DetailTab::Files), |s| {
            s.detail_tab = DetailTab::Files;
            s.files = Some(FilesState {
                path: "/volume".into(),
                loading: true,
                ..Default::default()
            });
        });
    let text = format!("Cannot open the files: {}", error.message);
    r.store.receive(Action::HelperFailed(error), move |s| {
        s.detail_tab = DetailTab::Info;
        s.files = None;
        s.toast = Some(text);
    });
    r.store.advance(TOAST_FOR);
    r.store.receive(Action::ToastCleared, |s| s.toast = None);
    r.store.finish();
}

/// Files: a helper that arrives after the tab or the row changed is closed at once and changes nothing
#[test]
fn volumes_s141_helper_opened_late_is_closed_at_once() {
    let mut start = loaded_state(busy_list());
    start.selection = Some("scratch".into());
    let mut r = rig_from("busy-20", start);
    // The tab is Info: the helper is not wanted.
    r.store.send(
        Action::HelperOpened {
            volume: "scratch".into(),
            id: "late".into(),
        },
        |_| {},
    );
    r.store.finish();
    assert_eq!(r.closed(), vec!["late".to_string()]);
    // Another volume is selected now.
    let mut start = loaded_state(busy_list());
    start.selection = Some("shop_db-data".into());
    start.detail_tab = DetailTab::Files;
    let mut r = rig_from("busy-20", start);
    r.store.send(
        Action::HelperOpened {
            volume: "scratch".into(),
            id: "other".into(),
        },
        |_| {},
    );
    r.store.finish();
    assert_eq!(r.closed(), vec!["other".to_string()]);
    // A helper already held: the second one is closed, the first stays.
    let mut start = loaded_state(busy_list());
    start.selection = Some("scratch".into());
    start.detail_tab = DetailTab::Files;
    start.helper = Some("first".into());
    let mut r = rig_from("busy-20", start);
    r.store.send(
        Action::HelperOpened {
            volume: "scratch".into(),
            id: "second".into(),
        },
        |_| {},
    );
    r.store.finish();
    assert_eq!(r.closed(), vec!["second".to_string()]);
    assert_eq!(r.store.state().helper.as_deref(), Some("first"));
    // No machine: nothing to close on.
    let mut r = rig_from("busy-20", no_machine(loaded_state(busy_list())));
    r.store.send(
        Action::HelperOpened {
            volume: "scratch".into(),
            id: "none".into(),
        },
        |_| {},
    );
    r.store.finish();
    assert!(r.closed().is_empty());
}

/// Files: another row, closing the detail and deleting the volume all close the helper
#[test]
fn volumes_s142_changing_the_row_or_closing_the_detail_closes_the_helper() {
    let mut r = rig("busy-20");
    load(&mut r);
    let (id1, _) = open_files(&mut r, "scratch");
    r.store.send(Action::RowTapped("shop_db-data".into()), |s| {
        s.selection = Some("shop_db-data".into());
        s.detail_tab = DetailTab::Info;
        s.files = None;
        s.helper = None;
    });
    r.store.finish();
    let (id2, _) = open_files(&mut r, "shop_redis-data");
    r.store.send(Action::CloseDetailTapped, |s| {
        s.selection = None;
        s.detail_tab = DetailTab::Info;
        s.files = None;
        s.helper = None;
    });
    r.store.finish();
    assert_eq!(r.closed(), vec![id1, id2]);
}

// ---- new volume, delete, prune -------------------------------------------------------------------------------------------------------

/// Delete: a volume in use is blocked with its users; an unused one asks; Dismiss and an unknown name change nothing more
#[test]
fn volumes_s143_delete_tapped_blocks_a_used_volume_and_asks_for_an_unused_one() {
    let list = busy_list();
    let mut r = rig_from("busy-20", loaded_state(list.clone()));
    r.store.send(Action::DeleteTapped("nope".into()), |_| {});
    let used = named(&list, "shop_db-data");
    r.store.send(Action::DeleteTapped(used.name.clone()), {
        let used = used.clone();
        move |s| {
            s.dialog = Some(Dialog::Blocked {
                name: used.name.clone(),
                users: used.used_by.clone(),
            })
        }
    });
    // Delete cannot be confirmed from the blocked dialog.
    r.store.send(Action::ConfirmDeleteTapped, |_| {});
    r.store.send(Action::DialogDismissed, |s| s.dialog = None);
    r.store.send(Action::DialogDismissed, |_| {});
    r.store.send(Action::DeleteTapped("scratch".into()), |s| {
        s.dialog = Some(Dialog::ConfirmDelete("scratch".into()))
    });
    r.store.send(Action::DialogDismissed, |s| s.dialog = None);
    // Confirm with no dialog does nothing.
    r.store.send(Action::ConfirmDeleteTapped, |_| {});
    r.store.finish();
}

/// Delete: confirming removes the volume, clears its selection and closes its files; the toast goes later
#[test]
fn volumes_s144_deleted_removes_the_volume_and_the_selection() {
    let mut r = rig("busy-20");
    load(&mut r);
    let (id, _) = open_files(&mut r, "scratch");
    r.store.send(Action::DeleteTapped("scratch".into()), |s| {
        s.dialog = Some(Dialog::ConfirmDelete("scratch".into()))
    });
    r.store
        .send(Action::ConfirmDeleteTapped, |s| s.dialog = None);
    r.store.receive(Action::Deleted("scratch".into()), |s| {
        s.volumes.retain(|v| v.name != "scratch");
        s.selection = None;
        s.files = None;
        s.helper = None;
        s.toast = Some("Deleted scratch".into());
    });
    r.store.advance(TOAST_FOR);
    r.store.receive(Action::ToastCleared, |s| s.toast = None);
    r.store.finish();
    assert_eq!(r.closed(), vec![id]);
}

/// Delete: deleting a volume that is not the selected one keeps the selection (Swift S12)
#[test]
fn volumes_s145_deleted_another_volume_keeps_the_selection() {
    let mut r = rig_from("busy-20", loaded_state(busy_list()));
    r.store.send(Action::RowTapped("shop_db-data".into()), |s| {
        s.selection = Some("shop_db-data".into())
    });
    r.store.send(Action::Deleted("scratch".into()), |s| {
        s.volumes.retain(|v| v.name != "scratch");
        s.toast = Some("Deleted scratch".into());
    });
    r.store.advance(TOAST_FOR);
    r.store.receive(Action::ToastCleared, |s| s.toast = None);
    r.store.finish();
}

/// Delete: a refused removal shows the engine's reason as a toast and keeps the row
#[test]
fn volumes_s146_delete_failed_shows_the_reason() {
    let mut r = rig("busy-20");
    load(&mut r);
    block_on(r.clients.volumes.remove(&target(), "scratch", false)).unwrap();
    let error = block_on(r.clients.volumes.remove(&target(), "scratch", false)).unwrap_err();
    r.store.send(Action::DeleteTapped("scratch".into()), |s| {
        s.dialog = Some(Dialog::ConfirmDelete("scratch".into()))
    });
    r.store
        .send(Action::ConfirmDeleteTapped, |s| s.dialog = None);
    let text = error.message.clone();
    r.store
        .receive(Action::DeleteFailed(error), move |s| s.toast = Some(text));
    assert!(r.store.state().volumes.iter().any(|v| v.name == "scratch"));
    r.store.advance(TOAST_FOR);
    r.store.receive(Action::ToastCleared, |s| s.toast = None);
    r.store.finish();
}

/// Prune: asks with the count and the bytes, nothing to prune does nothing
#[test]
fn volumes_s147_prune_tapped_asks_with_the_count_and_the_size() {
    let mut r = rig_from("busy-20", loaded_state(vec![]));
    r.store.send(Action::PruneTapped, |_| {});
    r.store.finish();
    let mut r = rig_from("busy-20", loaded_state(busy_list()));
    r.store.send(Action::PruneTapped, |s| {
        s.dialog = Some(Dialog::ConfirmPrune {
            count: 1,
            bytes: 4 << 20,
        })
    });
    r.store.send(Action::DialogDismissed, |s| s.dialog = None);
    // Confirm with no dialog does nothing.
    r.store.send(Action::ConfirmPruneTapped, |_| {});
    r.store.finish();
}

/// Prune: removes what the engine removed, closes a selection that went, says what it freed; nothing says so
#[test]
fn volumes_s148_pruned_removes_the_volumes_and_says_what_it_freed() {
    let mut r = rig("busy-20");
    load(&mut r);
    let (id, _) = open_files(&mut r, "scratch");
    r.store.send(Action::PruneTapped, |s| {
        s.dialog = Some(Dialog::ConfirmPrune {
            count: 1,
            bytes: 4 << 20,
        })
    });
    r.store
        .send(Action::ConfirmPruneTapped, |s| s.dialog = None);
    let result = PruneResult {
        deleted: vec!["scratch".into()],
        reclaimed_bytes: 4 << 20,
    };
    let text = format!("Removed 1 volume · freed {}", fmt::disk(4 << 20));
    r.store.receive(Action::Pruned(result), move |s| {
        s.volumes.retain(|v| v.name != "scratch");
        s.selection = None;
        s.files = None;
        s.helper = None;
        s.toast = Some(text);
    });
    r.store.advance(TOAST_FOR);
    r.store.receive(Action::ToastCleared, |s| s.toast = None);
    r.store.finish();
    assert_eq!(r.closed(), vec![id]);
    // Nothing removed.
    r.store.send(
        Action::Pruned(PruneResult {
            deleted: vec![],
            reclaimed_bytes: 0,
        }),
        |s| s.toast = Some("Nothing to remove".into()),
    );
    r.store.advance(TOAST_FOR);
    r.store.receive(Action::ToastCleared, |s| s.toast = None);
    r.store.finish();
}

/// Prune: a refused prune shows the reason as a toast
#[test]
fn volumes_s149_prune_failed_shows_the_reason() {
    let mut start = loaded_state(busy_list());
    start.dialog = Some(Dialog::ConfirmPrune {
        count: 1,
        bytes: 4 << 20,
    });
    let mut r = rig_from("error", start);
    let error = block_on(r.clients.volumes.prune(&target())).unwrap_err();
    r.store
        .send(Action::ConfirmPruneTapped, |s| s.dialog = None);
    let text = error.message.clone();
    r.store
        .receive(Action::PruneFailed(error), move |s| s.toast = Some(text));
    r.store.advance(TOAST_FOR);
    r.store.receive(Action::ToastCleared, |s| s.toast = None);
    r.store.finish();
}

/// Prune and delete: confirming without a machine does nothing
#[test]
fn volumes_s150_confirming_without_a_machine_does_nothing() {
    let mut start = no_machine(loaded_state(busy_list()));
    start.dialog = Some(Dialog::ConfirmPrune { count: 1, bytes: 1 });
    let mut r = rig_from("busy-20", start);
    r.store.send(Action::ConfirmPruneTapped, |_| {});
    r.store.finish();
    let mut start = no_machine(loaded_state(busy_list()));
    start.dialog = Some(Dialog::ConfirmDelete("scratch".into()));
    let mut r = rig_from("busy-20", start);
    r.store.send(Action::ConfirmDeleteTapped, |_| {});
    r.store.finish();
}

// ---- small things -----------------------------------------------------------------------------------------------------------------------

/// Copy mountpoint: with a volume selected the host puts its mountpoint on the clipboard and the page toasts; with none, nothing
#[test]
fn volumes_s151_copy_mountpoint_tapped_toasts_when_a_volume_is_selected() {
    let mut r = rig_from("busy-20", loaded_state(busy_list()));
    r.store.send(Action::CopyMountpointTapped, |_| {});
    assert_eq!(r.host.copied(), Vec::<String>::new());
    let mountpoint = busy_list()
        .into_iter()
        .find(|v| v.name == "scratch")
        .map(|v| v.mountpoint)
        .unwrap();
    r.store.send(Action::RowTapped("scratch".into()), |s| {
        s.selection = Some("scratch".into())
    });
    r.store.send(Action::CopyMountpointTapped, |s| {
        s.toast = Some("Mountpoint copied".into())
    });
    r.store.advance(TOAST_FOR);
    r.store.receive(Action::ToastCleared, |s| s.toast = None);
    r.store.finish();
    assert_eq!(r.host.copied(), vec![mountpoint]);
}

/// Containers jump: the blocked dialog's container closes it and opens the Containers page on that container's id
#[test]
fn volumes_s152_show_container_closes_the_dialog_and_opens_the_container() {
    let list = busy_list();
    let used = named(&list, "shop_db-data");
    let mut r = rig_from("busy-20", loaded_state(list));
    r.store.send(Action::DeleteTapped(used.name.clone()), {
        let used = used.clone();
        move |s| {
            s.dialog = Some(Dialog::Blocked {
                name: used.name.clone(),
                users: used.used_by.clone(),
            })
        }
    });
    r.store
        .send(Action::ShowContainerTapped(used.used_by[0].clone()), |s| {
            s.dialog = None
        });
    let id = block_on(r.clients.containers.list(&target()))
        .unwrap()
        .into_iter()
        .find(|c| c.name == used.used_by[0])
        .map(|c| c.id)
        .unwrap();
    r.store.receive(Action::ContainerFound(id.clone()), |_| {});
    r.store.finish();
    let opened = r.nav.opened();
    assert_eq!(opened.len(), 1);
    assert_eq!(opened[0].page, Page::Containers);
    assert_eq!(opened[0].selection.as_deref(), Some(id.as_str()));
}

/// Containers jump: an unknown name is passed on; a found id opens the page; without a machine nothing is looked up
#[test]
fn volumes_s153_container_found_opens_the_page_and_an_unknown_name_is_used_as_it_is() {
    let mut r = rig_from("busy-20", loaded_state(busy_list()));
    r.store
        .send(Action::ShowContainerTapped("ghost-1".into()), |_| {});
    r.store
        .receive(Action::ContainerFound("ghost-1".into()), |_| {});
    r.store.send(Action::ContainerFound("abc".into()), |_| {});
    r.store.finish();
    let opened = r.nav.opened();
    assert_eq!(opened.len(), 2);
    assert_eq!(opened[0].selection.as_deref(), Some("ghost-1"));
    assert_eq!(opened[1].selection.as_deref(), Some("abc"));
    assert!(opened.iter().all(|o| o.page == Page::Containers));
    let mut r = rig_from("busy-20", no_machine(loaded_state(busy_list())));
    r.store
        .send(Action::ShowContainerTapped("shop-db-1".into()), |_| {});
    r.store.finish();
    assert!(r.nav.opened().is_empty());
}

/// Search field: focus is kept in the state both ways
#[test]
fn volumes_s154_set_search_focused_keeps_the_focus() {
    let mut r = rig("busy-20");
    r.store
        .send(Action::SetSearchFocused(true), |s| s.search_focused = true);
    r.store.send(Action::SetSearchFocused(false), |s| {
        s.search_focused = false
    });
    r.store.finish();
}

/// Toast: a second toast restarts the timer, the first one's expiry does not clear it early
#[test]
fn volumes_s155_toast_cleared_after_a_second_toast_waits_the_full_time() {
    let mut r = rig_from("busy-20", loaded_state(busy_list()));
    r.store.send(Action::Deleted("a".into()), |s| {
        s.toast = Some("Deleted a".into())
    });
    r.store.advance(Duration::from_secs(1));
    r.store.send(Action::Deleted("b".into()), |s| {
        s.toast = Some("Deleted b".into())
    });
    r.store.advance(TOAST_FOR - Duration::from_secs(1));
    assert_eq!(r.store.state().toast.as_deref(), Some("Deleted b"));
    r.store.advance(Duration::from_secs(1));
    r.store.receive(Action::ToastCleared, |s| s.toast = None);
    r.store.finish();
}

/// A long preamble may run with exhaustivity off; the action under test is exact again after it
#[test]
fn volumes_s156_exhaustivity_off_for_the_preamble_and_on_for_the_action() {
    let mut r = rig("busy-20");
    r.store.exhaustivity(Exhaustivity::Off);
    r.store.send(Action::OnAppear, |_| {});
    r.store.skip_received();
    assert!(r.store.state().is_loaded());
    r.store.skip_in_flight();
    r.store.exhaustivity(Exhaustivity::On);
    r.store.send(Action::RowTapped("scratch".into()), |s| {
        s.selection = Some("scratch".into())
    });
    r.store.finish();
}

/// A picture of a named state is an action (`Stage`), so the view writes no state itself (review TQ4)
#[test]
fn volumes_s157_a_staged_picture_state_is_an_action() {
    let mut r = rig("busy-20");
    r.store.send(Action::Stage(Stage::Loading), |s| {
        s.status = Status::Loading
    });
    r.store
        .send(Action::Stage(Stage::Loaded), |s| s.status = Status::Loaded);
    r.store.send(
        Action::Stage(Stage::Script(|s| s.query = "zz".into())),
        |s| s.query = "zz".into(),
    );
    r.store.finish();
}
