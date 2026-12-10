//! The store of last known lists, one entry per target (`Sources/DeskBackend/Core/StateStore.swift`, per target now). Pages read a
//! snapshot; a target that goes unreachable keeps its last lists, with the reachability beside them.

use super::hub::Hub;
use super::reach::ReachTracker;
use async_channel::Receiver;
use desk_model::*;
use std::collections::HashMap;
use std::sync::Mutex;

/// Everything known about one target.
#[derive(Debug, Clone)]
pub struct TargetSnapshot {
    pub target: TargetId,
    pub containers: Vec<Container>,
    pub images: Vec<ContainerImage>,
    pub volumes: Vec<Volume>,
    pub networks: Vec<Network>,
    pub pods: Vec<Pod>,
    /// The time of the last refresh that brought something.
    pub refreshed: Option<Timestamp>,
    /// Why the lists are empty or short ("Machine work is not running").
    pub problem: Option<DeskError>,
    pub reachability: Reachability,
    pub last_seen: Option<Timestamp>,
}

impl TargetSnapshot {
    fn new(target: TargetId) -> Self {
        Self {
            target,
            containers: vec![],
            images: vec![],
            volumes: vec![],
            networks: vec![],
            pods: vec![],
            refreshed: None,
            problem: None,
            reachability: Reachability::Connecting,
            last_seen: None,
        }
    }
}

/// Which list changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Part {
    Containers,
    Images,
    Volumes,
    Networks,
    Pods,
}

pub(crate) struct Entry {
    pub snapshot: TargetSnapshot,
    pub reach: ReachTracker,
}

#[derive(Default)]
pub struct StoreInner {
    entries: HashMap<TargetId, Entry>,
}

pub struct Store {
    inner: Mutex<StoreInner>,
    changes: Hub<TargetId>,
}

impl Default for Store {
    fn default() -> Self {
        Self {
            inner: Mutex::new(StoreInner::default()),
            changes: Hub::all(),
        }
    }
}

impl Store {
    pub fn snapshot(&self, target: &TargetId) -> Option<TargetSnapshot> {
        self.inner
            .lock()
            .unwrap()
            .entries
            .get(target)
            .map(|e| e.snapshot.clone())
    }

    pub fn targets(&self) -> Vec<TargetId> {
        let mut ids: Vec<_> = self.inner.lock().unwrap().entries.keys().cloned().collect();
        ids.sort();
        ids
    }

    pub fn reachability(&self, target: &TargetId) -> Option<Reachability> {
        self.snapshot(target).map(|s| s.reachability)
    }

    /// The id of each target whose snapshot changed, as it changes.
    pub fn changes(&self) -> Receiver<TargetId> {
        self.changes.subscribe(None)
    }

    pub(crate) fn ensure(&self, target: &TargetId) {
        let mut inner = self.inner.lock().unwrap();
        inner
            .entries
            .entry(target.clone())
            .or_insert_with(|| Entry {
                snapshot: TargetSnapshot::new(target.clone()),
                reach: ReachTracker::default(),
            });
    }

    pub(crate) fn forget(&self, target: &TargetId) {
        if self.inner.lock().unwrap().entries.remove(target).is_some() {
            self.changes.publish(target);
        }
    }

    /// Changes one entry and tells the listeners.
    pub(crate) fn update<R>(&self, target: &TargetId, change: impl FnOnce(&mut Entry) -> R) -> R {
        let result = {
            let mut inner = self.inner.lock().unwrap();
            let entry = inner
                .entries
                .entry(target.clone())
                .or_insert_with(|| Entry {
                    snapshot: TargetSnapshot::new(target.clone()),
                    reach: ReachTracker::default(),
                });
            let result = change(entry);
            entry.snapshot.reachability = entry.reach.state().clone();
            entry.snapshot.last_seen = entry.reach.last_seen();
            result
        };
        self.changes.publish(target);
        result
    }

    pub(crate) fn tracker(&self, target: &TargetId) -> ReachTracker {
        self.inner
            .lock()
            .unwrap()
            .entries
            .get(target)
            .map(|e| e.reach.clone())
            .unwrap_or_default()
    }
}
