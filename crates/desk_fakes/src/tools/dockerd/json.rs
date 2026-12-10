// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The engine's objects as Docker Engine API v1.47 JSON.

use super::model::*;
use super::state::{now, State};
use super::util::{hash, human_age, iso};
use serde_json::{json, Map, Value};

pub const API_VERSION: &str = "1.47";
pub const SERVER_VERSION: &str = "27.3.1";
pub const KERNEL_VERSION: &str = "6.8.0-51-generic";

impl State {
    pub fn status_text(&self, c: &Cont) -> String {
        let t = now();
        let since = |d: Option<Time>| (t - d.unwrap_or(t)).num_seconds();
        match c.state.as_str() {
            "running" => format!(
                "Up {}{}",
                human_age(since(c.started_at)),
                c.health
                    .as_ref()
                    .map(|h| format!(" ({h})"))
                    .unwrap_or_default()
            ),
            "paused" => format!("Up {} (Paused)", human_age(since(c.started_at))),
            "created" => "Created".into(),
            _ => format!(
                "Exited ({}) {} ago",
                c.exit_code,
                human_age(since(c.finished_at))
            ),
        }
    }

    pub fn ports_json(&self, c: &Cont) -> Value {
        let running = c.state == "running";
        Value::Array(
            c.ports
                .iter()
                .map(|p| {
                    let mut d = json!({"PrivatePort": p.private_port, "Type": p.kind});
                    if running {
                        if let Some(public) = p.public_port {
                            d["IP"] = json!(p.host_ip);
                            d["PublicPort"] = json!(public);
                        }
                    }
                    d
                })
                .collect(),
        )
    }

    pub fn mounts_json(&self, c: &Cont) -> Value {
        Value::Array(
            c.mounts
                .iter()
                .map(|m| {
                    let mut d = json!({"Type": m.kind, "Source": m.source, "Destination": m.destination, "Mode": "z", "RW": true, "Propagation": "rprivate"});
                    if let Some(n) = &m.name {
                        d["Name"] = json!(n);
                        d["Driver"] = json!("local");
                    }
                    d
                })
                .collect(),
        )
    }

    pub fn network_settings(&self, c: &Cont) -> Value {
        let running = c.state == "running";
        let mut nets = Map::new();
        for n in &c.networks {
            let net = self.networks.iter().find(|x| x.name == *n);
            nets.insert(
                n.clone(),
                json!({
                    "NetworkID": net.map(|x| x.id.clone()).unwrap_or_default(),
                    "EndpointID": if running { hash(&format!("ep-{}-{n}", c.id)) } else { String::new() },
                    "Gateway": if running { net.map(|x| x.gateway.clone()).unwrap_or_default() } else { String::new() },
                    "IPAddress": if running { c.ip.clone() } else { String::new() },
                    "IPPrefixLen": if running { 16 } else { 0 },
                    "IPv6Gateway": "", "GlobalIPv6Address": "", "GlobalIPv6PrefixLen": 0,
                    "MacAddress": if running { "02:42:ac:11:00:02" } else { "" },
                    "Aliases": null, "DriverOpts": null,
                }),
            );
        }
        Value::Object(nets)
    }

    pub fn container_summary(&self, c: &Cont) -> Value {
        json!({
            "Id": c.id, "Names": [format!("/{}", c.name)], "Image": c.image, "ImageID": c.image_id,
            "Command": c.cmd.join(" "), "Created": c.created.timestamp(),
            "Ports": self.ports_json(c), "Labels": c.labels, "State": c.state, "Status": self.status_text(c),
            "HostConfig": {"NetworkMode": c.networks.first().cloned().unwrap_or_else(|| "bridge".into())},
            "NetworkSettings": {"Networks": self.network_settings(c)},
            "Mounts": self.mounts_json(c),
        })
    }

