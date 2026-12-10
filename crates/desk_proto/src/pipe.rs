//! An in-memory byte pipe: `pipe()` gives a [`PipeWriter`] and a [`PipeReader`]. Tests wire a client to a server with two of them, no
//! process or socket. Dropping the writer ends the reader (a read returns 0 once the bytes are gone), like a closed ssh stream.

use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::sync::{Arc, Condvar, Mutex};

#[derive(Default)]
struct Shared {
    bytes: Mutex<(VecDeque<u8>, bool)>, // (queue, writer gone)
    ready: Condvar,
}

pub struct PipeReader(Arc<Shared>);
pub struct PipeWriter(Arc<Shared>);

pub fn pipe() -> (PipeReader, PipeWriter) {
    let shared = Arc::new(Shared::default());
    (PipeReader(shared.clone()), PipeWriter(shared))
}

impl Read for PipeReader {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let mut guard = self.0.bytes.lock().unwrap();
        while guard.0.is_empty() && !guard.1 {
            guard = self.0.ready.wait(guard).unwrap();
        }
        let n = out.len().min(guard.0.len());
        for slot in out.iter_mut().take(n) {
            *slot = guard.0.pop_front().expect("counted");
        }
        Ok(n)
    }
}

impl Write for PipeWriter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let mut guard = self.0.bytes.lock().unwrap();
        guard.0.extend(bytes);
        self.0.ready.notify_all();
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Drop for PipeWriter {
    fn drop(&mut self) {
        self.0.bytes.lock().unwrap().1 = true;
        self.0.ready.notify_all();
    }
}
