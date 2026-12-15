//! Running programs without an executor: `std::process` and plain threads, with `async_channel` between them and the async side.
//! Also finds tools (kubectl, the auth plugins) on a PATH that includes what a login shell would give.

use crate::spawn::SpawnRetrying as _;
use async_channel::{Receiver, Sender};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// One line a program printed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub stderr: bool,
    pub text: String,
}

/// How a program ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Exit {
    /// None when a signal ended it.
    pub code: Option<i32>,
    /// The deadline or the cancel check killed it.
    pub killed: bool,
}

impl Exit {
    pub fn success(&self) -> bool {
        self.code == Some(0)
    }
}

pub struct Spawn {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
    /// Kill the program after this long.
    pub deadline: Option<Duration>,
    /// Polled every 20 ms; true kills the program.
    pub cancel: Option<Box<dyn Fn() -> bool + Send>>,
}

impl Spawn {
    pub fn new(program: PathBuf, args: Vec<String>, env: BTreeMap<String, String>) -> Self {
        Self {
            program,
            args,
            env,
            deadline: None,
            cancel: None,
        }
    }
}

/// A started program. Dropping it does not stop the program: call [`Running::kill`].
pub struct Running {
    pub lines: Receiver<Line>,
    exit: Receiver<Exit>,
    child: Arc<Mutex<Child>>,
}

/// Kills the program and its direct children (kubectl's exec plugins: a sign-in plugin waiting for the browser), so a cancelled
/// sign-in ends at once (ia-S63). Nothing further down is signalled: a browser a plugin opened (`xdg-open` may leave it a descendant)
/// stays open. A program that has ended already is left alone (its id may belong to another process by now).
fn kill_tree(child: &mut Child) {
    if !matches!(child.try_wait(), Ok(None)) {
        return;
    }
    #[cfg(unix)]
    let plugins = children_of(child.id());
    let _ = child.kill();
    #[cfg(unix)]
    for pid in plugins {
        if let Ok(pid) = i32::try_from(pid) {
            // SAFETY: kill(2) signals one process by its id; it touches no memory.
            unsafe {
                libc::kill(pid, libc::SIGKILL);
            }
        }
    }
}

/// The ids of a process's direct children: `/proc/<pid>/task/*/children` on Linux, else `ps -A -o pid= -o ppid=` (macOS).
#[cfg(unix)]
pub fn children_of(pid: u32) -> Vec<u32> {
    let mut found = vec![];
    if let Ok(tasks) = std::fs::read_dir(format!("/proc/{pid}/task")) {
        for task in tasks.flatten() {
            if let Ok(text) = std::fs::read_to_string(task.path().join("children")) {
                found.extend(
                    text.split_whitespace()
                        .filter_map(|w| w.parse::<u32>().ok()),
                );
            }
        }
        return found;
    }
    let Ok(out) = Command::new("ps")
        .args(["-A", "-o", "pid=", "-o", "ppid="])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
    else {
        return found;
    };
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let mut words = line.split_whitespace();
        if let (Some(Ok(child)), Some(Ok(parent))) = (
            words.next().map(str::parse::<u32>),
            words.next().map(str::parse::<u32>),
        ) {
            if parent == pid {
                found.push(child);
            }
        }
    }
    found
}

impl Running {
    pub fn kill(&self) {
        if let Ok(mut child) = self.child.lock() {
            kill_tree(&mut child);
        }
    }

    pub async fn wait(&self) -> Exit {
        self.exit.recv().await.unwrap_or(Exit {
            code: None,
            killed: true,
        })
    }

    pub fn wait_blocking(&self) -> Exit {
        self.exit.recv_blocking().unwrap_or(Exit {
            code: None,
            killed: true,
        })
    }
}