    pub fn container_inspect(&self, c: &Cont) -> Value {
        let running = c.state == "running";
        let mut bindings = Map::new();
        let mut exposed = Map::new();
        let mut port_map = Map::new();
        for p in &c.ports {
            let key = format!("{}/{}", p.private_port, p.kind);
            exposed.insert(key.clone(), json!({}));
            if let Some(public) = p.public_port {
                let ip = if p.host_ip == "0.0.0.0" {
                    ""
                } else {
                    p.host_ip.as_str()
                };
                bindings.insert(
                    key.clone(),
                    json!([{"HostIp": ip, "HostPort": public.to_string()}]),
                );
                port_map.insert(
                    key,
                    if running {
                        json!([{"HostIp": p.host_ip, "HostPort": public.to_string()}])
                    } else {
                        Value::Null
                    },
                );
            } else {
                port_map.insert(key, Value::Null);
            }
        }
        let mut state = json!({
            "Status": c.state, "Running": running, "Paused": c.state == "paused", "Restarting": false, "OOMKilled": false,
            "Dead": false, "Pid": if running { 4200 + c.cpu_seed } else { 0 }, "ExitCode": if running { 0 } else { c.exit_code }, "Error": "",
            "StartedAt": c.started_at.map(iso).unwrap_or_else(|| "0001-01-01T00:00:00Z".into()),
            "FinishedAt": if running { "0001-01-01T00:00:00Z".to_string() } else { c.finished_at.map(iso).unwrap_or_else(|| "0001-01-01T00:00:00Z".into()) },
        });
        if let Some(h) = &c.health {
            state["Health"] = json!({"Status": h, "FailingStreak": if h == "unhealthy" { 3 } else { 0 }, "Log": []});
        }
        let short = &c.id[..c.id.len().min(12)];
        json!({
            "Id": c.id, "Created": iso(c.created), "Path": c.cmd.first().cloned().unwrap_or_default(), "Args": c.cmd.iter().skip(1).collect::<Vec<_>>(),
            "State": state,
            "Image": c.image_id,
            "ResolvConfPath": format!("/var/lib/docker/containers/{}/resolv.conf", c.id),
            "HostnamePath": format!("/var/lib/docker/containers/{}/hostname", c.id),
            "HostsPath": format!("/var/lib/docker/containers/{}/hosts", c.id),
            "LogPath": format!("/var/lib/docker/containers/{0}/{0}-json.log", c.id),
            "Name": format!("/{}", c.name), "RestartCount": c.restart_count, "Driver": "overlay2", "Platform": "linux",
            "MountLabel": "", "ProcessLabel": "", "AppArmorProfile": "",
            "HostConfig": {
                "NetworkMode": c.networks.first().cloned().unwrap_or_else(|| "bridge".into()), "PortBindings": bindings,
                "RestartPolicy": {"Name": c.restart_policy.clone().unwrap_or_else(|| "no".into()), "MaximumRetryCount": 0},
                "AutoRemove": c.auto_remove, "Privileged": c.privileged, "Memory": 0, "NanoCpus": 0,
            },
            "GraphDriver": {"Name": "overlay2", "Data": {}},
            "Mounts": self.mounts_json(c),
            "Config": {
                "Hostname": short, "Domainname": "", "User": "", "AttachStdin": false, "AttachStdout": true,
                "AttachStderr": true, "ExposedPorts": exposed, "Tty": c.tty, "OpenStdin": c.tty, "StdinOnce": false,
                "Env": c.env, "Cmd": c.cmd, "Image": c.image, "Volumes": null,
                "WorkingDir": c.working_dir.clone().unwrap_or_else(|| "/".into()),
                "Entrypoint": c.entrypoint.clone().map(Value::from).unwrap_or(Value::Null),
                "Labels": c.labels,
            },
            "NetworkSettings": {
                "Bridge": "", "SandboxID": if running { hash(&format!("sandbox-{}", c.id)) } else { String::new() },
                "SandboxKey": if running { format!("/var/run/docker/netns/{short}") } else { String::new() },
                "Ports": port_map, "Networks": self.network_settings(c), "Gateway": if running { "172.17.0.1" } else { "" },
                "IPAddress": if running { c.ip.clone() } else { String::new() },
                "IPPrefixLen": if running { 16 } else { 0 }, "MacAddress": if running { "02:42:ac:11:00:02" } else { "" },
            },
        })
    }

