//! Kubernetes: pods, services, port forwards (`World+Kube.swift`).

use crate::kube_synth::{self, Synth};
use crate::state::*;
use crate::World;
use async_trait::async_trait;
use desk_model::*;

fn pod_not_found(ns: &str, name: &str) -> DeskError {
    DeskError::invalid_input(format!("No pod {ns}/{name}"))
}

/// The rest of the cluster of node `n`, made from its pods, with what was scaled in this run.
fn synth_of(i: &Inner, n: usize) -> Synth {
    let node = &i.nodes[n];
    let mut s = kube_synth::synth(&node.content.pods, &node.content.services, i.now);
    for (id, scaled) in &i.scaled {
        match s.workloads.iter_mut().find(|w| &w.id() == id) {
            Some(w) => w.desired = scaled.desired,
            None => s.workloads.push(scaled.clone()),
        }
    }
    s.workloads
        .sort_by(|a, b| (a.kind, &a.namespace, &a.name).cmp(&(b.kind, &b.namespace, &b.name)));
    s
}

fn in_ns(want: Option<&str>, ns: &str) -> bool {
    want.is_none_or(|w| w == ns)
}

#[async_trait]
impl Kube for World {
    /// The made-up sign-in (ia-S64): a few steps of the world's delay stand for the browser, then the cluster answers. No browser opens.
    async fn sign_in(&self, target: &TargetId) -> DeskResult<()> {
        self.with(|i| {
            i.check()?;
            i.find(target).map(|_| ())
        })?;
        for _ in 0..5 {
            self.pause().await;
        }
        self.with(|i| {
            let n = i.find(target)?;
            let TargetKind::Kube { context, .. } = i.nodes[n].conn.kind.clone() else {
                return Err(DeskError::invalid_input("Only a cluster signs in"));
            };
            for ctx in i.kubeconfig.contexts.iter_mut() {
                if ctx.name == context {
                    ctx.auth_expired = false;
                }
            }
            let node = &mut i.nodes[n];
            node.reach = Reachability::Reachable { latency_ms: 40 };
            if node.kube_version.is_none() {
                node.kube_version = Some("v1.31.2".into());
            }
            node.last_seen = Some(i.now);
            Ok(())
        })
    }

    async fn namespaces(&self, target: &TargetId) -> DeskResult<Vec<String>> {
        self.with(|i| {
            let n = &i.nodes[i.kube(target)?];
            let mut ns: Vec<String> = n.namespaces.clone();
            ns.extend(n.content.pods.iter().map(|p| p.namespace.clone()));
            ns.extend(n.content.services.iter().map(|s| s.namespace.clone()));
            ns.sort();
            ns.dedup();
            Ok(ns)
        })
    }

    async fn pods(&self, target: &TargetId, namespace: Option<&str>) -> DeskResult<Vec<Pod>> {
        self.with(|i| {
            Ok(i.nodes[i.kube(target)?]
                .content
                .pods
                .iter()
                .filter(|p| namespace.is_none_or(|n| p.namespace == n))
                .cloned()
                .collect())
        })
    }

    async fn services(
        &self,
        target: &TargetId,
        namespace: Option<&str>,
    ) -> DeskResult<Vec<KubeService>> {
        self.with(|i| {
            Ok(i.nodes[i.kube(target)?]
                .content
                .services
                .iter()
                .filter(|s| namespace.is_none_or(|n| s.namespace == n))
                .cloned()
                .collect())
        })
    }

