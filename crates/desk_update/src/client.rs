//! The client the app calls: [`Updates`] (async, executor-neutral) and its live implementation over [`Updater`].
//!
//! The pages never block: every call that may take time (a check, a download) runs on a worker thread and answers through a channel, so
//! it works under GPUI's executor or any other. `status()` never waits for a running check: it reads the last status the updater told.

use std::sync::{Arc, Mutex};

use async_channel::{Receiver, Sender};
use async_trait::async_trait;

use crate::error::{UpdateError, UpdateResult};
use crate::feed::Channel;
use crate::updater::{UpdateStatus, Updater};

/// Next consumers: Settings > General > Updates (`desk_state::settings`), the app menu, the menu bar, the About page.
#[async_trait]
pub trait Updates: Send + Sync {
    /// The status the pages show; never waits for a check in progress.
    async fn status(&self) -> UpdateStatus;
    /// Check for Updates… Starts the download too when automatic downloads are on.
    async fn check(&self) -> UpdateResult<UpdateStatus>;
    /// The automatic check: `Ok(None)` when none is due (updates-S04). Call it at launch and then once an hour; it is cheap.
    async fn check_if_due(&self) -> UpdateResult<Option<UpdateStatus>>;
    /// Skip This Version: automatic checks stay quiet about it (a manual check still shows it).
    async fn skip_version(&self, version: &str) -> UpdateResult<UpdateStatus>;
    /// Remind Me Later: automatic checks stay quiet for a day.
    async fn remind_later(&self) -> UpdateResult<UpdateStatus>;
    /// Cancel the download that runs: the update is offered again (its state goes back to `Available` at once).
    async fn cancel_download(&self) -> UpdateResult<UpdateStatus>;
    /// Download the found update.
    async fn download(&self) -> UpdateResult<UpdateStatus>;
    /// Install Update: starts the applier; the caller quits the app when this returns `Ok`.
    async fn install_and_restart(&self) -> UpdateResult<()>;
    /// Call when the app quits. `Ok(true)`: an update was handed to the applier (the app relaunches only if the person chose Install).
    async fn apply_on_quit(&self) -> UpdateResult<bool>;
    async fn set_automatic_checks(&self, on: bool) -> UpdateResult<UpdateStatus>;
    async fn set_automatic_downloads(&self, on: bool) -> UpdateResult<UpdateStatus>;
    async fn set_channel(&self, channel: Channel) -> UpdateResult<UpdateStatus>;
    /// An empty text is the default feed.
    async fn set_feed_address(&self, text: &str) -> UpdateResult<UpdateStatus>;
    /// Every change of the status, sent again at every change (a download's percent too).
    fn changes(&self) -> Receiver<UpdateStatus>;
}

/// Tells many receivers.
#[derive(Default)]
pub struct Broadcast {
    senders: Mutex<Vec<Sender<UpdateStatus>>>,
}

impl Broadcast {
    pub fn subscribe(&self) -> Receiver<UpdateStatus> {
        let (tx, rx) = async_channel::unbounded();
        self.senders.lock().unwrap().push(tx);
        rx
    }

    pub fn send(&self, status: &UpdateStatus) {
        self.senders
            .lock()
            .unwrap()
            .retain(|tx| tx.try_send(status.clone()).is_ok());
    }
}

/// Run `work` on its own thread and wait for it without blocking the caller's executor.
pub(crate) async fn on_worker<T, F>(work: F) -> UpdateResult<T>
where
    T: Send + 'static,
    F: FnOnce() -> UpdateResult<T> + Send + 'static,
{
    let (tx, rx) = async_channel::bounded(1);
    std::thread::spawn(move || {
        let _ = tx.send_blocking(work());
    });
    match rx.recv().await {
        Ok(result) => result,
        Err(_) => Err(UpdateError::other("the updater stopped unexpectedly")),
    }
}

