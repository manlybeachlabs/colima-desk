//! Containers, images, volumes, networks, files and engine facts (`World+Containers.swift`, `+Images`, `+Volumes`, `+Networks`,
//! `+NewContainer`, `+Engine`).

use crate::state::*;
use crate::terminal;
use crate::World;
use async_trait::async_trait;
use desk_model::*;
use std::path::Path;

pub fn status_text(state: ContainerState, health: ContainerHealth) -> String {
    match state {
        ContainerState::Running if health == ContainerHealth::None => "Up 2 hours".into(),
        ContainerState::Running => format!("Up 2 hours ({})", health.as_str()),
        ContainerState::Paused => "Up 2 hours (Paused)".into(),
        ContainerState::Exited => "Exited (0) 2 hours ago".into(),
        ContainerState::Created => "Created".into(),
        ContainerState::Restarting => "Restarting (1) 5 seconds ago".into(),
        ContainerState::Removing => "Removal In Progress".into(),
        ContainerState::Dead => "Dead".into(),
    }
}

/// A container by full id, name, or an id prefix of at least 12 characters.
pub(crate) fn find_container(n: &Node, id: &str) -> DeskResult<usize> {
    n.content
        .containers
        .iter()
        .position(|c| c.id == id || c.name == id || (id.len() >= 12 && c.id.starts_with(id)))
        .ok_or_else(|| {
            DeskError::new(
                ErrorCode::ContainerNotFound,
                format!("No container {id} on {}", n.name()),
            )
        })
}

fn with_tag(reference: &str) -> String {
    let last = reference.rsplit('/').next().unwrap_or(reference);
    if last.contains(':') {
        reference.to_string()
    } else {
        format!("{reference}:latest")
    }
}

fn command_of(image: &str) -> Vec<String> {
    let name = image.split(':').next().unwrap_or(image);
    let name = name.rsplit('/').next().unwrap_or(name);
    let v: &[&str] = match name {
        "mysql" => &["docker-entrypoint.sh", "mysqld"],
        "postgres" => &["docker-entrypoint.sh", "postgres"],
        "redis" => &["docker-entrypoint.sh", "redis-server"],
        "nginx" => &["/docker-entrypoint.sh", "nginx", "-g", "daemon off;"],
        _ => &["/docker-entrypoint.sh"],
    };
    v.iter().map(|s| s.to_string()).collect()
}

impl World {
    pub(crate) fn node_of(&self, target: &TargetId) -> DeskResult<usize> {
        self.with(|i| i.docker(target))
    }

    /// One action on one container, with the delay of a step.
    pub(crate) async fn act_one(
        &self,
        target: &TargetId,
        id: &str,
        action: ContainerAction,
    ) -> DeskResult<()> {
        let (n, full) = self.with(|i| -> DeskResult<_> {
            let n = i.docker(target)?;
            let c = find_container(&i.nodes[n], id)?;
            Ok((n, i.nodes[n].content.containers[c].id.clone()))
        })?;
        self.pause().await;
        self.with(|i| {
            let node = &mut i.nodes[n];
            let name = node
                .content
                .containers
                .iter()
                .position(|c| c.id == full)
                .map(|c| {
                    let ct = &mut node.content.containers[c];
                    let state = match action {
                        ContainerAction::Start
                        | ContainerAction::Restart
                        | ContainerAction::Unpause => ContainerState::Running,
                        ContainerAction::Stop | ContainerAction::Kill => ContainerState::Exited,
                        ContainerAction::Pause => ContainerState::Paused,
                    };
                    ct.state = state;
                    ct.status = if state == ContainerState::Running {
                        "Up Less than a second".into()
                    } else {
                        status_text(state, ContainerHealth::None)
                    };
                    if action == ContainerAction::Kill {
                        ct.status = "Exited (137) Less than a second ago".into();
                    }
                    ct.name.clone()
                });
            if let Some(name) = name {
                i.record(
                    n,
                    format!("{} container {name}", past(action)),
                    ActivityResult::Ok,
                );
            }
        });
        Ok(())
    }

    fn remove_one(&self, target: &TargetId, id: &str, force: bool) -> DeskResult<()> {
        self.with(|i| {
            let n = i.docker(target)?;
            let c = find_container(&i.nodes[n], id)?;
            let ct = &i.nodes[n].content.containers[c];
            if ct.state.is_running() && !force {
                return Err(DeskError::new(
                    ErrorCode::InUse,
                    format!("Container {} is running", ct.name),
                )
                .with_recovery("Stop it first or remove it with force"));
            }
            let name = ct.name.clone();
            i.nodes[n].content.containers.remove(c);
            i.record(n, format!("Removed container {name}"), ActivityResult::Ok);
            Ok(())
        })
    }

