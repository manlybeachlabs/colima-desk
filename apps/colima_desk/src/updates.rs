// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The updater of the app: `desk_update` over this computer's config folder. Settings' "Check for updates" and the daily check use it.
//!
//! The feed address is a setting (`updates.json`, kept by `desk_update`); `COLIMA_DESK_UPDATE_FEED` sets it for that run only and is never saved (an
//! https address, a loopback address or a folder on this computer: a local feed). Nothing here reaches the network by itself: the
//! engine is behind [`BackendFactory`], and a copy that is not an installed package cannot update and says why.

use crate::env::AppEnv;
use async_trait::async_trait;
use desk_ui::updates::{Problem, Release, Snapshot, Stage, UpdatesPort};
use desk_update::{
    velopack_factory, BackendFactory, FeedKey, LiveUpdates, UpdateError, UpdateState, UpdateStatus,
    Updater, UpdaterConfig, Updates,
};
use std::sync::Arc;

/// How often the app asks whether an automatic check is due (the updater itself decides: once a day).
pub const ASK_EVERY: std::time::Duration = std::time::Duration::from_secs(3600);

pub fn build(env: &AppEnv, factory: BackendFactory) -> Arc<dyn Updates> {
    let version = desk_ui::about::app_version();
    let config = UpdaterConfig {
        settings_dir: env.config_dir.clone(),
        app_version: version.to_string(),
        // Only an optimised build is a release copy; a development build never reaches the public feed.
        is_release_copy: !cfg!(debug_assertions),
        key: FeedKey::release(),
        sparkle_seed: sparkle_seed(env),
        clock: UpdaterConfig::system_clock(),
        // No beta feed in 0.3.1 (updates-S10): a stored `beta` reads as stable.
        beta_channel: false,
    };
    let mut updater = Updater::new(config, factory);
    if let Some(feed) = env.var("COLIMA_DESK_UPDATE_FEED") {
        // For this run only, never written to updates.json (updates-S11). A bad address is refused in words and the saved one stays.
        if let Err(e) = updater.set_run_feed(feed) {
            eprintln!("colima_desk: COLIMA_DESK_UPDATE_FEED: {}", e.message);
        }
    }
    Arc::new(LiveUpdates::new(updater))
}

/// The Software Update window's view of the updater: `desk_ui` links no updater, so its plain types are made here.
pub struct Port(pub Arc<dyn Updates>);

fn release(r: &desk_update::Release) -> Release {
    Release {
        version: r.version.clone(),
        notes_markdown: r.notes_markdown.clone(),
        notes_html: r.notes_html.clone(),
        size: r.size,
    }
}

fn problem(e: UpdateError) -> Problem {
    Problem {
        message: e.message,
        hint: e.recovery,
    }
}

/// The window's status of the updater's.
pub fn snapshot(s: &UpdateStatus) -> Snapshot {
    Snapshot {
        can_update: s.can_update,
        reason: s.reason.clone(),
        current_version: s.current_version.clone(),
        automatic_downloads: s.automatic_downloads,
        quiet: s.quiet,
        needs_admin: s.needs_admin,
        stage: match &s.state {
            UpdateState::Idle => Stage::Idle,
            UpdateState::Checking => Stage::Checking,
            UpdateState::UpToDate => Stage::UpToDate,
            UpdateState::Available(r) => Stage::Available(release(r)),
            UpdateState::Downloading {
                release: r,
                percent,
            } => Stage::Downloading {
                release: release(r),
                percent: *percent,
            },
            UpdateState::Ready(r) => Stage::Ready(release(r)),
            UpdateState::Applying(r) => Stage::Installing(release(r)),
            UpdateState::Failed(e) => Stage::Failed(problem(e.clone())),
        },
    }
}

