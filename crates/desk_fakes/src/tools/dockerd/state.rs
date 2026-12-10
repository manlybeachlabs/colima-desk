// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The in-memory state behind one fake Docker engine, and what can be done to it.

use super::model::*;
use super::tar;
use super::util::{hash, string_map, strings};
use crate::{EngineContent, WorldFile};
use chrono::{Duration, Utc};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{Condvar, Mutex, MutexGuard};

/// An engine error: the HTTP status and the message Docker would give.
pub type Fail = (u16, String);
pub type Res<T> = Result<T, Fail>;

pub fn now() -> Time {
    Utc::now()
}

pub struct State {
    pub machine: Machine,
    pub containers: Vec<Cont>,
    pub images: Vec<Image>,
    pub volumes: Vec<Volume>,
    pub networks: Vec<Network>,
    pub events: Vec<Event>,
    pub execs: HashMap<String, Exec>,
    pub stats_tick: i64,
    pub counter: u64,
    pub shutdown: bool,
    pub volume_files: BTreeMap<String, BTreeMap<String, Vec<u8>>>,
}

/// One engine: the state, the signal that wakes the streams, and the knobs.
pub struct Engine {
    pub state: Mutex<State>,
    pub cv: Condvar,
    /// Every call but `_ping` fails (world `error`).
    pub failing: bool,
    /// FAKE_DOCKER_FAIL: reading the image, volume or container of this name fails.
    pub fail_name: Option<String>,
    pub state_path: Option<PathBuf>,
    pub tick: std::time::Duration,
}

impl Engine {
    pub fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Runs `f` on the state; wakes the streams afterwards (an event or a log line may have been added).
    pub fn with<R>(&self, f: impl FnOnce(&mut State) -> R) -> R {
        let r = f(&mut self.lock());
        self.cv.notify_all();
        r
    }

    pub fn is_shutdown(&self) -> bool {
        self.lock().shutdown
    }

    pub fn stop_streams(&self) {
        self.with(|s| s.shutdown = true);
    }

    /// Waits up to `d` for a change; returns the guard.
    pub fn wait<'a>(
        &'a self,
        g: MutexGuard<'a, State>,
        d: std::time::Duration,
    ) -> MutexGuard<'a, State> {
        self.cv
            .wait_timeout(g, d)
            .map(|r| r.0)
            .unwrap_or_else(|e| e.into_inner().0)
    }

    /// Writes the objects to `--state` (write-through, atomic).
    pub fn persist(&self) {
        let Some(path) = &self.state_path else { return };
        let saved = {
            let s = self.lock();
            Saved {
                containers: s.containers.clone(),
                images: s.images.clone(),
                volumes: s.volumes.clone(),
                networks: s.networks.clone(),
                volume_files: s.volume_files.clone(),
            }
        };
        let Ok(bytes) = serde_json::to_vec(&saved) else {
            return;
        };
        let tmp = path.with_extension("tmp");
        if std::fs::write(&tmp, bytes).is_ok() {
            let _ = std::fs::rename(&tmp, path);
        }
    }
}

fn labels_of(pairs: &[(&str, String)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.clone()))
        .collect()
}

impl State {
    pub fn empty(machine: Machine) -> State {
        let t = now();
        let mut s = State {
            machine,
            containers: vec![],
            images: vec![],
            volumes: vec![],
            networks: vec![],
            events: vec![],
            execs: HashMap::new(),
            stats_tick: 0,
            counter: 0,
            shutdown: false,
            volume_files: BTreeMap::new(),
        };
        for (name, driver, subnet, gateway) in [
            ("bridge", "bridge", "172.17.0.0/16", "172.17.0.1"),
            ("host", "host", "", ""),
            ("none", "null", "", ""),
        ] {
            s.networks.push(Network {
                id: hash(&format!("net-{name}")),
                name: name.into(),
                driver: driver.into(),
                created: t - Duration::days(60),
                subnet: subnet.into(),
                gateway: gateway.into(),
                predefined: true,
                ..Default::default()
            });
        }
        s
    }

