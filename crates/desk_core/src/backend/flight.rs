//! Single flight (`Sources/DeskBackend/Core/SingleFlight.swift`): refreshes of one key never overlap. A caller that comes while one
//! runs waits for it; if it came after the run began, one more run follows, and every caller that came during it is covered by that.

use async_channel::{bounded, Sender};
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::sync::Mutex;

#[derive(Default)]
struct State {
    running: HashSet<String>,
    queued: HashSet<String>,
    waiters: HashMap<String, Vec<Sender<()>>>,
}

#[derive(Default)]
pub struct SingleFlight {
    state: Mutex<State>,
}

impl SingleFlight {
    pub fn new() -> Self {
        Self::default()
    }

    /// Runs `operation` for `key`, or waits for the run that is going on (and the one that follows it).
    pub async fn run<F, Fut>(&self, key: &str, mut operation: F)
    where
        F: FnMut() -> Fut,
        Fut: Future<Output = ()>,
    {
        let waiting = {
            let mut s = self.state.lock().unwrap();
            if s.running.contains(key) {
                s.queued.insert(key.to_string());
                let (tx, rx) = bounded(1);
                s.waiters.entry(key.to_string()).or_default().push(tx);
                Some(rx)
            } else {
                s.running.insert(key.to_string());
                None
            }
        };
        if let Some(rx) = waiting {
            let _ = rx.recv().await;
            return;
        }
        // If this future is dropped midway the key must not stay locked.
        struct Release<'a>(&'a SingleFlight, &'a str);
        impl Drop for Release<'_> {
            fn drop(&mut self) {
                let mut s = self.0.state.lock().unwrap();
                s.running.remove(self.1);
                s.queued.remove(self.1);
                s.waiters.remove(self.1); // dropping the senders wakes the waiters
            }
        }
        let _release = Release(self, key);
        loop {
            let covered = {
                let mut s = self.state.lock().unwrap();
                s.queued.remove(key);
                s.waiters.remove(key).unwrap_or_default()
            };
            operation().await;
            for tx in covered {
                let _ = tx.try_send(());
            }
            let again = self.state.lock().unwrap().queued.contains(key);
            if !again {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    use std::time::Duration;

    #[test]
    fn case_bkd_35_single_flight_coalesces() {
        let flight = Arc::new(SingleFlight::new());
        let runs = Arc::new(AtomicUsize::new(0));
        let handles: Vec<_> = (0..10)
            .map(|_| {
                let (flight, runs) = (flight.clone(), runs.clone());
                std::thread::spawn(move || {
                    futures_lite::future::block_on(flight.run("t", || {
                        let runs = runs.clone();
                        async move {
                            runs.fetch_add(1, Ordering::SeqCst);
                            async_io::Timer::after(Duration::from_millis(60)).await;
                        }
                    }))
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap();
        }
        let n = runs.load(Ordering::SeqCst);
        // Ten callers within one run: the first run plus at most one follow-up, never ten.
        assert!((1..=2).contains(&n), "ran {n} times");
    }
}