#[async_trait]
impl UpdatesPort for Port {
    async fn status(&self) -> Snapshot {
        snapshot(&self.0.status().await)
    }
    async fn check(&self) -> Result<Snapshot, Problem> {
        self.0.check().await.map(|s| snapshot(&s)).map_err(problem)
    }
    async fn download(&self) -> Result<Snapshot, Problem> {
        self.0
            .download()
            .await
            .map(|s| snapshot(&s))
            .map_err(problem)
    }
    async fn install_and_restart(&self) -> Result<(), Problem> {
        self.0.install_and_restart().await.map_err(problem)
    }
    async fn cancel_download(&self) -> Result<Snapshot, Problem> {
        self.0
            .cancel_download()
            .await
            .map(|s| snapshot(&s))
            .map_err(problem)
    }
    async fn skip_version(&self, version: &str) -> Result<Snapshot, Problem> {
        self.0
            .skip_version(version)
            .await
            .map(|s| snapshot(&s))
            .map_err(problem)
    }
    async fn remind_later(&self) -> Result<Snapshot, Problem> {
        self.0
            .remind_later()
            .await
            .map(|s| snapshot(&s))
            .map_err(problem)
    }
    async fn set_automatic_downloads(&self, on: bool) -> Result<Snapshot, Problem> {
        self.0
            .set_automatic_downloads(on)
            .await
            .map(|s| snapshot(&s))
            .map_err(problem)
    }
    fn changes(&self) -> async_channel::Receiver<Snapshot> {
        let from = self.0.changes();
        let (tx, rx) = async_channel::unbounded();
        // The updater tells every change to every listener; this thread turns them into the window's type and ends with the listener.
        std::thread::spawn(move || {
            while let Ok(status) = from.recv_blocking() {
                if tx.send_blocking(snapshot(&status)).is_err() {
                    break;
                }
            }
        });
        rx
    }
}

/// The version of an update that is downloaded and ready, for the tray's first item.
pub fn ready_version(s: &UpdateStatus) -> Option<String> {
    match &s.state {
        UpdateState::Ready(r) => Some(r.version.clone()),
        _ => None,
    }
}

/// Whether an automatic check's answer opens the window: a release is found or ready, and the person has not skipped it or asked to be
/// reminded later (updates-S18).
pub fn announces(s: &UpdateStatus) -> bool {
    matches!(s.state, UpdateState::Available(_) | UpdateState::Ready(_)) && !s.quiet
}

/// How long the fake world waits after Install and Relaunch before it quits (the real app quits at once).
pub const FAKE_QUIT_AFTER: std::time::Duration = std::time::Duration::from_millis(2500);

/// Starts the updater's part of the app: the Software Update window ([`desk_ui::updates::install`]), the tray's "Update Ready" item,
/// and the automatic check (at the start and every hour; the updater decides when one is due). A found update opens the window without
/// taking the keyboard.
pub fn wire(
    ctl: &std::rc::Rc<crate::app::Ctl>,
    updates: Arc<dyn Updates>,
    tray: Option<gpui::Entity<crate::tray_host::TrayHost>>,
    quit_after: std::time::Duration,
    cx: &mut gpui::App,
) {
    use desk_state::menubar::MenuBarAction;
    use gpui::AppContext as _;
    let driven = ctl.driven.clone();
    desk_ui::updates::install(
        Arc::new(Port(updates.clone())),
        // After Install and Relaunch the app leaves; the fake world waits a moment so "Installing…" can be seen.
        std::rc::Rc::new(move |cx| {
            if quit_after.is_zero() {
                cx.quit();
            } else {
                cx.spawn(async move |cx| {
                    cx.background_executor().timer(quit_after).await;
                    cx.update(|cx| cx.quit());
                })
                .detach();
            }
        }),
        std::rc::Rc::new(move |handle, focus, _| {
            *driven.borrow_mut() = Some(handle);
            if focus {
                desk_platform::host::set_dock_visible(true);
            }
        }),
        cx,
    );
    if let Some(tray) = tray {
        let updates = updates.clone();
        cx.spawn(async move |cx| {
            let rx = updates.changes();
            let mut shown: Option<Option<String>> = None;
            let mut status = updates.status().await;
            loop {
                let ready = ready_version(&status);
                if shown.as_ref() != Some(&ready) {
                    shown = Some(ready.clone());
                    tray.update(cx, |t, cx| {
                        t.act(MenuBarAction::UpdateReadyChanged(ready), cx)
                    });
                }
                match rx.recv().await {
                    Ok(next) => status = next,
                    Err(_) => break,
                }
            }
        })
        .detach();
    }
    let ctl = ctl.clone();
    cx.spawn(async move |cx| loop {
        let asked = updates.clone();
        let found = cx
            .background_spawn(async move { asked.check_if_due().await })
            .await;
        if let Ok(Some(status)) = found {
            if announces(&status) {
                let ctl = ctl.clone();
                cx.update(move |cx| ctl.show_update(desk_ui::updates::Show::Announce, cx));
            }
        }
        cx.background_executor().timer(ASK_EVERY).await;
    })
    .detach();
}