    async fn delete(
        &self,
        target: &TargetId,
        kind: KubeObjectKind,
        namespace: &str,
        name: &str,
    ) -> DeskResult<()> {
        self.with(|i| {
            let n = i.kube(target)?;
            let now = i.now;
            let node = &mut i.nodes[n];
            match kind {
                KubeObjectKind::Pod => {
                    let k = node
                        .content
                        .pods
                        .iter()
                        .position(|p| p.namespace == namespace && p.name == name)
                        .ok_or_else(|| pod_not_found(namespace, name))?;
                    // A real cluster replaces a pod its controller owns at once: a StatefulSet's keeps its name (`redis-0`), a ReplicaSet's gets a
                    // new suffix.
                    let p = &mut node.content.pods[k];
                    let stateful = name.rsplit_once('-').is_some_and(|(_, s)| {
                        !s.is_empty() && s.chars().all(|c| c.is_ascii_digit())
                    });
                    if !stateful {
                        if let Some((stem, _)) = name.rsplit_once('-') {
                            p.name =
                                format!("{stem}-{}", &fake_id(&format!("{name}-replaced"))[..5]);
                        }
                    }
                    p.created = now;
                    p.restarts = 0;
                    p.phase = "Running".into();
                    p.ready = p.total;
                }
                KubeObjectKind::Service => {
                    if !node
                        .content
                        .services
                        .iter()
                        .any(|s| s.namespace == namespace && s.name == name)
                    {
                        return Err(DeskError::invalid_input(format!(
                            "No service {namespace}/{name}"
                        )));
                    }
                    node.content
                        .services
                        .retain(|s| !(s.namespace == namespace && s.name == name));
                }
            }
            i.record(
                n,
                format!(
                    "Deleted {} {namespace}/{name}",
                    if kind == KubeObjectKind::Pod {
                        "pod"
                    } else {
                        "service"
                    }
                ),
                ActivityResult::Ok,
            );
            Ok(())
        })
    }

    async fn port_forward(
        &self,
        target: &TargetId,
        namespace: &str,
        service: &str,
        remote_port: u16,
        local_port: Option<u16>,
    ) -> DeskResult<PortForward> {
        if let Some(pod) = service.strip_prefix("pod/") {
            return self.with(|i| {
                let n = i.kube(target)?;
                let p = i.nodes[n]
                    .content
                    .pods
                    .iter()
                    .find(|p| p.namespace == namespace && p.name == pod)
                    .ok_or_else(|| pod_not_found(namespace, pod))?;
                if p.phase != "Running" {
                    return Err(DeskError::new(ErrorCode::CommandFailed, format!("error: unable to forward port because pod is not running. Current status={}", p.phase)));
                }
                let port = local_port.unwrap_or_else(|| {
                    i.next_local_port += 1;
                    i.next_local_port
                });
                let f = PortForward { id: format!("pf-{}-{port}", i.port_forwards.len() + 1), target: target.clone(), namespace: namespace.into(), service: service.into(), local_port: port, remote_port };
                i.port_forwards.push(f.clone());
                Ok(f)
            });
        }
        self.with(|i| {
            let n = i.kube(target)?;
            let svc = i.nodes[n]
                .content
                .services
                .iter()
                .find(|s| s.namespace == namespace && s.name == service)
                .ok_or_else(|| DeskError::invalid_input(format!("No service {namespace}/{service}")))?;
            // kubectl's own words for a service without a selector (like `kubernetes`).
            if svc.selector.is_empty() {
                return Err(DeskError::new(ErrorCode::CommandFailed, format!("cannot attach to *v1.Service: invalid service '{service}': Service is defined without a selector")));
            }
            let port = local_port.unwrap_or_else(|| {
                i.next_local_port += 1;
                i.next_local_port
            });
            let f = PortForward { id: format!("pf-{}-{port}", i.port_forwards.len() + 1), target: target.clone(), namespace: namespace.into(), service: service.into(), local_port: port, remote_port };
            i.port_forwards.push(f.clone());
            Ok(f)
        })
    }

    async fn stop_port_forward(&self, id: &str) -> DeskResult<()> {
        self.with(|i| {
            i.check()?;
            let before = i.port_forwards.len();
            i.port_forwards.retain(|f| f.id != id);
            if i.port_forwards.len() == before {
                return Err(DeskError::invalid_input(format!("No port forward {id}")));
            }
            Ok(())
        })
    }