    /// An engine with the content a world gives one machine (or one remote host).
    pub fn seeded(machine: Machine, content: &EngineContent, file: &WorldFile) -> State {
        let mut s = State::empty(machine);
        let t = now();
        let shift = t - file.now;
        let own_arch = s.machine.docker_arch();
        // The predefined networks come from the file when it has them (same names), with the file's subnets.
        for n in &content.networks {
            if let Some(existing) = s.networks.iter_mut().find(|e| e.name == n.name) {
                existing.created = n.created + shift;
                continue;
            }
            s.networks.push(Network {
                id: n.id.clone(),
                name: n.name.clone(),
                driver: n.driver.clone(),
                created: n.created + shift,
                subnet: n.subnet.clone().unwrap_or_default(),
                gateway: n.gateway.clone().unwrap_or_default(),
                labels: n.labels.clone(),
                predefined: false,
                ipv6: false,
            });
        }
        for i in &content.images {
            let arch = (!i.architecture.is_empty() && i.architecture != own_arch)
                .then(|| i.architecture.clone());
            let digests = i
                .tags
                .first()
                .map(|tag| {
                    let repo = tag.rsplit_once(':').map_or(tag.as_str(), |(r, _)| r);
                    vec![format!("{repo}@sha256:{}", hash(&format!("digest-{tag}")))]
                })
                .unwrap_or_default();
            s.images.push(Image {
                id: i.id.clone(),
                tags: i.tags.clone(),
                digests,
                created: i.created + shift,
                size: i.size_bytes,
                labels: BTreeMap::new(),
                arch,
            });
        }
        // Newest first, as an engine lists them.
        for v in &content.volumes {
            s.volumes.push(Volume {
                name: v.name.clone(),
                created: v.created + shift,
                labels: v.labels.clone(),
                size: v.size_bytes.unwrap_or(0),
            });
        }
        for (index, c) in content.containers.iter().enumerate() {
            let created = c.created + shift;
            let age = (t - created).num_seconds().max(0);
            let state = match c.state {
                desk_model::ContainerState::Running | desk_model::ContainerState::Restarting => {
                    "running"
                }
                desk_model::ContainerState::Paused => "paused",
                desk_model::ContainerState::Created => "created",
                _ => "exited",
            };
            let image_id = s
                .images
                .iter()
                .find(|i| i.tags.contains(&c.image))
                .map(|i| i.id.clone())
                .unwrap_or_else(|| format!("sha256:{}", hash(&format!("image-{}", c.image))));
            let cpu_seed = 1 + (c.name.chars().count() % 5) as i64;
            let mut k = Cont {
                id: c.id.clone(),
                name: c.name.clone(),
                image: c.image.clone(),
                image_id,
                cmd: if c.image.starts_with("nginx") {
                    vec!["nginx".into(), "-g".into(), "daemon off;".into()]
                } else {
                    vec!["/bin/sh".into()]
                },
                created,
                state: state.into(),
                exit_code: 0,
                labels: c.labels.clone(),
                env: vec![
                    "PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin".into(),
                    format!("APP_NAME={}", c.name),
                ],
                tty: c.name == "dev-ubuntu",
                ports: c
                    .ports
                    .iter()
                    .map(|p| Port {
                        private_port: p.container_port as u32,
                        public_port: p.host_port.map(|h| h as u32),
                        kind: p.proto.clone(),
                        host_ip: p.host_ip.clone().unwrap_or_else(|| "0.0.0.0".into()),
                    })
                    .collect(),
                networks: if c.networks.is_empty() {
                    vec!["bridge".into()]
                } else {
                    c.networks.clone()
                },
                mounts: c
                    .mounts
                    .iter()
                    .map(|m| {
                        if m.kind == "volume" {
                            Mount {
                                kind: "volume".into(),
                                name: Some(m.source.clone()),
                                source: format!("/var/lib/docker/volumes/{}/_data", m.source),
                                destination: m.destination.clone(),
                            }
                        } else {
                            Mount {
                                kind: m.kind.clone(),
                                name: None,
                                source: m.source.clone(),
                                destination: m.destination.clone(),
                            }
                        }
                    })
                    .collect(),
                restart_count: c.restarts,
                health: match c.health {
                    desk_model::ContainerHealth::None => None,
                    h => Some(h.as_str().to_string()),
                },
                ip: format!("172.17.0.{}", 2 + index),
                cpu_seed,
                mem_limit: 2_147_483_648,
                size_rw: 4096 * (cpu_seed + 1),
                ..Default::default()
            };
            // Running and paused ones are up for two hours, stopped ones exited two hours ago, created ones never ran.
            let two_hours = t - Duration::seconds(7200);
            let start = created.max(t - Duration::seconds(age.min(7200 + 1800)));
            match state {
                "running" | "paused" => {
                    k.started_at = Some(if two_hours < created {
                        created
                    } else {
                        two_hours
                    })
                }
                "created" => {}
                _ => {
                    k.started_at = Some(start);
                    k.finished_at = Some(start.max(two_hours));
                }
            }
            if state != "created" {
                let first = k.started_at.unwrap_or(start);
                let end = k.finished_at.unwrap_or(t);
                let span = ((end - first).num_milliseconds() as f64 / 1000.0 - 10.0).max(0.0);
                for i in 0..25 {
                    let at =
                        first + Duration::milliseconds((span * 1000.0 * i as f64 / 25.0) as i64);
                    let text = log_text(&k, i);
                    k.logs.push(LogLine {
                        date: at,
                        stream: if i % 9 == 8 { 2 } else { 1 },
                        text,
                    });
                }
            }
            s.containers.push(k);
        }
        s
    }

