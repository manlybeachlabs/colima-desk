// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! Routes Engine API requests to the fake engine.

use super::http::{Conn, Request};
use super::json::API_VERSION;
use super::model::*;
use super::shell::{frame, serve_exec, Shell};
use super::state::{Engine, Fail, Res, State};
use super::tar::{self, Entry, Tree};
use super::util::{iso, parse_body, string_map, strings};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::time::Duration;

type Filters = BTreeMap<String, Vec<String>>;

fn strip_version(path: &str) -> &str {
    let Some(rest) = path.strip_prefix("/v") else {
        return path;
    };
    let digits = rest
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(rest.len());
    let version = &rest[..digits];
    if version.contains('.') && !version.starts_with('.') && !version.ends_with('.') {
        &rest[digits..]
    } else {
        path
    }
}

fn filters(req: &Request) -> Filters {
    let mut out = Filters::new();
    let Some(raw) = req.q("filters").filter(|r| !r.is_empty()) else {
        return out;
    };
    let Ok(Value::Object(obj)) = serde_json::from_str::<Value>(raw) else {
        return out;
    };
    for (k, v) in obj {
        match v {
            Value::Array(a) => {
                out.insert(
                    k,
                    a.iter()
                        .filter_map(|s| s.as_str().map(str::to_string))
                        .collect(),
                );
            }
            Value::Object(m) => {
                out.insert(k, m.keys().cloned().collect());
            }
            _ => {}
        }
    }
    out
}

fn reply(r: Res<bool>, conn: &mut Conn) {
    match r {
        Ok(_) => conn.respond_empty(204),
        Err((s, m)) => conn.error(s, &m),
    }
}

fn reply_304(r: Res<bool>, conn: &mut Conn) {
    match r {
        Ok(changed) => conn.respond_empty(if changed { 204 } else { 304 }),
        Err((s, m)) => conn.error(s, &m),
    }
}

fn not_found(conn: &mut Conn) {
    conn.error(404, "page not found");
}

/// Handles one request. Returns true when the connection may serve another one.
pub fn handle(engine: &Engine, req: &Request, conn: &mut Conn) -> bool {
    let path = strip_version(&req.path).to_string();
    let head = req.method == "HEAD";
    let method = if head { "GET" } else { req.method.as_str() };
    let seg: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    if path == "/_ping" {
        conn.respond(
            200,
            "text/plain; charset=utf-8",
            b"OK",
            &[
                (
                    "Cache-Control",
                    "no-cache, no-store, must-revalidate".into(),
                ),
                ("Pragma", "no-cache".into()),
            ],
            head,
        );
        return true;
    }
    if engine.failing {
        conn.error(500, "fake engine failure (scenario error)");
        return true;
    }
    let keep = match (method, seg.first().copied().unwrap_or("")) {
        ("GET", "version") => {
            let v = engine.lock().version_json();
            conn.json(200, &v);
            true
        }
        ("GET", "info") => {
            let v = engine.lock().info_json();
            conn.json(200, &v);
            true
        }
        ("GET", "system") if seg.len() == 2 && seg[1] == "df" => {
            let v = engine.lock().disk_usage_json();
            conn.json(200, &v);
            true
        }
        (_, "containers") => containers(engine, method, &seg, req, conn, head),
        (_, "exec") => exec_routes(engine, method, &seg, req, conn),
        (_, "images") => images(engine, method, &seg, req, conn),
        (_, "volumes") => volumes(engine, method, &seg, req, conn),
        (_, "networks") => networks(engine, method, &seg, req, conn),
        ("GET", "events") => {
            events(engine, req, conn);
            false
        }
        _ => {
            not_found(conn);
            true
        }
    };
    if req.method != "GET" && req.method != "HEAD" {
        engine.persist();
    }
    keep
}

// ---- containers ----

