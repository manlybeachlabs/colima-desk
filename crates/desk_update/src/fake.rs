//! In-process fakes: [`ScriptedBackend`] (the engine, for the state machine's tests) and [`FakeUpdates`] (the client, for the pages'
//! pictures and tests). No file, no network, no thread: deterministic.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use async_channel::Receiver;
use async_trait::async_trait;

use crate::backend::{BackendFailure, Release, UpdateBackend};
use crate::client::{Broadcast, Updates};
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

    fn download(&self, release: &Release, progress: &dyn Fn(u8)) -> Result<(), BackendFailure> {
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
        notes_markdown: "- A faster Containers page\n- Updates through Velopack".to_string(),
        notes_html: "<ul><li>A faster Containers page</li><li>Updates through Velopack</li></ul>"
            .to_string(),
        size: 48_000_000,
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

/// The client of the fake world: a status that the person's actions change in the obvious way, with nothing underneath.
pub struct FakeUpdates {
    status: Mutex<UpdateStatus>,
    /// What a check finds.
    finds: Mutex<Result<Option<Release>, UpdateError>>,
    broadcast: Broadcast,
}

impl FakeUpdates {
    pub fn new(status: UpdateStatus, finds: Result<Option<Release>, UpdateError>) -> Self {
        Self {
            status: Mutex::new(status),
            finds: Mutex::new(finds),
            broadcast: Broadcast::default(),
        }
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
        let mut status = self.status.lock().unwrap();
        edit(&mut status);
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
}

#[async_trait]
impl Updates for FakeUpdates {
    async fn status(&self) -> UpdateStatus {
        self.status.lock().unwrap().clone()
    }

    async fn check(&self) -> UpdateResult<UpdateStatus> {
        self.guard()?;
        let finds = self.finds.lock().unwrap().clone();
        match finds {
            Ok(Some(release)) => Ok(self.set(|s| s.state = UpdateState::Available(release))),
            Ok(None) => Ok(self.set(|s| s.state = UpdateState::UpToDate)),
            Err(error) => {
                self.set(|s| s.state = UpdateState::Failed(error.clone()));
                Err(error)
            }
        }
    }

    async fn check_if_due(&self) -> UpdateResult<Option<UpdateStatus>> {
        Ok(None)
    }

    async fn download(&self) -> UpdateResult<UpdateStatus> {
        self.guard()?;
        let release = self
            .status
            .lock()
            .unwrap()
            .state
            .release()
            .cloned()
            .ok_or_else(UpdateError::not_ready)?;
        Ok(self.set(|s| s.state = UpdateState::Ready(release)))
    }

    async fn install_and_restart(&self) -> UpdateResult<()> {
        self.guard()?;
        let release = self
            .status
            .lock()
            .unwrap()
            .state
            .release()
            .cloned()
            .ok_or_else(UpdateError::not_ready)?;
        self.set(|s| s.state = UpdateState::Applying(release));
        Ok(())
    }

    async fn apply_on_quit(&self) -> UpdateResult<bool> {
        Ok(false)
    }

    async fn set_automatic_checks(&self, on: bool) -> UpdateResult<UpdateStatus> {
        self.guard()?;
        Ok(self.set(|s| s.automatic_checks = on))
    }

    async fn set_automatic_downloads(&self, on: bool) -> UpdateResult<UpdateStatus> {
        self.guard()?;
        Ok(self.set(|s| s.automatic_downloads = on))
    }

    async fn set_channel(&self, channel: Channel) -> UpdateResult<UpdateStatus> {
        self.guard()?;
        Ok(self.set(|s| s.channel = channel))
    }

    async fn set_feed_address(&self, text: &str) -> UpdateResult<UpdateStatus> {
        self.guard()?;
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
        self.broadcast.subscribe()
    }
}
