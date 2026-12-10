// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! Starting a process, with one retry rule: on Linux, starting a program fails with "Text file busy" (ETXTBSY) when the file was just
//! written and another thread of this process forked at that moment (the child holds the write handle until it execs). It clears in
//! milliseconds, so a start that fails that way is tried again a few times. Every process desk_core starts goes through here.

use std::io;
use std::process::{Child, Command};
use std::time::Duration;

/// ETXTBSY on Linux and macOS.
const TEXT_FILE_BUSY: i32 = 26;

pub trait SpawnRetrying {
    /// [`Command::spawn`], tried again (up to 8 times, 5 to 40 ms apart) while it fails with "Text file busy".
    fn spawn_retrying(&mut self) -> io::Result<Child>;
}

impl SpawnRetrying for Command {
    fn spawn_retrying(&mut self) -> io::Result<Child> {
        let mut wait = Duration::from_millis(5);
        for _ in 0..8 {
            match self.spawn() {
                Err(e) if e.raw_os_error() == Some(TEXT_FILE_BUSY) => {
                    std::thread::sleep(wait);
                    wait = (wait * 2).min(Duration::from_millis(40));
                }
                other => return other,
            }
        }
        self.spawn()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_normal_start_is_unchanged_and_a_missing_program_still_fails() {
        let out = Command::new("true")
            .spawn_retrying()
            .unwrap()
            .wait()
            .unwrap();
        assert!(out.success());
        let e = Command::new("/no/such/program")
            .spawn_retrying()
            .unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::NotFound);
    }
}