    fn project_members(&self, target: &TargetId, project: &str) -> DeskResult<Vec<Container>> {
        let mut members: Vec<Container> = self.with(|i| -> DeskResult<_> {
            let n = i.docker(target)?;
            Ok(i.nodes[n]
                .content
                .containers
                .iter()
                .filter(|c| c.compose_project.as_deref() == Some(project))
                .cloned()
                .collect())
        })?;
        if members.is_empty() {
            return Err(DeskError::invalid_input(format!(
                "No Compose project {project}"
            )));
        }
        members.sort_by_key(|c| c.created); // oldest first: the start order
        Ok(members)
    }
}

fn past(a: ContainerAction) -> &'static str {
    match a {
        ContainerAction::Start => "Started",
        ContainerAction::Stop => "Stopped",
        ContainerAction::Restart => "Restarted",
        ContainerAction::Kill => "Killed",
        ContainerAction::Pause => "Paused",
        ContainerAction::Unpause => "Unpaused",
    }
}

#[async_trait]
impl Containers for World {
    async fn list(&self, target: &TargetId) -> DeskResult<Vec<Container>> {
        self.with(|i| Ok(i.nodes[i.docker(target)?].content.containers.clone()))
    }

    async fn inspect(&self, target: &TargetId, id: &str) -> DeskResult<ContainerDetails> {
        self.with(|i| {
            let n = i.docker(target)?;
            let c = find_container(&i.nodes[n], id)?;
            let container = i.nodes[n].content.containers[c].clone();
            let running = container.state.is_running();
            Ok(ContainerDetails {
                command: command_of(&container.image),
                entrypoint: vec![],
                env: vec![
                    "PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin".into(),
                ],
                working_dir: "/".into(),
                ip_address: running.then(|| format!("172.17.0.{}", c + 2)),
                started_at: running.then(|| i.ago(7_200)),
                finished_at: (container.state == ContainerState::Exited).then(|| i.ago(7_200)),
                exit_code: (container.state == ContainerState::Exited).then_some(0),
                restart_policy: if container.compose_project.is_none() {
                    "no"
                } else {
                    "unless-stopped"
                }
                .into(),
                container,
            })
        })
    }

    async fn act(&self, target: &TargetId, id: &str, action: ContainerAction) -> DeskResult<()> {
        self.act_one(target, id, action).await
    }

    async fn kill_signal(&self, target: &TargetId, id: &str, _signal: &str) -> DeskResult<()> {
        self.act_one(target, id, ContainerAction::Kill).await
    }

    async fn project_action(
        &self,
        target: &TargetId,
        project: &str,
        action: ContainerAction,
    ) -> DeskResult<Vec<ProjectMemberResult>> {
        let mut members = self.project_members(target, project)?;
        if matches!(
            action,
            ContainerAction::Stop | ContainerAction::Kill | ContainerAction::Pause
        ) {
            members.reverse(); // stop in the reverse of the start order
        }
        let mut out = Vec::new();
        for m in members {
            // What the action does to this member: a paused member of "start" is unpaused; one already in the state is skipped.
            let todo = match action {
                ContainerAction::Start => match m.state {
                    s if s.is_running() => None,
                    ContainerState::Paused => Some(ContainerAction::Unpause),
                    _ => Some(ContainerAction::Start),
                },
                ContainerAction::Unpause => {
                    (m.state == ContainerState::Paused).then_some(ContainerAction::Unpause)
                }
                ContainerAction::Restart => Some(ContainerAction::Restart),
                ContainerAction::Stop => (m.state.is_running()
                    || m.state == ContainerState::Paused)
                    .then_some(ContainerAction::Stop),
                ContainerAction::Kill => m.state.is_running().then_some(ContainerAction::Kill),
                ContainerAction::Pause => {
                    (m.state == ContainerState::Running).then_some(ContainerAction::Pause)
                }
            };
            let mut r = ProjectMemberResult {
                id: m.id.clone(),
                name: m.name.clone(),
                action: action.as_str().into(),
                outcome: MemberOutcome::Skipped,
                performed: None,
                error: None,
            };
            if let Some(todo) = todo {
                match self.act_one(target, &m.id, todo).await {
                    Ok(()) => {
                        r.outcome = MemberOutcome::Done;
                        r.performed = (todo != action).then(|| todo.as_str().to_string());
                    }
                    Err(e) => {
                        r.outcome = MemberOutcome::Failed;
                        r.error = Some(e);
                    }
                }
            }
            out.push(r);
        }
        Ok(out)
    }

