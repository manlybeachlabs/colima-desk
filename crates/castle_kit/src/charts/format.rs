// Colima Desk's own: written for castle_kit (MIT).
//! The one way a figure is written: the Swift app's `PlainSize` (`Sources/CastleDesign/Figures/PlainSize.swift`), with the v0.2 fix
//! that a small use never reads "0 GB": memory in use is whole MB below 1 GB. A dot for decimals, no thousands separator in a size,
//! no trailing zeros ("6 GB", "1.5 GB"). Memory counts 2^30 bytes to the GB (Activity Monitor), disk and files count 10^9 (Finder).

/// `value` with at most `digits` decimals, rounded half up, no trailing zeros ("2.1", "6", "0").
pub fn number(value: f64, digits: usize) -> String {
    let scale = 10f64.powi(digits as i32);
    // Half up on the decimal figure, with a hair of room for 0.15 stored as 0.1499999.
    let rounded = (value.abs() * scale + 0.5 + 1e-9).floor() / scale;
    let mut s = format!("{rounded:.digits$}");
    if s.contains('.') {
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
    }
    if value < 0.0 && s != "0" {
        s.insert(0, '-');
    }
    s
}

const GIB: f64 = (1u64 << 30) as f64;
const MIB: f64 = (1u64 << 20) as f64;

/// Memory: GiB written "GB", one decimal and none when whole ("0.5 GB", "2.1 GB", "6 GB").
pub fn memory(bytes: i64) -> String {
    format!("{} GB", number(bytes.max(0) as f64 / GIB, 1))
}

/// Memory in use (a process, a machine now, a chart's axis): whole MB under 1 GB ("0 MB", "48 MB", "512 MB"), GB with one decimal
/// from 1 GB ("1 GB", "1.5 GB"). A small use never reads "0 GB".
pub fn memory_in_use(bytes: i64) -> String {
    let bytes = bytes.max(0);
    if (bytes as f64) < GIB {
        return format!("{} MB", number((bytes as f64 / MIB).round(), 0));
    }
    memory(bytes)
}

/// Memory from mebibytes, the unit a setting is kept in ("4 GB", "0.5 GB").
pub fn memory_mebibytes(mebibytes: i64) -> String {
    memory(mebibytes.max(0) << 20)
}

/// Disk and files as Finder prints them: 10^9 to the GB, MB and KB below it, TB above ("19.8 GB", "1.5 MB", "500 KB", "0 KB").
pub fn text(bytes: i64) -> String {
    if bytes <= 0 {
        return "0 KB".into();
    }
    let v = bytes as f64;
    if v < 1e6 {
        format!("{} KB", number(v / 1e3, 0))
    } else if v < 1e9 {
        format!("{} MB", number(v / 1e6, 1))
    } else if v < 1e12 {
        format!("{} GB", number(v / 1e9, 1))
    } else {
        format!("{} TB", number(v / 1e12, 2))
    }
}

/// A disk size, the one way a size on the disk is said everywhere: exact unit below 100 MB, else GB with one decimal.
pub fn disk(bytes: i64) -> String {
    if bytes < 100_000_000 {
        return text(bytes);
    }
    format!("{} GB", number(bytes as f64 / 1e9, 1))
}

/// Whole megabytes of 10^6 bytes ("412 MB"), for "412 MB of 4.2 GB".
pub fn megabytes(bytes: i64) -> String {
    format!("{} MB", number(bytes.max(0) as f64 / 1e6, 0))
}

/// A speed: "33 MB/s", "800 KB/s".
pub fn speed(bytes_per_second: f64) -> String {
    let mb = bytes_per_second / 1e6;
    if mb >= 1.0 {
        return format!("{} MB/s", number(mb.round(), 0));
    }
    format!("{} KB/s", number((mb * 1000.0).round().max(1.0), 0))
}

/// Whole GB of 10^9 bytes ("58 GB"), for a legend that adds up in whole numbers.
pub fn whole_disk(gigabytes: i64) -> String {
    format!("{} GB", number(gigabytes as f64, 0))
}