    async fn port_forwards(&self) -> DeskResult<Vec<PortForward>> {
        self.with(|i| i.check().map(|_| i.port_forwards.clone()))
    }

    async fn top(&self, target: &TargetId, namespace: &str, pod: &str) -> DeskResult<PodMetrics> {
        self.with(|i| {
            let n = &i.nodes[i.kube(target)?];
            let p = n
                .content
                .pods
                .iter()
                .find(|p| p.namespace == namespace && p.name == pod)
                .ok_or_else(|| pod_not_found(namespace, pod))?;
            if p.phase != "Running" {
                return Ok(PodMetrics::NotYet);
            }
            Ok(PodMetrics::Usage {
                cpu_millicores: 2 + (pod.len() % 9) as u32,
                memory_bytes: ((8 + pod.len() % 40) as i64) << 20,
            })
        })
    }

    async fn workloads(
        &self,
        target: &TargetId,
        kind: WorkloadKind,
        namespace: Option<&str>,
    ) -> DeskResult<Vec<Workload>> {
        self.with(|i| {
            let n = i.kube(target)?;
            Ok(synth_of(i, n)
                .workloads
                .into_iter()
                .filter(|w| w.kind == kind && in_ns(namespace, &w.namespace))
                .collect())
        })
    }

    async fn nodes(&self, target: &TargetId) -> DeskResult<Vec<KubeNode>> {
        self.with(|i| {
            let n = i.kube(target)?;
            Ok(synth_of(i, n).nodes)
        })
    }

    async fn node_metrics(&self, target: &TargetId) -> DeskResult<Option<Vec<NodeMetrics>>> {
        self.with(|i| {
            let n = i.kube(target)?;
            let node = &i.nodes[n];
            Ok(Some(
                synth_of(i, n)
                    .nodes
                    .iter()
                    .filter(|k| k.ready)
                    .map(|k| {
                        let on = node.content.pods.iter().filter(|p| {
                            p.node.as_deref() == Some(k.name.as_str()) && p.phase == "Running"
                        });
                        let (cpu, mem) = on.fold((150u64, 900i64 << 20), |(c, m), p| {
                            (
                                c + 2 + (p.name.len() % 9) as u64,
                                m + (((8 + p.name.len() % 40) as i64) << 20),
                            )
                        });
                        NodeMetrics {
                            name: k.name.clone(),
                            cpu_millicores: cpu,
                            memory_bytes: mem,
                        }
                    })
                    .collect(),
            ))
        })
    }

    async fn events(
        &self,
        target: &TargetId,
        namespace: Option<&str>,
        object: Option<(&str, &str)>,
    ) -> DeskResult<Vec<KubeEvent>> {
        self.with(|i| {
            let n = i.kube(target)?;
            Ok(synth_of(i, n)
                .events
                .into_iter()
                .filter(|e| {
                    in_ns(namespace, &e.namespace)
                        && object.is_none_or(|(k, o)| e.object_kind == k && e.object_name == o)
                })
                .collect())
        })
    }

    async fn config_maps(
        &self,
        target: &TargetId,
        namespace: Option<&str>,
    ) -> DeskResult<Vec<KubeConfigMap>> {
        self.with(|i| {
            let n = i.kube(target)?;
            Ok(synth_of(i, n)
                .config_maps
                .into_iter()
                .filter(|c| in_ns(namespace, &c.namespace))
                .collect())
        })
    }

    async fn secrets(
        &self,
        target: &TargetId,
        namespace: Option<&str>,
    ) -> DeskResult<Vec<KubeSecret>> {
        self.with(|i| {
            let n = i.kube(target)?;
            Ok(synth_of(i, n)
                .secrets
                .into_iter()
                .filter(|c| in_ns(namespace, &c.namespace))
                .collect())
        })
    }