    async fn remove_project(
        &self,
        target: &TargetId,
        project: &str,
        force: bool,
    ) -> DeskResult<Vec<ProjectMemberResult>> {
        let mut members = self.project_members(target, project)?;
        members.reverse();
        Ok(members
            .into_iter()
            .map(|m| {
                let r = self.remove_one(target, &m.id, force);
                ProjectMemberResult {
                    id: m.id,
                    name: m.name,
                    action: "remove".into(),
                    outcome: if r.is_ok() {
                        MemberOutcome::Done
                    } else {
                        MemberOutcome::Failed
                    },
                    performed: None,
                    error: r.err(),
                }
            })
            .collect())
    }

    async fn remove(&self, target: &TargetId, id: &str, force: bool) -> DeskResult<()> {
        self.remove_one(target, id, force)
    }

    async fn events(&self, target: &TargetId) -> DeskResult<EventStream<ContainerEvent>> {
        self.node_of(target)?;
        // Quiet until the world changes: the stream stays open until the receiver is dropped.
        Ok(self.spawn_stream(|tx| {
            while !tx.is_closed() {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            Ok(())
        }))
    }

    async fn create(
        &self,
        target: &TargetId,
        spec: ContainerCreateSpec,
    ) -> DeskResult<EventStream<ContainerCreateStep>> {
        let n = self.node_of(target)?;
        let w = self.clone();
        let target = target.clone();
        let _ = n;
        Ok(self.spawn_stream(move |tx| {
            let tag = with_tag(&spec.image);
            let has = w.with(|i| -> DeskResult<bool> {
                Ok(i.nodes[i.docker(&target)?]
                    .content
                    .images
                    .iter()
                    .any(|im| im.tags.contains(&tag)))
            })?;
            let send = |s: ContainerCreateStep| {
                tx.send_blocking(Ok(s))
                    .map_err(|_| DeskError::cancelled("Cancelled"))
            };
            if !has {
                let total = 120_000_000;
                for part in 1..=3 {
                    send(ContainerCreateStep::Pulling(PullProgress {
                        layer: Some("a1b2c3".into()),
                        status: "Downloading".into(),
                        current_bytes: Some(total * part / 3),
                        total_bytes: Some(total),
                    }))?;
                    w.sleep_open(tx, w.delay);
                }
                w.with(|i| -> DeskResult<()> {
                    let n = i.docker(&target)?;
                    let created = i.now;
                    i.nodes[n].content.images.push(ContainerImage {
                        id: format!("sha256:{}", fake_id(&tag)),
                        tags: vec![tag.clone()],
                        size_bytes: 120_000_000,
                        created,
                        containers: 0,
                        architecture: String::new(),
                    });
                    Ok(())
                })?;
            }
            send(ContainerCreateStep::Creating)?;
            let id = w.with(|i| -> DeskResult<String> {
                let n = i.docker(&target)?;
                let count = i.nodes[n].content.containers.len();
                let name = spec
                    .name
                    .clone()
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| format!("fake_container_{}", count + 1));
                if i.nodes[n].content.containers.iter().any(|c| c.name == name) {
                    return Err(DeskError::new(
                        ErrorCode::InUse,
                        format!("A container named {name} already exists"),
                    )
                    .with_recovery("Pick another name, or leave it empty"));
                }
                let c = Container {
                    id: fake_id(&format!("new-{name}")),
                    name: name.clone(),
                    image: tag.clone(),
                    state: ContainerState::Created,
                    status: "Created".into(),
                    created: i.now,
                    ports: spec
                        .ports
                        .iter()
                        .map(|p| {
                            // The protocol the person chose (tcp or udp) is kept.
                            let mut b = PortBinding::tcp(p.host_port, p.container_port);
                            b.proto = p.proto.clone();
                            b
                        })
                        .collect(),
                    labels: Default::default(),
                    compose_project: None,
                    compose_service: None,
                    health: ContainerHealth::None,
                    restarts: 0,
                    networks: vec!["bridge".into()],
                    mounts: spec
                        .binds
                        .iter()
                        .map(|b| ContainerMount {
                            kind: if b.source.starts_with('/') {
                                "bind"
                            } else {
                                "volume"
                            }
                            .into(),
                            source: b.source.clone(),
                            destination: b.target.clone(),
                            read_only: b.read_only,
                        })
                        .collect(),
                };
                let id = c.id.clone();
                i.nodes[n].content.containers.push(c);
                i.record(n, format!("Created container {name}"), ActivityResult::Ok);
                Ok(id)
            })?;
            send(ContainerCreateStep::Created { id })
        }))
    }