/// The Swift app's preferences file (its bundle id is the Rust app's), read only, never written.
pub const SWIFT_PREFERENCES: &str = "Library/Preferences/cx.castle.colima-desk.app.plist";

/// The Swift app's two Sparkle switches (`SUEnableAutomaticChecks`, `SUAutomaticallyUpdate`), so a person who turned automatic checks or
/// downloads off keeps them off after the hand-over (updates-S15; the updater uses them only when it has no `updates.json` yet). The Mac
/// only, read with `plutil` from the preferences file of the run's HOME; elsewhere, or with no file, nothing.
fn sparkle_seed(env: &AppEnv) -> Option<(Option<bool>, Option<bool>)> {
    if std::env::consts::OS != "macos" {
        return None;
    }
    let file = env.home.join(SWIFT_PREFERENCES);
    if !file.is_file() {
        return None;
    }
    let read = |key: &str| {
        let out = std::process::Command::new("/usr/bin/plutil")
            .args(["-extract", key, "raw", "-o", "-"])
            .arg(&file)
            .output()
            .ok()?;
        out.status
            .success()
            .then(|| sparkle_bool(&String::from_utf8_lossy(&out.stdout)))
            .flatten()
    };
    Some((
        read("SUEnableAutomaticChecks"),
        read("SUAutomaticallyUpdate"),
    ))
}

/// `plutil -extract <key> raw` prints a boolean as `true`/`false` (an integer as `1`/`0`).
fn sparkle_bool(raw: &str) -> Option<bool> {
    match raw.trim() {
        "true" | "1" | "YES" => Some(true),
        "false" | "0" | "NO" => Some(false),
        _ => None,
    }
}

