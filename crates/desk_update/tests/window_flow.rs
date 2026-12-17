//! What the update window needs of the engine: Skip This Version, Remind Me Later, the automatic check that stays quiet, Cancel, and the
//! scripted fake the flows run on (updates-S17 to updates-S20).

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

use desk_update::fake::{sample_release, FakeUpdates, ScriptedBackend};
use desk_update::{
    BackendFactory, BackendFailure, FeedKey, LiveUpdates, Release, SettingsStore, UpdateBackend,
    UpdateSettings, UpdateState, Updater, UpdaterConfig, Updates, REMIND_AFTER_SECS,
};
use futures_lite::future::block_on;

const NOW: i64 = 1_800_000_000;

struct Rig {
    dir: tempfile::TempDir,
    backend: Arc<ScriptedBackend>,
    clock: Arc<Mutex<i64>>,
}

fn rig(downloads: bool) -> (Rig, Updater) {
    let dir = tempfile::tempdir().unwrap();
    let backend = ScriptedBackend::new("0.3.1");
    let clock = Arc::new(Mutex::new(NOW));
    let factory: BackendFactory = {
        let backend = backend.clone();
        Arc::new(move |_, _| Ok(Box::new(backend.clone()) as Box<dyn UpdateBackend>))
    };
    SettingsStore::in_dir(dir.path())
        .save(&UpdateSettings {
            feed_url: Some("http://127.0.0.1:1".into()),
            automatic_downloads: downloads,
            ..Default::default()
        })
        .unwrap();
    let c = clock.clone();
    let updater = Updater::new(
        UpdaterConfig {
            settings_dir: dir.path().to_path_buf(),
            app_version: "0.3.1".into(),
            is_release_copy: false,
            key: FeedKey::of_seed(&[3; 32]),
            sparkle_seed: None,
            clock: Arc::new(move || *c.lock().unwrap()),
            beta_channel: true,
        },
        factory,
    );
    (
        Rig {
            dir,
            backend,
            clock,
        },
        updater,
    )
}

fn saved(rig: &Rig) -> UpdateSettings {
    SettingsStore::in_dir(rig.dir.path()).load()
}

#[test]
fn case_updr_23_skip_this_version_quiets_automatic_checks_only() {
    let (rig, mut updater) = rig(true);
    rig.backend.push_check(Ok(Some(sample_release("0.3.2"))));
    let found = updater.check_automatic().unwrap();
    assert!(
        matches!(found.state, UpdateState::Ready(_)),
        "downloads on: it is downloaded, then ready"
    );
    assert!(!found.quiet, "nothing skipped yet");
    let status = updater.skip_version("0.3.2").unwrap();
    assert!(status.quiet && status.skipped_version.as_deref() == Some("0.3.2"));
    assert_eq!(saved(&rig).skipped_version.as_deref(), Some("0.3.2"));
    // a skipped version found again by an automatic check is not downloaded ahead of time
    let (rig2, mut u2) = self::rig(true);
    u2.skip_version("0.3.2").unwrap();
    rig2.backend.push_check(Ok(Some(sample_release("0.3.2"))));
    let status = u2.check_automatic().unwrap();
    assert!(matches!(status.state, UpdateState::Available(_)) && status.quiet);
    assert_eq!(rig2.backend.calls(), vec!["check stable"], "no download");
    // a manual check still finds it, shows it as available, and (downloads on) downloads it
    rig2.backend.push_check(Ok(Some(sample_release("0.3.2"))));
    let status = u2.check().unwrap();
    assert!(matches!(status.state, UpdateState::Ready(_)));
    // a newer version is not the skipped one
    let (rig3, mut u3) = self::rig(false);
    u3.skip_version("0.3.2").unwrap();
    rig3.backend.push_check(Ok(Some(sample_release("0.3.3"))));
    assert!(!u3.check_automatic().unwrap().quiet);
    // skipping the same version again writes nothing new
    let before = std::fs::metadata(SettingsStore::in_dir(rig3.dir.path()).path())
        .unwrap()
        .modified()
        .unwrap();
    u3.skip_version("0.3.2").unwrap();
    assert_eq!(
        std::fs::metadata(SettingsStore::in_dir(rig3.dir.path()).path())
            .unwrap()
            .modified()
            .unwrap(),
        before
    );
}