    async fn exposed_ports(&self, target: &TargetId, image: &str) -> DeskResult<Vec<PortMapping>> {
        self.node_of(target)?;
        let repo = image
            .split(':')
            .next()
            .unwrap_or(image)
            .rsplit('/')
            .next()
            .unwrap_or(image);
        let ports: &[u16] = match repo {
            "nginx" | "httpd" => &[80],
            "postgres" => &[5432],
            "redis" => &[6379],
            "mysql" => &[3306],
            _ => &[],
        };
        Ok(ports
            .iter()
            .map(|p| PortMapping {
                host_port: *p,
                container_port: *p,
                proto: "tcp".into(),
            })
            .collect())
    }
}

#[async_trait]
impl Images for World {
    async fn list(&self, target: &TargetId) -> DeskResult<Vec<ContainerImage>> {
        self.with(|i| Ok(i.nodes[i.docker(target)?].content.images.clone()))
    }

    async fn pull(
        &self,
        target: &TargetId,
        reference: &str,
    ) -> DeskResult<EventStream<PullProgress>> {
        let tag = with_tag(reference);
        let (n, op) = self.with(|i| -> DeskResult<_> {
            let n = i.docker(target)?;
            let op = i.begin_op(OperationKind::Pull, target, Some(tag.clone()));
            Ok((n, op))
        })?;
        let w = self.clone();
        let reference = reference.to_string();
        let target = target.clone();
        Ok(self.spawn_stream(move |tx| {
            let send = |p: PullProgress| -> DeskResult<()> {
                w.with(|i| {
                    i.op_progress(
                        &op,
                        p.layer
                            .as_ref()
                            .map(|l| format!("{l}: {}", p.status))
                            .unwrap_or_else(|| p.status.clone()),
                    )
                });
                tx.send_blocking(Ok(p))
                    .map_err(|_| DeskError::cancelled(format!("Pull of {tag} was cancelled")))
            };
            let run = || -> DeskResult<()> {
                if reference.contains("does-not-exist") {
                    return Err(DeskError::new(
                        ErrorCode::ImageNotFound,
                        format!("pull access denied for {reference}, repository does not exist"),
                    )
                    .with_recovery("Check the name"));
                }
                send(PullProgress::status(format!(
                    "Pulling from {}",
                    tag.split(':').next().unwrap_or(&tag)
                )))?;
                let layers: Vec<String> = (0..3)
                    .map(|k| fake_id(&format!("{tag}{k}"))[..12].to_string())
                    .collect();
                let total: i64 = 8 << 20;
                for l in &layers {
                    send(PullProgress {
                        layer: Some(l.clone()),
                        status: "Pulling fs layer".into(),
                        current_bytes: None,
                        total_bytes: None,
                    })?;
                }
                for l in &layers {
                    for step in 1..=4 {
                        w.sleep_open(tx, w.delay);
                        if w.with(|i| i.op_cancelled(&op)) {
                            return Err(DeskError::cancelled(format!(
                                "Pull of {tag} was cancelled"
                            )));
                        }
                        send(PullProgress {
                            layer: Some(l.clone()),
                            status: "Downloading".into(),
                            current_bytes: Some(total * step / 4),
                            total_bytes: Some(total),
                        })?;
                    }
                    send(PullProgress {
                        layer: Some(l.clone()),
                        status: "Pull complete".into(),
                        current_bytes: None,
                        total_bytes: None,
                    })?;
                }
                send(PullProgress::status(format!(
                    "Digest: sha256:{}",
                    fake_id(&format!("{tag}digest"))
                )))?;
                // The image appears before the last message, so a page that reloads on "Status: Downloaded" finds it.
                w.with(|i| {
                    let created = i.now;
                    let arch = i.image_arch();
                    let node = &mut i.nodes[n];
                    if !node.content.images.iter().any(|im| im.tags.contains(&tag)) {
                        node.content.images.push(ContainerImage {
                            id: format!("sha256:{}", fake_id(&tag)),
                            tags: vec![tag.clone()],
                            size_bytes: total * 3,
                            created,
                            containers: 0,
                            architecture: arch.into(),
                        });
                    }
                    i.record(n, format!("Pulled image {tag}"), ActivityResult::Ok);
                });
                send(PullProgress::status(format!(
                    "Status: Downloaded newer image for {tag}"
                )))
            };
            let r = run();
            w.with(|i| i.op_finish(&op, r.clone().err()));
            let _ = &target;
            r
        }))
    }

