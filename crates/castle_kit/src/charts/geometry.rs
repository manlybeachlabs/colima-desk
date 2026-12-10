// Colima Desk's own: written for castle_kit (MIT).
//! The maths of the charts, with no drawing: scale, clip to the window, smooth (monotone cubic, like Swift Charts' `.monotone`), ticks and
//! the anchor of a time label. Pure, so tests and the pacing example can run it without a window.

/// Where a time label hangs from its mark: the right edge's "now" ends at the edge and the left edge's label starts at it, so neither is cut
/// by the plot's edge (a centred "now" lost its "w" on the Swift Stats tab); the ones between are centred.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LabelAnchor {
    Leading,
    Centre,
    Trailing,
}

/// `seconds` is relative to now (0 at the right edge, `-window` at the left).
pub fn label_anchor(seconds: f64, window: f64) -> LabelAnchor {
    if seconds >= 0.0 {
        LabelAnchor::Trailing
    } else if seconds <= -window {
        LabelAnchor::Leading
    } else {
        LabelAnchor::Centre
    }
}

/// The marks of the time axis: the left edge, the middle when it falls on a whole minute, and now.
pub fn time_marks(window: f64) -> Vec<f64> {
    let half = (window / 2.0 / 60.0).round() * 60.0;
    if half > 0.0 && half < window {
        vec![-window, -half, 0.0]
    } else {
        vec![-window, 0.0]
    }
}

/// The top of the y scale: `fixed` if given, else the largest value with 15 % of room rounded up to a round number, never under `minimum`.
pub fn y_top(max_value: f64, minimum: f64, fixed: Option<f64>) -> f64 {
    match fixed {
        Some(f) => f,
        None => nice_ceiling(minimum.max(max_value * 1.15)),
    }
}

/// A "nice" ceiling for an automatic scale (1, 2, 2.5, 5 times a power of ten) so the axis labels read round ("40 %", "250 MB").
pub fn nice_ceiling(value: f64) -> f64 {
    if value <= 0.0 {
        return 1.0;
    }
    let exp = value.log10().floor();
    let base = 10f64.powf(exp);
    let m = value / base;
    let step = [1.0, 1.2, 1.5, 2.0, 2.5, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0]
        .into_iter()
        .find(|&s| m <= s + 1e-9)
        .unwrap_or(10.0);
    step * base
}

/// Points `(seconds_before_now, value)` of a series, clipped to `[-window, 0]` (a segment that crosses an edge is cut there) and scaled to
/// plot coordinates `(x, y)` in points with y down: x 0 at the left edge, `width` at now; y 0 at the top (`top`), `height` at zero.
pub fn plot_points(
    points: impl Iterator<Item = (f64, f64)>,
    now: f64,
    window: f64,
    top: f64,
    width: f32,
    height: f32,
) -> Vec<(f32, f32)> {
    let to_xy = |t: f64, v: f64| {
        let x = ((t - now + window) / window).clamp(0.0, 1.0) as f32 * width;
        let y = height - (v / top).clamp(0.0, 1.0) as f32 * height;
        (x, y)
    };
    let mut out: Vec<(f32, f32)> = Vec::new();
    let mut prev: Option<(f64, f64)> = None;
    for (t, v) in points {
        let rel = t - now;
        if rel > 0.0 {
            // In the future of now: stop at now.
            if let Some((pt, pv)) = prev {
                if pt - now < 0.0 {
                    let k = (now - pt) / (t - pt);
                    out.push(to_xy(now, pv + (v - pv) * k));
                }
            }
            break;
        }
        if rel < -window {
            prev = Some((t, v));
            continue;
        }
        if out.is_empty() {
            if let Some((pt, pv)) = prev {
                // The segment from the previous point crosses the left edge: begin on the edge.
                let edge = now - window;
                let k = (edge - pt) / (t - pt);
                out.push(to_xy(edge, pv + (v - pv) * k));
            }
        }
        out.push(to_xy(t, v));
        prev = Some((t, v));
    }
    out
}

/// A monotone cubic through the points (Fritsch-Carlson), sampled `per_segment` times between each pair: smooth, and never over- or
/// undershooting the data (a spike stays as high as it is, a flat stretch stays flat).
pub fn monotone(points: &[(f32, f32)], per_segment: usize) -> Vec<(f32, f32)> {
    let n = points.len();
    if n < 3 || per_segment < 2 {
        return points.to_vec();
    }
    let dx: Vec<f32> = points.windows(2).map(|w| w[1].0 - w[0].0).collect();
    if dx.iter().any(|&d| d <= 0.0) {
        return points.to_vec();
    }
    let slope: Vec<f32> = points
        .windows(2)
        .zip(&dx)
        .map(|(w, d)| (w[1].1 - w[0].1) / d)
        .collect();
    let mut m = vec![0.0f32; n];
    m[0] = slope[0];
    m[n - 1] = slope[n - 2];
    for i in 1..n - 1 {
        m[i] = if slope[i - 1] * slope[i] <= 0.0 {
            0.0
        } else {
            (slope[i - 1] + slope[i]) / 2.0
        };
    }
    for i in 0..n - 1 {
        if slope[i] == 0.0 {
            m[i] = 0.0;
            m[i + 1] = 0.0;
        } else {
            let a = m[i] / slope[i];
            let b = m[i + 1] / slope[i];
            let s = a * a + b * b;
            if s > 9.0 {
                let t = 3.0 / s.sqrt();
                m[i] = t * a * slope[i];
                m[i + 1] = t * b * slope[i];
            }
        }
    }
    let mut out = Vec::with_capacity((n - 1) * per_segment + 1);
    for i in 0..n - 1 {
        let h = dx[i];
        for k in 0..per_segment {
            let t = k as f32 / per_segment as f32;
            let (t2, t3) = (t * t, t * t * t);
            let y = (2.0 * t3 - 3.0 * t2 + 1.0) * points[i].1
                + (t3 - 2.0 * t2 + t) * h * m[i]
                + (-2.0 * t3 + 3.0 * t2) * points[i + 1].1
                + (t3 - t2) * h * m[i + 1];
            out.push((points[i].0 + t * h, y));
        }
    }
    out.push(points[n - 1]);
    out
}

