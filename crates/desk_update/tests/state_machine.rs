//! The updater's state machine and the async client over a scripted engine (no file but updates.json in a temp folder, no network).

use std::sync::{Arc, Mutex};

use desk_update::fake::{sample_release, FakeUpdates, ScriptedBackend};
use desk_update::{
    BackendFactory, BackendFailure, Channel, FeedKey, LiveUpdates, SettingsStore, UpdateBackend,
    UpdateSettings, UpdateState, Updater, UpdaterConfig, Updates, CHECK_INTERVAL_SECS,
};

const NOW: i64 = 1_800_000_000;

struct Rig {
    dir: tempfile::TempDir,
    backend: Arc<ScriptedBackend>,
    clock: Arc<Mutex<i64>>,
}

fn config(
    rig_dir: &std::path::Path,
    clock: Arc<Mutex<i64>>,
    release: bool,
    key: FeedKey,
) -> UpdaterConfig {
    UpdaterConfig {
        settings_dir: rig_dir.to_path_buf(),
        app_version: "0.3.0".into(),
        is_release_copy: release,
        key,
        sparkle_seed: None,
        clock: Arc::new(move || *clock.lock().unwrap()),
        beta_channel: true,
    }
}

fn make_rig() -> (Rig, Updater) {
    make_rig_with(false, FeedKey::of_seed(&[3; 32]), None)
}

fn make_rig_with(
    release: bool,
    key: FeedKey,
    seed: Option<(Option<bool>, Option<bool>)>,
) -> (Rig, Updater) {
    let dir = tempfile::tempdir().unwrap();
    let backend = ScriptedBackend::new("0.3.0");
    let clock = Arc::new(Mutex::new(NOW));
    let factory: BackendFactory = {
        let backend = backend.clone();
        Arc::new(move |_location, _key| Ok(Box::new(backend.clone()) as Box<dyn UpdateBackend>))
    };
    let mut cfg = config(dir.path(), clock.clone(), release, key);
    cfg.sparkle_seed = seed;
    // a test copy's default feed is the public one: point it at a local folder so it may update
    SettingsStore::in_dir(dir.path())
        .save(&UpdateSettings {
            feed_url: Some("http://127.0.0.1:1".into()),
            ..Default::default()
        })
        .unwrap();
    let updater = Updater::new(cfg, factory);
    (
        Rig {
            dir,
            backend,
            clock,
        },
        updater,
    )
}

#[test]
fn case_updr_05_due_schedule() {
    let (rig, mut updater) = make_rig();
    assert!(updater.due(), "never checked");
    updater.check().unwrap();
    assert!(!updater.due(), "just checked");
    *rig.clock.lock().unwrap() = NOW + CHECK_INTERVAL_SECS - 1;
    assert!(!updater.due(), "less than a day");
    *rig.clock.lock().unwrap() = NOW + CHECK_INTERVAL_SECS;
    assert!(updater.due(), "a day");
    // switched off
    updater.set_automatic_checks(false).unwrap();
    assert!(!updater.due());
    // a clock set back far enough that the last check is in the future counts as due
    updater.set_automatic_checks(true).unwrap();
    *rig.clock.lock().unwrap() = NOW - 3 * 86_400;
    assert!(updater.due());
}

#[test]
fn case_updr_06_a_copy_that_cannot_update() {
    // not installed: the factory says so
    let dir = tempfile::tempdir().unwrap();
    let clock = Arc::new(Mutex::new(NOW));
    let factory: BackendFactory =
        Arc::new(|_, _| Err(BackendFailure::NotInstalled("cargo run".into())));
    let mut updater = Updater::new(
        config(dir.path(), clock, true, FeedKey::of_seed(&[1; 32])),
        factory,
    );
    let status = updater.status();
    assert!(!status.can_update && !status.automatic_checks && !status.automatic_downloads);
    assert_eq!(
        status.reason.as_deref(),
        Some("This copy of Colima Desk does not update itself")
    );
    assert!(!updater.due());
    let error = updater.check().unwrap_err();
    assert_eq!(
        error.message,
        "This copy of Colima Desk does not update itself"
    );
    assert!(updater.set_automatic_checks(false).is_err());
    assert!(updater.set_channel(Channel::Beta).is_err());
    assert!(updater.install_and_restart().is_err());
    assert_eq!(updater.apply_on_quit(), Ok(false));
    assert_eq!(
        std::fs::read_dir(dir.path()).unwrap().count(),
        0,
        "nothing written"
    );
}