    async fn remove(&self, target: &TargetId, id: &str, force: bool) -> DeskResult<()> {
        self.with(|i| {
            let n = i.docker(target)?;
            let imgs = &mut i.nodes[n].content.images;
            let k = imgs
                .iter()
                .position(|im| {
                    im.id == id || im.tags.iter().any(|t| t == id) || im.short_id() == id
                })
                .ok_or_else(|| {
                    DeskError::new(ErrorCode::ImageNotFound, format!("No image {id}"))
                })?;
            if imgs[k].containers > 0 && !force {
                return Err(DeskError::new(
                    ErrorCode::InUse,
                    format!("Image {id} is used by {} containers", imgs[k].containers),
                )
                .with_recovery("Remove the containers first or remove with force"));
            }
            // A reference removes that tag only while the image has others (like `docker rmi redis:7`).
            if imgs[k].tags.iter().any(|t| t == id) && imgs[k].tags.len() > 1 {
                imgs[k].tags.retain(|t| t != id);
            } else {
                imgs.remove(k);
            }
            i.record(n, format!("Removed image {id}"), ActivityResult::Ok);
            Ok(())
        })
    }

    async fn prune(&self, target: &TargetId, all: bool) -> DeskResult<PruneResult> {
        self.with(|i| {
            let n = i.docker(target)?;
            let imgs = &mut i.nodes[n].content.images;
            let gone: Vec<ContainerImage> = imgs
                .iter()
                .filter(|im| {
                    if all {
                        im.containers == 0
                    } else {
                        im.is_dangling()
                    }
                })
                .cloned()
                .collect();
            imgs.retain(|im| !gone.iter().any(|g| g.id == im.id));
            let r = PruneResult {
                deleted: gone.iter().map(|g| g.id.clone()).collect(),
                reclaimed_bytes: gone.iter().map(|g| g.size_bytes).sum(),
            };
            i.record(
                n,
                format!("Pruned {} images", r.deleted.len()),
                ActivityResult::Ok,
            );
            Ok(r)
        })
    }

    async fn search(&self, term: &str, limit: usize) -> DeskResult<Vec<HubImage>> {
        self.with(|i| i.check())?;
        let h = |name: &str, description: &str, stars, official| HubImage {
            name: name.into(),
            description: description.into(),
            stars,
            official,
        };
        let catalog = [
            h("nginx", "Official build of Nginx.", 20_900, true),
            h("node", "Node.js is a JavaScript-based platform for server-side and networking applications.", 13_900, true),
            h("postgres", "The PostgreSQL object-relational database system.", 14_200, true),
            h("redis", "Redis is the world's fastest data platform.", 13_000, true),
            h("alpine", "A minimal Docker image based on Alpine Linux.", 11_300, true),
            h("grafana/grafana", "The open-source platform for monitoring and observability.", 3_400, false),
            h("bitnami/nginx", "Bitnami container image for NGINX.", 190, false),
        ];
        let wanted = term.to_lowercase();
        Ok(catalog
            .into_iter()
            .filter(|c| {
                wanted.is_empty()
                    || c.name.contains(&wanted)
                    || c.description.to_lowercase().contains(&wanted)
            })
            .take(limit)
            .collect())
    }

    async fn tags(&self, repository: &str) -> DeskResult<Vec<HubTag>> {
        let now = self.with(|i| i.check().map(|_| i.now))?;
        let name = repository.split(':').next().unwrap_or(repository);
        if ![
            "nginx",
            "node",
            "postgres",
            "redis",
            "alpine",
            "grafana/grafana",
            "bitnami/nginx",
        ]
        .contains(&name)
        {
            return Ok(vec![]);
        }
        Ok(["latest", "1.27", "1.27-alpine", "1.26"]
            .iter()
            .enumerate()
            .map(|(k, t)| HubTag {
                name: t.to_string(),
                last_updated: Some(now - chrono::Duration::seconds(k as i64 * 86_400 * 9)),
                platforms: vec!["linux/amd64".into(), "linux/arm64".into()],
            })
            .collect())
    }

