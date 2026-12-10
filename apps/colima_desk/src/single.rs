// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! One process: the first launch listens on a socket in `$XDG_RUNTIME_DIR`; a second launch asks it to bring its window forward and
//! ends. A socket file left by a crash (nothing listens on it) is replaced. A unix socket path is limited to about 100 bytes: when
//! `$XDG_RUNTIME_DIR` is longer than that, the socket lives in a private folder under `/tmp` instead (the same one for every launch
//! that has the same runtime folder).

use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::{DirBuilderExt as _, MetadataExt as _};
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

/// The longest socket path we bind (the system limit is 108 bytes on Linux and 104 on macOS, with the final zero).
const MAX_SOCKET_PATH: usize = 100;

pub fn socket_path(runtime_dir: &Path) -> PathBuf {
    runtime_dir.join(SOCKET_NAME)
}

/// The socket for this runtime folder: inside it when that is short enough, else a short path in a private folder of `/tmp`
/// (`/tmp/colima-desk-<uid>/<hash of the runtime folder>.sock`, folder mode 0700 and ours, or an error saying why not).
pub fn socket_for(runtime_dir: &Path) -> Result<PathBuf, String> {
    let path = socket_path(runtime_dir);
    if path.as_os_str().len() <= MAX_SOCKET_PATH {
        return Ok(path);
    }
    let me = std::fs::metadata("/proc/self")
        .or_else(|_| std::fs::metadata(std::env::var_os("HOME").unwrap_or_else(|| "/".into())))
        .map_err(|e| format!("cannot tell who runs this process: {e}"))?
        .uid();
    let dir = PathBuf::from("/tmp").join(format!("colima-desk-{me}"));
    let _ = std::fs::DirBuilder::new().mode(0o700).create(&dir);
    let meta = std::fs::symlink_metadata(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    if !meta.is_dir() || meta.uid() != me || meta.mode() & 0o077 != 0 {
        return Err(format!(
            "{} is not a private folder of this user, so no socket goes there",
            dir.display()
        ));
    }
    use std::hash::{Hash as _, Hasher as _};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    runtime_dir.hash(&mut hasher);
    Ok(dir.join(format!("{:016x}.sock", hasher.finish())))
}

pub fn claim(runtime_dir: &Path) -> Claim {
    let path = match socket_for(runtime_dir) {
        Ok(path) => path,
        Err(why) => return Claim::Unguarded(why),
    };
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
    fn case_wire_42_a_long_runtime_folder_gets_a_short_socket_in_a_private_folder() {
        let long = short_dir().path().join("x".repeat(110));
        assert!(socket_path(&long).as_os_str().len() > MAX_SOCKET_PATH);
        let path = socket_for(&long).unwrap();
        assert!(
            path.as_os_str().len() <= MAX_SOCKET_PATH,
            "{}",
            path.display()
        );
        assert!(path.to_string_lossy().starts_with("/tmp/colima-desk-"));
        assert_eq!(
            socket_for(&long).unwrap(),
            path,
            "the same folder, the same socket"
        );
        let Claim::First(wishes) = claim(&long) else {
            panic!("a long runtime folder must not leave the app unguarded");
        };
        assert!(matches!(claim(&long), Claim::Forwarded));
        assert_eq!(
            futures_lite::future::block_on(wishes.recv()).unwrap(),
            Wish::Raise
        );
        let _ = std::fs::remove_file(path);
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