fn containers(
    engine: &Engine,
    method: &str,
    seg: &[&str],
    req: &Request,
    conn: &mut Conn,
    head: bool,
) -> bool {
    if seg.len() == 2 && seg[1] == "json" && method == "GET" {
        let all = req.flag("all", false);
        let f = filters(req);
        let st = engine.lock();
        let mut list: Vec<Cont> = st
            .containers
            .iter()
            .filter(|c| {
                if !all && c.state != "running" {
                    return false;
                }
                if let Some(s) = f.get("status") {
                    if !s.contains(&c.state) {
                        return false;
                    }
                }
                if let Some(n) = f.get("name") {
                    if !n.iter().any(|x| c.name.contains(x.as_str())) {
                        return false;
                    }
                }
                if let Some(i) = f.get("id") {
                    if !i.iter().any(|x| c.id.starts_with(x.as_str())) {
                        return false;
                    }
                }
                if let Some(l) = f.get("label") {
                    for want in l {
                        let (k, v) = match want.split_once('=') {
                            Some((k, v)) => (k, Some(v)),
                            None => (want.as_str(), None),
                        };
                        match c.labels.get(k) {
                            None => return false,
                            Some(have) if v.is_some_and(|v| v != have) => return false,
                            _ => {}
                        }
                    }
                }
                true
            })
            .cloned()
            .collect();
        list.sort_by(|a, b| b.created.cmp(&a.created).then(a.name.cmp(&b.name)));
        if let Some(limit) = req
            .q("limit")
            .and_then(|l| l.parse::<usize>().ok())
            .filter(|l| *l > 0)
        {
            list.truncate(limit);
        }
        let json: Vec<Value> = list.iter().map(|c| st.container_summary(c)).collect();
        drop(st);
        conn.json(200, &Value::Array(json));
        return true;
    }
    if seg.len() == 2 && seg[1] == "prune" && method == "POST" {
        let (deleted, reclaimed) = engine.with(|s| s.prune_containers());
        conn.json(
            200,
            &json!({"ContainersDeleted": deleted, "SpaceReclaimed": reclaimed}),
        );
        return true;
    }
    if seg.len() == 2 && seg[1] == "create" && method == "POST" {
        let body = parse_body(&req.body);
        match engine.with(|s| s.create(req.q("name"), &body, req.q("platform"))) {
            Ok(id) => conn.json(201, &json!({"Id": id, "Warnings": []})),
            Err((s, m)) => conn.error(s, &m),
        }
        return true;
    }
    if seg.len() < 2 {
        not_found(conn);
        return true;
    }
    let r = seg[1];
    let action = seg.get(2).copied().unwrap_or("");
    if seg.len() == 2 && method == "DELETE" {
        reply(engine.with(|s| s.remove(r, req.flag("force", false))), conn);
        return true;
    }
    let Some(c) = engine.lock().container(r) else {
        conn.error(404, &format!("No such container: {r}"));
        return true;
    };
    match (method, action) {
        ("GET", "json") => {
            let v = engine.lock().container_inspect(&c);
            conn.json_head(200, &v, head);
        }
        ("POST", "start") => reply_304(engine.with(|s| s.start(r)), conn),
        ("POST", "stop") => {
            reply_304(engine.with(|s| s.stop(r)), conn);
            engine.with(State::reap_auto_removed);
        }
        ("POST", "restart") => reply(engine.with(|s| s.restart(r)), conn),
        ("POST", "pause") => reply(engine.with(|s| s.pause(r)), conn),
        ("POST", "unpause") => reply(engine.with(|s| s.unpause(r)), conn),
        ("POST", "kill") => {
            reply(
                engine.with(|s| s.kill(r, req.q("signal").unwrap_or("SIGKILL"))),
                conn,
            );
            engine.with(State::reap_auto_removed);
        }
        ("GET", "logs") => {
            logs(engine, &c, req, conn);
            return false;
        }
        ("GET", "stats") => {
            stats(engine, &c, req, conn);
            return false;
        }
        ("POST", "exec") => {
            let body = parse_body(&req.body);
            let cmd = strings(&body["Cmd"]).unwrap_or_default();
            if cmd.is_empty() {
                conn.error(400, "No exec command specified");
            } else {
                match engine.with(|s| s.create_exec(r, cmd, body["Tty"].as_bool().unwrap_or(false)))
                {
                    Ok(id) => conn.json(201, &json!({"Id": id})),
                    Err((s, m)) => conn.error(s, &m),
                }
            }
        }
        (_, "archive") => archive(engine, &c, &req.method, req, conn),
        _ => not_found(conn),
    }
    true
}

// ---- logs ----

