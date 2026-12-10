//! A program in a pseudo terminal as a [`TerminalSession`] (`kubectl exec -it`).

use async_channel::Receiver;
use async_trait::async_trait;
use desk_model::clients::TerminalSession;
use desk_model::{DeskError, DeskResult, ErrorCode, TerminalSize};
use portable_pty::{native_pty_system, CommandBuilder, MasterPty, PtySize};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};

pub struct PtySession {
    output: Receiver<Vec<u8>>,
    writer: Mutex<Box<dyn Write + Send>>,
    master: Mutex<Box<dyn MasterPty + Send>>,
    killer: Mutex<Box<dyn portable_pty::ChildKiller + Send + Sync>>,
    exit: Arc<Mutex<Option<i32>>>,
}

fn size_of(size: TerminalSize) -> PtySize {
    PtySize {
        rows: size.rows.max(1),
        cols: size.columns.max(1),
        pixel_width: 0,
        pixel_height: 0,
    }
}

fn failed(what: &str, error: impl std::fmt::Display) -> DeskError {
    DeskError::new(
        ErrorCode::CommandFailed,
        format!("Could not open the terminal: {what}"),
    )
    .with_recovery(error.to_string())
}

impl PtySession {
    /// Starts `program args` with exactly `env` in a pseudo terminal of `size`.
    pub fn start(
        program: &Path,
        args: &[String],
        env: &BTreeMap<String, String>,
        size: TerminalSize,
    ) -> DeskResult<Arc<dyn TerminalSession>> {
        let pair = native_pty_system()
            .openpty(size_of(size))
            .map_err(|e| failed("no pseudo terminal", e))?;
        let mut command = CommandBuilder::new(program);
        command.args(args);
        command.env_clear();
        for (key, value) in env {
            command.env(key, value);
        }
        command.env("TERM", "xterm-256color");
        let mut child = pair
            .slave
            .spawn_command(command)
            .map_err(|e| failed("the program did not start", e))?;
        drop(pair.slave);
        let killer = child.clone_killer();
        let mut reader = pair
            .master
            .try_clone_reader()
            .map_err(|e| failed("no reader", e))?;
        let writer = pair
            .master
            .take_writer()
            .map_err(|e| failed("no writer", e))?;
        let (tx, output) = async_channel::unbounded::<Vec<u8>>();
        std::thread::spawn(move || {
            let mut buffer = [0u8; 8192];
            loop {
                match reader.read(&mut buffer) {
                    Ok(0) | Err(_) => return,
                    Ok(n) => {
                        if tx.send_blocking(buffer[..n].to_vec()).is_err() {
                            return;
                        }
                    }
                }
            }
        });
        let exit = Arc::new(Mutex::new(None));
        let done = exit.clone();
        std::thread::spawn(move || {
            let code = child.wait().map(|s| s.exit_code() as i32).unwrap_or(-1);
            *done.lock().unwrap() = Some(code);
        });
        Ok(Arc::new(Self {
            output,
            writer: Mutex::new(writer),
            master: Mutex::new(pair.master),
            killer: Mutex::new(killer),
            exit,
        }))
    }
}

#[async_trait]
impl TerminalSession for PtySession {
    fn output(&self) -> Receiver<Vec<u8>> {
        self.output.clone()
    }

    async fn write(&self, bytes: &[u8]) -> DeskResult<()> {
        let mut writer = self.writer.lock().unwrap();
        writer
            .write_all(bytes)
            .and_then(|_| writer.flush())
            .map_err(|e| {
                DeskError::new(ErrorCode::CommandFailed, format!("The terminal ended: {e}"))
            })
    }

    async fn resize(&self, size: TerminalSize) -> DeskResult<()> {
        self.master
            .lock()
            .unwrap()
            .resize(size_of(size))
            .map_err(|e| DeskError::new(ErrorCode::CommandFailed, format!("Could not resize: {e}")))
    }

    async fn exit_code(&self) -> Option<i32> {
        *self.exit.lock().unwrap()
    }

    async fn close(&self) {
        let _ = self.killer.lock().unwrap().kill();
    }
}

impl Drop for PtySession {
    fn drop(&mut self) {
        if let Ok(mut killer) = self.killer.lock() {
            let _ = killer.kill();
        }
    }
}
