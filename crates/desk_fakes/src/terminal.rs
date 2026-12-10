//! The scripted terminal session (answers like a small shell) and the fixed file tree of the fake containers.

use crate::docker::find_container;
use crate::machines::usage_of;
use crate::World;
use async_channel::{Receiver, Sender};
use async_trait::async_trait;
use chrono::Duration as D;
use desk_model::*;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

fn entry(
    now: Timestamp,
    path: &str,
    kind: FileKind,
    size: i64,
    ago: i64,
    mode: &str,
    link: Option<&str>,
) -> FileEntry {
    FileEntry {
        path: path.into(),
        name: path.rsplit('/').next().unwrap_or(path).into(),
        kind,
        size,
        modified: Some(now - D::seconds(ago)),
        mode: mode.into(),
        link_target: link.map(String::from),
    }
}

/// A small fixed tree: /etc/hostname, /etc/os-release, /app/index.html, /var/log.
pub fn tree(now: Timestamp) -> BTreeMap<String, Vec<FileEntry>> {
    use FileKind::*;
    let e = |p: &str, k, size, ago, mode: &str, link| entry(now, p, k, size, ago, mode, link);
    BTreeMap::from([
        (
            "/".to_string(),
            vec![
                e("/app", Directory, 0, 86_400, "drwxr-xr-x", None),
                e("/bin", Symlink, 0, 1_209_600, "lrwxrwxrwx", Some("usr/bin")),
                e("/etc", Directory, 0, 7_200, "drwxr-xr-x", None),
                e("/var", Directory, 0, 604_800, "drwxr-xr-x", None),
            ],
        ),
        (
            "/app".to_string(),
            vec![
                e("/app/index.html", File, 612, 86_400, "-rw-r--r--", None),
                e("/app/config.json", File, 148, 86_400, "-rw-r--r--", None),
            ],
        ),
        (
            "/etc".to_string(),
            vec![
                e("/etc/hostname", File, 13, 7_200, "-rw-r--r--", None),
                e("/etc/os-release", File, 94, 604_800, "-rw-r--r--", None),
            ],
        ),
        (
            "/var".to_string(),
            vec![e("/var/log", Directory, 0, 3_600, "drwxr-xr-x", None)],
        ),
        ("/var/log".to_string(), vec![]),
    ])
}

pub fn files() -> BTreeMap<&'static str, &'static str> {
    BTreeMap::from([
        ("/app/index.html", "<!DOCTYPE html>\n<html><body><h1>Welcome</h1></body></html>\n"),
        ("/app/config.json", "{\n  \"port\": 80,\n  \"debug\": false\n}\n"),
        ("/etc/hostname", "fake-container\n"),
        ("/etc/os-release", "NAME=\"Alpine Linux\"\nID=alpine\nVERSION_ID=3.20.3\nPRETTY_NAME=\"Alpine Linux v3.20\"\n"),
    ])
}

/// A volume's helper container: the volume under /volume.
pub fn volume_tree(now: Timestamp) -> BTreeMap<String, Vec<FileEntry>> {
    use FileKind::*;
    BTreeMap::from([
        (
            "/".to_string(),
            vec![entry(now, "/volume", Directory, 0, 0, "drwxr-xr-x", None)],
        ),
        (
            "/volume".to_string(),
            vec![
                entry(now, "/volume/data", Directory, 0, 3_600, "drwxr-xr-x", None),
                entry(
                    now,
                    "/volume/README.txt",
                    File,
                    42,
                    3_600,
                    "-rw-r--r--",
                    None,
                ),
            ],
        ),
        (
            "/volume/data".to_string(),
            vec![entry(
                now,
                "/volume/data/db.sqlite",
                File,
                24_576,
                7_200,
                "-rw-r--r--",
                None,
            )],
        ),
    ])
}

pub fn volume_files() -> BTreeMap<&'static str, &'static str> {
    BTreeMap::from([(
        "/volume/README.txt",
        "Files of this volume, as a container sees them.\n",
    )])
}

struct TermState {
    line: String,
    cwd: String,
    code: Option<i32>,
}

/// A fake terminal: prints a banner and a prompt, echoes typing, and answers a few commands (`ls`, `ps`, `env`, `pwd`, `cd`, `cat`,
/// `echo`, `whoami`, `hostname`, `uname`, `clear`, `exit`) like a small shell.
pub struct FakeTerminal {
    tx: Sender<Vec<u8>>,
    rx: Receiver<Vec<u8>>,
    state: Mutex<TermState>,
    hostname: String,
    user_prompt: String,
    env: Vec<String>,
    processes: Vec<String>,
    now: Timestamp,
    volume: bool,
}