/// Starts the program with exactly `env` (nothing inherited). The error is the OS error text.
pub fn spawn(spec: Spawn) -> std::io::Result<Running> {
    let mut command = Command::new(&spec.program);
    command
        .args(&spec.args)
        .env_clear()
        .envs(&spec.env)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn_retrying()?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let (line_tx, lines) = async_channel::bounded::<Line>(1024);
    let (exit_tx, exit) = async_channel::bounded::<Exit>(1);
    let child = Arc::new(Mutex::new(child));
    if let Some(out) = stdout {
        read_lines(out, false, line_tx.clone());
    }
    if let Some(err) = stderr {
        read_lines(err, true, line_tx.clone());
    }
    drop(line_tx);
    let watched = child.clone();
    let closer = lines.clone();
    let started = Instant::now();
    std::thread::spawn(move || {
        let mut killed = false;
        loop {
            {
                let mut child = watched.lock().unwrap();
                if let Ok(Some(status)) = child.try_wait() {
                    let _ = exit_tx.send_blocking(Exit {
                        code: status.code(),
                        killed,
                    });
                    // A grandchild (an auth plugin, a `sleep`) may keep the pipes open: give the readers a moment, then end the stream.
                    drop(child);
                    std::thread::sleep(Duration::from_millis(300));
                    closer.close();
                    return;
                }
                if !killed {
                    let late = spec.deadline.is_some_and(|limit| started.elapsed() > limit);
                    let cancelled = spec.cancel.as_ref().is_some_and(|check| check());
                    if late || cancelled {
                        killed = true;
                        kill_tree(&mut child);
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    });
    Ok(Running { lines, exit, child })
}

fn read_lines<R: Read + Send + 'static>(source: R, stderr: bool, tx: Sender<Line>) {
    std::thread::spawn(move || {
        let mut reader = BufReader::new(source);
        let mut buffer = Vec::new();
        loop {
            buffer.clear();
            match reader.read_until(b'\n', &mut buffer) {
                Ok(0) | Err(_) => return,
                Ok(_) => {
                    let mut text = String::from_utf8_lossy(&buffer).into_owned();
                    while text.ends_with('\n') || text.ends_with('\r') {
                        text.pop();
                    }
                    if tx.send_blocking(Line { stderr, text }).is_err() {
                        return;
                    }
                }
            }
        }
    });
}

/// What a finished program printed.
#[derive(Debug, Clone)]
pub struct Output {
    pub exit: Exit,
    pub stdout: String,
    pub stderr: String,
}

/// Kills the program (and its plugins) when the future that waits for it is dropped before it ended (a cancelled sign-in, ia-S63).
struct KillOnDrop<'a> {
    running: &'a Running,
    ended: bool,
}

impl Drop for KillOnDrop<'_> {
    fn drop(&mut self) {
        if !self.ended {
            self.running.kill();
        }
    }
}

/// Runs to the end (or the deadline) and collects both streams. Dropping the future kills the program and its direct children.
pub async fn run(spec: Spawn) -> std::io::Result<Output> {
    let running = spawn(spec)?;
    let mut guard = KillOnDrop {
        running: &running,
        ended: false,
    };
    let (mut out, mut err) = (Vec::new(), Vec::new());
    while let Ok(line) = running.lines.recv().await {
        if line.stderr {
            err.push(line.text);
        } else {
            out.push(line.text);
        }
    }
    let exit = running.wait().await;
    guard.ended = true;
    Ok(Output {
        exit,
        stdout: out.join("\n"),
        stderr: err.join("\n"),
    })
}

/// A free TCP port on localhost (bind to port 0 and read it back).
pub fn free_local_port() -> std::io::Result<u16> {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0))?;
    Ok(listener.local_addr()?.port())
}

// ---- finding tools -------------------------------------------------------------------------------------------------------------

