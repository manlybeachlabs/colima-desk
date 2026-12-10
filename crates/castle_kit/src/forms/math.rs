// Colima Desk's own: written for castle_kit (MIT).
//! The small rules behind the form rows as pure functions: the Swift `FormMath` (`Sources/CastleDesign/Forms/FormMath.swift`).

use std::ops::RangeInclusive;

/// `value` moved by `steps` of `step`, kept inside `range`.
pub fn stepped(value: i64, steps: i64, step: i64, range: &RangeInclusive<i64>) -> i64 {
    (value + steps * step).clamp(*range.start(), *range.end())
}

/// `value` snapped to the nearest step from the range's start and kept inside it.
pub fn snapped(value: f64, step: f64, range: &RangeInclusive<f64>) -> f64 {
    let (lo, hi) = (*range.start(), *range.end());
    if step <= 0.0 {
        return value.clamp(lo, hi);
    }
    let n = ((value - lo) / step).round();
    (lo + n * step).clamp(lo, hi)
}

/// 0 to 1 position of `value` in `range`.
pub fn fraction(value: f64, range: &RangeInclusive<f64>) -> f64 {
    let span = range.end() - range.start();
    if span > 0.0 {
        ((value - range.start()) / span).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// A path with its middle cut when longer than `limit` characters: the end (the folder's own name) stays.
pub fn shortened(path: &str, limit: usize) -> String {
    let chars: Vec<char> = path.chars().collect();
    if chars.len() <= limit || limit <= 8 {
        return path.to_string();
    }
    let tail_len = limit * 2 / 3;
    let head_len = limit - tail_len - 1;
    let head: String = chars[..head_len].iter().collect();
    let tail: String = chars[chars.len() - tail_len..].iter().collect();
    format!("{head}…{tail}")
}

/// The default limit of a path in a row.
pub const PATH_LIMIT: usize = 44;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_stays_inside_its_limits() {
        assert_eq!(stepped(2, 1, 1, &(1..=8)), 3);
        assert_eq!(stepped(8, 1, 1, &(1..=8)), 8);
        assert_eq!(stepped(1, -1, 1, &(1..=8)), 1);
        assert_eq!(stepped(2, 1, 4, &(0..=8)), 6);
    }

    #[test]
    fn a_slider_value_snaps_to_whole_steps_inside_the_range() {
        let r = 1.0..=16.0;
        assert_eq!(snapped(4.4, 1.0, &r), 4.0);
        assert_eq!(snapped(4.6, 1.0, &r), 5.0);
        assert_eq!(snapped(-3.0, 1.0, &r), 1.0);
        assert_eq!(snapped(99.0, 1.0, &r), 16.0);
        assert_eq!(snapped(0.74, 0.5, &(0.5..=4.0)), 0.5);
        assert_eq!(snapped(3.3, 0.0, &r), 3.3);
    }

    #[test]
    fn fraction_is_zero_to_one() {
        let r = 1.0..=9.0;
        assert_eq!(fraction(1.0, &r), 0.0);
        assert_eq!(fraction(5.0, &r), 0.5);
        assert_eq!(fraction(20.0, &r), 1.0);
        assert_eq!(fraction(3.0, &(2.0..=2.0)), 0.0);
    }

    #[test]
    fn a_long_path_keeps_its_end_and_loses_its_middle() {
        let long = "/Users/someone/Documents/projects/colima/very/deep/folder/name";
        let s = shortened(long, 44);
        assert_eq!(s.chars().count(), 44);
        assert!(s.contains('…'));
        assert!(s.ends_with("deep/folder/name"));
        assert!(s.starts_with("/Users/someone"));
        assert_eq!(shortened("/tmp/x", 44), "/tmp/x");
    }
}
