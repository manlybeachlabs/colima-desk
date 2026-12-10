//! Reachability of one target with back-off (`docs/spec-targets.md`): `Connecting` until the first answer, `Reachable` while it
//! answers, `Unreachable { error, since }` from the first failure until the next success. While a target is down the next try waits
//! longer each time (doubling, capped), and one success starts over.

use desk_model::{DeskError, Reachability, Timestamp};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Backoff {
    pub initial: Duration,
    pub max: Duration,
}

impl Default for Backoff {
    fn default() -> Self {
        Self {
            initial: Duration::from_secs(2),
            max: Duration::from_secs(60),
        }
    }
}

impl Backoff {
    /// The wait before try number `failures + 1`, after `failures` failures in a row (at least one).
    pub fn delay(&self, failures: u32) -> Duration {
        let steps = failures.saturating_sub(1).min(16);
        self.initial.saturating_mul(1u32 << steps).min(self.max)
    }
}

#[derive(Debug, Clone)]
pub struct ReachTracker {
    state: Reachability,
    failures: u32,
    last_seen: Option<Timestamp>,
}

impl Default for ReachTracker {
    fn default() -> Self {
        Self {
            state: Reachability::Connecting,
            failures: 0,
            last_seen: None,
        }
    }
}

impl ReachTracker {
    pub fn state(&self) -> &Reachability {
        &self.state
    }

    pub fn failures(&self) -> u32 {
        self.failures
    }

    pub fn last_seen(&self) -> Option<Timestamp> {
        self.last_seen
    }

    pub fn ok(&mut self, latency: Duration, now: Timestamp) {
        self.state = Reachability::Reachable {
            latency_ms: latency.as_millis().min(u32::MAX as u128) as u32,
        };
        self.failures = 0;
        self.last_seen = Some(now);
    }

    /// A failure to connect. `since` stays the time of the first one while the target stays down.
    pub fn failed(&mut self, error: DeskError, now: Timestamp) {
        let since = match &self.state {
            Reachability::Unreachable { since, .. } => *since,
            _ => now,
        };
        self.state = Reachability::Unreachable { error, since };
        self.failures = self.failures.saturating_add(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use desk_model::ErrorCode;

    #[test]
    fn case_bkd_44_backoff_doubles_to_a_cap() {
        let b = Backoff::default();
        let secs: Vec<u64> = (1..=8).map(|n| b.delay(n).as_secs()).collect();
        assert_eq!(secs, vec![2, 4, 8, 16, 32, 60, 60, 60]);
        assert_eq!(b.delay(1_000_000).as_secs(), 60);
        let mut t = ReachTracker::default();
        let now = Utc::now();
        t.failed(DeskError::new(ErrorCode::HostUnreachable, "down"), now);
        t.failed(DeskError::new(ErrorCode::HostUnreachable, "down"), now);
        assert_eq!(t.failures(), 2);
        t.ok(Duration::from_millis(12), now);
        assert_eq!(t.failures(), 0);
        assert_eq!(b.delay(t.failures() + 1).as_secs(), 2);
        assert_eq!(t.state(), &Reachability::Reachable { latency_ms: 12 });
    }
}
