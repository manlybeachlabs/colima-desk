// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! One process: the first launch listens on a socket in `$XDG_RUNTIME_DIR`; a second launch asks it to bring its window forward and
//! ends. A socket file left by a crash (nothing listens on it) is replaced.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const SOCKET_NAME: &str = "colima-desk.sock";

/// What the first launch hears.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wish {
    /// Bring the window forward (open one if only the tray is left).
    Raise,
}

pub enum Claim {
    /// This is the first launch: `wishes` brings what later launches ask for.
    First(async_channel::Receiver<Wish>),
    /// Another launch was running and has been asked to come forward; this process should end.
    Forwarded,
    /// The socket could not be used (a long runtime path, no permission): carry on as the only process, without the guard.
    Unguarded(String),
}

pub fn socket_path(runtime_dir: &Path) -> PathBuf {
    runtime_dir.join(SOCKET_NAME)
}

pub fn claim(runtime_dir: &Path) -> Claim {
    let path = socket_path(runtime_dir);
    let _ = std::fs::create_dir_all(runtime_dir);
    for _ in 0..2 {
        match UnixListener::bind(&path) {
            Ok(listener) => return Claim::First(serve(listener)),
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
                if forward(&path) {
                    return Claim::Forwarded;
                }
                // Nobody answers: the file is left from a crash. Take it over.
                let _ = std::fs::remove_file(&path);
            }
            Err(e) => return Claim::Unguarded(format!("{}: {e}", path.display())),
        }
    }
    Claim::Unguarded(format!(
        "{} is taken by something that does not answer",
        path.display()
    ))
}

/// Asks the running launch to come forward. `true` when it answered.
fn forward(path: &Path) -> bool {
    let Ok(mut stream) = UnixStream::connect(path) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    if stream.write_all(b"raise\n").is_err() {
        return false;
    }
    let mut answer = String::new();
    BufReader::new(stream).read_line(&mut answer).is_ok() && answer.trim() == "ok"
}

fn serve(listener: UnixListener) -> async_channel::Receiver<Wish> {
    let (tx, rx) = async_channel::unbounded();
    std::thread::Builder::new()
        .name("one-process".into())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut line = String::new();
                let mut reader = BufReader::new(&stream);
                let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                if reader.read_line(&mut line).is_ok() && line.trim() == "raise" {
                    let _ = tx.send_blocking(Wish::Raise);
                    let _ = (&stream).write_all(b"ok\n");
                }
            }
        })
        .ok();
    rx
}

#[cfg(test)]
mod tests {
    use super::*;

    // A short folder: a unix socket path is limited to about 100 bytes.
    fn short_dir() -> tempfile::TempDir {
        tempfile::Builder::new()
            .prefix("cd-")
            .tempdir_in("/tmp")
            .unwrap()
    }

    #[test]
    fn case_wire_40_a_second_launch_brings_the_first_forward_and_ends() {
        let dir = short_dir();
        let Claim::First(wishes) = claim(dir.path()) else {
            panic!("the first launch must be first");
        };
        assert!(matches!(claim(dir.path()), Claim::Forwarded));
        assert_eq!(
            futures_lite::future::block_on(wishes.recv()).unwrap(),
            Wish::Raise
        );
    }

    #[test]
    fn case_wire_41_a_socket_left_by_a_crash_is_taken_over() {
        let dir = short_dir();
        // A bound socket whose owner is gone: bind, then drop the listener (the file stays).
        drop(UnixListener::bind(socket_path(dir.path())).unwrap());
        assert!(socket_path(dir.path()).exists());
        assert!(matches!(claim(dir.path()), Claim::First(_)));
    }
}