#[test]
fn case_updr_24_remind_me_later_is_quiet_for_a_day() {
    let (rig, mut updater) = rig(false);
    rig.backend.push_check(Ok(Some(sample_release("0.3.2"))));
    updater.check_automatic().unwrap();
    let status = updater.remind_later().unwrap();
    assert!(status.quiet);
    assert_eq!(status.remind_after, Some(NOW + REMIND_AFTER_SECS));
    assert_eq!(saved(&rig).remind_after, Some(NOW + REMIND_AFTER_SECS));
    *rig.clock.lock().unwrap() = NOW + REMIND_AFTER_SECS - 1;
    assert!(updater.status().quiet, "an hour short of the day");
    *rig.clock.lock().unwrap() = NOW + REMIND_AFTER_SECS;
    assert!(!updater.status().quiet, "the day is over: it speaks again");
    // a quiet automatic check does not download ahead of time, a later one does
    let (rig2, mut u2) = self::rig(true);
    u2.remind_later().unwrap();
    rig2.backend.push_check(Ok(Some(sample_release("0.3.2"))));
    let status = u2.check_automatic().unwrap();
    assert!(matches!(status.state, UpdateState::Available(_)));
    assert_eq!(rig2.backend.calls(), vec!["check stable"]);
}

/// An engine whose download waits for the test, then reports how it ended.
struct SlowBackend {
    release: Release,
    started: std::sync::mpsc::Sender<()>,
    go: Mutex<std::sync::mpsc::Receiver<()>>,
}

impl UpdateBackend for SlowBackend {
    fn current_version(&self) -> String {
        "0.3.1".into()
    }
    fn check(&self, _: desk_update::Channel) -> Result<Option<Release>, BackendFailure> {
        Ok(Some(self.release.clone()))
    }
    fn download(
        &self,
        _: &Release,
        progress: &dyn Fn(u8),
        _: &desk_update::source::CancelFlag,
    ) -> Result<(), BackendFailure> {
        progress(10);
        let _ = self.started.send(());
        let _ = self.go.lock().unwrap().recv();
        progress(100);
        Ok(())
    }
    fn pending(&self) -> Option<Release> {
        None
    }
    fn apply(&self, _: &Release, _: bool) -> Result<(), BackendFailure> {
        Ok(())
    }
}

#[test]
fn case_updr_25_cancel_goes_back_to_available_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let (started_tx, started_rx) = std::sync::mpsc::channel();
    let (go_tx, go_rx) = std::sync::mpsc::channel();
    let backend = Arc::new(SlowBackend {
        release: sample_release("0.3.2"),
        started: started_tx,
        go: Mutex::new(go_rx),
    });
    struct Shared(Arc<SlowBackend>);
    impl UpdateBackend for Shared {
        fn current_version(&self) -> String {
            self.0.current_version()
        }
        fn check(&self, c: desk_update::Channel) -> Result<Option<Release>, BackendFailure> {
            self.0.check(c)
        }
        fn download(
            &self,
            r: &Release,
            p: &dyn Fn(u8),
            c: &desk_update::source::CancelFlag,
        ) -> Result<(), BackendFailure> {
            self.0.download(r, p, c)
        }
        fn pending(&self) -> Option<Release> {
            self.0.pending()
        }
        fn apply(&self, r: &Release, q: bool) -> Result<(), BackendFailure> {
            self.0.apply(r, q)
        }
    }
    let factory: BackendFactory = {
        let backend = backend.clone();
        Arc::new(move |_, _| Ok(Box::new(Shared(backend.clone())) as Box<dyn UpdateBackend>))
    };
    SettingsStore::in_dir(dir.path())
        .save(&UpdateSettings {
            feed_url: Some("http://127.0.0.1:1".into()),
            automatic_downloads: false,
            ..Default::default()
        })
        .unwrap();
    let updater = Updater::new(
        UpdaterConfig {
            settings_dir: dir.path().to_path_buf(),
            app_version: "0.3.1".into(),
            is_release_copy: false,
            key: FeedKey::of_seed(&[3; 32]),
            sparkle_seed: None,
            clock: UpdaterConfig::system_clock(),
            beta_channel: true,
        },
        factory,
    );
    let client = Arc::new(LiveUpdates::new(updater));
    block_on(client.check()).unwrap();
    let changes = client.changes();
    let download = {
        let client = client.clone();
        std::thread::spawn(move || block_on(client.download()))
    };
    started_rx.recv().unwrap();
    assert!(matches!(
        block_on(client.status()).state,
        UpdateState::Downloading { .. }
    ));
    let status = block_on(client.cancel_download()).unwrap();
    assert!(
        matches!(status.state, UpdateState::Available(_)),
        "the pages see the update offered again at once"
    );
    go_tx.send(()).unwrap();
    let finished = download.join().unwrap().unwrap();
    assert!(
        matches!(finished.state, UpdateState::Available(_)),
        "the finished download is dropped, not made ready"
    );
    assert!(matches!(
        block_on(client.status()).state,
        UpdateState::Available(_)
    ));
    // nobody was told "Ready" at any time after the cancel
    while let Ok(s) = changes.try_recv() {
        assert!(!matches!(s.state, UpdateState::Ready(_)), "{:?}", s.state);
    }
    // cancelling with nothing downloading changes nothing
    assert!(matches!(
        block_on(client.cancel_download()).unwrap().state,
        UpdateState::Available(_)
    ));
    // the next download works
    go_tx.send(()).unwrap();
    let again = block_on(client.download()).unwrap();
    assert!(matches!(again.state, UpdateState::Ready(_)));
    let _ = (started_rx.try_recv(), Ordering::SeqCst);
}