    pub fn image_summary(&self, img: &Image) -> Value {
        json!({
            "Id": img.id, "ParentId": "",
            "RepoTags": if img.tags.is_empty() { vec!["<none>:<none>".to_string()] } else { img.tags.clone() },
            "RepoDigests": if img.digests.is_empty() { vec!["<none>@<none>".to_string()] } else { img.digests.clone() },
            "Created": img.created.timestamp(), "Size": img.size, "SharedSize": -1, "VirtualSize": img.size,
            "Labels": if img.labels.is_empty() { Value::Null } else { json!(img.labels) },
            "Containers": self.containers.iter().filter(|c| c.image_id == img.id).count(),
        })
    }

    pub fn image_inspect(&self, img: &Image) -> Value {
        json!({
            "Id": img.id, "RepoTags": img.tags, "RepoDigests": img.digests, "Parent": "", "Comment": "",
            "Created": iso(img.created),
            "Architecture": img.arch.clone().unwrap_or_else(|| self.machine.docker_arch().to_string()),
            "Os": "linux", "Size": img.size, "VirtualSize": img.size,
            "Config": {"Env": ["PATH=/usr/local/bin:/usr/bin:/bin"], "Cmd": ["/bin/sh"], "Labels": null,
                       "ExposedPorts": exposed_ports(img.tags.first().map(String::as_str).unwrap_or(""))},
            "RootFS": {"Type": "layers", "Layers": [img.id]},
        })
    }

    pub fn volume_json(&self, v: &Volume, usage: bool) -> Value {
        let mut d = json!({
            "Name": v.name, "Driver": "local", "Mountpoint": format!("/var/lib/docker/volumes/{}/_data", v.name),
            "CreatedAt": iso(v.created).replace(".000000000Z", "Z"), "Labels": v.labels, "Scope": "local",
            "Options": null,
        });
        if usage {
            d["UsageData"] = json!({"Size": v.size, "RefCount": self.volume_ref_count(&v.name)});
        }
        d
    }

    pub fn network_json(&self, n: &Network) -> Value {
        let mut members = Map::new();
        for c in self
            .containers
            .iter()
            .filter(|c| c.state == "running" && c.networks.contains(&n.name))
        {
            members.insert(
                c.id.clone(),
                json!({"Name": c.name, "EndpointID": hash(&format!("ep-{}-{}", c.id, n.name)), "MacAddress": "02:42:ac:11:00:02", "IPv4Address": format!("{}/16", c.ip), "IPv6Address": ""}),
            );
        }
        let config = if n.subnet.is_empty() {
            json!([])
        } else {
            json!([{"Subnet": n.subnet, "Gateway": n.gateway}])
        };
        json!({
            "Name": n.name, "Id": n.id, "Created": iso(n.created), "Scope": "local", "Driver": n.driver,
            "EnableIPv6": n.ipv6, "IPAM": {"Driver": "default", "Options": null, "Config": config},
            "Internal": false, "Attachable": false, "Ingress": false, "ConfigFrom": {"Network": ""}, "ConfigOnly": false,
            "Containers": members,
            "Options": if n.predefined && n.name == "bridge" { json!({"com.docker.network.bridge.default_bridge": "true", "com.docker.network.bridge.name": "docker0"}) } else { json!({}) },
            "Labels": n.labels,
        })
    }

