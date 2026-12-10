//! A test helper: runs a reducer against client traits (usually `desk_fakes`) and lets a test assert the state.
//!
//! ```ignore
//! let clients = desk_fakes::World::load("busy-20").unwrap().clients();
//! let mut store = TestStore::new(MyState::default(), my_page::reduce, clients);
//! store.send(MyAction::Load);                    // runs the effects, feeds their actions back
//! assert_eq!(store.state.rows.len(), 20);
//! ```

use crate::Effect;
use async_channel::Receiver;
use desk_model::DeskClients;
use futures_lite::future::block_on;

type Reducer<S, A> = fn(&mut S, A) -> Vec<Effect<A>>;

pub struct TestStore<S, A: Send + 'static> {
    pub state: S,
    reducer: Reducer<S, A>,
    clients: DeskClients,
    /// Names of the effects that ran, in order (assert on them to check a page asked for the right thing).
    pub ran: Vec<&'static str>,
    streams: Vec<(&'static str, Receiver<A>)>,
}

impl<S, A: Send + 'static> TestStore<S, A> {
    pub fn new(state: S, reducer: Reducer<S, A>, clients: DeskClients) -> Self {
        Self {
            state,
            reducer,
            clients,
            ran: vec![],
            streams: vec![],
        }
    }

    /// Sends an action, then runs every effect it asks for (and the effects of the actions they return) until none is left.
    /// Streams are opened but not read: use [`TestStore::pump`].
    pub fn send(&mut self, action: A) {
        let mut queue = std::collections::VecDeque::from([action]);
        while let Some(action) = queue.pop_front() {
            for effect in (self.reducer)(&mut self.state, action) {
                self.ran.push(effect.name());
                match effect {
                    Effect::Run { run, .. } => queue.extend(block_on(run(self.clients.clone()))),
                    Effect::Stream { key, open } => {
                        let rx = block_on(open(self.clients.clone()));
                        self.streams.push((key, rx));
                    }
                    Effect::Cancel { key } => self.streams.retain(|(k, _)| *k != key),
                }
            }
        }
    }

    /// Reduces an action without running its effects; returns them for inspection.
    pub fn send_no_run(&mut self, action: A) -> Vec<Effect<A>> {
        (self.reducer)(&mut self.state, action)
    }

    /// Reads up to `max` items from the open stream `key` (waiting for each) and sends them as actions. Returns how many it sent.
    pub fn pump(&mut self, key: &str, max: usize) -> usize {
        let Some(rx) = self
            .streams
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, rx)| rx.clone())
        else {
            return 0;
        };
        let mut n = 0;
        while n < max {
            match block_on(rx.recv()) {
                Ok(action) => {
                    self.send(action);
                    n += 1;
                }
                Err(_) => {
                    self.streams.retain(|(k, _)| *k != key);
                    break;
                }
            }
        }
        n
    }

    pub fn open_streams(&self) -> Vec<&'static str> {
        self.streams.iter().map(|(k, _)| *k).collect()
    }
}
