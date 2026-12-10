//! Effects: what a reducer asks the app to do. A reducer returns them and never runs them.

use async_channel::Receiver;
use desk_model::DeskClients;
use std::future::Future;
use std::pin::Pin;

/// A boxed future that can run on any executor.
pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send + 'static>>;

/// One thing to do, with the actions that come back from it.
pub enum Effect<A> {
    /// Calls client traits once; the returned actions go back to the reducer (usually one: the result or the error).
    Run {
        label: &'static str,
        run: Box<dyn FnOnce(DeskClients) -> BoxFuture<Vec<A>> + Send>,
    },
    /// Opens a stream (logs, stats, pull progress); every item goes back to the reducer as an action until the stream closes.
    /// The app drops the receiver on `Cancel` with the same key, which stops the work behind it.
    Stream {
        key: &'static str,
        open: Box<dyn FnOnce(DeskClients) -> BoxFuture<Receiver<A>> + Send>,
    },
    /// Stops the stream opened with this key.
    Cancel { key: &'static str },
}

impl<A: Send + 'static> Effect<A> {
    /// `Effect::run("stop container", |c| async move { ... vec![Action::Stopped(..)] })`
    pub fn run<F, Fut>(label: &'static str, f: F) -> Self
    where
        F: FnOnce(DeskClients) -> Fut + Send + 'static,
        Fut: Future<Output = Vec<A>> + Send + 'static,
    {
        Effect::Run {
            label,
            run: Box::new(move |clients| Box::pin(f(clients))),
        }
    }

    /// Like [`Effect::run`] for the common case of one action back.
    pub fn run_one<F, Fut>(label: &'static str, f: F) -> Self
    where
        F: FnOnce(DeskClients) -> Fut + Send + 'static,
        Fut: Future<Output = A> + Send + 'static,
    {
        Self::run(label, move |clients| async move { vec![f(clients).await] })
    }

    pub fn stream<F, Fut>(key: &'static str, f: F) -> Self
    where
        F: FnOnce(DeskClients) -> Fut + Send + 'static,
        Fut: Future<Output = Receiver<A>> + Send + 'static,
    {
        Effect::Stream {
            key,
            open: Box::new(move |clients| Box::pin(f(clients))),
        }
    }

    pub fn cancel(key: &'static str) -> Self {
        Effect::Cancel { key }
    }

    /// A name for logs and test failures.
    pub fn name(&self) -> &'static str {
        match self {
            Effect::Run { label, .. } => label,
            Effect::Stream { key, .. } => key,
            Effect::Cancel { key } => key,
        }
    }

    /// Wraps the actions that come back into a parent page's action (a page that embeds another).
    pub fn map<B: Send + 'static>(
        self,
        f: impl Fn(A) -> B + Send + Sync + Clone + 'static,
    ) -> Effect<B> {
        match self {
            Effect::Run { label, run } => Effect::Run {
                label,
                run: Box::new(move |c| {
                    Box::pin(async move { run(c).await.into_iter().map(f).collect() })
                }),
            },
            Effect::Stream { key, open } => Effect::Stream {
                key,
                open: Box::new(move |c| {
                    Box::pin(async move {
                        let inner = open(c).await;
                        let (tx, rx) = async_channel::unbounded();
                        std::thread::spawn(move || {
                            while let Ok(item) = inner.recv_blocking() {
                                if tx.send_blocking(f(item)).is_err() {
                                    break;
                                }
                            }
                        });
                        rx
                    })
                }),
            },
            Effect::Cancel { key } => Effect::Cancel { key },
        }
    }
}