#[test]
fn case_updr_18_who_updates_itself() {
    let counted = |built: &Arc<Mutex<Vec<String>>>| built.lock().unwrap().len();
    let factory = |built: Arc<Mutex<Vec<String>>>| -> BackendFactory {
        let backend = ScriptedBackend::new("0.3.0");
        Arc::new(move |location, _| {
            built.lock().unwrap().push(location.display());
            Ok(Box::new(backend.clone()) as Box<dyn UpdateBackend>)
        })
    };
    // the release copy with the placeholder key: no update key
    let built = Arc::new(Mutex::new(vec![]));
    let dir = tempfile::tempdir().unwrap();
    let updater = Updater::new(
        config(
            dir.path(),
            Arc::new(Mutex::new(NOW)),
            true,
            // the key before the release setup: 32 zero bytes (the real key is in `feed::FEED_PUBLIC_KEY_BASE64`)
            FeedKey::from_base64("AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=").unwrap(),
        ),
        factory(built.clone()),
    );
    assert_eq!(
        updater.status().reason.as_deref(),
        Some("This version does not update itself yet: new versions are on github.com/manlybeachlabs/colima-desk/releases")
    );
    assert_eq!(
        counted(&built),
        0,
        "no engine is built, so nothing can reach the network"
    );
    // the release copy with a real key on the public feed: updates
    let built = Arc::new(Mutex::new(vec![]));
    let dir = tempfile::tempdir().unwrap();
    let updater = Updater::new(
        config(
            dir.path(),
            Arc::new(Mutex::new(NOW)),
            true,
            FeedKey::of_seed(&[1; 32]),
        ),
        factory(built.clone()),
    );
    assert!(updater.can_update());
    assert_eq!(built.lock().unwrap()[0], desk_update::DEFAULT_FEED_URL);
    // a test copy on the public feed: never
    let built = Arc::new(Mutex::new(vec![]));
    let dir = tempfile::tempdir().unwrap();
    let mut updater = Updater::new(
        config(
            dir.path(),
            Arc::new(Mutex::new(NOW)),
            false,
            FeedKey::of_seed(&[1; 32]),
        ),
        factory(built.clone()),
    );
    assert_eq!(
        updater.status().reason.as_deref(),
        Some("This test copy does not update itself")
    );
    assert_eq!(counted(&built), 0);
    // ... but it may use a local feed, set through the setting
    updater.set_feed_address("http://127.0.0.1:4000").unwrap();
    assert!(updater.can_update());
    // a refused address changes nothing and writes nothing new
    let before = std::fs::read(dir.path().join("updates.json")).unwrap();
    let error = updater
        .set_feed_address("http://example.org/feed")
        .unwrap_err();
    assert_eq!(error.message, "The update feed must use https");
    assert_eq!(
        std::fs::read(dir.path().join("updates.json")).unwrap(),
        before
    );
    assert!(updater.can_update());
    // pointing a test copy back at the public feed is refused and the old feed stays
    assert!(updater.set_feed_address("").is_err());
    assert!(updater.can_update());
    assert_eq!(updater.status().feed_url, "http://127.0.0.1:4000");
}

