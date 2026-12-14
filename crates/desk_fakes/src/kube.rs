//! Kubernetes: pods, services, port forwards (`World+Kube.swift`).

use crate::state::*;
use crate::World;
use async_trait::async_trait;
use desk_model::*;

fn pod_not_found(ns: &str, name: &str) -> DeskError {
    DeskError::invalid_input(format!("No pod {ns}/{name}"))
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
}