    async fn load(
        &self,
        target: &TargetId,
        file: &Path,
    ) -> DeskResult<EventStream<UploadProgress>> {
        self.node_of(target)?;
        let w = self.clone();
        let target = target.clone();
        let file = file.to_path_buf();
        Ok(self.spawn_stream(move |tx| {
            let total = std::fs::metadata(&file)
                .map(|m| m.len() as i64)
                .unwrap_or(4 << 20);
            for step in 0..=4 {
                w.sleep_open(tx, w.delay);
                tx.send_blocking(Ok(UploadProgress {
                    sent_bytes: total * step / 4,
                    total_bytes: total,
                    made: None,
                }))
                .map_err(|_| DeskError::cancelled("Cancelled"))?;
            }
            if file.extension().map(|e| e.to_ascii_lowercase()) != Some("tar".into()) {
                return Err(DeskError::invalid_input(
                    "Docker could not load this file: unexpected EOF",
                )
                .with_recovery("Choose an archive made by docker save"));
            }
            let reference = format!(
                "{}:latest",
                file.file_stem().and_then(|s| s.to_str()).unwrap_or("image")
            );
            w.with(|i| -> DeskResult<()> {
                let n = i.docker(&target)?;
                let created = i.now;
                let arch = i.image_arch();
                if !i.nodes[n]
                    .content
                    .images
                    .iter()
                    .any(|im| im.tags.contains(&reference))
                {
                    i.nodes[n].content.images.push(ContainerImage {
                        id: format!("sha256:{}", fake_id(&reference)),
                        tags: vec![reference.clone()],
                        size_bytes: total.max(1 << 20),
                        created,
                        containers: 0,
                        architecture: arch.into(),
                    });
                }
                Ok(())
            })?;
            tx.send_blocking(Ok(UploadProgress {
                sent_bytes: total,
                total_bytes: total,
                made: Some(vec![reference]),
            }))
            .map_err(|_| DeskError::cancelled("Cancelled"))
        }))
    }

    async fn start_scratch(&self, target: &TargetId, reference: &str) -> DeskResult<String> {
        self.node_of(target)?;
        Ok(format!("scratch-{}", fake_id(reference)))
    }

    async fn create_scratch(&self, target: &TargetId, reference: &str) -> DeskResult<String> {
        self.start_scratch(target, reference).await
    }

    async fn remove_scratch(&self, _target: &TargetId, _id: &str) {}
}

#[async_trait]
impl Volumes for World {
    async fn list(&self, target: &TargetId) -> DeskResult<Vec<Volume>> {
        self.with(|i| Ok(i.nodes[i.docker(target)?].content.volumes.clone()))
    }

    async fn create(&self, target: &TargetId, name: &str) -> DeskResult<Volume> {
        self.with(|i| make_volume(i, target, name))
    }

    async fn remove(&self, target: &TargetId, name: &str, force: bool) -> DeskResult<()> {
        self.with(|i| {
            let n = i.docker(target)?;
            let vols = &mut i.nodes[n].content.volumes;
            let k = vols.iter().position(|v| v.name == name).ok_or_else(|| {
                DeskError::new(ErrorCode::VolumeNotFound, format!("No volume {name}"))
            })?;
            if !vols[k].used_by.is_empty() && !force {
                return Err(DeskError::new(
                    ErrorCode::InUse,
                    format!("Volume {name} is in use by {}", vols[k].used_by.join(", ")),
                )
                .with_recovery("Remove the containers first"));
            }
            vols.remove(k);
            i.record(n, format!("Removed volume {name}"), ActivityResult::Ok);
            Ok(())
        })
    }

    async fn prune(&self, target: &TargetId) -> DeskResult<PruneResult> {
        self.with(|i| {
            let n = i.docker(target)?;
            let vols = &mut i.nodes[n].content.volumes;
            let gone: Vec<Volume> = vols
                .iter()
                .filter(|v| v.used_by.is_empty())
                .cloned()
                .collect();
            vols.retain(|v| !v.used_by.is_empty());
            Ok(PruneResult {
                deleted: gone.iter().map(|v| v.name.clone()).collect(),
                reclaimed_bytes: gone.iter().map(|v| v.size_bytes.unwrap_or(0)).sum(),
            })
        })
    }

    async fn open_helper(&self, target: &TargetId, volume: &str) -> DeskResult<String> {
        self.node_of(target)?;
        Ok(format!("helper-{}", fake_id(volume)))
    }