#[test]
fn case_updr_26_the_scripted_fake_walks_every_state_of_the_window() {
    let env = |pairs: &'static [(&str, &str)]| {
        move |k: &str| {
            pairs
                .iter()
                .find(|(n, _)| *n == k)
                .map(|(_, v)| v.to_string())
        }
    };
    // nothing set: up to date, nothing by itself
    let none = FakeUpdates::from_env("0.3.1", env(&[]));
    assert!(block_on(none.check_if_due()).unwrap().is_none());
    assert!(matches!(
        block_on(none.check()).unwrap().state,
        UpdateState::UpToDate
    ));
    // an update is available: the automatic check at launch finds it once; downloads are off, so it is only found
    let fake = FakeUpdates::from_env("0.3.1", env(&[("COLIMA_DESK_FAKE_UPDATE", "0.3.2")]));
    let status = block_on(fake.check_if_due()).unwrap().unwrap();
    assert_eq!(status.current_version, "0.3.1");
    assert!(
        matches!(&status.state, UpdateState::Available(r) if r.version == "0.3.2") && !status.quiet
    );
    assert!(block_on(fake.check_if_due()).unwrap().is_none(), "once");
    // Skip: quiet; Remind: quiet; a manual check still finds it
    let status = block_on(fake.skip_version("0.3.2")).unwrap();
    assert!(status.quiet);
    let status = block_on(fake.check()).unwrap();
    assert!(matches!(status.state, UpdateState::Available(_)));
    // download, then Ready; Install applies
    let status = block_on(fake.download()).unwrap();
    assert!(matches!(status.state, UpdateState::Ready(_)));
    block_on(fake.install_and_restart()).unwrap();
    assert!(matches!(
        block_on(fake.status()).state,
        UpdateState::Applying(_)
    ));
    // downloads on: the automatic check downloads first, and a skipped version is not downloaded by an automatic check
    let auto = FakeUpdates::from_env(
        "0.3.1",
        env(&[
            ("COLIMA_DESK_FAKE_UPDATE", "0.3.2"),
            ("COLIMA_DESK_FAKE_UPDATE_DOWNLOADS", "1"),
        ]),
    );
    let status = block_on(auto.check_if_due()).unwrap().unwrap();
    assert!(matches!(status.state, UpdateState::Ready(_)));
    // failures
    let bad_check =
        FakeUpdates::from_env("0.3.1", env(&[("COLIMA_DESK_FAKE_UPDATE_FAIL", "check")]));
    assert!(block_on(bad_check.check_if_due()).is_err());
    let err = block_on(bad_check.check()).unwrap_err();
    assert_eq!(err.message, "Could not reach the update server");
    let bad_dl = FakeUpdates::from_env(
        "0.3.1",
        env(&[
            ("COLIMA_DESK_FAKE_UPDATE", "0.3.2"),
            ("COLIMA_DESK_FAKE_UPDATE_FAIL", "download"),
        ]),
    );
    block_on(bad_dl.check()).unwrap();
    assert!(block_on(bad_dl.download()).is_err());
    assert!(matches!(
        block_on(bad_dl.status()).state,
        UpdateState::Failed(_)
    ));
    let off = FakeUpdates::from_env("0.3.1", env(&[("COLIMA_DESK_FAKE_UPDATE_FAIL", "off")]));
    let s = block_on(off.status());
    assert!(!s.can_update && s.reason.is_some());
}

#[test]
fn case_updr_26_a_paced_fake_download_can_be_cancelled() {
    let fake = Arc::new(FakeUpdates::from_env("0.3.1", |k| match k {
        "COLIMA_DESK_FAKE_UPDATE" => Some("0.3.2".into()),
        "COLIMA_DESK_FAKE_UPDATE_PACE_MS" => Some("2000".into()),
        _ => None,
    }));
    block_on(fake.check()).unwrap();
    let rx = fake.changes();
    let worker = {
        let fake = fake.clone();
        std::thread::spawn(move || block_on(fake.download()))
    };
    // wait for the first percent
    let first = block_on(async {
        loop {
            let s = rx.recv().await.unwrap();
            if matches!(s.state, UpdateState::Downloading { percent, .. } if percent >= 10) {
                break s;
            }
        }
    });
    assert!(matches!(first.state, UpdateState::Downloading { .. }));
    let cancelled = block_on(fake.cancel_download()).unwrap();
    assert!(matches!(cancelled.state, UpdateState::Available(_)));
    worker.join().unwrap().unwrap();
    assert!(matches!(
        block_on(fake.status()).state,
        UpdateState::Available(_)
    ));
}
