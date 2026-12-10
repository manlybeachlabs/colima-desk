//! Runs a program to its end, executor-neutral: the blocking work sits on a plain thread and the caller awaits an `async_channel`.
//! stderr is read line by line (a `\r` ends a line too, as Colima's download bar prints) and handed on while the program runs.

use super::config_file::Env;
use crate::spawn::SpawnRetrying as _;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunError {
    /// The program is not there or may not be run.
    Missing,
    TimedOut,
    Io(String),
}

/// Called with each line of stderr as it arrives.
pub type LineSink = Arc<dyn Fn(String) + Send + Sync>;

#[derive(Clone)]
pub struct Job {
    pub executable: PathBuf,
    pub args: Vec<String>,
    pub env: Env,
    pub timeout: Duration,
    pub on_stderr_line: Option<LineSink>,
}

/// Runs the job on its own thread; dropping the future does not stop the program (it ends or times out on its own).
pub async fn run(job: Job) -> Result<Output, RunError> {
    let (tx, rx) = async_channel::bounded(1);
    std::thread::spawn(move || {
        let _ = tx.send_blocking(run_blocking(&job));
    });
    rx.recv()
        .await
        .unwrap_or_else(|_| Err(RunError::Io("the runner thread ended".into())))
}

fn feed(
    mut pipe: impl Read,
    buffer: Arc<Mutex<Vec<u8>>>,
    sink: Option<LineSink>,
    done: async_channel::Sender<()>,
) {
    let mut chunk = [0u8; 4096];
    let mut line: Vec<u8> = vec![];
    loop {
        match pipe.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                buffer.lock().unwrap().extend_from_slice(&chunk[..n]);
                if let Some(sink) = &sink {
                    for byte in &chunk[..n] {
                        if *byte == b'\n' || *byte == b'\r' {
                            if !line.is_empty() {
                                sink(String::from_utf8_lossy(&line).to_string());
                                line.clear();
                            }
                        } else {
                            line.push(*byte);
                        }
                    }
                }
            }
        }
    }
    if let (Some(sink), false) = (&sink, line.is_empty()) {
        sink(String::from_utf8_lossy(&line).to_string());
    }
    let _ = done.send_blocking(());
}

pub fn run_blocking(job: &Job) -> Result<Output, RunError> {
    let mut command = Command::new(&job.executable);
    command
        .args(&job.args)
        .env_clear()
        .envs(&job.env)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn_retrying().map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound | std::io::ErrorKind::PermissionDenied => RunError::Missing,
        _ => RunError::Io(e.to_string()),
    })?;
    let out_buf = Arc::new(Mutex::new(vec![]));
    let err_buf = Arc::new(Mutex::new(vec![]));
    let (done_tx, done_rx) = async_channel::unbounded();
    if let Some(pipe) = child.stdout.take() {
        let (b, d) = (out_buf.clone(), done_tx.clone());
        std::thread::spawn(move || feed(pipe, b, None, d));
    }
    if let Some(pipe) = child.stderr.take() {
        let (b, d, s) = (err_buf.clone(), done_tx.clone(), job.on_stderr_line.clone());
        std::thread::spawn(move || feed(pipe, b, s, d));
    }
    drop(done_tx);
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(e) => return Err(RunError::Io(e.to_string())),
        }
        if started.elapsed() >= job.timeout {
            let _ = child.kill();
            let _ = child.wait();
            return Err(RunError::TimedOut);
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    // The readers end with the pipes; a grandchild that keeps a pipe open must not hold the call, so wait a bounded time.
    let grace = Instant::now();
    let mut ended = 0;
    while ended < 2 && grace.elapsed() < Duration::from_secs(2) {
        match done_rx.try_recv() {
            Ok(()) => ended += 1,
            Err(async_channel::TryRecvError::Closed) => break,
            Err(async_channel::TryRecvError::Empty) => std::thread::sleep(Duration::from_millis(5)),
        }
    }
    let text = |b: &Arc<Mutex<Vec<u8>>>| String::from_utf8_lossy(&b.lock().unwrap()).to_string();
    Ok(Output {
        code: status.code().unwrap_or(-1),
        stdout: text(&out_buf),
        stderr: text(&err_buf),
    })
}

/// Whether `path` is a file that may be run.
pub fn is_executable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        path.metadata()
            .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        path.is_file()
    }
}