    async fn secret_value(
        &self,
        target: &TargetId,
        namespace: &str,
        name: &str,
        key: &str,
    ) -> DeskResult<String> {
        self.with(|i| {
            let n = i.kube(target)?;
            let found = synth_of(i, n).secrets.iter().any(|s| {
                s.namespace == namespace && s.name == name && s.keys.iter().any(|k| k == key)
            });
            if !found {
                return Err(DeskError::invalid_input(format!(
                    "No key {key} in secret {namespace}/{name}"
                )));
            }
            Ok(kube_synth::secret_value(namespace, name, key))
        })
    }

    async fn ingresses(
        &self,
        target: &TargetId,
        namespace: Option<&str>,
    ) -> DeskResult<Vec<KubeIngress>> {
        self.with(|i| {
            let n = i.kube(target)?;
            Ok(synth_of(i, n)
                .ingresses
                .into_iter()
                .filter(|c| in_ns(namespace, &c.namespace))
                .collect())
        })
    }

    async fn pod_detail(
        &self,
        target: &TargetId,
        namespace: &str,
        name: &str,
    ) -> DeskResult<PodDetail> {
        self.with(|i| {
            let n = i.kube(target)?;
            let pod = i.nodes[n]
                .content
                .pods
                .iter()
                .find(|p| p.namespace == namespace && p.name == name)
                .ok_or_else(|| pod_not_found(namespace, name))?;
            Ok(kube_synth::pod_detail(pod))
        })
    }

    async fn yaml(
        &self,
        target: &TargetId,
        kind: &str,
        namespace: Option<&str>,
        name: &str,
    ) -> DeskResult<String> {
        self.with(|i| {
            let n = i.kube(target)?;
            let node = &i.nodes[n];
            if yaml_resource(kind) == "pod" {
                let pod = node
                    .content
                    .pods
                    .iter()
                    .find(|p| Some(p.namespace.as_str()) == namespace && p.name == name)
                    .ok_or_else(|| pod_not_found(namespace.unwrap_or(""), name))?;
                return Ok(kube_synth::pod_yaml(&kube_synth::pod_detail(pod)));
            }
            Ok(format!(
                "apiVersion: v1\nkind: {kind}\nmetadata:\n  name: {name}\n{}",
                namespace
                    .map(|ns| format!("  namespace: {ns}\n"))
                    .unwrap_or_default()
            ))
        })
    }

    async fn exec_command(
        &self,
        target: &TargetId,
        namespace: &str,
        pod: &str,
        _container: Option<&str>,
        command: &str,
    ) -> DeskResult<ExecOutput> {
        self.with(|i| {
            let n = i.kube(target)?;
            let p = i.nodes[n]
                .content
                .pods
                .iter()
                .find(|p| p.namespace == namespace && p.name == pod)
                .ok_or_else(|| pod_not_found(namespace, pod))?;
            Ok(kube_synth::exec_output(p, command))
        })
    }

    async fn open_shell_in_terminal(
        &self,
        target: &TargetId,
        namespace: &str,
        pod: &str,
        container: Option<&str>,
    ) -> DeskResult<String> {
        self.with(|i| {
            let n = i.kube(target)?;
            let p = i.nodes[n]
                .content
                .pods
                .iter()
                .find(|p| p.namespace == namespace && p.name == pod)
                .ok_or_else(|| pod_not_found(namespace, pod))?;
            let context = match &i.nodes[n].conn.kind {
                TargetKind::Kube { context, .. } => context.clone(),
                _ => "colima".into(),
            };
            let container = container
                .map(str::to_string)
                .or_else(|| p.containers.first().cloned())
                .unwrap_or_default();
            // A fake world opens nothing: it keeps the command it would have run.
            let line = format!(
                "kubectl --context {context} exec -it {pod} -n {namespace} -c {container} -- sh"
            );
            i.opened_shells.push(line.clone());
            Ok(line)
        })
    }

