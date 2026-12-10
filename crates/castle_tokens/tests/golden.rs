//! The golden test: `tests/tokens.md` is written by hand from the Swift source; every cell must equal the Rust token.

use castle_tokens::{color, metrics, motion::Timing, shadow::SurfaceLevel, typography::TextStyle};

const GOLDEN: &str = include_str!("tokens.md");

/// The rows of the table that follows the heading `## <title>`, cells trimmed and backticks removed, header and rule skipped.
fn table(title: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut inside = false;
    let mut seen_rule = false;
    for line in GOLDEN.lines() {
        if let Some(h) = line.strip_prefix("## ") {
            inside = h.trim() == title;
            seen_rule = false;
            continue;
        }
        if inside && line.starts_with('|') {
            if line.contains("---") {
                seen_rule = true;
                continue;
            }
            if seen_rule {
                rows.push(
                    line.trim()
                        .trim_matches('|')
                        .split('|')
                        .map(|c| c.trim().replace('`', ""))
                        .collect(),
                );
            }
        }
    }
    assert!(!rows.is_empty(), "no table under '{title}'");
    rows
}

fn num(s: &str) -> f32 {
    s.parse().unwrap_or_else(|_| panic!("not a number: {s}"))
}

#[test]
fn colours_match_the_hand_written_table() {
    let rows = table("Colours");
    assert_eq!(rows.len(), color::ALL.len(), "one row per token");
    for t in color::ALL {
        let row = rows
            .iter()
            .find(|r| r[0] == t.swift)
            .unwrap_or_else(|| panic!("tokens.md has no row for {}", t.swift));
        let got = [
            t.light.describe(),
            t.dark.describe(),
            t.light_contrast.describe(),
            t.dark_contrast.describe(),
        ];
        for (i, name) in ["light", "dark", "light (contrast)", "dark (contrast)"]
            .iter()
            .enumerate()
        {
            assert_eq!(
                row[1 + i],
                got[i],
                "{} {name}: tokens.md says {}, Rust says {}",
                t.swift,
                row[1 + i],
                got[i]
            );
        }
        assert!(!row[5].is_empty(), "{} has no Swift citation", t.swift);
    }
}

#[test]
fn type_matches() {
    let rows = table("Type");
    assert_eq!(rows.len(), TextStyle::ALL.len());
    for s in TextStyle::ALL {
        let row = rows
            .iter()
            .find(|r| r[0] == s.swift_name())
            .unwrap_or_else(|| panic!("no row for {}", s.swift_name()));
        assert_eq!(num(&row[1]), s.size(), "{} size", s.swift_name());
        assert_eq!(num(&row[2]) as u16, s.weight(), "{} weight", s.swift_name());
    }
    // the six sizes of CastleScale.sizes
    let mut sizes: Vec<f32> = TextStyle::ALL
        .iter()
        .filter(|s| s.family() == castle_tokens::FontFamily::Text)
        .map(|s| s.size())
        .collect();
    sizes.sort_by(f32::total_cmp);
    sizes.dedup();
    assert_eq!(sizes, vec![11.0, 13.0, 15.0, 19.0, 20.0, 28.0]);
}

#[test]
fn radii_and_spacing_match() {
    for r in table("Radii") {
        let want = metrics::Radius::ALL
            .iter()
            .find(|x| x.swift_name() == r[0])
            .unwrap_or_else(|| panic!("radius {}", r[0]));
        assert_eq!(num(&r[1]), want.points().unwrap(), "radius {}", r[0]);
    }
    let spacing = table("Spacing");
    assert_eq!(spacing.len(), metrics::Space::ALL.len());
    for r in spacing {
        let want = metrics::Space::ALL
            .iter()
            .find(|x| x.swift_name() == r[0])
            .unwrap();
        assert_eq!(num(&r[1]), want.points(), "space {}", r[0]);
    }
}

#[test]
fn component_sizes_match() {
    use metrics::size;
    let want: &[(&str, f32)] = &[
        ("controlHeight", size::CONTROL_REGULAR),
        ("primaryHeight", size::PRIMARY),
        ("rowMinHeight", size::ROW_MIN),
        ("roundAction", size::TOOLBAR_ROUND),
        ("pageMargin", size::PAGE_MARGIN),
        ("narrowPageMargin", size::NARROW_PAGE_MARGIN),
        ("groupPadding", size::GROUP_PADDING),
        ("sheetPadding", size::SHEET_PADDING),
        ("gapBetweenGroups", size::GAP_BETWEEN_GROUPS),
        ("sheet footer button", size::CONTROL_SMALL),
        ("sheet width", size::SHEET_WIDTH),
        ("tab or segment height", size::SEGMENT),
        ("badge height", size::BADGE),
        ("empty-state tile", size::EMPTY_TILE),
        ("status shape, row", size::STATUS_ROW),
        ("status shape, head", size::STATUS_HEAD),
        (
            "disabled opacity (percent)",
            castle_tokens::DISABLED_OPACITY * 100.0,
        ),
        (
            "pressed scale (percent)",
            castle_tokens::display::PRESSED_SCALE * 100.0,
        ),
    ];
    let rows = table("Component sizes");
    assert_eq!(rows.len(), want.len());
    for (name, value) in want {
        let row = rows
            .iter()
            .find(|r| r[0] == *name)
            .unwrap_or_else(|| panic!("no row {name}"));
        assert!(
            (num(&row[1]) - value).abs() < 1e-4,
            "{name}: tokens.md {} vs Rust {value}",
            row[1]
        );
    }
}

#[test]
fn shadow_and_motion_match() {
    let seg = SurfaceLevel::Segment.shadow(false);
    assert_eq!(seg.len(), 1);
    let rows = table("Shadows");
    assert_eq!(
        rows[0][1],
        format!("{:.2}/{}/{}", seg[0].opacity, seg[0].radius, seg[0].y)
    );
    assert_eq!(
        SurfaceLevel::Segment.shadow(true),
        seg,
        "one value in both appearances"
    );
    let m = table("Motion");
    assert_eq!(num(&m[0][1]), Timing::EASE_OUT);
    assert_eq!(num(&m[1][1]), Timing::LOOP);
    assert_eq!(castle_tokens::Spring::Snappy.duration(), Timing::EASE_OUT);
}
