// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! Every SF Symbol name the app asks for exists on the system that draws it (a typo would silently keep Lucide on the Mac).
//! Where the system has no symbols (Linux) the checks pass without looking: the Linux build never asks.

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