    /// FAKE_DOCKER_BULK: `count` extra volumes (bulk-vol-N) and `network_count` extra networks (bulk-net-N).
    pub fn add_bulk(&mut self, count: usize, network_count: usize) {
        let made = now();
        for i in 1..=count {
            self.volumes.push(Volume {
                name: format!("bulk-vol-{i}"),
                created: made,
                labels: BTreeMap::new(),
                size: i as i64 * 4096,
            });
        }
        for i in 1..=network_count {
            self.networks.push(Network {
                id: format!("{:064x}", 0xB01C000 + i),
                name: format!("bulk-net-{i}"),
                driver: "bridge".into(),
                created: made,
                subnet: format!("10.{}.{}.0/24", 100 + i / 250, i % 250),
                gateway: format!("10.{}.{}.1", 100 + i / 250, i % 250),
                ..Default::default()
            });
        }
    }

    /// Replaces the objects with the saved ones; the machine was stopped meanwhile, so nothing is running.
    pub fn restore(&mut self, saved: Saved) {
        self.containers = saved.containers;
        self.images = saved.images;
        self.volumes = saved.volumes;
        self.networks = saved.networks;
        self.volume_files = saved.volume_files;
        let t = now();
        for c in &mut self.containers {
            if c.state == "running" || c.state == "paused" {
                c.state = "exited".into();
                c.exit_code = 0;
                c.finished_at = Some(t);
            }
        }
    }

    pub fn next_id(&mut self, prefix: &str) -> String {
        self.counter += 1;
        hash(&format!(
            "{prefix}-{}-{}-{}",
            self.machine.profile,
            self.counter,
            now().timestamp_nanos_opt().unwrap_or(0)
        ))
    }

    // ---- events ----

    pub fn emit(
        &mut self,
        kind: &str,
        action: &str,
        id: &str,
        from: Option<&str>,
        attributes: BTreeMap<String, String>,
    ) {
        self.events.push(Event {
            kind: kind.into(),
            action: action.into(),
            id: id.into(),
            from: from.map(str::to_string),
            attributes,
            time: now(),
        });
    }

    pub fn container_attributes(c: &Cont) -> BTreeMap<String, String> {
        let mut a = c.labels.clone();
        a.insert("image".into(), c.image.clone());
        a.insert("name".into(), c.name.clone());
        a
    }

    fn emit_container(&mut self, i: usize, action: &str, extra: &[(&str, String)]) {
        let c = &self.containers[i];
        let mut attrs = State::container_attributes(c);
        for (k, v) in extra {
            attrs.insert(k.to_string(), v.clone());
        }
        let (id, image) = (c.id.clone(), c.image.clone());
        self.emit("container", action, &id, Some(&image), attrs);
    }

    // ---- lookup ----

    pub fn container_index(&self, r: &str) -> Option<usize> {
        if let Some(i) = self
            .containers
            .iter()
            .position(|c| c.id == r || c.name == r || format!("/{}", c.name) == r)
        {
            return Some(i);
        }
        if r.len() >= 4 {
            return self.containers.iter().position(|c| c.id.starts_with(r));
        }
        None
    }

    pub fn container(&self, r: &str) -> Option<Cont> {
        self.container_index(r).map(|i| self.containers[i].clone())
    }

    pub fn image_index(&self, r: &str) -> Option<usize> {
        let with_tag = if r.contains(':') || r.starts_with("sha256:") {
            r.to_string()
        } else {
            format!("{r}:latest")
        };
        if let Some(i) = self
            .images
            .iter()
            .position(|i| i.id == r || i.tags.contains(&with_tag) || i.tags.iter().any(|t| t == r))
        {
            return Some(i);
        }
        let bare = r.strip_prefix("sha256:").unwrap_or(r);
        if bare.len() >= 4 {
            return self.images.iter().position(|i| {
                i.id.strip_prefix("sha256:")
                    .unwrap_or(&i.id)
                    .starts_with(bare)
            });
        }
        None
    }

    pub fn network_index(&self, r: &str) -> Option<usize> {
        if let Some(i) = self.networks.iter().position(|n| n.id == r || n.name == r) {
            return Some(i);
        }
        if r.len() >= 4 {
            return self.networks.iter().position(|n| n.id.starts_with(r));
        }
        None
    }

    fn no_container(r: &str) -> Fail {
        (404, format!("No such container: {r}"))
    }

    // ---- containers ----

    /// Ok(true) when the container changed state.
    pub fn start(&mut self, r: &str) -> Res<bool> {
        let i = self
            .container_index(r)
            .ok_or_else(|| Self::no_container(r))?;
        match self.containers[i].state.as_str() {
            "running" => return Ok(false),
            "paused" => {
                return Err((
                    409,
                    "cannot start a paused container, try unpause instead".into(),
                ))
            }
            _ => {}
        }
        let t = now();
        let c = &mut self.containers[i];
        c.state = "running".into();
        c.started_at = Some(t);
        c.exit_code = 0;
        c.logs.push(LogLine {
            date: t,
            stream: 1,
            text: "container started".into(),
        });
        self.emit_container(i, "start", &[]);
        Ok(true)
    }