    async fn scale(
        &self,
        target: &TargetId,
        kind: WorkloadKind,
        namespace: &str,
        name: &str,
        replicas: u32,
    ) -> DeskResult<()> {
        self.with(|i| {
            let n = i.kube(target)?;
            let mut w = synth_of(i, n)
                .workloads
                .into_iter()
                .find(|w| w.kind == kind && w.namespace == namespace && w.name == name)
                .ok_or_else(|| {
                    DeskError::invalid_input(format!("No {} {namespace}/{name}", kind.kind()))
                })?;
            if !kind.scales() {
                return Err(DeskError::invalid_input(format!(
                    "A {} is not scaled",
                    kind.kind()
                )));
            }
            let now = i.now;
            let pods = &mut i.nodes[n].content.pods;
            let owned: Vec<usize> = pods
                .iter()
                .enumerate()
                .filter(|(_, p)| {
                    p.namespace == namespace && kube_synth::owner_of(p) == (kind, name.to_string())
                })
                .map(|(k, _)| k)
                .collect();
            let have = owned.len() as u32;
            if replicas < have {
                let drop: Vec<usize> = owned[replicas as usize..].to_vec();
                let mut k = 0;
                pods.retain(|_| {
                    let keep = !drop.contains(&k);
                    k += 1;
                    keep
                });
            } else if let Some(&first) = owned.first() {
                let model = pods[first].clone();
                for x in have..replicas {
                    let mut p = model.clone();
                    p.name = if kind == WorkloadKind::StatefulSet {
                        format!("{name}-{x}")
                    } else {
                        let stem = model
                            .name
                            .rsplit_once('-')
                            .map(|(s, _)| s.to_string())
                            .unwrap_or(model.name.clone());
                        format!("{stem}-{}", &fake_id(&format!("{name}-{x}-scaled"))[..5])
                    };
                    p.created = now;
                    p.restarts = 0;
                    p.phase = "Running".into();
                    p.ready = p.total;
                    pods.push(p);
                }
            }
            w.desired = replicas;
            w.ready = w.ready.min(replicas);
            w.available = w.available.min(replicas);
            i.scaled.insert(w.id(), w);
            i.record(
                n,
                format!("Scaled {} {namespace}/{name} to {replicas}", kind.kind()),
                ActivityResult::Ok,
            );
            Ok(())
        })
    }

    async fn rollout_restart(
        &self,
        target: &TargetId,
        kind: WorkloadKind,
        namespace: &str,
        name: &str,
    ) -> DeskResult<()> {
        self.with(|i| {
            let n = i.kube(target)?;
            if !kind.restarts() {
                return Err(DeskError::invalid_input(format!(
                    "A {} is not restarted",
                    kind.kind()
                )));
            }
            let now = i.now;
            let mut found = false;
            for p in i.nodes[n].content.pods.iter_mut() {
                if p.namespace == namespace && kube_synth::owner_of(p) == (kind, name.to_string()) {
                    found = true;
                    if kind == WorkloadKind::Deployment {
                        let tail = p
                            .name
                            .rsplit_once('-')
                            .map(|(_, t)| t.to_string())
                            .unwrap_or_default();
                        p.name =
                            format!("{name}-{}-{tail}", &fake_id(&format!("{name}-{now}"))[..10]);
                    }
                    p.created = now;
                    p.restarts = 0;
                    p.phase = "Running".into();
                    p.ready = p.total;
                }
            }
            if !found {
                return Err(DeskError::invalid_input(format!(
                    "No {} {namespace}/{name}",
                    kind.kind()
                )));
            }
            i.record(
                n,
                format!("Restarted {} {namespace}/{name}", kind.kind()),
                ActivityResult::Ok,
            );
            Ok(())
        })
    }

    async fn server_version(&self, target: &TargetId) -> DeskResult<String> {
        self.with(|i| {
            let n = i.kube(target)?;
            Ok(i.nodes[n]
                .kube_version
                .clone()
                .unwrap_or_else(|| "v1.31.4".into()))
        })
    }
}
