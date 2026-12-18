// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! Every SF Symbol name the app asks for exists on the system that draws it (a typo would silently keep Lucide on the Mac).
//! Where the system has no symbols (Linux) the checks pass without looking: the Linux build never asks.
//! Also: every name has a way to be drawn on macOS 14 (the app's minimum), by Apple's own availability table.

use std::path::Path;

fn available() -> bool {
    desk_platform::symbols::available()
}

#[test]
fn every_mapped_symbol_exists() {
    if !available() {
        return;
    }
    let mut missing = Vec::new();
    for id in castle_kit::assets::icon_names() {
        if let Some((name, _)) = castle_kit::symbol_map::symbol_of(id) {
            if !desk_platform::symbols::exists(name) {
                missing.push(format!("{id} -> {name}"));
            }
        }
    }
    assert!(
        missing.is_empty(),
        "no such SF Symbol on this system: {missing:?}"
    );
}

/// The `"lucide-id:sf.symbol"` ids written in the sources (and `.symbol("…")` calls) name real symbols too.
#[test]
fn every_symbol_named_in_the_sources_exists() {
    if !available() {
        return;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates");
    let mut names = std::collections::BTreeSet::new();
    let mut stack = vec![root];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                let text = std::fs::read_to_string(&path).unwrap_or_default();
                collect(&text, &mut names);
            }
        }
    }
    assert!(!names.is_empty(), "the scan found no symbol names at all");
    let missing: Vec<_> = names
        .iter()
        .filter(|n| !desk_platform::symbols::exists(n))
        .collect();
    assert!(
        missing.is_empty(),
        "no such SF Symbol on this system: {missing:?}"
    );
}

/// `"lucide-id:sf.name"` string literals and `.symbol("sf.name")` arguments.
fn collect(text: &str, out: &mut std::collections::BTreeSet<String>) {
    let ids: std::collections::BTreeSet<&str> = castle_kit::assets::icon_names().collect();
    let mut i = 0;
    while let Some(q) = text[i..].find('"') {
        let start = i + q + 1;
        let Some(end) = text[start..].find('"') else {
            break;
        };
        let lit = &text[start..start + end];
        i = start + end + 1;
        if let Some((l, s)) = lit.split_once(':') {
            let ident = |t: &str, dots: bool| {
                !t.is_empty()
                    && t.bytes().all(|b| {
                        b.is_ascii_lowercase()
                            || b.is_ascii_digit()
                            || b == b'-'
                            || (dots && b == b'.')
                    })
            };
            if ids.contains(l) && ident(s, true) && !s.contains('-') {
                out.insert(s.to_string());
            }
        }
    }
    for part in text.split(".symbol(\"").skip(1) {
        if let Some(end) = part.find('"') {
            out.insert(part[..end].to_string());
        }
    }
}

/// Names newer than macOS 14.0 that the app still uses, each with what a Mac on 14 gets. Empty: every name the app uses is in SF Symbols 5
/// (macOS 14.0) or older. An entry is `(name, fallback)`: the fallback is another SF Symbol older than 14.0 (the call site then picks it by
/// the OS major), or `"lucide"` when the kit's Lucide drawing of the icon id is the intended look on 14 (the provider answers nothing for a
/// name the system lacks, and the kit draws Lucide then).
const NEWER_THAN_14: &[(&str, &str)] = &[];

/// The macOS release that introduced each symbol, from the system's own `name_availability.plist` (read through `plutil`, so on a Mac only).
fn availability() -> Option<std::collections::HashMap<String, String>> {
    let plist =
        "/System/Library/CoreServices/CoreGlyphs.bundle/Contents/Resources/name_availability.plist";
    if !Path::new(plist).exists() {
        return None;
    }
    let out = std::process::Command::new("plutil")
        .args(["-convert", "json", "-o", "-", plist])
        .output()
        .ok()?;
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    let release_macos: std::collections::HashMap<String, String> = json["year_to_release"]
        .as_object()?
        .iter()
        .filter_map(|(year, v)| Some((year.clone(), v["macOS"].as_str()?.to_string())))
        .collect();
    Some(
        json["symbols"]
            .as_object()?
            .iter()
            .filter_map(|(name, year)| {
                Some((name.clone(), release_macos.get(year.as_str()?)?.clone()))
            })
            .collect(),
    )
}

/// `"14.2"` as numbers, to compare.
fn version(v: &str) -> (u32, u32) {
    let mut it = v.split('.').map(|p| p.parse().unwrap_or(0));
    (it.next().unwrap_or(0), it.next().unwrap_or(0))
}

/// Every symbol name the app uses (the icon table and the names written in the sources) is older than macOS 14.0, or listed in
/// [`NEWER_THAN_14`] with a fallback: a Mac on 14 must not get a hole where an icon should be. Skipped off the Mac.
#[test]
fn every_symbol_has_a_macos_14_path() {
    let Some(symbols) = availability() else {
        return;
    };
    let mut names = std::collections::BTreeSet::new();
    for id in castle_kit::assets::icon_names() {
        if let Some((name, _)) = castle_kit::symbol_map::symbol_of(id) {
            names.insert(name.to_string());
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates");
    let mut stack = vec![root];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                collect(
                    &std::fs::read_to_string(&path).unwrap_or_default(),
                    &mut names,
                );
            }
        }
    }
    assert!(
        names.len() > 100,
        "the scan found only {} names",
        names.len()
    );
    let mut bad = Vec::new();
    for name in &names {
        let Some(release) = symbols.get(name) else {
            bad.push(format!("{name}: not in the availability table"));
            continue;
        };
        if version(release) <= (14, 0) {
            continue;
        }
        match NEWER_THAN_14.iter().find(|(n, _)| n == name) {
            None => bad.push(format!(
                "{name}: macOS {release}, no macOS 14 path (add it to NEWER_THAN_14 with a fallback)"
            )),
            Some((_, "lucide")) => {}
            Some((_, other)) => match symbols.get(*other) {
                Some(r) if version(r) <= (14, 0) => {}
                _ => bad.push(format!("{name}: its fallback {other} is not on macOS 14")),
            },
        }
    }
    assert!(bad.is_empty(), "symbols without a macOS 14 path: {bad:#?}");
    // A fallback entry for a name the app no longer uses, or one that 14 has after all, is a stale line.
    for (name, _) in NEWER_THAN_14 {
        assert!(
            names.contains(*name) && symbols.get(*name).is_some_and(|r| version(r) > (14, 0)),
            "{name} is listed in NEWER_THAN_14 but is not used or is not newer than 14"
        );
    }
}
