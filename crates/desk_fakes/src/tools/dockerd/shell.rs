// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The tiny shell behind fake exec sessions: echo, ls, cat, pwd, cd, whoami, hostname, env, uname, exit.

use super::http::Conn;
use super::model::{Cont, Exec};
use super::state::Engine;
use super::tar::{normalize, Tree};
use std::time::Duration;

#[derive(Default, Debug)]
pub struct Output {
    pub stdout: String,
    pub stderr: String,
    /// Some when the shell should end.
    pub exit: Option<i64>,
}

pub struct Shell {
    container: Cont,
    pub cwd: String,
    pub last_exit: i64,
}

pub fn tokenize(line: &str) -> Vec<String> {
    let mut out = vec![];
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut has = false;
    for ch in line.chars() {
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            } else {
                cur.push(ch);
            }
        } else if ch == '"' || ch == '\'' {
            quote = Some(ch);
            has = true;
        } else if ch == ' ' || ch == '\t' {
            if has || !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
                has = false;
            }
        } else {
            cur.push(ch);
        }
    }
    if has || !cur.is_empty() {
        out.push(cur);
    }
    out
}

impl Shell {
    pub fn new(container: Cont) -> Shell {
        Shell {
            container,
            cwd: "/".into(),
            last_exit: 0,
        }
    }

    fn resolve(&self, p: &str) -> String {
        normalize(&if p.starts_with('/') {
            p.to_string()
        } else {
            format!("{}/{p}", self.cwd)
        })
    }

    pub fn run(&mut self, engine: &Engine, line: &str) -> Output {
        let mut result = Output::default();
        for part in line.split(';') {
            let o = self.run_one(engine, part);
            result.stdout += &o.stdout;
            result.stderr += &o.stderr;
            if let Some(e) = o.exit {
                result.exit = Some(e);
                break;
            }
        }
        result
    }

    fn run_one(&mut self, engine: &Engine, line: &str) -> Output {
        let t = tokenize(line);
        let Some(cmd) = t.first() else {
            return Output::default();
        };
        let args = &t[1..];
        let mut o = Output::default();
        let c = &self.container;
        let short = &c.id[..c.id.len().min(12)];
        // The container's tree as it is now: the volumes may have been written since the session began.
        let tree = || {
            let files = engine.lock().volume_files.clone();
            Tree::of(c, &files)
        };
        match cmd.as_str() {
            "echo" => {
                let mut a = args;
                let mut newline = true;
                if a.first().is_some_and(|f| f == "-n") {
                    newline = false;
                    a = &a[1..];
                }
                o.stdout = a.join(" ") + if newline { "\n" } else { "" };
                self.last_exit = 0;
            }
            "pwd" => {
                o.stdout = format!("{}\n", self.cwd);
                self.last_exit = 0;
            }
            "whoami" => {
                o.stdout = "root\n".into();
                self.last_exit = 0;
            }
            "hostname" => {
                o.stdout = format!("{short}\n");
                self.last_exit = 0;
            }
            "uname" => {
                o.stdout = "Linux\n".into();
                self.last_exit = 0;
            }
            "id" => {
                o.stdout = "uid=0(root) gid=0(root) groups=0(root)\n".into();
                self.last_exit = 0;
            }
            "env" => {
                let mut env = c.env.clone();
                env.push(format!("HOSTNAME={short}"));
                env.push("HOME=/root".into());
                o.stdout = env.join("\n") + "\n";
                self.last_exit = 0;
            }
            "cd" => {
                let target = self.resolve(args.first().map_or("/", String::as_str));
                if tree().is_dir(&target) {
                    self.cwd = target;
                    self.last_exit = 0;
                } else {
                    o.stderr = format!(
                        "sh: cd: can't cd to {}: No such file or directory\n",
                        args.first().map_or("", String::as_str)
                    );
                    self.last_exit = 1;
                }
            }
            "ls" => {
                let target = self.resolve(
                    args.iter()
                        .find(|a| !a.starts_with('-'))
                        .map_or(".", String::as_str),
                );
                let tree = tree();
                if tree.is_dir(&target) {
                    let names = tree.children(&target);
                    o.stdout = if names.is_empty() {
                        String::new()
                    } else {
                        names.join("\n") + "\n"
                    };
                    self.last_exit = 0;
                } else if tree.files.contains_key(&target) {
                    o.stdout = format!("{}\n", args.last().cloned().unwrap_or(target));
                    self.last_exit = 0;
                } else {
                    o.stderr = format!(
                        "ls: {}: No such file or directory\n",
                        args.last().cloned().unwrap_or(target)
                    );
                    self.last_exit = 1;
                }
            }
            "cat" => {
                let tree = tree();
                for a in args {
                    if let Some(f) = tree.files.get(&self.resolve(a)) {
                        o.stdout += &String::from_utf8_lossy(f);
                        self.last_exit = 0;
                    } else {
                        o.stderr += &format!("cat: can't open '{a}': No such file or directory\n");
                        self.last_exit = 1;
                    }
                }
            }
            "exit" => {
                o.exit = Some(
                    args.first()
                        .and_then(|a| a.parse().ok())
                        .unwrap_or(self.last_exit),
                );
            }
            "true" => self.last_exit = 0,
            "false" => self.last_exit = 1,
            other => {
                o.stderr = format!("sh: {other}: not found\n");
                self.last_exit = 127;
            }
        }
        o
    }
}