    async fn close_helper(&self, _target: &TargetId, _id: &str) {}

    async fn import_archive(
        &self,
        target: &TargetId,
        name: &str,
        file: &Path,
    ) -> DeskResult<EventStream<UploadProgress>> {
        self.node_of(target)?;
        let w = self.clone();
        let (target, name, file) = (target.clone(), name.to_string(), file.to_path_buf());
        Ok(self.spawn_stream(move |tx| {
            let total = std::fs::metadata(&file)
                .map(|m| m.len() as i64)
                .unwrap_or(4 << 20);
            if file.extension().map(|e| e.to_ascii_lowercase()) != Some("tar".into()) {
                return Err(DeskError::invalid_input(
                    "Docker could not unpack this file: unexpected EOF",
                )
                .with_recovery("Choose a .tar archive"));
            }
            let vol = w.with(|i| make_volume(i, &target, &name))?;
            for step in 0..=4 {
                w.sleep_open(tx, w.delay);
                tx.send_blocking(Ok(UploadProgress {
                    sent_bytes: total * step / 4,
                    total_bytes: total,
                    made: None,
                }))
                .map_err(|_| DeskError::cancelled("Cancelled"))?;
            }
            w.with(|i| -> DeskResult<()> {
                let n = i.docker(&target)?;
                if let Some(v) = i.nodes[n]
                    .content
                    .volumes
                    .iter_mut()
                    .find(|v| v.name == vol.name)
                {
                    v.size_bytes = Some(total);
                }
                Ok(())
            })?;
            tx.send_blocking(Ok(UploadProgress {
                sent_bytes: total,
                total_bytes: total,
                made: Some(vec![vol.name]),
            }))
            .map_err(|_| DeskError::cancelled("Cancelled"))
        }))
    }
}

fn make_volume(i: &mut Inner, target: &TargetId, name: &str) -> DeskResult<Volume> {
    let n = i.docker(target)?;
    // An empty name: Docker picks one (a 64-hex id).
    let name = if name.is_empty() {
        format!("{:064x}", i.nodes[n].content.volumes.len() + 1)
    } else {
        name.to_string()
    };
    if let Some(v) = i.nodes[n].content.volumes.iter().find(|v| v.name == name) {
        return Ok(v.clone());
    }
    let v = Volume {
        mountpoint: format!("/var/lib/docker/volumes/{name}/_data"),
        name,
        driver: "local".into(),
        created: i.now,
        size_bytes: Some(0),
        used_by: vec![],
        labels: Default::default(),
    };
    i.nodes[n].content.volumes.push(v.clone());
    i.record(n, format!("Created volume {}", v.name), ActivityResult::Ok);
    Ok(v)
}

#[async_trait]
impl Networks for World {
    async fn list(&self, target: &TargetId) -> DeskResult<Vec<Network>> {
        self.with(|i| Ok(i.nodes[i.docker(target)?].content.networks.clone()))
    }

    async fn create(&self, target: &TargetId, spec: NetworkCreateSpec) -> DeskResult<Network> {
        self.with(|i| {
            let n = i.docker(target)?;
            if spec.name.is_empty() {
                return Err(DeskError::invalid_input("A network needs a name"));
            }
            let nets = &mut i.nodes[n].content.networks;
            if nets.iter().any(|x| x.name == spec.name) {
                return Err(DeskError::invalid_input(format!(
                    "A network named {} exists",
                    spec.name
                )));
            }
            let net = Network {
                id: fake_id(&spec.name),
                name: spec.name.clone(),
                driver: spec.driver.clone(),
                scope: "local".into(),
                subnet: spec
                    .subnet
                    .clone()
                    .or_else(|| Some(format!("172.{}.0.0/16", 30 + nets.len()))),
                gateway: None,
                is_internal: false,
                containers: vec![],
                created: i.now,
                labels: Default::default(),
            };
            i.nodes[n].content.networks.push(net.clone());
            i.record(
                n,
                format!("Created network {}", net.name),
                ActivityResult::Ok,
            );
            Ok(net)
        })
    }

