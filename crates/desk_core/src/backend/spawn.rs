//! Running background work without naming an executor. The app gives the backend a [`Spawner`] that hands a future to GPUI's
//! executor; tests and `cdesk` use [`thread_spawner`].

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

pub type BoxFuture = Pin<Box<dyn Future<Output = ()> + Send + 'static>>;

/// Runs a future to its end somewhere in the background.
pub type Spawner = Arc<dyn Fn(BoxFuture) + Send + Sync>;

/// One OS thread per task, each blocking on its future. Fine for tests and a command line tool; the app passes its own.
pub fn thread_spawner() -> Spawner {
    Arc::new(|future: BoxFuture| {
        std::thread::Builder::new()
            .name("desk-backend".into())
            .spawn(move || futures_lite::future::block_on(future))
            .expect("spawn a backend thread");
    })
}