    pub fn event_json(&self, e: &Event) -> Value {
        let mut attrs = e.attributes.clone();
        if !attrs.contains_key("name") && e.kind == "image" {
            attrs.insert("name".into(), e.id.clone());
        }
        let mut d = json!({
            "Type": e.kind, "Action": e.action, "Actor": {"ID": e.id, "Attributes": attrs},
            "scope": "local", "time": e.time.timestamp(), "timeNano": e.time.timestamp_nanos_opt().unwrap_or(0),
        });
        if e.kind == "container" || e.kind == "image" {
            d["status"] = json!(e.action);
            d["id"] = json!(e.id);
        }
        if let Some(f) = &e.from {
            d["from"] = json!(f);
        }
        d
    }

    pub fn info_json(&self) -> Value {
        let running = self
            .containers
            .iter()
            .filter(|c| c.state == "running")
            .count();
        let paused = self
            .containers
            .iter()
            .filter(|c| c.state == "paused")
            .count();
        let m = &self.machine;
        json!({
            "ID": &hash(&format!("engine-{}", m.profile))[..36], "Containers": self.containers.len(),
            "ContainersRunning": running, "ContainersPaused": paused, "ContainersStopped": self.containers.len() - running - paused,
            "Images": self.images.len(), "Driver": "overlay2", "DriverStatus": [["Backing Filesystem", "extfs"]],
            "Plugins": {"Volume": ["local"], "Network": ["bridge", "host", "null"], "Log": ["json-file", "local"]},
            "MemoryLimit": true, "SwapLimit": false, "KernelMemoryTCP": false, "CpuCfsPeriod": true, "CpuCfsQuota": true,
            "OomKillDisable": true, "IPv4Forwarding": true, "LoggingDriver": "json-file", "CgroupDriver": "systemd", "CgroupVersion": "2",
            "NFd": 40 + running, "NGoroutines": 60 + running * 4, "SystemTime": iso(now()), "NEventsListener": 0,
            "KernelVersion": KERNEL_VERSION, "OperatingSystem": "Ubuntu 24.04.1 LTS", "OSVersion": "24.04", "OSType": "linux",
            "Architecture": m.arch, "NCPU": m.cpus, "MemTotal": m.memory, "DockerRootDir": "/var/lib/docker",
            "Name": format!("colima{}", if m.profile == "default" { String::new() } else { format!("-{}", m.profile) }),
            "ServerVersion": SERVER_VERSION,
            "DefaultRuntime": "runc", "Runtimes": {"runc": {"path": "runc"}},
            "LiveRestoreEnabled": false, "Isolation": "", "InitBinary": "docker-init",
            "SecurityOptions": ["name=apparmor", "name=seccomp,profile=builtin", "name=cgroupns"],
            "Warnings": null,
        })
    }

    pub fn version_json(&self) -> Value {
        let arch = self.machine.docker_arch();
        json!({
            "Platform": {"Name": "Docker Engine - Community"},
            "Components": [{"Name": "Engine", "Version": SERVER_VERSION, "Details": {"ApiVersion": API_VERSION, "Arch": arch, "Experimental": "false", "GitCommit": "41ca978", "GoVersion": "go1.22.7", "KernelVersion": KERNEL_VERSION, "MinAPIVersion": "1.24", "Os": "linux"}}],
            "Version": SERVER_VERSION, "ApiVersion": API_VERSION, "MinAPIVersion": "1.24", "GitCommit": "41ca978",
            "GoVersion": "go1.22.7", "Os": "linux", "Arch": arch, "KernelVersion": KERNEL_VERSION, "BuildTime": "2024-09-20T11:39:19.000000000+00:00",
        })
    }

    pub fn disk_usage_json(&self) -> Value {
        let layers: i64 = self.images.iter().map(|i| i.size).sum();
        let containers: Vec<Value> = self
            .containers
            .iter()
            .map(|c| {
                let mut s = self.container_summary(c);
                s["SizeRw"] = json!(c.size_rw);
                s["SizeRootFs"] = json!(self
                    .images
                    .iter()
                    .find(|i| i.id == c.image_id)
                    .map(|i| i.size)
                    .unwrap_or(0));
                s
            })
            .collect();
        json!({
            "LayersSize": layers, "Images": self.images.iter().map(|i| self.image_summary(i)).collect::<Vec<_>>(),
            "Containers": containers,
            "Volumes": self.volumes.iter().map(|v| self.volume_json(v, true)).collect::<Vec<_>>(),
            "BuilderSize": 0, "BuildCache": [],
        })
    }

