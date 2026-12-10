// Colima Desk's own: written for castle_kit (MIT).
//! The points of one line: `(seconds, value)` in time order, trimmed to a window (plus a margin so the line enters from the left edge).

use castle_tokens::color::Tone;
use gpui::SharedString;
use std::collections::VecDeque;

#[derive(Clone, Debug)]
pub struct Series {
    pub name: SharedString,
    pub tone: Tone,
    points: VecDeque<(f64, f64)>,
    /// Points older than `newest - keep` are dropped on push.
    keep: f64,
}

impl Series {
    /// An empty series that keeps `keep_seconds` of history (give the chart's window, it adds a margin).
    pub fn new(name: impl Into<SharedString>, tone: Tone, keep_seconds: f64) -> Self {
        Self {
            name: name.into(),
            tone,
            points: VecDeque::new(),
            keep: keep_seconds + 5.0,
        }
    }
    /// A series from points already in hand (a picture, a test).
    pub fn from_points(
        name: impl Into<SharedString>,
        tone: Tone,
        points: impl IntoIterator<Item = (f64, f64)>,
    ) -> Self {
        let points: VecDeque<(f64, f64)> = points.into_iter().collect();
        Self {
            name: name.into(),
            tone,
            points,
            keep: f64::INFINITY,
        }
    }
    /// Adds a sample. A sample older than the newest one is ignored (time never runs back).
    pub fn push(&mut self, seconds: f64, value: f64) {
        if self.points.back().is_some_and(|&(t, _)| seconds < t) {
            return;
        }
        self.points.push_back((seconds, value));
        let floor = seconds - self.keep;
        while self.points.front().is_some_and(|&(t, _)| t < floor) {
            self.points.pop_front();
        }
    }
    pub fn len(&self) -> usize {
        self.points.len()
    }
    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }
    pub fn newest(&self) -> Option<(f64, f64)> {
        self.points.back().copied()
    }
    pub fn points(&self) -> impl Iterator<Item = (f64, f64)> + '_ {
        self.points.iter().copied()
    }
    pub fn max_value(&self) -> f64 {
        self.points.iter().map(|p| p.1).fold(0.0, f64::max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_keeps_the_window_and_a_margin() {
        let mut s = Series::new("CPU", Tone::Accent, 60.0);
        for i in 0..1200 {
            s.push(i as f64 / 10.0, 1.0);
        }
        // 120 s were pushed; 65 s are kept.
        assert!(s.len() <= 651 && s.len() >= 640, "{}", s.len());
        assert_eq!(s.newest().map(|p| p.0), Some(119.9));
    }

    #[test]
    fn time_does_not_run_back() {
        let mut s = Series::new("CPU", Tone::Accent, 60.0);
        s.push(10.0, 1.0);
        s.push(9.0, 2.0);
        assert_eq!(s.len(), 1);
    }
}
