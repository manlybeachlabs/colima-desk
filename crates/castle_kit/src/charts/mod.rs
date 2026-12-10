// Colima Desk's own: written for castle_kit (MIT).
//! Numbers and small charts (KIT-008): the figure formatting (`format`: MB below 1 GB), the progress `meter`, the `Sparkline`, the live
//! `LineChart` and `StatsCard` with a time window and a "now" label that is never clipped, and the `StackedBar` for disk use with its legend.
//! Swift twin: `Sources/CastleDesign/Figures/StatsCard.swift` and `PlainSize.swift`.
//!
//! A chart draws from a [`Series`]: a ring buffer of `(seconds, value)` the page pushes into as samples arrive. At 10 samples a second a
//! 2 minute window holds 1,200 points; a frame costs one path per series, so it stays smooth.

pub mod format;
pub mod geometry;
pub mod line;
pub mod meter;
pub mod series;
pub mod spark;
pub mod stacked;
#[cfg(test)]
mod tests;

pub use line::{LineChart, StatsCard};
pub use meter::{indeterminate_meter, meter};
pub use series::Series;
pub use spark::Sparkline;
pub use stacked::{StackedBar, StackedSegment};