    async fn remove(&self, target: &TargetId, id: &str) -> DeskResult<()> {
        self.with(|i| {
            let n = i.docker(target)?;
            let nets = &mut i.nodes[n].content.networks;
            let k = nets
                .iter()
                .position(|x| x.id == id || x.name == id)
                .ok_or_else(|| {
                    DeskError::new(ErrorCode::NetworkNotFound, format!("No network {id}"))
                })?;
            if nets[k].is_built_in() {
                return Err(DeskError::invalid_input(format!(
                    "{} is a built-in network and cannot be removed",
                    nets[k].name
                )));
            }
            if !nets[k].containers.is_empty() {
                return Err(DeskError::new(
                    ErrorCode::InUse,
                    format!("Network {} has containers attached", nets[k].name),
                )
                .with_recovery("Stop or disconnect them first"));
            }
            nets.remove(k);
            i.record(n, format!("Removed network {id}"), ActivityResult::Ok);
            Ok(())
        })
    }

    async fn prune(&self, target: &TargetId) -> DeskResult<PruneResult> {
        self.with(|i| {
            let n = i.docker(target)?;
            let nets = &mut i.nodes[n].content.networks;
            let gone: Vec<String> = nets
                .iter()
                .filter(|x| !x.is_built_in() && x.containers.is_empty())
                .map(|x| x.name.clone())
                .collect();
            nets.retain(|x| !gone.contains(&x.name));
            Ok(PruneResult {
                deleted: gone,
                reclaimed_bytes: 0,
            })
        })
    }
}

fn archive_check(i: &Inner, target: &TargetId, id: &str) -> DeskResult<()> {
    let n = i.docker(target)?;
    if id.starts_with("scratch-") || id.starts_with("helper-") {
        return Ok(());
    }
    find_container(&i.nodes[n], id).map(|_| ())
}

fn archive_entries(
    i: &Inner,
    target: &TargetId,
    id: &str,
    path: &str,
) -> DeskResult<Vec<FileEntry>> {
    archive_check(i, target, id)?;
    let key = if path.len() > 1 {
        path.trim_end_matches('/')
    } else {
        path
    };
    let tree = if id.starts_with("helper-") {
        terminal::volume_tree(i.now)
    } else {
        terminal::tree(i.now)
    };
    tree.get(key)
        .cloned()
        .ok_or_else(|| DeskError::invalid_input(format!("No folder {path} in the container")))
}

#[async_trait]
impl Archive for World {
    async fn list(&self, target: &TargetId, id: &str, path: &str) -> DeskResult<Vec<FileEntry>> {
        self.with(|i| archive_entries(i, target, id, path))
    }

    async fn listing(&self, target: &TargetId, id: &str, path: &str) -> DeskResult<FileListing> {
        self.with(|i| {
            Ok(FileListing {
                entries: archive_entries(i, target, id, path)?,
                truncated: false,
            })
        })
    }

    async fn read(
        &self,
        target: &TargetId,
        id: &str,
        path: &str,
        max_bytes: usize,
    ) -> DeskResult<Vec<u8>> {
        self.with(|i| {
            archive_check(i, target, id)?;
            let files = if id.starts_with("helper-") {
                terminal::volume_files()
            } else {
                terminal::files()
            };
            let text = files.get(path).ok_or_else(|| {
                DeskError::invalid_input(format!("No file {path} in the container"))
            })?;
            Ok(text.bytes().take(max_bytes).collect())
        })
    }
}

/// The streams and calls that read the engine: used by `System`.
pub(crate) fn engine_info_of(i: &Inner, target: &TargetId) -> DeskResult<EngineInfo> {
    let n = i.docker(target)?;
    let node = &i.nodes[n];
    let base = node.engine_info.clone().unwrap_or(EngineInfo {
        version: "28.4.0".into(),
        api_version: "1.51".into(),
        os: "Ubuntu 24.04.3 LTS".into(),
        kernel: "6.8.0-79-generic".into(),
        containers: 0,
        running: 0,
        images: 0,
    });
    Ok(EngineInfo {
        containers: node.content.containers.len() as u32,
        running: node.running_containers() as u32,
        images: node.content.images.len() as u32,
        ..base
    })
}

pub(crate) fn disk_usage_of(i: &Inner, target: &TargetId) -> DeskResult<DiskUsage> {
    let n = i.docker(target)?;
    let c = &i.nodes[n].content;
    Ok(DiskUsage {
        images_bytes: c.images.iter().map(|x| x.size_bytes).sum(),
        containers_bytes: (c.containers.len() as i64) << 20,
        volumes_bytes: c.volumes.iter().map(|v| v.size_bytes.unwrap_or(0)).sum(),
        build_cache_bytes: 0,
        reclaimable_bytes: c
            .images
            .iter()
            .filter(|x| x.containers == 0)
            .map(|x| x.size_bytes)
            .sum(),
    })
}