#[test]
fn case_updr_07_check_states() {
    let (rig, mut updater) = make_rig();
    // up to date
    rig.backend.push_check(Ok(None));
    let status = updater.check().unwrap();
    assert_eq!(status.state, UpdateState::UpToDate);
    assert_eq!(status.last_checked, Some(NOW));
    // available (automatic downloads are on by default, so it goes on to Ready; see case 08 for the off case)
    updater.set_automatic_downloads(false).unwrap();
    *rig.clock.lock().unwrap() = NOW + 100;
    rig.backend.push_check(Ok(Some(sample_release("0.3.1"))));
    let status = updater.check().unwrap();
    assert_eq!(
        status.state,
        UpdateState::Available(sample_release("0.3.1"))
    );
    assert!(status
        .state
        .release()
        .unwrap()
        .notes_markdown
        .contains("Velopack"));
    assert_eq!(status.last_checked, Some(NOW + 100));
    // a failed check keeps the last good time (case 10 checks the words)
    updater.set_automatic_downloads(true).unwrap();
    *rig.clock.lock().unwrap() = NOW + 200;
    rig.backend
        .push_check(Err(BackendFailure::Unreachable("dns".into())));
    let error = updater.check().unwrap_err();
    assert_eq!(error.message, "Could not reach the update server");
    let status = updater.status();
    assert_eq!(status.last_checked, Some(NOW + 100));
    assert!(matches!(status.state, UpdateState::Failed(_)));
    assert_eq!(
        rig.backend
            .calls()
            .iter()
            .filter(|c| c.starts_with("check"))
            .count(),
        3
    );
}

#[test]
fn case_updr_08_download() {
    let (rig, mut updater) = make_rig();
    let seen: Arc<Mutex<Vec<UpdateState>>> = Arc::default();
    {
        let seen = seen.clone();
        updater.set_listener(Arc::new(move |status| {
            seen.lock().unwrap().push(status.state.clone())
        }));
    }
    // automatic downloads on: check goes through Available to Ready on its own, with progress
    rig.backend.push_check(Ok(Some(sample_release("0.3.1"))));
    let status = updater.check().unwrap();
    assert_eq!(status.state, UpdateState::Ready(sample_release("0.3.1")));
    let seen = seen.lock().unwrap().clone();
    assert!(seen.iter().any(|s| matches!(s, UpdateState::Checking)));
    assert!(seen
        .iter()
        .any(|s| matches!(s, UpdateState::Downloading { percent: 40, .. })));
    assert!(matches!(seen.last(), Some(UpdateState::Ready(_))));
    // off: it stays Available until the person asks
    let (rig, mut updater) = make_rig();
    updater.set_automatic_downloads(false).unwrap();
    rig.backend.push_check(Ok(Some(sample_release("0.3.1"))));
    assert!(matches!(
        updater.check().unwrap().state,
        UpdateState::Available(_)
    ));
    assert!(!rig
        .backend
        .calls()
        .iter()
        .any(|c| c.starts_with("download")));
    assert!(matches!(
        updater.download().unwrap().state,
        UpdateState::Ready(_)
    ));
    // a failed download can be tried again
    let (rig, mut updater) = make_rig();
    updater.set_automatic_downloads(false).unwrap();
    rig.backend.push_check(Ok(Some(sample_release("0.3.1"))));
    updater.check().unwrap();
    rig.backend.push_download(Err(BackendFailure::DiskFull));
    let error = updater.download().unwrap_err();
    assert_eq!(
        error.message,
        "There is not enough free space to download the update"
    );
    assert!(matches!(
        updater.download().unwrap().state,
        UpdateState::Ready(_)
    ));
    // nothing found yet: nothing to download
    let (_rig, mut updater) = make_rig();
    assert_eq!(
        updater.download().unwrap_err().message,
        "No update is ready to install"
    );
}