fn logs(engine: &Engine, c: &Cont, req: &Request, conn: &mut Conn) {
    let follow = req.flag("follow", false);
    let want_out = req.flag("stdout", false);
    let want_err = req.flag("stderr", false);
    let timestamps = req.flag("timestamps", false);
    let since = req
        .q("since")
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(0.0);
    let until = req
        .q("until")
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(0.0);
    let tail = req.q("tail").and_then(|t| t.parse::<i64>().ok());
    if !want_out && !want_err {
        conn.error(400, "Bad parameters: you must choose at least one stream");
        return;
    }
    let tty = c.tty;
    conn.start_chunked(
        if tty {
            "application/vnd.docker.raw-stream"
        } else {
            "application/vnd.docker.multiplexed-stream"
        },
        &[],
    );
    let render = |l: &LogLine| -> Vec<u8> {
        let text = format!(
            "{}{}\n",
            if timestamps {
                format!("{} ", iso(l.date))
            } else {
                String::new()
            },
            l.text
        );
        if tty {
            text.into_bytes()
        } else {
            frame(l.stream, &text)
        }
    };
    let accept = |l: &LogLine| {
        let ts = l.date.timestamp_millis() as f64 / 1000.0;
        (if l.stream == 1 { want_out } else { want_err })
            && (since == 0.0 || ts >= since)
            && (until == 0.0 || ts <= until)
    };
    let lines = {
        let g = engine.lock();
        g.container_index(&c.id)
            .map(|i| g.containers[i].logs.clone())
            .unwrap_or_default()
    };
    let mut sent = lines.len();
    let mut first: Vec<LogLine> = lines.into_iter().filter(|l| accept(l)).collect();
    if let Some(t) = tail.filter(|t| *t >= 0) {
        let skip = first.len().saturating_sub(t as usize);
        first.drain(..skip);
    }
    for l in &first {
        if !conn.chunk(&render(l)) {
            return;
        }
    }
    if follow {
        while !engine.is_shutdown() {
            if conn.peer_closed(Duration::ZERO) {
                return;
            }
            let (fresh, running) = {
                let snapshot = |s: &State| match s.container_index(&c.id) {
                    None => (vec![], false),
                    Some(i) => (
                        s.containers[i]
                            .logs
                            .iter()
                            .skip(sent)
                            .cloned()
                            .collect::<Vec<_>>(),
                        s.containers[i].state == "running",
                    ),
                };
                let mut g = engine.lock();
                let mut s = snapshot(&g);
                if s.0.is_empty() && s.1 && !g.shutdown {
                    g = engine.wait(g, Duration::from_millis(300));
                    s = snapshot(&g);
                }
                s
            };
            sent += fresh.len();
            for l in fresh.iter().filter(|l| accept(l)) {
                if !conn.chunk(&render(l)) {
                    return;
                }
            }
            if !running && fresh.is_empty() {
                break;
            }
        }
    }
    conn.end_chunked();
}

// ---- stats ----

fn stats(engine: &Engine, c: &Cont, req: &Request, conn: &mut Conn) {
    let stream = req.flag("stream", true);
    let sample = |engine: &Engine| {
        let g = engine.lock();
        g.container_index(&c.id)
            .map(|i| g.stats_json(&g.containers[i], g.stats_tick))
    };
    if !stream || req.flag("one-shot", false) {
        conn.json(200, &sample(engine).unwrap_or(json!({})));
        return;
    }
    conn.start_chunked("application/json", &[]);
    while !engine.is_shutdown() {
        engine.lock().stats_tick += 1;
        let Some(s) = sample(engine) else { break };
        let mut bytes = serde_json::to_vec(&s).unwrap_or_default();
        bytes.push(10);
        if !conn.chunk(&bytes) {
            return;
        }
        if conn.peer_closed(engine.tick.max(Duration::from_millis(1))) {
            return;
        }
    }
    conn.end_chunked();
}

// ---- archive ----