/// Folders that hold cloud tools and kubectl when a desktop launcher gave the app a short PATH.
fn well_known_folders(home: Option<&str>) -> Vec<String> {
    let mut folders: Vec<String> = [
        "/opt/homebrew/bin",
        "/usr/local/bin",
        "/usr/local/google-cloud-sdk/bin",
        "/snap/bin",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    if let Some(home) = home {
        for sub in [
            "google-cloud-sdk/bin",
            ".local/bin",
            "bin",
            ".krew/bin",
            ".linuxbrew/bin",
        ] {
            folders.push(format!("{home}/{sub}"));
        }
    }
    folders.push("/home/linuxbrew/.linuxbrew/bin".to_string());
    folders
}

/// The PATH of the login shell (`$SHELL -l -i -c 'echo $PATH'`), read once per run of the app. A desktop launcher starts the app with a
/// short PATH (`/usr/bin:/bin`), while kubeconfigs call `gke-gcloud-auth-plugin`, `aws` or `kubelogin` from the folders a shell adds.
/// Empty when the shell does not answer in five seconds.
pub fn login_shell_path(shell: Option<&str>) -> Vec<String> {
    LOGIN_PATH
        .get_or_init(|| probe_login_shell(shell.unwrap_or("/bin/sh")))
        .clone()
}

static LOGIN_PATH: OnceLock<Vec<String>> = OnceLock::new();

/// The login shell's PATH when it was read already.
pub fn login_shell_path_cached() -> Option<Vec<String>> {
    LOGIN_PATH.get().cloned()
}

fn probe_login_shell(shell: &str) -> Vec<String> {
    const MARK: &str = "__DESK_PATH__";
    let fish = shell.ends_with("fish");
    let script = if fish {
        format!("printf '{MARK}%s{MARK}' (string join : $PATH)")
    } else {
        format!("printf '{MARK}%s{MARK}' \"$PATH\"")
    };
    let mut env = BTreeMap::new();
    for key in ["HOME", "USER", "SHELL", "TERM"] {
        if let Ok(value) = std::env::var(key) {
            env.insert(key.to_string(), value);
        }
    }
    env.insert("DESK_PROBE".into(), "1".into());
    let mut spec = Spawn::new(
        PathBuf::from(shell),
        vec!["-l".into(), "-i".into(), "-c".into(), script],
        env,
    );
    spec.deadline = Some(Duration::from_secs(5));
    let Ok(running) = spawn(spec) else {
        return Vec::new();
    };
    let mut stdout = String::new();
    while let Ok(line) = running.lines.recv_blocking() {
        if !line.stderr {
            stdout.push_str(&line.text);
            stdout.push('\n');
        }
    }
    let _ = running.wait_blocking();
    let Some(start) = stdout.find(MARK) else {
        return Vec::new();
    };
    let rest = &stdout[start + MARK.len()..];
    let Some(end) = rest.find(MARK) else {
        return Vec::new();
    };
    split_path(&rest[..end])
}

/// The probe without the once-per-run cache, for tests of the marker reading.
#[cfg(test)]
pub fn probe_login_shell_for_tests(shell: &str) -> Vec<String> {
    probe_login_shell(shell)
}

pub fn split_path(path: &str) -> Vec<String> {
    path.split(':')
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

/// `process` first (what the person launched us with wins), then the login shell's, then the well-known folders that exist; no repeats.
pub fn merge_path(process: &str, login: &[String], home: Option<&str>) -> String {
    let mut out: Vec<String> = Vec::new();
    let known = well_known_folders(home);
    let extra = known.iter().filter(|f| Path::new(f.as_str()).is_dir());
    let all = split_path(process)
        .into_iter()
        .chain(login.iter().cloned())
        .chain(extra.cloned());
    for folder in all {
        if !out.contains(&folder) {
            out.push(folder);
        }
    }
    out.join(":")
}

/// The first executable called `name` in the folders of `path`.
pub fn find_in_path(name: &str, path: &str) -> Option<PathBuf> {
    split_path(path)
        .into_iter()
        .map(|folder| Path::new(&folder).join(name))
        .find(|candidate| is_executable(candidate))
}

fn is_executable(path: &Path) -> bool {
    // No permission bits here: that keeps this file free of Unix-only code (a file that is not executable fails to start, with a plain error).
    path.is_file()
}