#[test]
fn case_updr_09_install_and_quit() {
    // Install Update on an Available update downloads, then applies with a relaunch
    let (rig, mut updater) = make_rig();
    updater.set_automatic_downloads(false).unwrap();
    rig.backend.push_check(Ok(Some(sample_release("0.3.1"))));
    updater.check().unwrap();
    updater.install_and_restart().unwrap();
    assert_eq!(
        rig.backend.calls()[1..],
        ["download 0.3.1", "apply 0.3.1 restart"]
    );
    assert!(matches!(updater.status().state, UpdateState::Applying(_)));
    // quitting with a Ready update and automatic downloads on applies without a relaunch
    let (rig, mut updater) = make_rig();
    rig.backend.push_check(Ok(Some(sample_release("0.3.1"))));
    updater.check().unwrap();
    assert_eq!(updater.apply_on_quit(), Ok(true));
    assert_eq!(rig.backend.calls().last().unwrap(), "apply 0.3.1 quit");
    // automatic downloads off: quitting installs nothing
    let (rig, mut updater) = make_rig();
    rig.backend.push_check(Ok(Some(sample_release("0.3.1"))));
    updater.check().unwrap();
    updater.set_automatic_downloads(false).unwrap();
    assert_eq!(updater.apply_on_quit(), Ok(false));
    assert!(!rig.backend.calls().iter().any(|c| c.starts_with("apply")));
    // not Ready: nothing to apply
    let (rig, mut updater) = make_rig();
    assert_eq!(updater.apply_on_quit(), Ok(false));
    assert_eq!(
        updater.install_and_restart().unwrap_err().message,
        "No update is ready to install"
    );
    assert!(rig.backend.calls().is_empty());
    // a failed apply says so and keeps running
    let (rig, mut updater) = make_rig();
    rig.backend.push_check(Ok(Some(sample_release("0.3.1"))));
    rig.backend
        .push_apply(Err(BackendFailure::ApplyFailed("permission denied".into())));
    updater.check().unwrap();
    assert_eq!(
        updater.install_and_restart().unwrap_err().message,
        "The update could not be installed"
    );
    // a download that finished in an earlier run is Ready at start
    let (rig2, _) = make_rig();
    rig2.backend.set_pending(Some(sample_release("0.3.2")));
    let dir = tempfile::tempdir().unwrap();
    let backend = rig2.backend.clone();
    let factory: BackendFactory =
        Arc::new(move |_, _| Ok(Box::new(backend.clone()) as Box<dyn UpdateBackend>));
    let updater = Updater::new(
        config(
            dir.path(),
            Arc::new(Mutex::new(NOW)),
            true,
            FeedKey::of_seed(&[1; 32]),
        ),
        factory,
    );
    assert_eq!(
        updater.status().state,
        UpdateState::Ready(sample_release("0.3.2"))
    );
}

#[test]
fn case_updr_10_errors_in_plain_words() {
    let all = [
        BackendFailure::NotInstalled("x".into()),
        BackendFailure::Unreachable("x".into()),
        BackendFailure::FeedMissing,
        BackendFailure::Unverified,
        BackendFailure::Damaged,
        BackendFailure::DiskFull,
        BackendFailure::ApplyFailed("x".into()),
        BackendFailure::Other("it broke.".into()),
    ];
    for failure in all {
        let error = failure.clone().into_error();
        assert!(
            !error.message.ends_with('.'),
            "{failure:?}: {}",
            error.message
        );
        assert!(!error.message.is_empty());
        assert!(
            error.recovery.as_deref().is_some_and(|h| !h.is_empty()),
            "{failure:?} has a hint"
        );
        assert!(
            !error.message.contains("x"),
            "internal detail must not reach the person: {}",
            error.message
        );
    }
    assert_eq!(
        BackendFailure::Unverified.into_error().message,
        "The update could not be verified"
    );
    assert_eq!(
        BackendFailure::Damaged.into_error().code.as_str(),
        "command-failed"
    );
    assert_eq!(
        BackendFailure::Unreachable(String::new())
            .into_error()
            .code
            .as_str(),
        "host-unreachable"
    );
}

