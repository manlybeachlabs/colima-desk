// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! Small helpers: ids, times, JSON.

use super::model::Time;
use serde_json::Value;
use std::collections::hash_map::DefaultHasher;
use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};

/// A 64-hex-digit id made from a seed; the same seed always gives the same id.
pub fn hash(seed: &str) -> String {
    let mut out = String::with_capacity(64);
    for round in 0u8..4 {
        let mut h = DefaultHasher::new();
        round.hash(&mut h);
        seed.hash(&mut h);
        out.push_str(&format!("{:016x}", h.finish()));
    }
    out
}

/// Docker's time text: `2026-12-01T09:00:00.000000000Z`.
pub fn iso(t: Time) -> String {
    t.format("%Y-%m-%dT%H:%M:%S.%6f000Z").to_string()
}

pub fn human_age(seconds: i64) -> String {
    let s = seconds.max(0);
    match s {
        0 => "Less than a second".into(),
        1..=59 => format!("{s} seconds"),
        60..=119 => "About a minute".into(),
        120..=3599 => format!("{} minutes", s / 60),
        3600..=7199 => "About an hour".into(),
        7200..=86399 => format!("{} hours", s / 3600),
        86400..=172799 => "About a day".into(),
        _ => format!("{} days", s / 86400),
    }
}

pub fn parse_body(bytes: &[u8]) -> Value {
    match serde_json::from_slice::<Value>(bytes) {
        Ok(v @ Value::Object(_)) => v,
        _ => Value::Object(Default::default()),
    }
}

pub fn strings(v: &Value) -> Option<Vec<String>> {
    v.as_array().map(|a| {
        a.iter()
            .filter_map(|s| s.as_str().map(str::to_string))
            .collect()
    })
}

pub fn string_map(v: &Value) -> BTreeMap<String, String> {
    v.as_object()
        .map(|o| {
            o.iter()
                .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                .collect()
        })
        .unwrap_or_default()
}