pub fn is_shell(cmd: &[String]) -> bool {
    let Some(first) = cmd.first() else {
        return false;
    };
    let base = first.rsplit('/').next().unwrap_or(first);
    ["sh", "bash", "ash", "zsh"].contains(&base)
}

/// A multiplexed-stream frame.
pub fn frame(stream: u8, text: &str) -> Vec<u8> {
    let payload = text.as_bytes();
    let n = payload.len() as u32;
    let mut out = vec![stream, 0, 0, 0];
    out.extend_from_slice(&n.to_be_bytes());
    out.extend_from_slice(payload);
    out
}

/// Serves one hijacked exec session until the shell exits or the peer closes.
pub fn serve_exec(engine: &Engine, exec: &Exec, container: Cont, conn: &mut Conn) {
    let mut shell = Shell::new(container.clone());
    let tty = exec.tty;
    let emit = |conn: &mut Conn, o: &Output| {
        if tty {
            let text = (o.stdout.clone() + &o.stderr).replace('\n', "\r\n");
            if !text.is_empty() {
                conn.write_text(&text);
            }
        } else {
            if !o.stdout.is_empty() {
                conn.write(&frame(1, &o.stdout));
            }
            if !o.stderr.is_empty() {
                conn.write(&frame(2, &o.stderr));
            }
        }
    };
    let end = |conn: &mut Conn, code: i64| {
        engine.with(|s| {
            if let Some(e) = s.execs.get_mut(&exec.id) {
                e.running = false;
                e.exit_code = Some(code);
            }
            let attrs = [
                ("execID".to_string(), exec.id.clone()),
                ("exitCode".to_string(), code.to_string()),
            ]
            .into();
            s.emit(
                "container",
                "exec_die",
                &container.id,
                Some(&container.image),
                attrs,
            );
        });
        conn.close();
    };

    // One-shot command: `sh -c "..."` or a direct command.
    let c = &exec.cmd;
    if !(is_shell(c) && c.len() == 1) {
        let line = if is_shell(c) && c.len() >= 3 && c[1] == "-c" {
            c[2].clone()
        } else {
            c.join(" ")
        };
        let o = shell.run(engine, &line);
        emit(conn, &o);
        let code = o.exit.unwrap_or(shell.last_exit);
        end(conn, code);
        return;
    }
    // Interactive shell.
    let prompt = |conn: &mut Conn, shell: &Shell| {
        if tty {
            conn.write_text(&format!("{} # ", shell.cwd));
        }
    };
    prompt(conn, &shell);
    let mut line = String::new();
    while let Some(bytes) = conn.read_raw(Duration::from_millis(250)) {
        if engine.is_shutdown() {
            break;
        }
        for b in bytes {
            match b {
                13 | 10 => {
                    if tty {
                        conn.write_text("\r\n");
                    }
                    let o = shell.run(engine, &line);
                    line.clear();
                    emit(conn, &o);
                    if let Some(code) = o.exit {
                        end(conn, code);
                        return;
                    }
                    prompt(conn, &shell);
                }
                127 | 8 => {
                    if line.pop().is_some() && tty {
                        conn.write_text("\u{8} \u{8}");
                    }
                }
                3 => {
                    line.clear();
                    if tty {
                        conn.write_text("^C\r\n");
                    }
                    prompt(conn, &shell);
                }
                4 => {
                    if line.is_empty() {
                        let code = shell.last_exit;
                        end(conn, code);
                        return;
                    }
                }
                b if b >= 32 => {
                    line.push(b as char);
                    if tty {
                        conn.write_text(&(b as char).to_string());
                    }
                }
                _ => {}
            }
        }
    }
    let code = shell.last_exit;
    end(conn, code);
}