    fn finish(&mut self, i: usize, exit_code: i64, signal: Option<&str>) {
        let c = &mut self.containers[i];
        c.state = "exited".into();
        c.exit_code = exit_code;
        c.finished_at = Some(now());
        let extra: Vec<(&str, String)> = signal
            .map(|s| vec![("signal", s.to_string())])
            .unwrap_or_default();
        self.emit_container(i, "kill", &extra);
        self.emit_container(i, "die", &[("exitCode", exit_code.to_string())]);
    }

    pub fn stop(&mut self, r: &str) -> Res<bool> {
        let i = self
            .container_index(r)
            .ok_or_else(|| Self::no_container(r))?;
        if self.containers[i].state != "running" && self.containers[i].state != "paused" {
            return Ok(false);
        }
        self.finish(i, 0, Some("15"));
        self.emit_container(i, "stop", &[]);
        Ok(true)
    }

    pub fn pause(&mut self, r: &str) -> Res<bool> {
        let i = self
            .container_index(r)
            .ok_or_else(|| Self::no_container(r))?;
        let id = self.containers[i].id.clone();
        match self.containers[i].state.as_str() {
            "paused" => return Err((409, format!("Container {id} is already paused"))),
            "running" => {}
            _ => return Err((409, format!("Container {id} is not running"))),
        }
        self.containers[i].state = "paused".into();
        self.emit_container(i, "pause", &[]);
        Ok(true)
    }

    pub fn unpause(&mut self, r: &str) -> Res<bool> {
        let i = self
            .container_index(r)
            .ok_or_else(|| Self::no_container(r))?;
        if self.containers[i].state != "paused" {
            return Err((
                409,
                format!("Container {} is not paused", self.containers[i].id),
            ));
        }
        self.containers[i].state = "running".into();
        self.emit_container(i, "unpause", &[]);
        Ok(true)
    }

    /// `SIGHUP`, `hup`, `1` -> `HUP`.
    pub fn signal_name(raw: &str) -> String {
        let upper = raw.to_uppercase();
        let upper = upper.strip_prefix("SIG").unwrap_or(&upper).to_string();
        match upper.as_str() {
            "1" => "HUP".into(),
            "2" => "INT".into(),
            "3" => "QUIT".into(),
            "9" => "KILL".into(),
            "15" => "TERM".into(),
            _ => upper,
        }
    }

    pub fn kill(&mut self, r: &str, signal: &str) -> Res<bool> {
        let i = self
            .container_index(r)
            .ok_or_else(|| Self::no_container(r))?;
        if self.containers[i].state != "running" {
            return Err((
                409,
                format!("Container {} is not running", self.containers[i].id),
            ));
        }
        // As a real engine: the signal is delivered, and only the ones that end a process end the container.
        let name = Self::signal_name(signal);
        match name.as_str() {
            "KILL" => self.finish(i, 137, Some("9")),
            "TERM" => self.finish(i, 143, Some("15")),
            "INT" => self.finish(i, 130, Some("2")),
            "QUIT" => self.finish(i, 131, Some("3")),
            _ => self.emit_container(i, "kill", &[("signal", name)]),
        }
        Ok(true)
    }

    pub fn restart(&mut self, r: &str) -> Res<bool> {
        let i = self
            .container_index(r)
            .ok_or_else(|| Self::no_container(r))?;
        if self.containers[i].state == "running" {
            self.finish(i, 0, Some("15"));
        }
        let c = &mut self.containers[i];
        c.state = "running".into();
        c.started_at = Some(now());
        c.restart_count += 1;
        self.emit_container(i, "restart", &[]);
        Ok(true)
    }

    pub fn remove(&mut self, r: &str, force: bool) -> Res<bool> {
        let i = self
            .container_index(r)
            .ok_or_else(|| Self::no_container(r))?;
        if self.containers[i].state == "running" && !force {
            return Err((
                409,
                format!(
                    "cannot remove container \"/{}\": container is running: stop the container before removing or force remove",
                    self.containers[i].name
                ),
            ));
        }
        if self.containers[i].state == "running" {
            self.finish(i, 137, Some("9"));
        }
        let c = self.containers.remove(i);
        let attrs = State::container_attributes(&c);
        self.emit("container", "destroy", &c.id, Some(&c.image), attrs);
        Ok(true)
    }

    /// `--rm`: deletes every stopped container that asked for it (the engine does this when the container stops).
    pub fn reap_auto_removed(&mut self) {
        let gone: Vec<Cont> = self
            .containers
            .iter()
            .filter(|c| c.auto_remove && c.state == "exited")
            .cloned()
            .collect();
        for c in &gone {
            self.emit(
                "container",
                "destroy",
                &c.id,
                Some(&c.image),
                State::container_attributes(c),
            );
        }
        self.containers
            .retain(|c| !gone.iter().any(|g| g.id == c.id));
    }