/// A count with a comma between thousands ("1,240").
pub fn count(value: i64) -> String {
    let digits = value.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if value < 0 {
        out.insert(0, '-');
    }
    out
}

/// A decimal with one digit and none when whole ("2.1" of "2.1 of 4 GB").
pub fn plain(value: f64) -> String {
    number(value, 1)
}

/// A percentage: "42 %" (the Swift stats card's axis).
pub fn percent(value: f64) -> String {
    format!("{} %", number(value, 0))
}

/// "0:42", "12:05", "1:02:03".
pub fn clock(seconds: u64) -> String {
    let (h, m, s) = (seconds / 3600, seconds % 3600 / 60, seconds % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// "last minute", "last 2 minutes": the words for a chart's window.
pub fn window_words(seconds: f64) -> String {
    let minutes = (seconds / 60.0).round() as i64;
    if minutes <= 1 {
        "last minute".into()
    } else {
        format!("last {minutes} minutes")
    }
}

/// The label under a chart's time axis: "now" at the right edge, "5 min" before it, "30 s" under a minute.
pub fn time_label(seconds_before_now: f64) -> String {
    let s = (-seconds_before_now).max(0.0);
    if s < 0.5 {
        "now".into()
    } else if s < 60.0 {
        format!("{} s", s.round() as i64)
    } else {
        format!("{} min", (s / 60.0).floor() as i64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_have_no_trailing_zeros() {
        assert_eq!(number(6.0, 1), "6");
        assert_eq!(number(1.5, 1), "1.5");
        assert_eq!(number(0.0, 1), "0");
        assert_eq!(number(2.15, 1), "2.2");
        assert_eq!(number(0.04, 1), "0");
        assert_eq!(number(1240.0, 0), "1240");
    }

    #[test]
    fn memory_below_one_gb_is_whole_mb() {
        assert_eq!(memory_in_use(0), "0 MB");
        assert_eq!(memory_in_use(48 << 20), "48 MB");
        assert_eq!(memory_in_use(512 << 20), "512 MB");
        assert_eq!(memory_in_use(1023 << 20), "1023 MB");
        assert_eq!(memory_in_use(1 << 30), "1 GB");
        assert_eq!(memory_in_use(3 << 29), "1.5 GB");
        assert_eq!(memory_in_use(-5), "0 MB");
    }

    #[test]
    fn memory_counts_binary_and_disk_counts_decimal() {
        assert_eq!(memory(6 << 30), "6 GB");
        assert_eq!(memory_mebibytes(512), "0.5 GB");
        assert_eq!(memory_mebibytes(4096), "4 GB");
        assert_eq!(disk(64_000_000_000), "64 GB");
        assert_eq!(disk(200_000_000), "0.2 GB");
        assert_eq!(disk(12_300_000), "12.3 MB");
        assert_eq!(disk(500_000), "500 KB");
        assert_eq!(disk(0), "0 KB");
        assert_eq!(text(19_800_000_000), "19.8 GB");
        assert_eq!(text(2_500_000_000_000), "2.5 TB");
    }

    #[test]
    fn speeds_and_counts() {
        assert_eq!(speed(33_400_000.0), "33 MB/s");
        assert_eq!(speed(800_000.0), "800 KB/s");
        assert_eq!(speed(10.0), "1 KB/s");
        assert_eq!(count(1240), "1,240");
        assert_eq!(count(7), "7");
        assert_eq!(count(1_234_567), "1,234,567");
        assert_eq!(percent(41.6), "42 %");
        assert_eq!(megabytes(412_300_000), "412 MB");
    }

    #[test]
    fn clock_and_axis_words() {
        assert_eq!(clock(42), "0:42");
        assert_eq!(clock(725), "12:05");
        assert_eq!(clock(3723), "1:02:03");
        assert_eq!(window_words(60.0), "last minute");
        assert_eq!(window_words(120.0), "last 2 minutes");
        assert_eq!(time_label(0.0), "now");
        assert_eq!(time_label(-30.0), "30 s");
        assert_eq!(time_label(-300.0), "5 min");
    }
}
