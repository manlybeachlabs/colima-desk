//! One module per area (`cdesk machines`, `cdesk containers`, …), each a port of the Swift `Areas/<Area>Command.swift`.

pub mod containers;
pub mod context;
pub mod files;
pub mod images;
pub mod kube;
pub mod machines;
pub mod networks;
pub mod stats;
pub mod targets;
pub mod volumes;

use crate::{Cx, Fail, Res};
use desk_model::DeskClients;
use serde::Serialize;
use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub use futures_lite::future::block_on;

/// A serde value as its plain word (`running`, `vz`).
pub fn word<T: Serialize>(value: &T) -> String {
    match serde_json::to_value(value) {
        Ok(serde_json::Value::String(s)) => s,
        Ok(other) => other.to_string(),
        Err(_) => String::new(),
    }
}

/// A usage error for a bad option value, as ArgumentParser words it.
pub fn bad_value(value: &str, option: &str) -> Fail {
    Fail::Usage(format!("The value '{value}' is invalid for '--{option}'"))
}

/// Parses an enum option by its serde word.
pub fn choice<T: serde::de::DeserializeOwned>(value: Option<&str>, option: &str) -> Res<Option<T>> {
    match value {
        None => Ok(None),
        Some(v) => serde_json::from_value(serde_json::Value::String(v.to_string()))
            .map(Some)
            .map_err(|_| bad_value(v, option)),
    }
}

/// Runs a long action; in text mode Colima's own progress lines go to stderr while it runs, so a first create is not silent.
pub fn with_progress<T>(
    cx: &mut Cx<'_, '_>,
    clients: &DeskClients,
    body: impl Future<Output = T>,
) -> T {
    if cx.json {
        return block_on(body);
    }
    let printed: Arc<Mutex<std::collections::HashMap<String, usize>>> = Arc::default();
    let done = Arc::new(AtomicBool::new(false));
    let updates = clients.operations.updates();
    let (p, d) = (printed.clone(), done.clone());
    let watcher = std::thread::spawn(move || {
        while !d.load(Ordering::SeqCst) {
            match updates.try_recv() {
                Ok(ops) => print_new(&p, &ops),
                Err(async_channel::TryRecvError::Empty) => {
                    std::thread::sleep(Duration::from_millis(30))
                }
                Err(_) => break,
            }
        }
    });
    let result = block_on(body);
    done.store(true, Ordering::SeqCst);
    let _ = watcher.join();
    print_new(&printed, &block_on(clients.operations.current()));
    result
}

fn print_new(
    seen: &Mutex<std::collections::HashMap<String, usize>>,
    ops: &[desk_model::DeskOperation],
) {
    let mut seen = seen.lock().unwrap();
    for op in ops {
        let done = seen.get(&op.id).copied().unwrap_or(0);
        for line in op.progress.iter().skip(done) {
            eprintln!("{line}");
        }
        seen.insert(op.id.clone(), op.progress.len());
    }
}