    pub fn prune_containers(&mut self) -> (Vec<String>, i64) {
        let gone: Vec<Cont> = self
            .containers
            .iter()
            .filter(|c| c.state == "exited" || c.state == "created")
            .cloned()
            .collect();
        for c in &gone {
            self.emit(
                "container",
                "destroy",
                &c.id,
                Some(&c.image),
                State::container_attributes(c),
            );
        }
        self.containers
            .retain(|c| !gone.iter().any(|g| g.id == c.id));
        (
            gone.iter().map(|c| c.id.clone()).collect(),
            gone.iter().map(|c| c.size_rw).sum(),
        )
    }

    /// `172.30.30.0/24` -> `172.30.30.1` (the gateway Docker picks).
    pub fn first_host(subnet: &str) -> String {
        let ip = subnet.split('/').next().unwrap_or("");
        let parts: Vec<&str> = ip.split('.').collect();
        match (
            parts.len(),
            parts.get(3).and_then(|p| p.parse::<u32>().ok()),
        ) {
            (4, Some(last)) => format!("{}.{}.{}.{}", parts[0], parts[1], parts[2], last + 1),
            _ => String::new(),
        }
    }

    pub fn create(
        &mut self,
        name: Option<&str>,
        body: &Value,
        platform: Option<&str>,
    ) -> Res<String> {
        let image_ref = body["Image"].as_str().unwrap_or("").to_string();
        let ii = self
            .image_index(&image_ref)
            .ok_or_else(|| (404, format!("No such image: {image_ref}")))?;
        self.counter += 1;
        let id = hash(&format!(
            "create-{}-{}-{}",
            self.machine.profile,
            self.counter,
            name.unwrap_or("")
        ));
        let cname = name
            .map(str::to_string)
            .unwrap_or_else(|| format!("fake_container_{}", self.counter));
        if let Some(other) = self.containers.iter().find(|c| c.name == cname) {
            return Err((
                409,
                format!(
                    "Conflict. The container name \"/{cname}\" is already in use by container \"{}\". You have to remove (or rename) that container to be able to reuse that name.",
                    other.id
                ),
            ));
        }
        let host = &body["HostConfig"];
        let restart = host["RestartPolicy"]["Name"]
            .as_str()
            .unwrap_or("")
            .to_string();
        let auto_remove = host["AutoRemove"].as_bool().unwrap_or(false);
        if auto_remove && !restart.is_empty() && restart != "no" {
            return Err((
                400,
                "conflicting options: cannot specify both --restart and --rm".into(),
            ));
        }
        let mut c = Cont {
            id: id.clone(),
            name: cname,
            image: image_ref.clone(),
            image_id: self.images[ii].id.clone(),
            cmd: strings(&body["Cmd"]).unwrap_or_else(|| vec!["/bin/sh".into()]),
            created: now(),
            state: "created".into(),
            labels: string_map(&body["Labels"]),
            env: strings(&body["Env"]).unwrap_or_default(),
            tty: body["Tty"].as_bool().unwrap_or(false),
            networks: vec!["bridge".into()],
            cpu_seed: 1,
            mem_limit: 2_147_483_648,
            ..Default::default()
        };
        if let Some(e) = strings(&body["Entrypoint"]).filter(|e| !e.is_empty()) {
            c.entrypoint = Some(e);
        }
        if let Some(d) = body["WorkingDir"].as_str().filter(|d| !d.is_empty()) {
            c.working_dir = Some(d.into());
        }
        c.restart_policy = (!restart.is_empty()).then_some(restart);
        c.auto_remove = auto_remove;
        c.privileged = host["Privileged"].as_bool().unwrap_or(false);
        c.platform = platform.filter(|p| !p.is_empty()).map(str::to_string);
        if let Some(bindings) = host["PortBindings"].as_object() {
            for (key, value) in bindings {
                let mut parts = key.split('/');
                let Some(private) = parts.next().and_then(|p| p.parse::<u32>().ok()) else {
                    continue;
                };
                let public = value
                    .as_array()
                    .and_then(|a| a.first())
                    .and_then(|b| b["HostPort"].as_str())
                    .and_then(|p| p.parse::<u32>().ok());
                c.ports.push(Port {
                    private_port: private,
                    public_port: public,
                    kind: parts.next().unwrap_or("tcp").to_string(),
                    host_ip: "0.0.0.0".into(),
                });
            }
        } else if let Some(exposed) = body["ExposedPorts"].as_object() {
            for key in exposed.keys() {
                if let Some(private) = key.split('/').next().and_then(|p| p.parse::<u32>().ok()) {
                    c.ports.push(Port::tcp(private, None));
                }
            }
        }
        if let Some(mode) = host["NetworkMode"].as_str().filter(|m| *m != "default") {
            c.networks = vec![mode.to_string()];
        }
        for b in strings(&host["Binds"]).unwrap_or_default() {
            let p: Vec<&str> = b.split(':').collect();
            if p.len() >= 2 {
                let is_bind = p[0].starts_with('/');
                c.mounts.push(Mount {
                    kind: if is_bind { "bind" } else { "volume" }.into(),
                    name: (!is_bind).then(|| p[0].to_string()),
                    source: if is_bind {
                        p[0].to_string()
                    } else {
                        format!("/var/lib/docker/volumes/{}/_data", p[0])
                    },
                    destination: p[1].to_string(),
                });
                if !is_bind && !self.volumes.iter().any(|v| v.name == p[0]) {
                    self.volumes.push(Volume {
                        name: p[0].into(),
                        created: now(),
                        labels: BTreeMap::new(),
                        size: 0,
                    });
                    self.emit(
                        "volume",
                        "create",
                        p[0],
                        None,
                        labels_of(&[("driver", "local".into())]),
                    );
                }
            }
        }
        c.ip = format!("172.17.0.{}", 2 + self.containers.len());
        let attrs = State::container_attributes(&c);
        self.containers.push(c);
        self.emit("container", "create", &id, Some(&image_ref), attrs);
        Ok(id)
    }