#[test]
fn case_updr_17_async_client() {
    let (rig, updater) = make_rig();
    let Rig {
        dir: _dir, backend, ..
    } = rig;
    let client = LiveUpdates::new(updater);
    let changes = client.changes();
    futures_lite::future::block_on(async {
        let status = client.status().await;
        assert!(status.can_update && status.automatic_checks);
        assert_eq!(status.current_version, "0.3.0");
        // the automatic check runs when due, then not again
        backend.push_check(Ok(Some(sample_release("0.3.1"))));
        let checked = client.check_if_due().await.unwrap().unwrap();
        assert!(matches!(checked.state, UpdateState::Ready(_)));
        assert!(client.check_if_due().await.unwrap().is_none());
        assert!(matches!(client.status().await.state, UpdateState::Ready(_)));
        // the stream saw the check, the download's percent and the result
        let mut states = vec![];
        while let Ok(s) = changes.try_recv() {
            states.push(s.state);
        }
        assert!(states.iter().any(|s| matches!(s, UpdateState::Checking)));
        assert!(states
            .iter()
            .any(|s| matches!(s, UpdateState::Downloading { percent: 40, .. })));
        // settings
        let status = client.set_channel(Channel::Beta).await.unwrap();
        assert_eq!(status.channel, Channel::Beta);
        let status = client.set_automatic_downloads(false).await.unwrap();
        assert!(!status.automatic_downloads);
        assert_eq!(client.apply_on_quit().await, Ok(false));
        client.install_and_restart().await.unwrap();
        assert!(matches!(
            client.status().await.state,
            UpdateState::Applying(_)
        ));
    });
    assert!(backend.calls().contains(&"apply 0.3.1 restart".to_string()));
}

#[test]
fn case_updr_20_fake_client() {
    futures_lite::future::block_on(async {
        let fake = FakeUpdates::available();
        assert!(matches!(
            fake.status().await.state,
            UpdateState::Available(_)
        ));
        assert!(matches!(
            fake.download().await.unwrap().state,
            UpdateState::Ready(_)
        ));
        fake.install_and_restart().await.unwrap();
        assert!(matches!(
            fake.status().await.state,
            UpdateState::Applying(_)
        ));
        let up = FakeUpdates::up_to_date();
        assert_eq!(up.check().await.unwrap().state, UpdateState::UpToDate);
        let off = FakeUpdates::off();
        assert!(!off.status().await.can_update);
        assert_eq!(
            off.check().await.unwrap_err().message,
            "This copy of Colima Desk does not update itself"
        );
        assert!(off.set_channel(Channel::Beta).await.is_err());
        assert!(up.set_feed_address("http://example.org").await.is_err());
        assert_eq!(up.set_feed_address("").await.unwrap().feed_url, "");
    });
}

#[test]
fn case_updr_16_first_run_takes_the_sparkle_switches() {
    // seeded only when updates.json does not exist
    let dir = tempfile::tempdir().unwrap();
    let backend = ScriptedBackend::new("0.3.0");
    let factory: BackendFactory = {
        let backend = backend.clone();
        Arc::new(move |_, _| Ok(Box::new(backend.clone()) as Box<dyn UpdateBackend>))
    };
    let mut cfg = config(
        dir.path(),
        Arc::new(Mutex::new(NOW)),
        true,
        FeedKey::of_seed(&[1; 32]),
    );
    cfg.sparkle_seed = Some((Some(false), None));
    let updater = Updater::new(cfg, factory.clone());
    assert!(!updater.status().automatic_checks && updater.status().automatic_downloads);
    // the second run: the file exists, a different seed is ignored
    let mut cfg = config(
        dir.path(),
        Arc::new(Mutex::new(NOW)),
        true,
        FeedKey::of_seed(&[1; 32]),
    );
    cfg.sparkle_seed = Some((Some(true), Some(false)));
    let updater = Updater::new(cfg, factory);
    assert!(!updater.status().automatic_checks && updater.status().automatic_downloads);
}