/// The real engine (Velopack), found from the running executable.
pub fn real(env: &AppEnv) -> Arc<dyn Updates> {
    build(env, velopack_factory(desk_ui::about::app_version()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn case_updr_21_the_swift_apps_sparkle_switches_read_as_booleans() {
        assert_eq!(sparkle_bool("true\n"), Some(true));
        assert_eq!(sparkle_bool("false"), Some(false));
        assert_eq!(sparkle_bool("1"), Some(true));
        assert_eq!(sparkle_bool("0"), Some(false));
        assert_eq!(sparkle_bool(""), None);
        assert_eq!(sparkle_bool("maybe"), None);
    }
    use desk_update::{BackendFailure, Channel, FeedLocation, Release, UpdateBackend, UpdateState};
    use std::path::PathBuf;

    /// A backend over a feed folder: reads `releases.<channel>.json` the way the real feed lays it out and finds the newest `Version`
    /// above the installed one. No network, no package: a folder in a temporary place.
    struct FolderFeed {
        dir: PathBuf,
        installed: String,
    }

    impl UpdateBackend for FolderFeed {
        fn current_version(&self) -> String {
            self.installed.clone()
        }
        fn check(&self, channel: Channel) -> Result<Option<Release>, BackendFailure> {
            let file = self.dir.join(format!("releases.{}.json", channel.as_str()));
            let text = std::fs::read_to_string(&file).map_err(|_| BackendFailure::FeedMissing)?;
            let doc: serde_json::Value =
                serde_json::from_str(&text).map_err(|_| BackendFailure::Unverified)?;
            let newest = doc["Assets"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|a| a["Version"].as_str())
                .filter(|v| *v > self.installed.as_str())
                .max();
            Ok(newest.map(|v| Release {
                version: v.to_string(),
                notes_markdown: String::new(),
                notes_html: String::new(),
                size: 0,
            }))
        }
        fn download(
            &self,
            _r: &Release,
            _p: &dyn Fn(u8),
            _cancel: &desk_update::source::CancelFlag,
        ) -> Result<(), BackendFailure> {
            Ok(())
        }
        fn pending(&self) -> Option<Release> {
            None
        }
        fn apply(&self, _r: &Release, _restart: bool) -> Result<(), BackendFailure> {
            Ok(())
        }
    }

    fn app_env(dir: &std::path::Path, feed: &std::path::Path) -> AppEnv {
        AppEnv::from_vars(
            [
                ("HOME", dir.join("home")),
                ("XDG_CONFIG_HOME", dir.join("config")),
                ("COLIMA_DESK_UPDATE_FEED", feed.to_path_buf()),
            ]
            .into_iter()
            .map(|(k, v)| (k.to_string(), v.to_string_lossy().to_string()))
            .collect(),
        )
        .unwrap()
    }

    fn factory() -> BackendFactory {
        Arc::new(|location, _key| match location {
            FeedLocation::Dir(dir) => Ok(Box::new(FolderFeed {
                dir: dir.clone(),
                installed: "0.3.0".into(),
            }) as Box<dyn UpdateBackend>),
            _ => Err(BackendFailure::NotInstalled("a test".into())),
        })
    }

    #[test]
    fn case_wire_60_a_check_against_a_local_feed_finds_the_newer_version() {
        let dir = tempfile::tempdir().unwrap();
        let feed = dir.path().join("feed");
        std::fs::create_dir_all(&feed).unwrap();
        std::fs::write(
            feed.join("releases.stable.json"),
            r#"{"Assets":[{"Version":"0.3.0"},{"Version":"0.3.1"}]}"#,
        )
        .unwrap();
        let updates = build(&app_env(dir.path(), &feed), factory());
        let status = futures_lite::future::block_on(updates.check()).unwrap();
        // Automatic downloads are on by default, so a found update is downloaded at once (the stand-in engine has nothing to fetch).
        let found = status.state.release().map(|r| r.version.clone());
        assert_eq!(found.as_deref(), Some("0.3.1"), "{:?}", status.state);
        // The feed address is a setting: it was kept in updates.json.
        let saved =
            std::fs::read_to_string(dir.path().join("config/colima-desk/updates.json")).unwrap();
        assert!(saved.contains("feed"), "{saved}");
    }

    #[test]
    fn case_wire_61_a_feed_with_nothing_newer_says_up_to_date() {
        let dir = tempfile::tempdir().unwrap();
        let feed = dir.path().join("feed");
        std::fs::create_dir_all(&feed).unwrap();
        std::fs::write(
            feed.join("releases.stable.json"),
            r#"{"Assets":[{"Version":"0.3.0"}]}"#,
        )
        .unwrap();
        let updates = build(&app_env(dir.path(), &feed), factory());
        let status = futures_lite::future::block_on(updates.check()).unwrap();
        assert!(matches!(status.state, UpdateState::UpToDate));
    }

    #[test]
    fn case_wire_62_an_unreadable_feed_is_said_in_words_not_a_crash() {
        let dir = tempfile::tempdir().unwrap();
        let feed = dir.path().join("feed");
        std::fs::create_dir_all(&feed).unwrap();
        let updates = build(&app_env(dir.path(), &feed), factory());
        let result = futures_lite::future::block_on(updates.check());
        assert!(result.is_err(), "{result:?}");
    }
}

#[cfg(test)]
mod window_tests {
    use super::*;
    use desk_ui::updates::{self, Act, Screen, Show, UpdateHub, UpdateView};
    use desk_update::{FakeUpdates, Release as FakeRelease};
    use gpui::{TestAppContext, WindowHandle};
    use std::cell::Cell;
    use std::rc::Rc;
    use std::time::Duration;

    struct Rig {
        fake: Arc<FakeUpdates>,
        quits: Rc<Cell<u32>>,
    }

    /// The window over the scripted fake updater: `env` says what the fake world's run would say.
    fn rig(cx: &mut TestAppContext, env: &'static [(&'static str, &'static str)]) -> Rig {
        castle_kit::test_id::enable();
        cx.executor().allow_parking();
        let fake = Arc::new(FakeUpdates::from_env("0.3.1", move |k| {
            env.iter()
                .find(|(n, _)| *n == k)
                .map(|(_, v)| v.to_string())
        }));
        let quits = Rc::new(Cell::new(0));
        let q = quits.clone();
        let port: Arc<dyn UpdatesPort> = Arc::new(Port(fake.clone()));
        cx.update(|cx| {
            cx.set_global(castle_kit::Theme::new(castle_tokens::Appearance::Light));
            desk_ui::init(cx, castle_tokens::Appearance::Light).expect("the kit starts");
            updates::install(
                port,
                Rc::new(move |_| q.set(q.get() + 1)),
                Rc::new(|_, _, _| {}),
                cx,
            );
        });
        Rig { fake, quits }
    }

    fn window(cx: &mut TestAppContext) -> WindowHandle<UpdateView> {
        cx.update(|cx| cx.global::<UpdateHub>().clone().window(cx))
            .expect("the update window is open")
    }

    fn screen(cx: &mut TestAppContext) -> Screen {
        let w = window(cx);
        w.read_with(cx, |v, _| v.screen()).unwrap()
    }

    fn act(cx: &mut TestAppContext, a: Act) {
        let w = window(cx);
        w.update(cx, |v, window, cx| v.act(a, window, cx)).unwrap();
    }

    /// Runs the app until `done` says so (the fake's checks and downloads run on threads).
    fn settle(cx: &mut TestAppContext, done: impl Fn(&mut TestAppContext) -> bool) {
        for _ in 0..400 {
            cx.run_until_parked();
            if done(cx) {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("the window did not settle: {:?}", {
            let w = cx.update(|cx| cx.global::<UpdateHub>().clone().window(cx));
            w.map(|w| w.read_with(cx, |v, _| v.screen()).unwrap())
        });
    }

    fn open_count(cx: &mut TestAppContext) -> usize {
        cx.update(|cx| {
            cx.windows()
                .iter()
                .filter(|w| w.downcast::<UpdateView>().is_some())
                .count()
        })
    }

    #[gpui::test]
    fn case_updr_29_found_install_downloading_ready_and_one_window(cx: &mut TestAppContext) {
        let r = rig(
            cx,
            &[
                ("COLIMA_DESK_FAKE_UPDATE", "0.3.2"),
                ("COLIMA_DESK_FAKE_UPDATE_PACE_MS", "300"),
            ],
        );
        // an automatic check finds it
        let found = futures_lite::future::block_on(r.fake.check_if_due())
            .unwrap()
            .unwrap();
        assert!(announces(&found));
        cx.update(|cx| updates::show(Show::Announce, cx));
        settle(cx, |cx| open_count(cx) == 1);
        let Screen::Found {
            release,
            current,
            auto_download,
        } = screen(cx)
        else {
            panic!("found")
        };
        assert_eq!(
            (release.version.as_str(), current.as_str()),
            ("0.3.2", "0.3.1")
        );
        assert!(!auto_download);
        // another ask (the menu, Settings, the tray) never makes a second window
        cx.update(|cx| updates::show(Show::Check, cx));
        cx.update(|cx| updates::show(Show::Current, cx));
        cx.run_until_parked();
        assert_eq!(open_count(cx), 1, "one window, reused");
        assert!(
            matches!(screen(cx), Screen::Found { .. }),
            "an update that is found is not asked about again"
        );
        // Install Update: downloading with progress, then ready
        act(cx, Act::Install);
        settle(cx, |cx| matches!(screen(cx), Screen::Downloading { .. }));
        settle(cx, |cx| matches!(screen(cx), Screen::Ready { .. }));
        let Screen::Ready { release, .. } = screen(cx) else {
            panic!()
        };
        assert_eq!(release.version, "0.3.2");
        // Install and Relaunch: the updater applies and the app leaves
        assert_eq!(r.quits.get(), 0);
        act(cx, Act::InstallAndRelaunch);
        settle(cx, |_| r.quits.get() == 1);
        assert!(matches!(
            futures_lite::future::block_on(r.fake.status()).state,
            desk_update::UpdateState::Applying(_)
        ));
    }

    /// The window's bounds after it drew the screen it shows now.
    fn drawn_bounds(cx: &mut TestAppContext) -> gpui::Bounds<gpui::Pixels> {
        let w = window(cx);
        gpui::AppContext::update_window(cx, w.into(), |_, window, cx| {
            window.draw(cx).clear(cx);
            window.bounds()
        })
        .unwrap()
    }

    #[gpui::test]
    fn case_updr_47_the_window_is_as_big_as_its_screen_and_keeps_its_corner(
        cx: &mut TestAppContext,
    ) {
        let r = rig(
            cx,
            &[
                ("COLIMA_DESK_FAKE_UPDATE", "0.3.2"),
                ("COLIMA_DESK_FAKE_UPDATE_PACE_MS", "300"),
            ],
        );
        let _ = futures_lite::future::block_on(r.fake.check_if_due());
        cx.update(|cx| updates::show(Show::Announce, cx));
        settle(cx, |cx| open_count(cx) == 1);
        // update found: the tall window, with room for the notes
        let found = drawn_bounds(cx);
        assert_eq!(
            (f32::from(found.size.width), f32::from(found.size.height)),
            (560.0, 420.0)
        );
        // Install Update: downloading is a small window (420 wide, the height of its content), at the same place
        act(cx, Act::Install);
        settle(cx, |cx| matches!(screen(cx), Screen::Downloading { .. }));
        let downloading = drawn_bounds(cx);
        assert_eq!(f32::from(downloading.size.width), 420.0);
        assert!(
            f32::from(downloading.size.height) < 200.0,
            "{downloading:?}"
        );
        assert_eq!(
            downloading.origin, found.origin,
            "the top-left corner stays"
        );
        // ready: the small window again, the height its own words need
        settle(cx, |cx| matches!(screen(cx), Screen::Ready { .. }));
        let ready = drawn_bounds(cx);
        assert_eq!(f32::from(ready.size.width), 420.0);
        assert!(f32::from(ready.size.height) < 200.0, "{ready:?}");
        assert_eq!(ready.origin, found.origin);
        // drawing again asks for nothing more
        assert_eq!(drawn_bounds(cx).size, ready.size);
    }

    #[gpui::test]
    fn case_updr_29_a_manual_check_ends_up_to_date_and_ok_closes(cx: &mut TestAppContext) {
        let r = rig(cx, &[("COLIMA_DESK_FAKE_UPDATE_CHECK_MS", "200")]);
        cx.update(|cx| updates::show(Show::Check, cx));
        settle(cx, |cx| open_count(cx) == 1);
        assert_eq!(screen(cx), Screen::Checking);
        settle(cx, |cx| matches!(screen(cx), Screen::UpToDate { .. }));
        assert_eq!(
            screen(cx),
            Screen::UpToDate {
                current: "0.3.1".into()
            }
        );
        assert_eq!(screen(cx).default_act(), Some(Act::Ok));
        act(cx, Act::Ok);
        cx.run_until_parked();
        assert_eq!(open_count(cx), 0);
        // an automatic check that finds nothing never opens it
        assert!(futures_lite::future::block_on(r.fake.check_if_due())
            .unwrap()
            .is_none());
    }

    #[gpui::test]
    fn case_updr_29_a_failed_check_is_an_error_screen_only_when_asked_for(cx: &mut TestAppContext) {
        let r = rig(cx, &[("COLIMA_DESK_FAKE_UPDATE_FAIL", "check")]);
        // the automatic check fails: nothing opens
        assert!(futures_lite::future::block_on(r.fake.check_if_due()).is_err());
        assert_eq!(open_count(cx), 0);
        // the manual one says it in a sentence and a hint
        cx.update(|cx| updates::show(Show::Check, cx));
        settle(cx, |cx| matches!(screen(cx), Screen::Error(_)));
        let Screen::Error(p) = screen(cx) else {
            panic!()
        };
        assert_eq!(p.message, "Could not reach the update server");
        assert_eq!(
            p.hint.as_deref(),
            Some("Check your connection and try again")
        );
        act(cx, Act::Ok);
        cx.run_until_parked();
        assert_eq!(open_count(cx), 0);
    }

    #[gpui::test]
    fn case_updr_29_a_copy_that_cannot_update_says_why(cx: &mut TestAppContext) {
        let _r = rig(cx, &[("COLIMA_DESK_FAKE_UPDATE_FAIL", "off")]);
        cx.update(|cx| updates::show(Show::Check, cx));
        settle(cx, |cx| open_count(cx) == 1);
        assert_eq!(
            screen(cx),
            Screen::Off {
                reason: "This copy of Colima Desk does not update itself".into()
            }
        );
        assert_eq!(
            screen(cx).message().as_deref(),
            Some("This copy of Colima Desk does not update itself.")
        );
    }

    #[gpui::test]
    fn case_updr_29_a_failed_download_and_a_failed_apply_show_their_error(cx: &mut TestAppContext) {
        let _r = rig(
            cx,
            &[
                ("COLIMA_DESK_FAKE_UPDATE", "0.3.2"),
                ("COLIMA_DESK_FAKE_UPDATE_FAIL", "download"),
            ],
        );
        cx.update(|cx| updates::show(Show::Check, cx));
        settle(cx, |cx| {
            open_count(cx) == 1 && matches!(screen(cx), Screen::Found { .. })
        });
        act(cx, Act::Install);
        settle(cx, |cx| matches!(screen(cx), Screen::Error(_)));
        let Screen::Error(p) = screen(cx) else {
            panic!()
        };
        assert_eq!(p.message, "The downloaded update is damaged");
        // an apply that fails keeps the app running and says so
        let r2 = rig(
            cx,
            &[
                ("COLIMA_DESK_FAKE_UPDATE", "0.3.2"),
                ("COLIMA_DESK_FAKE_UPDATE_FAIL", "apply"),
                ("COLIMA_DESK_FAKE_UPDATE_DOWNLOADS", "1"),
            ],
        );
        cx.update(|cx| {
            if let Some(w) = cx.global::<UpdateHub>().clone().window(cx) {
                let _ = w.update(cx, |_, window, _| window.remove_window());
            }
        });
        let found = futures_lite::future::block_on(r2.fake.check_if_due())
            .unwrap()
            .unwrap();
        assert!(found.state.release().is_some());
        cx.update(|cx| updates::show(Show::Announce, cx));
        settle(cx, |cx| matches!(screen(cx), Screen::Ready { .. }));
        act(cx, Act::InstallAndRelaunch);
        settle(cx, |cx| matches!(screen(cx), Screen::Error(_)));
        assert_eq!(r2.quits.get(), 0, "the app did not quit");
    }

    #[gpui::test]
    fn case_updr_30_skip_closes_the_window_and_quiets_the_next_automatic_check(
        cx: &mut TestAppContext,
    ) {
        let r = rig(cx, &[("COLIMA_DESK_FAKE_UPDATE", "0.3.2")]);
        let found = futures_lite::future::block_on(r.fake.check_if_due())
            .unwrap()
            .unwrap();
        assert!(announces(&found));
        cx.update(|cx| updates::show(Show::Announce, cx));
        settle(cx, |cx| open_count(cx) == 1);
        act(cx, Act::Skip);
        settle(cx, |cx| open_count(cx) == 0);
        let status = futures_lite::future::block_on(r.fake.status());
        assert_eq!(status.skipped_version.as_deref(), Some("0.3.2"));
        assert!(
            status.quiet && !announces(&status),
            "an automatic check stays quiet"
        );
        // a manual check still shows it
        cx.update(|cx| updates::show(Show::Check, cx));
        settle(cx, |cx| {
            open_count(cx) == 1 && matches!(screen(cx), Screen::Found { .. })
        });
    }

    #[gpui::test]
    fn case_updr_30_remind_me_later_closes_the_window_and_is_quiet_for_a_day(
        cx: &mut TestAppContext,
    ) {
        let r2 = rig(cx, &[("COLIMA_DESK_FAKE_UPDATE", "0.3.2")]);
        cx.update(|cx| updates::show(Show::Check, cx));
        settle(cx, |cx| matches!(screen(cx), Screen::Found { .. }));
        act(cx, Act::Remind);
        settle(cx, |cx| open_count(cx) == 0);
        let status = futures_lite::future::block_on(r2.fake.status());
        assert!(status.remind_after.is_some() && status.quiet && !announces(&status));
    }

    #[gpui::test]
    fn case_updr_30_cancel_goes_back_to_found_and_the_box_is_the_download_switch(
        cx: &mut TestAppContext,
    ) {
        let r = rig(
            cx,
            &[
                ("COLIMA_DESK_FAKE_UPDATE", "0.3.2"),
                ("COLIMA_DESK_FAKE_UPDATE_PACE_MS", "30000"),
            ],
        );
        cx.update(|cx| updates::show(Show::Check, cx));
        settle(cx, |cx| matches!(screen(cx), Screen::Found { .. }));
        let w = window(cx);
        // the checkbox is "Download updates automatically"
        w.update(cx, |v, _, cx| v.set_auto_download_for_test(true, cx))
            .unwrap();
        settle(cx, |_| {
            futures_lite::future::block_on(r.fake.status()).automatic_downloads
        });
        w.update(cx, |v, _, cx| v.set_auto_download_for_test(false, cx))
            .unwrap();
        settle(cx, |_| {
            !futures_lite::future::block_on(r.fake.status()).automatic_downloads
        });
        act(cx, Act::Install);
        settle(cx, |cx| matches!(screen(cx), Screen::Downloading { .. }));
        act(cx, Act::Cancel);
        settle(cx, |cx| matches!(screen(cx), Screen::Found { .. }));
        assert!(matches!(
            futures_lite::future::block_on(r.fake.status()).state,
            desk_update::UpdateState::Available(FakeRelease { .. })
        ));
    }

    #[gpui::test]
    fn case_updr_30_the_tray_item_and_the_announce_rule(cx: &mut TestAppContext) {
        let r = rig(
            cx,
            &[
                ("COLIMA_DESK_FAKE_UPDATE", "0.3.2"),
                ("COLIMA_DESK_FAKE_UPDATE_DOWNLOADS", "1"),
            ],
        );
        let status = futures_lite::future::block_on(r.fake.check_if_due())
            .unwrap()
            .unwrap();
        assert_eq!(ready_version(&status).as_deref(), Some("0.3.2"));
        // the window opens at Ready, and "Current" (the tray's item) opens the same window
        cx.update(|cx| updates::show(Show::Current, cx));
        settle(cx, |cx| open_count(cx) == 1);
        assert!(matches!(screen(cx), Screen::Ready { .. }));
        let mut up_to_date = status.clone();
        up_to_date.state = desk_update::UpdateState::UpToDate;
        assert_eq!(ready_version(&up_to_date), None);
        assert!(!announces(&up_to_date));
    }
}