    // ---- logs and stats ----

    /// Appends one log line to each running container. Called by the ticker.
    pub fn tick_logs(&mut self) {
        self.stats_tick += 1;
        let t = now();
        for c in self.containers.iter_mut().filter(|c| c.state == "running") {
            let n = c.logs.len();
            let stream = if n % 9 == 8 { 2 } else { 1 };
            let text = log_text(c, n);
            c.logs.push(LogLine {
                date: t,
                stream,
                text,
            });
        }
    }

    // ---- images ----

    /// What a pull will do: (reference, layers, digest, existed).
    pub fn pull_plan(&self, reference: &str) -> Res<(Vec<String>, String, bool)> {
        if reference.contains("doesnotexist") {
            let repo = reference.split(':').next().unwrap_or("");
            return Err((
                404,
                format!("pull access denied for {repo}, repository does not exist or may require 'docker login': denied: requested access to the resource is denied"),
            ));
        }
        let existed = self.image_index(reference).is_some();
        let digest = format!("sha256:{}", hash(&format!("digest-{reference}")));
        let layers = (0..3)
            .map(|i| hash(&format!("layer{i}-{reference}"))[..12].to_string())
            .collect();
        Ok((layers, digest, existed))
    }

    pub fn finish_pull(&mut self, reference: &str, digest: &str) {
        if self.image_index(reference).is_none() {
            let repo = reference.rsplit_once(':').map_or(reference, |(r, _)| r);
            self.images.push(Image {
                id: format!("sha256:{}", hash(&format!("image-{reference}"))),
                tags: vec![reference.into()],
                digests: vec![format!("{repo}@{digest}")],
                created: now() - Duration::days(7),
                size: 120_000_000,
                ..Default::default()
            });
            self.emit(
                "image",
                "pull",
                reference,
                None,
                labels_of(&[("name", reference.into())]),
            );
        }
    }

    pub fn remove_image(&mut self, r: &str, force: bool) -> Res<Vec<Value>> {
        let i = self
            .image_index(r)
            .ok_or_else(|| (404, format!("No such image: {r}")))?;
        let img = self.images[i].clone();
        let tag = if r.contains(':') {
            r.to_string()
        } else {
            format!("{r}:latest")
        };
        let short = img.id.strip_prefix("sha256:").unwrap_or(&img.id)[..12].to_string();
        if let Some(user) = self
            .containers
            .iter()
            .find(|c| c.image_id == img.id)
            .cloned()
        {
            if !force || user.state == "running" {
                // Like dockerd: a forced remove by tag of an image a running container uses only untags it.
                if force && !r.starts_with("sha256:") && img.tags.contains(&tag) {
                    self.images[i].tags.retain(|t| *t != tag);
                    self.emit(
                        "image",
                        "untag",
                        &img.id,
                        None,
                        labels_of(&[("name", tag.clone())]),
                    );
                    return Ok(vec![serde_json::json!({"Untagged": tag})]);
                }
                return Err((
                    409,
                    format!(
                        "conflict: unable to delete {short} (cannot be forced) - image is being used by {} container {}",
                        if user.state == "running" { "running" } else { "stopped" },
                        &user.id[..12]
                    ),
                ));
            }
        }
        // Like dockerd: a delete by id of an image with several tags needs force.
        if !force
            && img.tags.len() > 1
            && !img.tags.contains(&r.to_string())
            && !img.tags.contains(&tag)
        {
            return Err((
                409,
                format!("conflict: unable to delete {short} (must be forced) - image is referenced in multiple repositories"),
            ));
        }
        let by_tag = !r.starts_with("sha256:") && img.tags.len() > 1 && img.tags.contains(&tag);
        let mut out = vec![];
        if by_tag {
            self.images[i].tags.retain(|t| *t != tag);
            out.push(serde_json::json!({"Untagged": tag}));
        } else {
            for t in &img.tags {
                out.push(serde_json::json!({"Untagged": t}));
            }
            out.push(serde_json::json!({"Deleted": img.id}));
            self.images.remove(i);
            self.emit(
                "image",
                "delete",
                &img.id,
                None,
                labels_of(&[("name", img.id.clone())]),
            );
        }
        Ok(out)
    }

