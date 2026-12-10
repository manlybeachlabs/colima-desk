//! Output and error formatting of every command, in one place (counterpart of the Swift `Output`).
//!
//! Text goes to stdout; errors go to stderr as `cdesk: <message>` and a `hint:` line. With `--json` a result is `{"ok":true,"data":…}` and an
//! error `{"ok":false,"error":{…}}` on stdout. JSON keys are camelCase as in the Swift tool.

use desk_model::{DeskError, ErrorCode};
use serde::Serialize;
use serde_json::{json, Map, Value};

/// Keys whose inner keys are the user's own (labels, env): never converted.
const VERBATIM: [&str; 3] = ["labels", "env", "selector"];

pub fn camel(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut upper = false;
    for c in name.chars() {
        if c == '_' {
            upper = true;
        } else if upper {
            out.extend(c.to_uppercase());
            upper = false;
        } else {
            out.push(c);
        }
    }
    out
}

/// snake_case keys to camelCase, then the names the Swift model spells differently.
pub fn to_swift_keys(value: Value, renames: &[(&str, &str)]) -> Value {
    match value {
        Value::Object(map) => {
            let mut out = Map::new();
            for (k, v) in map {
                let mut key = camel(&k);
                if let Some((_, to)) = renames.iter().find(|(from, _)| *from == key) {
                    key = (*to).to_string();
                }
                let v = if VERBATIM.contains(&k.as_str()) {
                    v
                } else {
                    to_swift_keys(v, renames)
                };
                out.insert(key, v);
            }
            Value::Object(out)
        }
        Value::Array(items) => Value::Array(
            items
                .into_iter()
                .map(|v| to_swift_keys(v, renames))
                .collect(),
        ),
        other => other,
    }
}

pub fn data_value<T: Serialize>(value: &T, renames: &[(&str, &str)]) -> Value {
    to_swift_keys(serde_json::to_value(value).unwrap_or(Value::Null), renames)
}

pub fn envelope_ok(data: Value) -> String {
    pretty(&json!({"ok": true, "data": data}))
}

pub fn envelope_error(error: &DeskError) -> String {
    pretty(&json!({"ok": false, "error": data_value(error, &[])}))
}

/// Pretty printed with sorted keys (serde_json's maps are sorted).
pub fn pretty(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_else(|_| "{}".into())
}

pub fn compact<T: Serialize>(value: &T) -> String {
    serde_json::to_string(&data_value(value, &[])).unwrap_or_else(|_| "{}".into())
}

/// The exit status of an error: 69 for "not built yet", else 1.
pub fn exit_code(error: &DeskError) -> i32 {
    if error.code == ErrorCode::NotBuiltYet {
        69
    } else {
        1
    }
}

/// A plain text table with left-aligned columns; the last column is not padded.
pub fn table(headers: &[&str], rows: &[Vec<String>]) -> String {
    let mut all: Vec<Vec<String>> = vec![headers.iter().map(|h| h.to_string()).collect()];
    all.extend(rows.iter().cloned());
    let widths: Vec<usize> = (0..headers.len())
        .map(|c| {
            all.iter()
                .map(|r| r.get(c).map_or(0, |x| x.chars().count()))
                .max()
                .unwrap_or(0)
        })
        .collect();
    all.iter()
        .map(|row| {
            row.iter()
                .enumerate()
                .map(|(c, cell)| {
                    if c + 1 == row.len() {
                        cell.clone()
                    } else {
                        format!("{cell:<w$}", w = widths[c])
                    }
                })
                .collect::<Vec<_>>()
                .join("  ")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// `ByteCountFormatter` (file style): decimal units, one decimal below 100 for KB and up, "Zero KB".
pub fn file_bytes(value: i64) -> String {
    if value == 0 {
        return "Zero KB".into();
    }
    if value < 1000 {
        return format!("{value} bytes");
    }
    let units = ["KB", "MB", "GB", "TB"];
    let mut n = value as f64 / 1000.0;
    let mut u = 0;
    while n >= 1000.0 && u < units.len() - 1 {
        n /= 1000.0;
        u += 1;
    }
    if n >= 100.0 || (n - n.round()).abs() < 0.05 && u == 0 {
        format!("{:.0} {}", n, units[u])
    } else {
        format!("{:.1} {}", n, units[u])
    }
}

/// GiB with a decimal only when needed (`MachinesFormat.size`).
pub fn gib(bytes: i64) -> String {
    let g = bytes as f64 / (1u64 << 30) as f64;
    if g == g.round() {
        format!("{} GiB", g as i64)
    } else {
        format!("{g:.1} GiB")
    }
}

pub fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            T[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            T[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}