/// Fewer points for a wide series: when more points fall in one device pixel column than are useful, keep the extremes of each bucket.
/// At 1,200 points over a 400 pt plot this halves the work and loses no spike.
pub fn decimate(points: &[(f32, f32)], max_points: usize) -> Vec<(f32, f32)> {
    if points.len() <= max_points || max_points < 4 {
        return points.to_vec();
    }
    let buckets = max_points / 2;
    let per = points.len().div_ceil(buckets);
    let mut out = Vec::with_capacity(max_points + 2);
    out.push(points[0]);
    for chunk in points[1..points.len() - 1].chunks(per) {
        let (mut lo, mut hi) = (chunk[0], chunk[0]);
        for &p in chunk {
            if p.1 < lo.1 {
                lo = p;
            }
            if p.1 > hi.1 {
                hi = p;
            }
        }
        if lo.0 <= hi.0 {
            out.push(lo);
            if hi != lo {
                out.push(hi);
            }
        } else {
            out.push(hi);
            out.push(lo);
        }
    }
    out.push(points[points.len() - 1]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn now_hangs_from_its_mark_and_the_left_label_starts_at_its_edge() {
        assert_eq!(label_anchor(0.0, 120.0), LabelAnchor::Trailing);
        assert_eq!(label_anchor(-120.0, 120.0), LabelAnchor::Leading);
        assert_eq!(label_anchor(-60.0, 120.0), LabelAnchor::Centre);
    }

    #[test]
    fn marks_are_the_edges_and_a_whole_minute_in_the_middle() {
        assert_eq!(time_marks(120.0), vec![-120.0, -60.0, 0.0]);
        assert_eq!(time_marks(60.0), vec![-60.0, 0.0]);
        assert_eq!(time_marks(300.0), vec![-300.0, -180.0, 0.0]);
    }

    #[test]
    fn the_top_has_room_and_a_floor() {
        assert_eq!(y_top(80.0, 0.0, None), 100.0);
        assert_eq!(y_top(3.0, 100.0, None), 100.0);
        assert_eq!(y_top(300.0, 0.0, Some(100.0)), 100.0);
        assert_eq!(nice_ceiling(92.0), 100.0);
        assert_eq!(nice_ceiling(37.0), 40.0);
        assert_eq!(nice_ceiling(2.1), 2.5);
        assert_eq!(nice_ceiling(0.0), 1.0);
    }

    #[test]
    fn points_are_clipped_to_the_window_and_end_at_now() {
        let pts = vec![(0.0, 0.0), (10.0, 100.0), (20.0, 0.0)];
        // now = 20, window = 10: the visible part is 10..20.
        let out = plot_points(pts.into_iter(), 20.0, 10.0, 100.0, 100.0, 50.0);
        assert_eq!(out.first().map(|p| p.0), Some(0.0));
        assert_eq!(out.last().map(|p| p.0), Some(100.0));
        // The point at t=10 is on the left edge, at full height (y 0).
        assert_eq!(out[0], (0.0, 0.0));
        assert_eq!(out.last().map(|p| p.1), Some(50.0));
    }

    #[test]
    fn a_segment_crossing_the_left_edge_is_cut_there() {
        let pts = vec![(0.0, 0.0), (20.0, 100.0)];
        let out = plot_points(pts.into_iter(), 20.0, 10.0, 100.0, 100.0, 100.0);
        assert_eq!(out[0].0, 0.0);
        assert!((out[0].1 - 50.0).abs() < 1e-3, "{:?}", out);
    }

    #[test]
    fn monotone_never_overshoots() {
        let pts = vec![
            (0.0, 0.0),
            (10.0, 0.0),
            (20.0, 50.0),
            (30.0, 50.0),
            (40.0, 10.0),
        ];
        let s = monotone(&pts, 8);
        assert!(s.iter().all(|p| p.1 >= -1e-4 && p.1 <= 50.0 + 1e-4));
        assert_eq!(s.first(), Some(&(0.0, 0.0)));
        assert_eq!(s.last(), Some(&(40.0, 10.0)));
        // The flat stretch stays flat.
        assert!(s
            .iter()
            .filter(|p| p.0 > 20.0 && p.0 < 30.0)
            .all(|p| (p.1 - 50.0).abs() < 1e-3));
    }

    #[test]
    fn decimating_keeps_the_spike() {
        let mut pts: Vec<(f32, f32)> = (0..1200).map(|i| (i as f32 / 3.0, 10.0)).collect();
        pts[600].1 = 90.0;
        let d = decimate(&pts, 400);
        assert!(d.len() <= 410, "{}", d.len());
        assert!(d.iter().any(|p| p.1 == 90.0));
        assert_eq!(d.first(), pts.first());
        assert_eq!(d.last(), pts.last());
    }
}
