//! In-process fakes: [`ScriptedBackend`] (the engine, for the state machine's tests) and [`FakeUpdates`] (the client, for the pages'
//! pictures and tests). No file, no network, no thread: deterministic.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_channel::Receiver;
use async_trait::async_trait;

use crate::backend::{BackendFailure, Release, UpdateBackend};
use crate::client::{on_worker, Broadcast, Updates};
use crate::error::{UpdateError, UpdateResult};
use crate::feed::Channel;
use crate::updater::{UpdateState, UpdateStatus};

/// An engine that answers from a script and remembers what it was asked.
#[derive(Default)]
pub struct ScriptedBackend {
    pub version: String,
    inner: Mutex<Script>,
}

#[derive(Default)]
struct Script {
    checks: VecDeque<Result<Option<Release>, BackendFailure>>,
    downloads: VecDeque<Result<(), BackendFailure>>,
    applies: VecDeque<Result<(), BackendFailure>>,
    pending: Option<Release>,
    calls: Vec<String>,
}

impl ScriptedBackend {
    pub fn new(version: &str) -> Arc<Self> {
        Arc::new(Self {
            version: version.to_string(),
            inner: Mutex::default(),
        })
    }

    pub fn push_check(&self, result: Result<Option<Release>, BackendFailure>) {
        self.inner.lock().unwrap().checks.push_back(result);
    }

    pub fn push_download(&self, result: Result<(), BackendFailure>) {
        self.inner.lock().unwrap().downloads.push_back(result);
    }

    pub fn push_apply(&self, result: Result<(), BackendFailure>) {
        self.inner.lock().unwrap().applies.push_back(result);
    }

    pub fn set_pending(&self, release: Option<Release>) {
        self.inner.lock().unwrap().pending = release;
    }

    /// What was asked, in order: "check stable", "download 0.3.1", "apply 0.3.1 restart", "apply 0.3.1 quit".
    pub fn calls(&self) -> Vec<String> {
        self.inner.lock().unwrap().calls.clone()
    }
}

impl UpdateBackend for Arc<ScriptedBackend> {
    fn current_version(&self) -> String {
        self.version.clone()
    }

    fn check(&self, channel: Channel) -> Result<Option<Release>, BackendFailure> {
        let mut inner = self.inner.lock().unwrap();
        inner.calls.push(format!("check {}", channel.as_str()));
        inner.checks.pop_front().unwrap_or(Ok(None))
    }

    fn download(
        &self,
        release: &Release,
        progress: &dyn Fn(u8),
        cancel: &crate::source::CancelFlag,
    ) -> Result<(), BackendFailure> {
        if cancel.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(BackendFailure::Cancelled);
        }
        let result = {
            let mut inner = self.inner.lock().unwrap();
            inner.calls.push(format!("download {}", release.version));
            inner.downloads.pop_front().unwrap_or(Ok(()))
        };
        if result.is_ok() {
            for percent in [0, 40, 100] {
                progress(percent);
            }
            self.inner.lock().unwrap().pending = Some(release.clone());
        }
        result
    }

    fn pending(&self) -> Option<Release> {
        self.inner.lock().unwrap().pending.clone()
    }

    fn apply(&self, release: &Release, restart: bool) -> Result<(), BackendFailure> {
        let mut inner = self.inner.lock().unwrap();
        inner.calls.push(format!(
            "apply {} {}",
            release.version,
            if restart { "restart" } else { "quit" }
        ));
        inner.applies.pop_front().unwrap_or(Ok(()))
    }
}

/// The release the fakes offer.
pub fn sample_release(version: &str) -> Release {
    Release {
        version: version.to_string(),
        notes_markdown: "## What's new\n\n- A faster Containers page\n- Updates through Velopack\n- Fixes: the tray menu on GNOME, and [the release notes](https://github.com/manlybeachlabs/colima-desk/releases) open in your browser"
            .to_string(),
        notes_html: "<h2>What's new</h2><ul><li>A faster Containers page</li><li>Updates through Velopack</li></ul>"
            .to_string(),
        size: 18_900_000,
    }
}

/// A status for the pages to draw, one per state they show.
pub fn sample_status(state: UpdateState) -> UpdateStatus {
    UpdateStatus {
        can_update: true,
        reason: None,
        automatic_checks: true,
        automatic_downloads: true,
        channel: Channel::Stable,
        feed_url: String::new(),
        last_checked: Some(1_797_000_000),
        current_version: "0.3.0".to_string(),
        state,
        skipped_version: None,
        remind_after: None,
        quiet: false,
        needs_admin: false,
    }
}