    /// One `stats` sample.
    pub fn stats_json(&self, c: &Cont, tick: i64) -> Value {
        let running = c.state == "running";
        // The engine answers a container that is not running with zeros and no counters: no limit, no block I/O, no network.
        if !running && c.state != "paused" {
            return json!({
                "read": "0001-01-01T00:00:00Z", "preread": "0001-01-01T00:00:00Z", "name": format!("/{}", c.name), "id": c.id,
                "num_procs": 0, "pids_stats": {}, "cpu_stats": {"cpu_usage": {"total_usage": 0}, "throttling_data": {}},
                "precpu_stats": {"cpu_usage": {"total_usage": 0}, "throttling_data": {}},
                "memory_stats": {}, "blkio_stats": {"io_service_bytes_recursive": null}, "storage_stats": {},
            });
        }
        let t = tick;
        let cpus = self.machine.cpus;
        let cpu_total: i64 = if running {
            1_000_000_000 + c.cpu_seed * 5_000_000 * t
        } else {
            0
        };
        let sys: i64 = 40_000_000_000_000 + t * cpus * 1_000_000_000;
        let cpu = |total: i64, s: i64| {
            json!({
                "cpu_usage": {"total_usage": total, "usage_in_kernelmode": total / 4, "usage_in_usermode": total * 3 / 4},
                "system_cpu_usage": s, "online_cpus": cpus,
                "throttling_data": {"periods": 0, "throttled_periods": 0, "throttled_time": 0},
            })
        };
        let mem: i64 = if running {
            20_000_000 * (c.cpu_seed + 1) + (t % 7) * 100_000
        } else {
            0
        };
        let when = now();
        json!({
            "read": iso(when), "preread": iso(when - chrono::Duration::seconds(1)),
            "name": format!("/{}", c.name), "id": c.id,
            "num_procs": 0, "pids_stats": {"current": if running { 4 } else { 0 }},
            "cpu_stats": cpu(cpu_total, sys),
            "precpu_stats": cpu((cpu_total - c.cpu_seed * 5_000_000).max(0), sys - cpus * 1_000_000_000),
            "memory_stats": {"usage": mem, "limit": c.mem_limit, "stats": {"cache": 1_000_000, "inactive_file": 1_000_000, "active_anon": mem}},
            "blkio_stats": {"io_service_bytes_recursive": [{"major": 254, "minor": 0, "op": "read", "value": t * 4096}, {"major": 254, "minor": 0, "op": "write", "value": t * 8192}]},
            "networks": {"eth0": {"rx_bytes": if running { t * 1500 } else { 0 }, "rx_packets": t, "rx_errors": 0, "rx_dropped": 0, "tx_bytes": if running { t * 900 } else { 0 }, "tx_packets": t, "tx_errors": 0, "tx_dropped": 0}},
        })
    }
}

/// The ports an image of this repository exposes (`EXPOSE` of the official images); none for the rest.
pub fn exposed_ports(tag: &str) -> Value {
    let repository = tag
        .split(':')
        .next()
        .unwrap_or("")
        .rsplit('/')
        .next()
        .unwrap_or("");
    let ports: &[&str] = match repository {
        "nginx" | "httpd" | "wordpress" => &["80/tcp"],
        "postgres" => &["5432/tcp"],
        "redis" => &["6379/tcp"],
        "mysql" => &["3306/tcp", "33060/tcp"],
        "grafana" => &["3000/tcp"],
        "prometheus" => &["9090/tcp"],
        _ => &[],
    };
    Value::Object(ports.iter().map(|p| (p.to_string(), json!({}))).collect())
}
