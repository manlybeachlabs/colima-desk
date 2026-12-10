//! Shared helpers of the Docker engine tests: a scripted engine on a real unix socket, and the golden files.
#![allow(dead_code)]

use desk_core::docker::containers::{DockerContainers, StaticEngines};
use desk_core::docker::http::DockerEngine;
use desk_core::docker::transport::UnixTransport;
use desk_model::TargetId;
use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

pub fn golden(file: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/golden/docker")
        .join(file);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// A short socket path (unix socket paths are limited to about 100 bytes).
pub fn socket_path(label: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    PathBuf::from(format!("/tmp/dkrs-{}-{n}-{label}.sock", std::process::id()))
}

#[derive(Debug, Clone)]
pub struct Req {
    pub method: String,
    pub target: String,
    pub head: String,
    pub body: Vec<u8>,
}

impl Req {
    /// The target without the API version prefix.
    pub fn path(&self) -> String {
        match self.target.strip_prefix("/v1.44") {
            Some(rest) => rest.to_string(),
            None => self.target.clone(),
        }
    }
}

pub type Handler = Arc<dyn Fn(&Req, &mut UnixStream) + Send + Sync>;

/// An engine that answers each connection with `handler`; `/version` is answered by the golden file.
pub struct Scripted {
    pub path: PathBuf,
    pub requests: Arc<Mutex<Vec<Req>>>,
}

impl Drop for Scripted {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

pub fn read_request(stream: &mut UnixStream) -> Option<Req> {
    let mut buf = Vec::new();
    let mut byte = [0u8; 1];
    while !buf.ends_with(b"\r\n\r\n") {
        match stream.read(&mut byte) {
            Ok(1) => buf.push(byte[0]),
            _ => return None,
        }
    }
    let head = String::from_utf8_lossy(&buf).to_string();
    let first = head.lines().next().unwrap_or("").to_string();
    let mut parts = first.split(' ');
    let method = parts.next().unwrap_or("").to_string();
    let target = parts.next().unwrap_or("").to_string();
    let length = head
        .lines()
        .find_map(|l| {
            l.to_lowercase()
                .strip_prefix("content-length:")
                .map(|v| v.trim().parse::<usize>().unwrap_or(0))
        })
        .unwrap_or(0);
    let mut body = vec![0u8; length];
    stream.read_exact(&mut body).ok()?;
    Some(Req {
        method,
        target,
        head,
        body,
    })
}

pub fn scripted(handler: impl Fn(&Req, &mut UnixStream) + Send + Sync + 'static) -> Scripted {
    scripted_with_version(&golden("version.json"), handler)
}

pub fn scripted_with_version(
    version: &str,
    handler: impl Fn(&Req, &mut UnixStream) + Send + Sync + 'static,
) -> Scripted {
    let path = socket_path("s");
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path).expect("bind");
    let requests = Arc::new(Mutex::new(Vec::new()));
    let log = requests.clone();
    let handler: Handler = Arc::new(handler);
    let version = version.to_string();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            let handler = handler.clone();
            let log = log.clone();
            let version = version.clone();
            std::thread::spawn(move || {
                if let Some(request) = read_request(&mut stream) {
                    log.lock().unwrap().push(request.clone());
                    if request.target == "/version" {
                        stream.write_all(&json(200, &version)).ok();
                    } else {
                        handler(&request, &mut stream);
                    }
                }
            });
        }
    });
    Scripted { path, requests }
}

impl Scripted {
    /// The requests after the version probe, as `METHOD path` without the API prefix.
    pub fn calls(&self) -> Vec<String> {
        self.requests
            .lock()
            .unwrap()
            .iter()
            .filter(|r| r.target != "/version")
            .map(|r| format!("{} {}", r.method, r.path()))
            .collect()
    }

    pub fn engine(&self) -> Arc<DockerEngine> {
        Arc::new(DockerEngine::new(Arc::new(UnixTransport::new(&self.path))))
    }

    pub fn target() -> TargetId {
        TargetId::new("docker/test")
    }

    pub fn client(&self) -> DockerContainers {
        DockerContainers::new(Arc::new(
            StaticEngines::new().with(Self::target(), self.engine()),
        ))
    }
}

pub fn response(status: u16, headers: &[(&str, &str)], body: &[u8]) -> Vec<u8> {
    let reason = match status {
        200 => "OK",
        201 => "Created",
        204 => "No Content",
        304 => "Not Modified",
        404 => "Not Found",
        409 => "Conflict",
        _ => "Status",
    };
    let mut out = format!("HTTP/1.1 {status} {reason}\r\n");
    for (n, v) in headers {
        out.push_str(&format!("{n}: {v}\r\n"));
    }
    if status != 204 && status != 304 {
        out.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    out.push_str("\r\n");
    let mut bytes = out.into_bytes();
    bytes.extend_from_slice(body);
    bytes
}

pub fn json(status: u16, body: &str) -> Vec<u8> {
    response(
        status,
        &[("Content-Type", "application/json")],
        body.as_bytes(),
    )
}

pub fn chunked_head(headers: &[(&str, &str)]) -> Vec<u8> {
    let mut out = String::from("HTTP/1.1 200 OK\r\n");
    for (n, v) in headers {
        out.push_str(&format!("{n}: {v}\r\n"));
    }
    out.push_str("Transfer-Encoding: chunked\r\n\r\n");
    out.into_bytes()
}

pub fn chunk(data: &[u8]) -> Vec<u8> {
    let mut out = format!("{:x}\r\n", data.len()).into_bytes();
    out.extend_from_slice(data);
    out.extend_from_slice(b"\r\n");
    out
}

pub const END_CHUNK: &[u8] = b"0\r\n\r\n";

/// A multiplexed log frame.
pub fn frame(stream: u8, text: &str) -> Vec<u8> {
    let mut out = vec![stream, 0, 0, 0];
    out.extend_from_slice(&(text.len() as u32).to_be_bytes());
    out.extend_from_slice(text.as_bytes());
    out
}

pub fn run<T>(future: impl std::future::Future<Output = T>) -> T {
    futures_lite::future::block_on(future)
}

/// Waits (briefly) until `check` is true.
pub fn eventually(what: &str, check: impl Fn() -> bool) {
    for _ in 0..200 {
        if check() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    panic!("timed out waiting for: {what}");
}
