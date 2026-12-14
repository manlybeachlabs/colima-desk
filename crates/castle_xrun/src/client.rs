// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! The client of the app's test socket (`COLIMA_DESK_TEST_IDS`): a Unix socket path or `tcp://127.0.0.1:port`. One request per
//! connection, one answer line.

use serde_json::Value;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::time::Duration;

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub enabled: bool,
    pub focused: bool,
    pub text: String,
}

impl Entry {
    pub fn centre(&self) -> (f64, f64) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    fn from_json(v: &Value) -> Option<Entry> {
        let f = |k: &str| v.get(k).and_then(|n| n.as_f64());
        Some(Entry {
            id: v.get("id")?.as_str()?.to_string(),
            x: f("x")?,
            y: f("y")?,
            w: f("w")?,
            h: f("h")?,
            enabled: v.get("enabled").and_then(|b| b.as_bool()).unwrap_or(true),
            focused: v.get("focused").and_then(|b| b.as_bool()).unwrap_or(false),
            text: v
                .get("text")
                .and_then(|t| t.as_str())
                .unwrap_or_default()
                .to_string(),
        })
    }
}

/// What `snapshot` answers: the window (points and scale), the page the app shows, and every element with an id.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub w: f64,
    pub h: f64,
    pub scale: f64,
    /// The window's origin on the screen in points (the window the test socket follows, when the app has several).
    pub x: f64,
    pub y: f64,
    pub page: String,
    pub ids: Vec<Entry>,
    /// The ids two elements drew in this frame (empty when every id is unique).
    pub duplicates: Vec<String>,
}

impl Snapshot {
    pub fn find(&self, id: &str) -> Option<&Entry> {
        self.ids.iter().find(|e| e.id == id)
    }
}

pub fn parse_snapshot(text: &str) -> Result<Snapshot, String> {
    let v: Value = serde_json::from_str(text)
        .map_err(|e| format!("The snapshot is not JSON: {e} (the app said: {text})"))?;
    let win = v.get("window").ok_or("The snapshot has no window")?;
    let n = |k: &str| win.get(k).and_then(|x| x.as_f64()).unwrap_or(0.0);
    Ok(Snapshot {
        w: n("w"),
        h: n("h"),
        scale: n("scale").max(1.0),
        x: n("x"),
        y: n("y"),
        page: v
            .get("page")
            .and_then(|p| p.as_str())
            .unwrap_or_default()
            .to_string(),
        ids: v
            .get("ids")
            .and_then(|i| i.as_array())
            .map(|a| a.iter().filter_map(Entry::from_json).collect())
            .unwrap_or_default(),
        duplicates: v
            .get("duplicates")
            .and_then(|i| i.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|d| d.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default(),
    })
}

#[derive(Clone, Debug)]
pub struct Client {
    target: String,
}

/// A free loopback port, for `tcp://127.0.0.1:<port>`.
pub fn free_port() -> std::io::Result<u16> {
    Ok(TcpListener::bind("127.0.0.1:0")?.local_addr()?.port())
}

impl Client {
    pub fn new(target: impl Into<String>) -> Self {
        Self {
            target: target.into(),
        }
    }

    pub fn target(&self) -> &str {
        &self.target
    }

    pub fn request(&self, cmd: &str) -> Result<String, String> {
        let mut line = String::new();
        if let Some(addr) = self.target.strip_prefix("tcp://") {
            let addr = addr
                .parse()
                .map_err(|e| format!("{addr} is not an address: {e}"))?;
            let mut s = TcpStream::connect_timeout(&addr, Duration::from_secs(2))
                .map_err(|e| format!("test socket {}: {e}", self.target))?;
            s.set_read_timeout(Some(Duration::from_secs(10))).ok();
            writeln!(s, "{cmd}").map_err(|e| e.to_string())?;
            BufReader::new(s)
                .read_line(&mut line)
                .map_err(|e| e.to_string())?;
        } else {
            #[cfg(unix)]
            {
                let mut s = std::os::unix::net::UnixStream::connect(&self.target)
                    .map_err(|e| format!("test socket {}: {e}", self.target))?;
                s.set_read_timeout(Some(Duration::from_secs(10))).ok();
                writeln!(s, "{cmd}").map_err(|e| e.to_string())?;
                BufReader::new(s)
                    .read_line(&mut line)
                    .map_err(|e| e.to_string())?;
            }
            #[cfg(not(unix))]
            return Err("A socket path works on Unix; use tcp://127.0.0.1:port".into());
        }
        Ok(line.trim().to_string())
    }

    pub fn ping(&self) -> bool {
        self.request("ping").is_ok_and(|a| a == "pong")
    }

    pub fn snapshot(&self) -> Result<Snapshot, String> {
        parse_snapshot(&self.request("snapshot")?)
    }

    /// A command that answers `ok` or `error: <words>`.
    pub fn command(&self, cmd: &str) -> Result<(), String> {
        match self.request(cmd)? {
            a if a == "ok" => Ok(()),
            a => Err(a.strip_prefix("error: ").unwrap_or(&a).to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_snapshot_reads_window_page_and_entries() {
        let s = parse_snapshot(r#"{"window":{"w":1280,"h":800,"scale":2},"page":"images","ids":[{"id":"a.b","x":10,"y":20,"w":100,"h":40,"enabled":false,"text":"hi"},{"id":"broken"}]}"#).unwrap();
        assert_eq!((s.scale, s.page.as_str(), s.ids.len()), (2.0, "images", 1));
        let e = s.find("a.b").unwrap();
        assert_eq!(
            (e.centre(), e.enabled, e.text.as_str()),
            ((60.0, 40.0), false, "hi")
        );
        assert!(parse_snapshot("nope").is_err());
    }

    #[test]
    fn the_client_speaks_the_line_protocol_over_loopback() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for c in l.incoming().flatten() {
                let mut out = c.try_clone().unwrap();
                for line in BufReader::new(c).lines().map_while(Result::ok) {
                    let a = match line.as_str() {
                        "ping" => "pong",
                        "press nope" => "error: no element with the id nope is on screen",
                        "press ok" => "ok",
                        _ => r#"{"window":{"w":10,"h":10,"scale":1},"page":"p","ids":[]}"#,
                    };
                    writeln!(out, "{a}").unwrap();
                }
            }
        });
        let c = Client::new(format!("tcp://127.0.0.1:{port}"));
        assert!(c.ping());
        assert_eq!(c.snapshot().unwrap().page, "p");
        assert_eq!(c.command("press ok"), Ok(()));
        assert!(c.command("press nope").unwrap_err().contains("no element"));
    }
}