impl FakeTerminal {
    pub fn new(
        banner: &str,
        hostname: &str,
        prompt: &str,
        env: Vec<String>,
        processes: Vec<String>,
        now: Timestamp,
    ) -> Arc<Self> {
        let (tx, rx) = async_channel::unbounded();
        let t = Arc::new(Self {
            tx,
            rx,
            state: Mutex::new(TermState {
                line: String::new(),
                cwd: "/".into(),
                code: None,
            }),
            hostname: hostname.into(),
            user_prompt: prompt.into(),
            env,
            processes,
            now,
            volume: false,
        });
        t.print(&format!("{banner}\r\n{}", t.prompt("/")));
        t
    }

    fn prompt(&self, cwd: &str) -> String {
        if self.user_prompt.contains('~') || cwd == "/" {
            self.user_prompt.clone()
        } else {
            format!("{cwd} # ")
        }
    }

    fn print(&self, text: &str) {
        let _ = self.tx.try_send(text.as_bytes().to_vec());
    }

    fn run(&self, line: &str, st: &mut TermState) -> String {
        let mut parts = line.split_whitespace();
        let Some(cmd) = parts.next() else {
            return String::new();
        };
        let args: Vec<&str> = parts.collect();
        let resolve = |p: &str, cwd: &str| -> String {
            let abs = if p.starts_with('/') {
                p.to_string()
            } else if cwd == "/" {
                format!("/{p}")
            } else {
                format!("{cwd}/{p}")
            };
            if abs.len() > 1 {
                abs.trim_end_matches('/').to_string()
            } else {
                abs
            }
        };
        let tree = if self.volume {
            volume_tree(self.now)
        } else {
            tree(self.now)
        };
        match cmd {
            "ls" => {
                let dir = args
                    .iter()
                    .find(|a| !a.starts_with('-'))
                    .map(|a| resolve(a, &st.cwd))
                    .unwrap_or_else(|| st.cwd.clone());
                match tree.get(&dir) {
                    Some(entries) => {
                        let long = args.iter().any(|a| a.starts_with('-') && a.contains('l'));
                        if long {
                            entries
                                .iter()
                                .map(|e| {
                                    format!("{} 1 root root {:>6} {}\r\n", e.mode, e.size, e.name)
                                })
                                .collect()
                        } else if entries.is_empty() {
                            String::new()
                        } else {
                            format!(
                                "{}\r\n",
                                entries
                                    .iter()
                                    .map(|e| if e.kind == FileKind::Directory {
                                        format!("{}/", e.name)
                                    } else {
                                        e.name.clone()
                                    })
                                    .collect::<Vec<_>>()
                                    .join("  ")
                            )
                        }
                    }
                    None => format!(
                        "ls: {}: No such file or directory\r\n",
                        args.first().unwrap_or(&"")
                    ),
                }
            }
            "pwd" => format!("{}\r\n", st.cwd),
            "cd" => {
                let target = args
                    .first()
                    .map(|a| resolve(a, &st.cwd))
                    .unwrap_or_else(|| "/".into());
                if tree.contains_key(&target) {
                    st.cwd = target;
                    String::new()
                } else {
                    format!(
                        "sh: cd: can't cd to {}: No such file or directory\r\n",
                        args.first().unwrap_or(&"")
                    )
                }
            }
            "cat" => match args.first() {
                None => String::new(),
                Some(a) => match files().get(resolve(a, &st.cwd).as_str()) {
                    Some(text) => text.replace('\n', "\r\n"),
                    None => format!("cat: can't open '{a}': No such file or directory\r\n"),
                },
            },
            "echo" => format!("{}\r\n", args.join(" ")),
            "whoami" => "root\r\n".into(),
            "hostname" => format!("{}\r\n", self.hostname),
            "uname" => "Linux\r\n".into(),
            "id" => "uid=0(root) gid=0(root) groups=0(root)\r\n".into(),
            "env" | "printenv" => {
                let mut lines = self.env.clone();
                lines.push(format!("HOSTNAME={}", self.hostname));
                lines.push("HOME=/root".into());
                lines.push(format!("PWD={}", st.cwd));
                lines.iter().map(|l| format!("{l}\r\n")).collect()
            }
            "ps" => {
                let mut out = String::from("PID   USER     TIME  COMMAND\r\n");
                for (k, p) in self.processes.iter().enumerate() {
                    out.push_str(&format!("{:>3}   root      0:0{}  {p}\r\n", k + 1, k % 10));
                }
                out
            }
            "clear" => "\x1b[2J\x1b[H".into(),
            "exit" => {
                st.code = Some(0);
                "exit\r\n".into()
            }
            other => format!("sh: {other}: not found\r\n"),
        }
    }
}