/// The off copy of updates-S05.
pub fn sample_off_status() -> UpdateStatus {
    UpdateStatus {
        can_update: false,
        reason: Some(crate::words::CANNOT_UPDATE.to_string()),
        automatic_checks: false,
        automatic_downloads: false,
        last_checked: None,
        ..sample_status(UpdateState::Idle)
    }
}

/// How a scripted [`FakeUpdates`] behaves besides the status it starts with.
#[derive(Clone)]
pub struct FakeScript {
    /// What a check finds.
    pub finds: Result<Option<Release>, UpdateError>,
    /// A download fails with this after 40 percent.
    pub download_error: Option<UpdateError>,
    /// Install and Relaunch fails with this.
    pub apply_error: Option<UpdateError>,
    /// How long a whole download takes, in steps of a tenth (zero: at once).
    pub pace: Duration,
    /// How long a check shows "Checking…" (zero: no pause).
    pub check_delay: Duration,
    /// The automatic check at launch (the first `check_if_due`) happens once.
    pub auto_check: bool,
}

impl Default for FakeScript {
    fn default() -> Self {
        Self {
            finds: Ok(None),
            download_error: None,
            apply_error: None,
            pace: Duration::ZERO,
            check_delay: Duration::ZERO,
            auto_check: false,
        }
    }
}

struct Inner {
    status: Mutex<UpdateStatus>,
    script: Mutex<FakeScript>,
    broadcast: Broadcast,
    cancel: AtomicBool,
    clock: Box<dyn Fn() -> i64 + Send + Sync>,
}

impl Inner {
    fn set(&self, edit: impl FnOnce(&mut UpdateStatus)) -> UpdateStatus {
        let mut status = self.status.lock().unwrap();
        edit(&mut status);
        let now = (self.clock)();
        status.quiet = status.state.release().is_some_and(|r| {
            crate::settings::is_quiet(
                status.skipped_version.as_deref(),
                status.remind_after,
                &r.version,
                now,
            )
        });
        self.broadcast.send(&status);
        status.clone()
    }

    fn guard(&self) -> UpdateResult<()> {
        let status = self.status.lock().unwrap();
        if status.can_update {
            Ok(())
        } else {
            Err(UpdateError::updates_off(
                status
                    .reason
                    .as_deref()
                    .unwrap_or(crate::words::CANNOT_UPDATE),
            ))
        }
    }

    fn release(&self) -> UpdateResult<Release> {
        self.status
            .lock()
            .unwrap()
            .state
            .release()
            .cloned()
            .ok_or_else(UpdateError::not_ready)
    }

    /// A check, manual or automatic (an automatic one does not download a release the person put off).
    fn check_blocking(&self, automatic: bool) -> UpdateResult<UpdateStatus> {
        self.guard()?;
        let busy = matches!(
            self.status.lock().unwrap().state,
            UpdateState::Downloading { .. } | UpdateState::Applying(_) | UpdateState::Ready(_)
        );
        if busy {
            return Ok(self.status.lock().unwrap().clone());
        }
        let script = self.script.lock().unwrap().clone();
        self.set(|s| s.state = UpdateState::Checking);
        if !script.check_delay.is_zero() {
            std::thread::sleep(script.check_delay);
        }
        let now = (self.clock)();
        match script.finds {
            Ok(Some(release)) => {
                let status = self.set(|s| {
                    s.last_checked = Some(now);
                    s.state = UpdateState::Available(release);
                });
                if status.automatic_downloads && !(automatic && status.quiet) {
                    return self.download_blocking();
                }
                Ok(status)
            }
            Ok(None) => Ok(self.set(|s| {
                s.last_checked = Some(now);
                s.state = UpdateState::UpToDate;
            })),
            Err(error) => {
                self.set(|s| s.state = UpdateState::Failed(error.clone()));
                Err(error)
            }
        }
    }

    fn download_blocking(&self) -> UpdateResult<UpdateStatus> {
        self.guard()?;
        let release = self.release()?;
        if matches!(
            self.status.lock().unwrap().state,
            UpdateState::Ready(_) | UpdateState::Applying(_)
        ) {
            return Ok(self.status.lock().unwrap().clone());
        }
        let script = self.script.lock().unwrap().clone();
        self.cancel.store(false, Ordering::SeqCst);
        self.set(|s| {
            s.state = UpdateState::Downloading {
                release: release.clone(),
                percent: 0,
            }
        });
        for step in 1..=10u8 {
            if !script.pace.is_zero() {
                std::thread::sleep(script.pace / 10);
            }
            if self.cancel.swap(false, Ordering::SeqCst) {
                return Ok(self.status.lock().unwrap().clone());
            }
            if step == 4 {
                if let Some(error) = &script.download_error {
                    self.set(|s| s.state = UpdateState::Failed(error.clone()));
                    return Err(error.clone());
                }
            }
            if step < 10 {
                self.set(|s| {
                    s.state = UpdateState::Downloading {
                        release: release.clone(),
                        percent: step * 10,
                    }
                });
            }
        }
        Ok(self.set(|s| s.state = UpdateState::Ready(release)))
    }
}