fn archive(engine: &Engine, c: &Cont, method: &str, req: &Request, conn: &mut Conn) {
    let p = req.q("path").unwrap_or("/").to_string();
    let mut norm = tar::normalize(&p);
    // PUT at / whose entries sit under a volume mount (`volume/<files>`, Migrate's copy of a volume): each mount gets its part.
    if method == "PUT"
        && norm == "/"
        && tar::is_archive(&req.body)
        && c.mounts.iter().any(|m| m.kind == "volume")
    {
        let files = tar::read(&req.body);
        for mount in c.mounts.iter().filter(|m| m.kind == "volume") {
            let Some(volume) = &mount.name else { continue };
            let prefix = format!("{}/", &tar::normalize(&mount.destination)[1..]);
            let inside: BTreeMap<String, Vec<u8>> = files
                .iter()
                .filter(|(k, _)| {
                    k.starts_with(&prefix) && !k.ends_with('/') && k.len() > prefix.len()
                })
                .map(|(k, v)| (k[prefix.len()..].to_string(), v.clone()))
                .collect();
            engine.with(|s| s.put_files(volume, inside, req.body.len() as i64));
        }
        conn.respond(200, "text/plain", b"", &[], false);
        return;
    }
    if method == "GET" {
        if let Some(fail) = &engine.fail_name {
            if c.mounts
                .iter()
                .any(|m| m.kind == "volume" && m.name.as_deref() == Some(fail))
            {
                conn.error(500, "archive/tar: write too long");
                return;
            }
        }
    }
    if method == "PUT" {
        if let Some(volume) = c
            .mounts
            .iter()
            .find(|m| m.kind == "volume" && tar::normalize(&m.destination) == norm)
            .and_then(|m| m.name.clone())
        {
            if !tar::is_archive(&req.body) {
                conn.error(
                    400,
                    "Error processing tar file(exit status 1): unexpected EOF",
                );
                return;
            }
            engine.with(|s| s.put_archive(&volume, &req.body));
            conn.respond(200, "text/plain", b"", &[], false);
            return;
        }
    }
    // As the engine: a symbolic link is archived as the link itself, unless the path ends in `/.` (or `/`), which follows it.
    let follows_link = p.ends_with("/.") || (p.ends_with('/') && p.len() > 1);
    let link_target = tar::link_of(&norm).unwrap_or("").to_string();
    if follows_link {
        if let Some(resolved) = tar::resolve_link(&norm) {
            norm = resolved;
        }
    }
    let tree = {
        let files = engine.lock().volume_files.clone();
        Tree::of(c, &files)
    };
    let Some(entries) = tree.entries(&norm) else {
        conn.error(
            404,
            &format!("Could not find the file {p} in container {}", c.id),
        );
        return;
    };
    let is_dir = tree.is_dir(&norm);
    let is_link = !follows_link && !link_target.is_empty();
    let size = if is_dir {
        4096
    } else if is_link {
        link_target.len()
    } else {
        entries[0].content.len()
    };
    let name = if norm == "/" {
        "/".to_string()
    } else {
        norm.rsplit('/').next().unwrap_or("").to_string()
    };
    let stat = json!({
        "name": name, "size": size, "mode": if is_link { 134218239u64 } else if is_dir { 2147484141u64 } else { 420 },
        "mtime": iso(c.created).replace(".000000000Z", "Z"), "linkTarget": if is_link { link_target.as_str() } else { "" },
    });
    let header = (
        "X-Docker-Container-Path-Stat",
        base64(&serde_json::to_vec(&stat).unwrap_or_default()),
    );
    match method {
        "HEAD" => conn.respond(200, "application/x-tar", b"", &[header], true),
        "GET" => {
            let body = tar::archive(&entries);
            conn.respond(200, "application/x-tar", &body, &[header], false);
        }
        "PUT" => conn.respond(200, "text/plain", b"", &[], false),
        _ => not_found(conn),
    }
}

fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = (chunk[0] as u32) << 16
            | (*chunk.get(1).unwrap_or(&0) as u32) << 8
            | *chunk.get(2).unwrap_or(&0) as u32;
        out.push(T[(n >> 18 & 63) as usize] as char);
        out.push(T[(n >> 12 & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            T[(n >> 6 & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            T[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

// ---- exec ----

fn exec_routes(
    engine: &Engine,
    method: &str,
    seg: &[&str],
    req: &Request,
    conn: &mut Conn,
) -> bool {
    if seg.len() != 3 {
        not_found(conn);
        return true;
    }
    let Some(exec) = engine.lock().execs.get(seg[1]).cloned() else {
        conn.error(404, &format!("No such exec instance: {}", seg[1]));
        return true;
    };
    match (method, seg[2]) {
        ("POST", "start") => {
            let body = parse_body(&req.body);
            let detach = body["Detach"].as_bool().unwrap_or(false);
            let Some(container) = engine.lock().container(&exec.container_id) else {
                conn.error(404, &format!("No such container: {}", exec.container_id));
                return true;
            };
            let current = engine.with(|s| {
                if let Some(e) = s.execs.get_mut(&exec.id) {
                    e.running = true;
                    if let Some(tty) = body["Tty"].as_bool() {
                        e.tty = tty;
                    }
                }
                let attrs = State::container_attributes(&container);
                s.emit(
                    "container",
                    &format!("exec_start: {}", exec.cmd.join(" ")),
                    &container.id,
                    Some(&container.image),
                    attrs,
                );
                s.execs
                    .get(&exec.id)
                    .cloned()
                    .unwrap_or_else(|| exec.clone())
            });
            if detach {
                let mut shell = Shell::new(container);
                let o = shell.run(engine, &exec.cmd.join(" "));
                engine.with(|s| {
                    if let Some(e) = s.execs.get_mut(&exec.id) {
                        e.running = false;
                        e.exit_code = Some(o.exit.unwrap_or(shell.last_exit));
                    }
                });
                conn.respond(200, "application/vnd.docker.raw-stream", b"", &[], false);
                return true;
            }
            conn.hijack(if current.tty {
                "application/vnd.docker.raw-stream"
            } else {
                "application/vnd.docker.multiplexed-stream"
            });
            serve_exec(engine, &current, container, conn);
            false
        }
        ("POST", "resize") => {
            let h = req.q("h").and_then(|v| v.parse().ok()).unwrap_or(24);
            let w = req.q("w").and_then(|v| v.parse().ok()).unwrap_or(80);
            engine.with(|s| {
                if let Some(e) = s.execs.get_mut(&exec.id) {
                    e.height = h;
                    e.width = w;
                }
            });
            conn.respond(200, "text/plain", b"", &[], false);
            true
        }
        ("GET", "json") => {
            conn.json(
                200,
                &json!({
                    "ID": exec.id, "Running": exec.running, "ExitCode": exec.exit_code,
                    "ProcessConfig": {"tty": exec.tty, "entrypoint": exec.cmd.first().cloned().unwrap_or_default(), "arguments": exec.cmd.iter().skip(1).collect::<Vec<_>>(), "privileged": false, "user": ""},
                    "OpenStdin": true, "OpenStderr": true, "OpenStdout": true, "CanRemove": !exec.running,
                    "ContainerID": exec.container_id, "DetachKeys": "", "Pid": if exec.running { 4321 } else { 0 },
                }),
            );
            true
        }
        _ => {
            not_found(conn);
            true
        }
    }
}

// ---- images ----

fn images(engine: &Engine, method: &str, seg: &[&str], req: &Request, conn: &mut Conn) -> bool {
    if seg.len() == 2 && seg[1] == "json" && method == "GET" {
        let f = filters(req);
        let st = engine.lock();
        let list: Vec<Value> = st
            .images
            .iter()
            .filter(|img| {
                if let Some(d) = f.get("dangling") {
                    if img.tags.is_empty() != d.iter().any(|v| v == "true") {
                        return false;
                    }
                }
                if let Some(r) = f.get("reference") {
                    if !r.iter().any(|pat| {
                        img.tags
                            .iter()
                            .any(|t| t.starts_with(pat.as_str()) || t == pat)
                    }) {
                        return false;
                    }
                }
                true
            })
            .map(|i| st.image_summary(i))
            .collect();
        drop(st);
        conn.json(200, &Value::Array(list));
        return true;
    }
    if seg.len() == 2 && seg[1] == "create" && method == "POST" {
        pull(engine, req, conn);
        return false;
    }
    if seg.len() == 2 && seg[1] == "load" && method == "POST" {
        // As the engine: the answer is a JSON stream with a 200 status; a body that is not an image archive says so inside it.
        let Some(tags) = tar::manifest_tags(&req.body) else {
            conn.respond(
                200,
                "application/json",
                b"{\"errorDetail\":{\"message\":\"unexpected EOF\"},\"error\":\"unexpected EOF\"}\n",
                &[],
                false,
            );
            return true;
        };
        let (size, arch) = tar::manifest_facts(&req.body);
        let names =
            engine.with(|s| s.load_images(&tags, size.unwrap_or(req.body.len() as i64), arch));
        let mut body = vec![];
        for name in names {
            let text = format!(
                "{}{name}\n",
                if name.starts_with("sha256:") {
                    "Loaded image ID: "
                } else {
                    "Loaded image: "
                }
            );
            body.extend(serde_json::to_vec(&json!({"stream": text})).unwrap_or_default());
            body.push(10);
        }
        conn.respond(200, "application/json", &body, &[], false);
        return true;
    }
    if seg.len() == 2 && seg[1] == "prune" && method == "POST" {
        let dangling = filters(req)
            .get("dangling")
            .map(|d| d.iter().any(|v| v == "true" || v == "1"))
            .unwrap_or(true);
        let (deleted, reclaimed) = engine.with(|s| s.prune_images(dangling));
        conn.json(
            200,
            &json!({"ImagesDeleted": if deleted.is_empty() { Value::Null } else { Value::Array(deleted) }, "SpaceReclaimed": reclaimed}),
        );
        return true;
    }
    if seg.len() == 2 && seg[1] == "search" && method == "GET" {
        let term = req.q("term").unwrap_or("");
        let limit = req
            .q("limit")
            .and_then(|l| l.parse::<usize>().ok())
            .unwrap_or(25);
        let names = [
            "nginx",
            "postgres",
            "redis",
            "node",
            "python",
            "mysql",
            "alpine",
            "busybox",
            "traefik",
            "grafana/grafana",
        ];
        let hits: Vec<Value> = names
            .iter()
            .filter(|n| n.contains(term))
            .take(limit)
            .enumerate()
            .map(|(i, n)| {
                json!({"name": n, "description": format!("Fake {n} image"), "is_official": !n.contains('/'), "is_automated": false, "star_count": 10_000 - i as i64 * 700})
            })
            .collect();
        conn.json(200, &Value::Array(hits));
        return true;
    }
    // /images/{name...}/get: `docker save` of one image, a tar with manifest.json (its tags, its size for the loader) and a layer of
    // a thousandth of its size (Migrate from Docker Desktop streams it into the other engine's /images/load).
    if method == "GET" && seg.last() == Some(&"get") && seg.len() >= 3 {
        let name = seg[1..seg.len() - 1].join("/");
        let image = {
            let g = engine.lock();
            g.image_index(&name).map(|i| g.images[i].clone())
        };
        let Some(image) = image else {
            conn.error(404, "reference does not exist");
            return true;
        };
        if let Some(fail) = &engine.fail_name {
            if image.tags.contains(fail) || &name == fail {
                conn.error(
                    500,
                    "write /var/lib/docker/tmp/docker-export: input/output error",
                );
                return true;
            }
        }
        let config = image.id.replace("sha256:", "");
        let manifest = json!([{"Config": format!("blobs/sha256/{config}"), "RepoTags": image.tags, "Layers": ["blobs/sha256/layer"], "FakeSize": image.size,
                               "FakeArch": image.arch.clone().unwrap_or_else(|| "arm64".into())}]);
        let layer = vec![0x2eu8; (image.size / 1000).clamp(4096, 8 << 20) as usize];
        let now = super::state::now();
        let body = tar::archive(&[
            Entry::file(
                "manifest.json",
                serde_json::to_vec(&manifest).unwrap_or_default(),
                now,
            ),
            Entry::file("blobs/sha256/layer", layer, now),
        ]);
        conn.respond(200, "application/x-tar", &body, &[], false);
        return true;
    }
    // /images/{name...}/json and DELETE /images/{name...}; names may contain slashes.
    if method == "GET" && seg.last() == Some(&"json") && seg.len() >= 3 {
        let name = seg[1..seg.len() - 1].join("/");
        let found = {
            let g = engine.lock();
            g.image_index(&name).map(|i| g.image_inspect(&g.images[i]))
        };
        match found {
            Some(j) => conn.json(200, &j),
            None => conn.error(404, &format!("No such image: {name}")),
        }
        return true;
    }
    if method == "DELETE" && seg.len() >= 2 {
        let name = seg[1..].join("/");
        match engine.with(|s| s.remove_image(&name, req.flag("force", false))) {
            Ok(r) => conn.json(200, &Value::Array(r)),
            Err((s, m)) => conn.error(s, &m),
        }
        return true;
    }
    not_found(conn);
    true
}

fn pull(engine: &Engine, req: &Request, conn: &mut Conn) {
    let from = req.q("fromImage").unwrap_or("").to_string();
    let mut tag = req.q("tag").unwrap_or("").to_string();
    let mut repo = from.clone();
    if let Some((r, t)) = from.split_once('@') {
        repo = r.to_string();
        tag = t.to_string();
    } else if tag.is_empty() {
        if let Some((r, t)) = from.rsplit_once(':') {
            if !t.contains('/') {
                repo = r.to_string();
                tag = t.to_string();
            }
        }
    }
    if tag.is_empty() {
        tag = "latest".into();
    }
    let reference = format!("{repo}:{tag}");
    let plan: Result<_, Fail> = engine.lock().pull_plan(&reference);
    let (layers, digest, existed) = match plan {
        Ok(p) => p,
        Err((s, m)) => {
            conn.error(s, &m);
            return;
        }
    };
    conn.start_chunked("application/json", &[]);
    let official = if repo.contains('/') {
        repo.clone()
    } else {
        format!("library/{repo}")
    };
    let line = |conn: &mut Conn, d: Value| -> bool {
        let mut b = serde_json::to_vec(&d).unwrap_or_default();
        b.extend_from_slice(b"\r\n");
        conn.chunk(&b)
    };
    if !line(
        conn,
        json!({"status": format!("Pulling from {official}"), "id": tag}),
    ) {
        return;
    }
    for l in &layers {
        if !line(
            conn,
            json!({"status": "Pulling fs layer", "progressDetail": {}, "id": l}),
        ) {
            return;
        }
    }
    let total = 12_000_000i64;
    for step in 1..=4usize {
        for l in &layers {
            let cur = total * step as i64 / 4;
            let bar = format!("{}>{}", "=".repeat(step * 5), " ".repeat(20 - step * 5));
            if !line(
                conn,
                json!({"status": "Downloading", "progressDetail": {"current": cur, "total": total}, "progress": format!("[{bar}]  {}kB/{}kB", cur / 1000, total / 1000), "id": l}),
            ) {
                return;
            }
        }
        if conn.peer_closed(engine.tick / 5) {
            return;
        }
        if reference.contains("flaky") && step == 2 {
            line(
                conn,
                json!({"errorDetail": {"message": "unexpected EOF"}, "error": "unexpected EOF"}),
            );
            conn.end_chunked();
            return;
        }
    }
    for l in &layers {
        line(
            conn,
            json!({"status": "Verifying Checksum", "progressDetail": {}, "id": l}),
        );
        line(
            conn,
            json!({"status": "Download complete", "progressDetail": {}, "id": l}),
        );
        line(
            conn,
            json!({"status": "Extracting", "progressDetail": {"current": total, "total": total}, "progress": format!("[==================================================>]  {}kB/{}kB", total / 1000, total / 1000), "id": l}),
        );
        line(
            conn,
            json!({"status": "Pull complete", "progressDetail": {}, "id": l}),
        );
    }
    engine.with(|s| s.finish_pull(&reference, &digest));
    engine.persist();
    line(conn, json!({"status": format!("Digest: {digest}")}));
    line(
        conn,
        json!({"status": if existed { format!("Status: Image is up to date for {reference}") } else { format!("Status: Downloaded newer image for {reference}") }}),
    );
    conn.end_chunked();
}

// ---- volumes ----

fn volumes(engine: &Engine, method: &str, seg: &[&str], req: &Request, conn: &mut Conn) -> bool {
    match (method, seg.len(), seg.get(1).copied().unwrap_or("")) {
        ("GET", 1, _) => {
            let f = filters(req);
            let g = engine.lock();
            let list: Vec<Value> = g
                .volumes
                .iter()
                .filter(|v| {
                    if let Some(d) = f.get("dangling") {
                        let want = d.iter().any(|x| x == "true" || x == "1");
                        if (g.volume_ref_count(&v.name) == 0) != want {
                            return false;
                        }
                    }
                    if let Some(l) = f.get("label") {
                        if !l
                            .iter()
                            .all(|x| v.labels.contains_key(x.split('=').next().unwrap_or("")))
                        {
                            return false;
                        }
                    }
                    true
                })
                .map(|v| g.volume_json(v, false))
                .collect();
            drop(g);
            conn.json(200, &json!({"Volumes": list, "Warnings": null}));
        }
        ("POST", 2, "create") => {
            let b = parse_body(&req.body);
            let name = b["Name"].as_str().filter(|n| !n.is_empty());
            match engine.with(|s| s.create_volume(name, string_map(&b["Labels"]))) {
                Ok(v) => {
                    let j = engine.lock().volume_json(&v, false);
                    conn.json(201, &j);
                }
                Err((s, m)) => conn.error(s, &m),
            }
        }
        ("POST", 2, "prune") => {
            let all = filters(req)
                .get("all")
                .is_some_and(|a| a.iter().any(|v| v == "true"));
            let (deleted, reclaimed) = engine.with(|s| s.prune_volumes(all));
            conn.json(
                200,
                &json!({"VolumesDeleted": if deleted.is_empty() { Value::Null } else { json!(deleted) }, "SpaceReclaimed": reclaimed}),
            );
        }
        ("GET", 2, name) => {
            let g = engine.lock();
            match g.volumes.iter().find(|v| v.name == name) {
                Some(v) => {
                    let j = g.volume_json(v, true);
                    drop(g);
                    conn.json(200, &j);
                }
                None => {
                    drop(g);
                    conn.error(404, &format!("get {name}: no such volume"));
                }
            }
        }
        ("DELETE", 2, name) => reply(
            engine.with(|s| s.remove_volume(name, req.flag("force", false))),
            conn,
        ),
        _ => not_found(conn),
    }
    true
}

// ---- networks ----

fn networks(engine: &Engine, method: &str, seg: &[&str], req: &Request, conn: &mut Conn) -> bool {
    match (method, seg.len(), seg.get(1).copied().unwrap_or("")) {
        ("GET", 1, _) => {
            let g = engine.lock();
            let list: Vec<Value> = g.networks.iter().map(|n| g.network_json(n)).collect();
            drop(g);
            conn.json(200, &Value::Array(list));
        }
        ("POST", 2, "create") => {
            let b = parse_body(&req.body);
            let Some(name) = b["Name"].as_str().filter(|n| !n.is_empty()) else {
                conn.error(400, "network name is required");
                return true;
            };
            let subnet = b["IPAM"]["Config"][0]["Subnet"]
                .as_str()
                .filter(|s| !s.is_empty());
            match engine.with(|s| {
                s.create_network(
                    name,
                    b["Driver"].as_str().unwrap_or("bridge"),
                    string_map(&b["Labels"]),
                    b["EnableIPv6"].as_bool().unwrap_or(false),
                    subnet,
                )
            }) {
                Ok(n) => conn.json(201, &json!({"Id": n.id, "Warning": ""})),
                Err((s, m)) => conn.error(s, &m),
            }
        }
        ("POST", 2, "prune") => {
            let r = engine.with(|s| s.prune_networks());
            conn.json(
                200,
                &json!({"NetworksDeleted": if r.is_empty() { Value::Null } else { json!(r) }}),
            );
        }
        ("GET", 2, r) => {
            let g = engine.lock();
            match g.network_index(r) {
                Some(i) => {
                    let j = g.network_json(&g.networks[i]);
                    drop(g);
                    conn.json(200, &j);
                }
                None => {
                    drop(g);
                    conn.error(404, &format!("network {r} not found"));
                }
            }
        }
        ("DELETE", 2, r) => reply(engine.with(|s| s.remove_network(r)), conn),
        _ => not_found(conn),
    }
    true
}

// ---- events ----

fn events(engine: &Engine, req: &Request, conn: &mut Conn) {
    let f = filters(req);
    let since = req.q("since").and_then(|s| s.parse::<f64>().ok());
    let until = req.q("until").and_then(|s| s.parse::<f64>().ok());
    conn.start_chunked(
        "application/json",
        &[("Api-Version", API_VERSION.to_string())],
    );
    let ts = |e: &Event| e.time.timestamp_millis() as f64 / 1000.0;
    let mut index = {
        let g = engine.lock();
        match since {
            None => g.events.len(),
            Some(s) => g
                .events
                .iter()
                .position(|e| ts(e) >= s)
                .unwrap_or(g.events.len()),
        }
    };
    while !engine.is_shutdown() {
        if conn.peer_closed(Duration::ZERO) {
            return;
        }
        let fresh: Vec<(Event, Value)> = {
            let mut g = engine.lock();
            if g.events.len() <= index && !g.shutdown {
                g = engine.wait(g, Duration::from_millis(300));
            }
            let out: Vec<(Event, Value)> = g
                .events
                .iter()
                .skip(index)
                .map(|e| (e.clone(), g.event_json(e)))
                .collect();
            index += out.len();
            out
        };
        for (e, j) in fresh {
            if f.get("type").is_some_and(|t| !t.contains(&e.kind)) {
                continue;
            }
            if f.get("event").is_some_and(|a| !a.contains(&e.action)) {
                continue;
            }
            if f.get("container").is_some_and(|c| {
                !c.iter()
                    .any(|x| e.attributes.get("name") == Some(x) || e.id.starts_with(x.as_str()))
            }) {
                continue;
            }
            if until.is_some_and(|u| ts(&e) > u) {
                conn.end_chunked();
                return;
            }
            let mut bytes = serde_json::to_vec(&j).unwrap_or_default();
            bytes.push(10);
            if !conn.chunk(&bytes) {
                return;
            }
        }
        if until.is_some_and(|u| super::state::now().timestamp_millis() as f64 / 1000.0 > u) {
            break;
        }
    }
    conn.end_chunked();
}
