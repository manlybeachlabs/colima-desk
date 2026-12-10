//! A small fan-out of values to receivers, executor-neutral (`async_channel`). Receivers that were dropped are forgotten.

use async_channel::{Receiver, Sender, TrySendError};
use std::sync::Mutex;

enum Mode {
    /// Keeps only the newest value for a slow receiver (a snapshot that is sent again at every change).
    Latest,
    /// Keeps every value (a list of changes).
    All,
}

struct Listener<T> {
    tx: Sender<T>,
    /// A clone of the receiving end, used only to throw an older value away in `Latest` mode.
    rx: Receiver<T>,
}

pub(crate) struct Hub<T: Clone> {
    mode: Mode,
    listeners: Mutex<Vec<Listener<T>>>,
}

impl<T: Clone> Hub<T> {
    pub(crate) fn latest() -> Self {
        Self {
            mode: Mode::Latest,
            listeners: Mutex::new(Vec::new()),
        }
    }

    pub(crate) fn all() -> Self {
        Self {
            mode: Mode::All,
            listeners: Mutex::new(Vec::new()),
        }
    }

    /// A new receiver; in `Latest` mode `first` is its first value.
    pub(crate) fn subscribe(&self, first: Option<T>) -> Receiver<T> {
        let (tx, rx) = match self.mode {
            Mode::Latest => async_channel::bounded(1),
            Mode::All => async_channel::unbounded(),
        };
        if let Some(value) = first {
            let _ = tx.try_send(value);
        }
        let receiver = rx.clone();
        self.listeners.lock().unwrap().push(Listener { tx, rx });
        receiver
    }

    pub(crate) fn publish(&self, value: &T) {
        let mut listeners = self.listeners.lock().unwrap();
        // Only our own clone left: the person dropped the receiver.
        listeners.retain(|l| l.rx.receiver_count() > 1);
        for l in listeners.iter() {
            match self.mode {
                Mode::All => {
                    let _ = l.tx.try_send(value.clone());
                }
                Mode::Latest => {
                    let mut value = value.clone();
                    loop {
                        match l.tx.try_send(value) {
                            Ok(()) | Err(TrySendError::Closed(_)) => break,
                            Err(TrySendError::Full(back)) => {
                                let _ = l.rx.try_recv();
                                value = back;
                            }
                        }
                    }
                }
            }
        }
    }
}