/// The client of the fake world: a status that the person's actions change in the obvious way, with nothing underneath. A script
/// ([`FakeScript`], or [`FakeUpdates::from_env`]) gives it what a check finds, a pace, and failures, so a flow can walk the window through
/// every state; it keeps Skip and Remind in memory only.
pub struct FakeUpdates {
    inner: Arc<Inner>,
    /// The automatic check at launch has not happened yet.
    auto_pending: AtomicBool,
}

impl FakeUpdates {
    pub fn new(status: UpdateStatus, finds: Result<Option<Release>, UpdateError>) -> Self {
        Self::scripted(
            status,
            FakeScript {
                finds,
                ..FakeScript::default()
            },
        )
    }

    pub fn scripted(status: UpdateStatus, script: FakeScript) -> Self {
        let auto = script.auto_check;
        Self {
            inner: Arc::new(Inner {
                status: Mutex::new(status),
                script: Mutex::new(script),
                broadcast: Broadcast::default(),
                cancel: AtomicBool::new(false),
                clock: Box::new(|| {
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_secs() as i64)
                        .unwrap_or(0)
                }),
            }),
            auto_pending: AtomicBool::new(auto),
        }
    }

    /// The fake world's updater, from the environment of a test run (`get` reads a variable): a run says "an update 0.3.2 is available"
    /// with `COLIMA_DESK_FAKE_UPDATE=0.3.2`. Without it the copy is up to date and nothing happens by itself.
    ///
    /// - `COLIMA_DESK_FAKE_UPDATE=<version>`: a check finds it, and the automatic check at launch does
    /// - `COLIMA_DESK_FAKE_UPDATE_CURRENT=<version>`: the version this copy is (default `current`)
    /// - `COLIMA_DESK_FAKE_UPDATE_DOWNLOADS=1`: "Download updates automatically" is on (default off, so Install Update is pressed)
    /// - `COLIMA_DESK_FAKE_UPDATE_PACE_MS=<ms>`: a download takes this long (default 0)
    /// - `COLIMA_DESK_FAKE_UPDATE_CHECK_MS=<ms>`: a check shows "Checking…" this long (default 0)
    /// - `COLIMA_DESK_FAKE_UPDATE_FAIL=check|download|apply|off`: that step fails (`off`: this copy cannot update)
    /// - `COLIMA_DESK_FAKE_UPDATE_NOTES=<text>`: the release notes (markdown)
    pub fn from_env(current: &str, get: impl Fn(&str) -> Option<String>) -> Self {
        let var = |name: &str| get(name).filter(|v| !v.trim().is_empty());
        let ms = |name: &str| {
            var(name)
                .and_then(|v| v.trim().parse::<u64>().ok())
                .map(Duration::from_millis)
                .unwrap_or_default()
        };
        let current = var("COLIMA_DESK_FAKE_UPDATE_CURRENT").unwrap_or_else(|| current.to_string());
        let fail = var("COLIMA_DESK_FAKE_UPDATE_FAIL");
        let mut status = sample_status(UpdateState::Idle);
        status.current_version = current;
        status.automatic_downloads =
            var("COLIMA_DESK_FAKE_UPDATE_DOWNLOADS").is_some_and(|v| v == "1");
        status.last_checked = None;
        if fail.as_deref() == Some("off") {
            let off = sample_off_status();
            return Self::scripted(
                UpdateStatus {
                    current_version: status.current_version,
                    ..off
                },
                FakeScript {
                    finds: Err(UpdateError::updates_off(crate::words::CANNOT_UPDATE)),
                    ..FakeScript::default()
                },
            );
        }
        let release = var("COLIMA_DESK_FAKE_UPDATE")
            .filter(|v| v != "none")
            .map(|v| {
                let mut r = sample_release(&v);
                if let Some(notes) = var("COLIMA_DESK_FAKE_UPDATE_NOTES") {
                    r.notes_markdown = notes;
                }
                r
            });
        let finds = if fail.as_deref() == Some("check") {
            Err(UpdateError::unreachable())
        } else {
            Ok(release.clone())
        };
        Self::scripted(
            status,
            FakeScript {
                finds,
                download_error: (fail.as_deref() == Some("download")).then(UpdateError::damaged),
                apply_error: (fail.as_deref() == Some("apply")).then(UpdateError::apply_failed),
                pace: ms("COLIMA_DESK_FAKE_UPDATE_PACE_MS"),
                check_delay: ms("COLIMA_DESK_FAKE_UPDATE_CHECK_MS"),
                auto_check: release.is_some() || fail.as_deref() == Some("check"),
            },
        )
    }

    /// Up to date, and a check finds nothing newer.
    pub fn up_to_date() -> Self {
        Self::new(sample_status(UpdateState::UpToDate), Ok(None))
    }

    /// A newer version is waiting.
    pub fn available() -> Self {
        let release = sample_release("0.3.1");
        Self::new(
            sample_status(UpdateState::Available(release.clone())),
            Ok(Some(release)),
        )
    }

    /// A copy that cannot update.
    pub fn off() -> Self {
        Self::new(
            sample_off_status(),
            Err(UpdateError::updates_off(crate::words::CANNOT_UPDATE)),
        )
    }

    fn set(&self, edit: impl FnOnce(&mut UpdateStatus)) -> UpdateStatus {
        self.inner.set(edit)
    }
}