/// The real client.
pub struct LiveUpdates {
    updater: Arc<Mutex<Updater>>,
    latest: Arc<Mutex<UpdateStatus>>,
    broadcast: Arc<Broadcast>,
    cancel: Arc<std::sync::atomic::AtomicBool>,
}

impl LiveUpdates {
    pub fn new(mut updater: Updater) -> Self {
        let latest = Arc::new(Mutex::new(updater.status()));
        let broadcast = Arc::new(Broadcast::default());
        {
            let latest = latest.clone();
            let broadcast = broadcast.clone();
            updater.set_listener(Arc::new(move |status: &UpdateStatus| {
                *latest.lock().unwrap() = status.clone();
                broadcast.send(status);
            }));
        }
        let cancel = updater.cancel_flag();
        Self {
            updater: Arc::new(Mutex::new(updater)),
            latest,
            broadcast,
            cancel,
        }
    }

    async fn run<T, F>(&self, work: F) -> UpdateResult<T>
    where
        T: Send + 'static,
        F: FnOnce(&mut Updater) -> UpdateResult<T> + Send + 'static,
    {
        let updater = self.updater.clone();
        on_worker(move || {
            let mut guard = updater
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            work(&mut guard)
        })
        .await
    }
}

#[async_trait]
impl Updates for LiveUpdates {
    async fn status(&self) -> UpdateStatus {
        self.latest.lock().unwrap().clone()
    }

    async fn check(&self) -> UpdateResult<UpdateStatus> {
        self.run(|u| u.check()).await
    }

    async fn check_if_due(&self) -> UpdateResult<Option<UpdateStatus>> {
        self.run(|u| {
            if u.due() {
                u.check_automatic().map(Some)
            } else {
                Ok(None)
            }
        })
        .await
    }

    async fn skip_version(&self, version: &str) -> UpdateResult<UpdateStatus> {
        let version = version.to_string();
        self.run(move |u| u.skip_version(&version)).await
    }

    async fn remind_later(&self) -> UpdateResult<UpdateStatus> {
        self.run(|u| u.remind_later()).await
    }

    async fn cancel_download(&self) -> UpdateResult<UpdateStatus> {
        // The updater is locked by the download itself: set the flag, and tell the pages now. The download thread drops its result when
        // the engine returns, and the state stays `Available`.
        let status = {
            let mut latest = self.latest.lock().unwrap();
            match latest.state.clone() {
                crate::UpdateState::Downloading { release, .. } => {
                    self.cancel.store(true, std::sync::atomic::Ordering::SeqCst);
                    latest.state = crate::UpdateState::Available(release);
                    latest.clone()
                }
                _ => return Ok(latest.clone()),
            }
        };
        self.broadcast.send(&status);
        Ok(status)
    }

    async fn download(&self) -> UpdateResult<UpdateStatus> {
        self.run(|u| u.download()).await
    }

    async fn install_and_restart(&self) -> UpdateResult<()> {
        self.run(|u| u.install_and_restart()).await
    }

    async fn apply_on_quit(&self) -> UpdateResult<bool> {
        self.run(|u| u.apply_on_quit()).await
    }

    async fn set_automatic_checks(&self, on: bool) -> UpdateResult<UpdateStatus> {
        self.run(move |u| u.set_automatic_checks(on)).await
    }

    async fn set_automatic_downloads(&self, on: bool) -> UpdateResult<UpdateStatus> {
        self.run(move |u| u.set_automatic_downloads(on)).await
    }

    async fn set_channel(&self, channel: Channel) -> UpdateResult<UpdateStatus> {
        self.run(move |u| u.set_channel(channel)).await
    }

    async fn set_feed_address(&self, text: &str) -> UpdateResult<UpdateStatus> {
        let text = text.to_string();
        self.run(move |u| u.set_feed_address(&text)).await
    }

    fn changes(&self) -> Receiver<UpdateStatus> {
        self.broadcast.subscribe()
    }
}