    pub fn prune_images(&mut self, dangling: bool) -> (Vec<Value>, i64) {
        let used: Vec<String> = self.containers.iter().map(|c| c.image_id.clone()).collect();
        let mut out = vec![];
        let mut bytes = 0;
        let mut gone = vec![];
        for img in &self.images {
            if !used.contains(&img.id) && (!dangling || img.tags.is_empty()) {
                for t in &img.tags {
                    out.push(serde_json::json!({"Untagged": t}));
                }
                out.push(serde_json::json!({"Deleted": img.id}));
                bytes += img.size;
                gone.push(img.id.clone());
            }
        }
        self.images.retain(|i| !gone.contains(&i.id));
        (out, bytes)
    }

    /// `POST /images/load`: each tag becomes an image (an untagged one is named by its id); returns what was loaded.
    pub fn load_images(&mut self, tags: &[String], size: i64, arch: Option<String>) -> Vec<String> {
        for tag in tags.iter().filter(|t| !t.starts_with("sha256:")) {
            let id = format!("sha256:{}", hash(&format!("image-{tag}")));
            self.images
                .retain(|i| !(i.tags == [tag.clone()] && i.id != id));
            if !self.images.iter().any(|i| i.id == id) {
                self.images.push(Image {
                    id: id.clone(),
                    tags: vec![tag.clone()],
                    created: now(),
                    size: size.max(1 << 20),
                    arch: arch.clone().filter(|a| a != "arm64"),
                    ..Default::default()
                });
            }
            self.emit(
                "image",
                "load",
                &id,
                None,
                labels_of(&[("name", tag.clone())]),
            );
        }
        tags.to_vec()
    }

    // ---- volumes ----

    pub fn valid_volume_name(name: &str) -> bool {
        let ok = |c: char| c.is_ascii_alphanumeric();
        name.chars().count() >= 2
            && name.chars().all(|c| ok(c) || "_.-".contains(c))
            && name.chars().next().is_some_and(ok)
    }

    pub fn volume_ref_count(&self, name: &str) -> usize {
        self.containers
            .iter()
            .filter(|c| c.mounts.iter().any(|m| m.name.as_deref() == Some(name)))
            .count()
    }

    pub fn create_volume(
        &mut self,
        name: Option<&str>,
        labels: BTreeMap<String, String>,
    ) -> Res<Volume> {
        self.counter += 1;
        let n = name
            .map(str::to_string)
            .unwrap_or_else(|| hash(&format!("anon-volume-{}", self.counter)));
        if name.is_some() && !Self::valid_volume_name(&n) {
            return Err((
                400,
                format!("create {n}: \"{n}\" includes invalid characters for a local volume name, only \"[a-zA-Z0-9][a-zA-Z0-9_.-]\" are allowed. If you intended to pass a host directory, use absolute path"),
            ));
        }
        if let Some(v) = self.volumes.iter().find(|v| v.name == n) {
            return Ok(v.clone());
        }
        let v = Volume {
            name: n.clone(),
            created: now(),
            labels,
            size: 0,
        };
        self.volumes.push(v.clone());
        self.emit(
            "volume",
            "create",
            &n,
            None,
            labels_of(&[("driver", "local".into())]),
        );
        Ok(v)
    }

    pub fn remove_volume(&mut self, name: &str, force: bool) -> Res<bool> {
        let i = self
            .volumes
            .iter()
            .position(|v| v.name == name)
            .ok_or_else(|| (404, format!("get {name}: no such volume")))?;
        if self.volume_ref_count(name) > 0 && !force {
            let user = self
                .containers
                .iter()
                .find(|c| c.mounts.iter().any(|m| m.name.as_deref() == Some(name)))
                .map(|c| c.id.clone())
                .unwrap_or_default();
            return Err((409, format!("remove {name}: volume is in use - [{user}]")));
        }
        self.volumes.remove(i);
        self.volume_files.remove(name);
        self.emit(
            "volume",
            "destroy",
            name,
            None,
            labels_of(&[("driver", "local".into())]),
        );
        Ok(true)
    }

    pub fn prune_volumes(&mut self, all: bool) -> (Vec<String>, i64) {
        let gone: Vec<Volume> = self
            .volumes
            .iter()
            .filter(|v| self.volume_ref_count(&v.name) == 0 && (all || v.name.len() == 64))
            .cloned()
            .collect();
        self.volumes
            .retain(|v| !gone.iter().any(|g| g.name == v.name));
        for v in &gone {
            self.emit(
                "volume",
                "destroy",
                &v.name,
                None,
                labels_of(&[("driver", "local".into())]),
            );
        }
        (
            gone.iter().map(|v| v.name.clone()).collect(),
            gone.iter().map(|v| v.size).sum(),
        )
    }