#[async_trait]
impl Updates for FakeUpdates {
    async fn status(&self) -> UpdateStatus {
        self.inner.status.lock().unwrap().clone()
    }

    async fn check(&self) -> UpdateResult<UpdateStatus> {
        let inner = self.inner.clone();
        on_worker(move || inner.check_blocking(false)).await
    }

    async fn check_if_due(&self) -> UpdateResult<Option<UpdateStatus>> {
        if !self.auto_pending.swap(false, Ordering::SeqCst) {
            return Ok(None);
        }
        let inner = self.inner.clone();
        on_worker(move || inner.check_blocking(true).map(Some)).await
    }

    async fn skip_version(&self, version: &str) -> UpdateResult<UpdateStatus> {
        self.inner.guard()?;
        let version = version.to_string();
        Ok(self.set(|s| s.skipped_version = Some(version)))
    }

    async fn remind_later(&self) -> UpdateResult<UpdateStatus> {
        self.inner.guard()?;
        let until = (self.inner.clock)() + crate::settings::REMIND_AFTER_SECS;
        Ok(self.set(|s| s.remind_after = Some(until)))
    }

    async fn cancel_download(&self) -> UpdateResult<UpdateStatus> {
        let release = match self.inner.status.lock().unwrap().state.clone() {
            UpdateState::Downloading { release, .. } => release,
            _ => return Ok(self.inner.status.lock().unwrap().clone()),
        };
        self.inner.cancel.store(true, Ordering::SeqCst);
        Ok(self.set(|s| s.state = UpdateState::Available(release)))
    }

    async fn download(&self) -> UpdateResult<UpdateStatus> {
        let inner = self.inner.clone();
        on_worker(move || inner.download_blocking()).await
    }

    async fn install_and_restart(&self) -> UpdateResult<()> {
        self.inner.guard()?;
        let release = self.inner.release()?;
        if let Some(error) = self.inner.script.lock().unwrap().apply_error.clone() {
            self.set(|s| s.state = UpdateState::Failed(error.clone()));
            return Err(error);
        }
        self.set(|s| s.state = UpdateState::Applying(release));
        Ok(())
    }

    async fn apply_on_quit(&self) -> UpdateResult<bool> {
        Ok(false)
    }

    async fn set_automatic_checks(&self, on: bool) -> UpdateResult<UpdateStatus> {
        self.inner.guard()?;
        Ok(self.set(|s| s.automatic_checks = on))
    }

    async fn set_automatic_downloads(&self, on: bool) -> UpdateResult<UpdateStatus> {
        self.inner.guard()?;
        Ok(self.set(|s| s.automatic_downloads = on))
    }

    async fn set_channel(&self, channel: Channel) -> UpdateResult<UpdateStatus> {
        self.inner.guard()?;
        Ok(self.set(|s| s.channel = channel))
    }

    async fn set_feed_address(&self, text: &str) -> UpdateResult<UpdateStatus> {
        self.inner.guard()?;
        let text = text.trim().to_string();
        crate::feed::FeedLocation::parse(&text)
            .map(|_| ())
            .or_else(|why| {
                if text.is_empty() {
                    Ok(())
                } else {
                    Err(UpdateError::bad_feed_address(&why))
                }
            })?;
        Ok(self.set(|s| s.feed_url = text))
    }

    fn changes(&self) -> Receiver<UpdateStatus> {
        self.inner.broadcast.subscribe()
    }
}