#[async_trait]
impl TerminalSession for FakeTerminal {
    fn output(&self) -> Receiver<Vec<u8>> {
        self.rx.clone()
    }

    async fn write(&self, bytes: &[u8]) -> DeskResult<()> {
        let mut st = self.state.lock().unwrap();
        if st.code.is_some() {
            return Err(DeskError::new(
                ErrorCode::CommandFailed,
                "The terminal has ended",
            ));
        }
        let mut echo = String::new();
        for &b in bytes {
            match b {
                13 | 10 => {
                    echo.push_str("\r\n");
                    let line = std::mem::take(&mut st.line);
                    let out = self.run(&line, &mut st);
                    echo.push_str(&out);
                    if st.code.is_none() {
                        echo.push_str(&self.prompt(&st.cwd));
                    }
                }
                8 | 127 => {
                    if st.line.pop().is_some() {
                        echo.push_str("\x08 \x08");
                    }
                }
                b if b >= 32 => {
                    st.line.push(b as char);
                    echo.push(b as char);
                }
                _ => {}
            }
        }
        let ended = st.code.is_some();
        drop(st);
        self.print(&echo);
        if ended {
            self.tx.close();
        }
        Ok(())
    }

    async fn resize(&self, _size: TerminalSize) -> DeskResult<()> {
        Ok(())
    }

    async fn exit_code(&self) -> Option<i32> {
        self.state.lock().unwrap().code
    }

    async fn close(&self) {
        let mut st = self.state.lock().unwrap();
        st.code.get_or_insert(0);
        drop(st);
        self.tx.close();
    }
}

#[async_trait]
impl Exec for World {
    async fn container(
        &self,
        target: &TargetId,
        id: &str,
        command: &[String],
        _size: TerminalSize,
    ) -> DeskResult<Arc<dyn TerminalSession>> {
        let (name, running, image, now) = self.with(|i| -> DeskResult<_> {
            let n = i.docker(target)?;
            let k = find_container(&i.nodes[n], id)?;
            let c = &i.nodes[n].content.containers[k];
            Ok((c.name.clone(), c.state.is_running(), c.image.clone(), i.now))
        })?;
        if !running {
            return Err(
                DeskError::invalid_input(format!("Container {name} is not running"))
                    .with_recovery("Start it first"),
            );
        }
        let env = vec![
            "PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin".to_string(),
            format!("IMAGE={image}"),
        ];
        let procs = vec!["/docker-entrypoint.sh".to_string(), "sh".to_string()];
        Ok(FakeTerminal::new(
            &format!("{} in {name}", command.join(" ")),
            &name,
            "/ # ",
            env,
            procs,
            now,
        ))
    }

    async fn machine(
        &self,
        target: &TargetId,
        _size: TerminalSize,
    ) -> DeskResult<Arc<dyn TerminalSession>> {
        let now = self.with(|i| usage_of(i, target).map(|_| i.now))?;
        let name = target
            .as_str()
            .rsplit('/')
            .next()
            .unwrap_or("default")
            .to_string();
        Ok(FakeTerminal::new(
            &format!("Welcome to Ubuntu 24.04.3 LTS (colima {name})"),
            &format!("colima-{name}"),
            "colima:~$ ",
            vec!["SHELL=/bin/bash".into()],
            vec!["/sbin/init".into(), "dockerd".into(), "containerd".into()],
            now,
        ))
    }

    async fn pod(
        &self,
        target: &TargetId,
        namespace: &str,
        pod: &str,
        _container: Option<&str>,
        _size: TerminalSize,
    ) -> DeskResult<Arc<dyn TerminalSession>> {
        let (phase, now) = self.with(|i| -> DeskResult<_> {
            let n = &i.nodes[i.kube(target)?];
            let p = n
                .content
                .pods
                .iter()
                .find(|p| p.namespace == namespace && p.name == pod)
                .ok_or_else(|| DeskError::invalid_input(format!("No pod {namespace}/{pod}")))?;
            Ok((p.phase.clone(), i.now))
        })?;
        if phase != "Running" {
            return Err(DeskError::new(
                ErrorCode::CommandFailed,
                format!("pod {pod} is not running ({phase})"),
            )
            .with_recovery("Wait for it to run, then try again"));
        }
        Ok(FakeTerminal::new(
            &format!("sh in {pod}"),
            pod,
            "/ # ",
            vec![
                "KUBERNETES_SERVICE_HOST=10.43.0.1".to_string(),
                format!("POD_NAMESPACE={namespace}"),
            ],
            vec!["/app/server".into(), "sh".into()],
            now,
        ))
    }
}