    /// A PUT archive into a volume's mount: the volume holds its files (the Files tab lists them) and grows by the archive's size.
    pub fn put_archive(&mut self, name: &str, archive: &[u8]) {
        self.put_files(name, tar::read(archive), archive.len() as i64);
    }

    /// Files unpacked into a volume: the volume holds them and grows by `size`.
    pub fn put_files(&mut self, name: &str, files: BTreeMap<String, Vec<u8>>, size: i64) {
        self.volume_files
            .entry(name.to_string())
            .or_default()
            .extend(files);
        if let Some(v) = self.volumes.iter_mut().find(|v| v.name == name) {
            v.size += size;
        }
    }

    // ---- networks ----

    pub fn create_network(
        &mut self,
        name: &str,
        driver: &str,
        labels: BTreeMap<String, String>,
        ipv6: bool,
        subnet: Option<&str>,
    ) -> Res<Network> {
        if self.networks.iter().any(|n| n.name == name) {
            return Err((409, format!("network with name {name} already exists")));
        }
        if let Some(subnet) = subnet {
            if self.networks.iter().any(|n| n.subnet == subnet) {
                return Err((
                    403,
                    "Pool overlaps with other one on this address space".into(),
                ));
            }
        }
        self.counter += 1;
        let third = 18 + self.networks.len();
        let mut n = Network {
            id: hash(&format!(
                "network-{}-{}-{name}",
                self.machine.profile, self.counter
            )),
            name: name.into(),
            driver: driver.into(),
            created: now(),
            subnet: format!("172.{third}.0.0/16"),
            gateway: format!("172.{third}.0.1"),
            labels,
            predefined: false,
            ipv6,
        };
        if let Some(subnet) = subnet {
            n.subnet = subnet.into();
            n.gateway = Self::first_host(subnet);
        }
        self.networks.push(n.clone());
        self.emit(
            "network",
            "create",
            &n.id,
            None,
            labels_of(&[("name", name.into()), ("type", driver.into())]),
        );
        Ok(n)
    }

    pub fn remove_network(&mut self, r: &str) -> Res<bool> {
        let i = self
            .network_index(r)
            .ok_or_else(|| (404, format!("network {r} not found")))?;
        let n = self.networks[i].clone();
        if n.predefined {
            return Err((
                403,
                format!("{} is a pre-defined network and cannot be removed", n.name),
            ));
        }
        if self.containers.iter().any(|c| c.networks.contains(&n.name)) {
            return Err((
                403,
                format!(
                    "error while removing network: network {} id {} has active endpoints",
                    n.name, n.id
                ),
            ));
        }
        self.networks.remove(i);
        self.emit(
            "network",
            "destroy",
            &n.id,
            None,
            labels_of(&[("name", n.name.clone()), ("type", n.driver.clone())]),
        );
        Ok(true)
    }

    pub fn prune_networks(&mut self) -> Vec<String> {
        let gone: Vec<Network> = self
            .networks
            .iter()
            .filter(|n| {
                !n.predefined && !self.containers.iter().any(|c| c.networks.contains(&n.name))
            })
            .cloned()
            .collect();
        self.networks.retain(|n| !gone.iter().any(|g| g.id == n.id));
        for n in &gone {
            self.emit(
                "network",
                "destroy",
                &n.id,
                None,
                labels_of(&[("name", n.name.clone()), ("type", n.driver.clone())]),
            );
        }
        gone.iter().map(|n| n.name.clone()).collect()
    }

    // ---- exec ----

    pub fn create_exec(&mut self, r: &str, cmd: Vec<String>, tty: bool) -> Res<String> {
        let i = self
            .container_index(r)
            .ok_or_else(|| Self::no_container(r))?;
        if self.containers[i].state != "running" {
            return Err((
                409,
                format!("Container {} is not running", self.containers[i].id),
            ));
        }
        self.counter += 1;
        let id = hash(&format!("exec-{}-{r}", self.counter));
        self.execs.insert(
            id.clone(),
            Exec {
                id: id.clone(),
                container_id: self.containers[i].id.clone(),
                cmd: cmd.clone(),
                tty,
                running: false,
                exit_code: None,
                width: 80,
                height: 24,
            },
        );
        self.emit_container(i, &format!("exec_create: {}", cmd.join(" ")), &[]);
        Ok(id)
    }
}

pub fn log_text(c: &Cont, n: usize) -> String {
    if c.image.starts_with("nginx") {
        return format!(
            "172.17.0.1 - - [05/Dec/2026:10:{:02}:00 +0000] \"GET /{n} HTTP/1.1\" 200 {}",
            n % 60,
            600 + n
        );
    }
    if c.image.starts_with("postgres") {
        return format!("LOG:  checkpoint complete: wrote {} buffers", n + 3);
    }
    if c.image.starts_with("redis") {
        return format!("{} changes in 60 seconds. Saving...", n + 1);
    }
    if n % 9 == 8 {
        format!("WARN slow request id={n}")
    } else {
        format!("INFO {} handled request {n}", c.name)
    }
}
