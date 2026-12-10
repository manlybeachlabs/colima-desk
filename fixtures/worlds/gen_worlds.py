#!/usr/bin/env python3
"""Writes fixtures/worlds/*.json from the content of Sources/DeskFakes/World*.swift (names, images, ports, sizes and dates), plus the
new `remote` world. Run once; from then on the JSON files are the source and this script is only a record of how they were made.
Usage: python3 -I gen_worlds.py   (writes next to itself)"""
import json, os
from datetime import datetime, timedelta, timezone

EPOCH = datetime(2026, 12, 1, 9, 0, 0, tzinfo=timezone.utc)
MASK = (1 << 64) - 1
G = 1 << 30
M = 1 << 20

def ts(d): return d.strftime("%Y-%m-%dT%H:%M:%SZ")
def ago(s): return ts(EPOCH - timedelta(seconds=s))

def fid(seed):  # Fake.id in World.swift: FNV-1a rounds, 16 hex digits each
    out, h, r = "", 0xcbf29ce484222325, 0
    while len(out) < 64:
        for b in (seed + str(r)).encode():
            h ^= b
            h = (h * 0x100000001b3) & MASK
        out += "%016x" % h
        r += 1
    return out[:64]

def status_text(state, health="none"):
    return {"running": "Up 2 hours" if health == "none" else f"Up 2 hours ({health})", "paused": "Up 2 hours (Paused)",
            "exited": "Exited (0) 2 hours ago", "created": "Created", "restarting": "Restarting (1) 5 seconds ago",
            "removing": "Removal In Progress", "dead": "Dead"}[state]

def port(host, cont, ip="0.0.0.0"): return {"host_ip": ip, "host_port": host, "container_port": cont, "proto": "tcp"}
def mount(src, dst): return {"type": "volume", "source": src, "destination": dst, "read_only": False}

def container(name, image, state, ports=(), health="none", restarts=0, mounts=(), age=3600, project=None, service=None, networks=None):
    labels, c = {}, {}
    if project:
        labels = {"com.docker.compose.project": project, "com.docker.compose.service": service,
                  "com.docker.compose.project.working_dir": f"/Users/<name>/code/{project}"}
    return {"id": fid(name), "name": name, "image": image, "state": state, "status": status_text(state, health), "created": ago(age),
            "ports": list(ports), "labels": labels, "compose_project": project, "compose_service": service, "health": health,
            "restarts": restarts, "networks": networks if networks is not None else ([f"{project}_default"] if project else ["bridge"]),
            "mounts": list(mounts)}

def compose(project, service, image, state, ports=(), health="none", restarts=0, mounts=(), age=86400):
    return container(f"{project}-{service}-1", image, state, ports, health, restarts, mounts, age, project, service)

def busy_containers():
    return [
        compose("shop", "web", "nginx:1.27", "running", [port(8080, 80)]),
        compose("shop", "api", "node:22-alpine", "running", [port(3000, 3000)]),
        compose("shop", "db", "postgres:16", "running", health="healthy", mounts=[mount("shop_db-data", "/var/lib/postgresql/data")]),
        compose("shop", "redis", "redis:7", "running", mounts=[mount("shop_redis-data", "/data")]),
        compose("shop", "worker", "python:3.12-slim", "running", restarts=2),
        compose("shop", "migrate", "node:22-alpine", "exited"),
        compose("blog", "wordpress", "wordpress:6", "running", [port(8081, 80)], mounts=[mount("blog_wp-content", "/var/www/html/wp-content")], age=172800),
        compose("blog", "mysql", "mysql:8.4", "running", health="healthy", mounts=[mount("blog_mysql-data", "/var/lib/mysql")], age=172800),
        compose("blog", "proxy", "nginx:1.27", "running", [port(8443, 443)], age=172800),
        compose("blog", "backup", "alpine:3.20", "exited", age=172800),
        compose("metrics", "prometheus", "prom/prometheus:v3.0.0", "running", [port(9090, 9090)], mounts=[mount("metrics_prom-data", "/prometheus")], age=604800),
        compose("metrics", "grafana", "grafana/grafana:11.3.0", "running", [port(3001, 3000)], age=604800),
        compose("metrics", "exporter", "python:3.12-slim", "running", health="unhealthy", restarts=5, age=604800),
        compose("metrics", "proxy", "nginx:1.27", "paused", age=604800),
        container("dev-ubuntu", "ubuntu:24.04", "running", age=7200),
        container("cache", "redis:7", "running", [port(6380, 6379, "127.0.0.1")]),
        container("docs", "nginx:1.27", "running", [port(8090, 80)]),
        container("hello-alpine", "alpine:3.20", "exited", age=900),
        container("scratch-node", "node:22-alpine", "exited", age=1800),
        container("temp-alpine", "alpine:3.20", "created", age=60),
    ]

def k8s_system_containers():
    def k8s(name, image, state):
        pod = name.split("_")[2]
        c = container(name, image, state, age=5400, networks=["none"])
        c["labels"] = {"io.kubernetes.pod.name": pod, "io.kubernetes.pod.namespace": "kube-system"}
        return c
    return [
        k8s("k8s_POD_coredns-7f496c8d7d-x2k9p_kube-system_6d3f0a1e-2c4b-4f7a-9e1d-0b8c5a7d3e21_0", "rancher/mirrored-pause:3.6", "running"),
        k8s("k8s_coredns_coredns-7f496c8d7d-x2k9p_kube-system_6d3f0a1e-2c4b-4f7a-9e1d-0b8c5a7d3e21_0", "rancher/mirrored-coredns-coredns:1.12.0", "running"),
        k8s("k8s_POD_helm-install-traefik-crd-6kq7v_kube-system_1a2b3c4d-5e6f-4a7b-8c9d-0e1f2a3b4c5d_0", "rancher/mirrored-pause:3.6", "exited"),
        k8s("k8s_helm_helm-install-traefik-crd-6kq7v_kube-system_1a2b3c4d-5e6f-4a7b-8c9d-0e1f2a3b4c5d_0", "rancher/klipper-helm:v0.9.3", "exited"),
        k8s("k8s_POD_helm-install-traefik-9xw2d_kube-system_7c8d9e0f-1a2b-4c3d-8e4f-5a6b7c8d9e0f_0", "rancher/mirrored-pause:3.6", "exited"),
        k8s("k8s_helm_helm-install-traefik-9xw2d_kube-system_7c8d9e0f-1a2b-4c3d-8e4f-5a6b7c8d9e0f_1", "rancher/klipper-helm:v0.9.3", "exited"),
    ]

IMAGE_SIZES = {"nginx:1.27": 192, "node:22-alpine": 160, "postgres:16": 438, "redis:7": 117, "python:3.12-slim": 155, "wordpress:6": 702,
               "mysql:8.4": 603, "alpine:3.20": 8, "prom/prometheus:v3.0.0": 300, "grafana/grafana:11.3.0": 473, "ubuntu:24.04": 101}

def images_for(containers, sizes=IMAGE_SIZES):
    out = []
    for offset, tag in enumerate(sorted(sizes)):
        out.append({"id": "sha256:" + fid(tag), "tags": [tag], "size_bytes": sizes[tag] * M, "created": ago((offset + 1) * 86400 * 3),
                    "containers": sum(1 for c in containers if c["image"] == tag), "architecture": "amd64" if tag == "mysql:8.4" else "arm64"})
    out.append({"id": "sha256:" + fid("dangling"), "tags": [], "size_bytes": 88 * M, "created": ago(86400 * 40), "containers": 0, "architecture": ""})
    return out

def volume(name, size, used_by=(), labels=None, age=86400 * 7):
    return {"name": name, "driver": "local", "mountpoint": f"/var/lib/docker/volumes/{name}/_data", "created": ago(age), "size_bytes": size,
            "used_by": list(used_by), "labels": labels or {}}

def busy_volumes():
    def cv(p, n, size, used): return volume(f"{p}_{n}", size * M, [used], {"com.docker.compose.project": p, "com.docker.compose.volume": n})
    return [cv("shop", "db-data", 412, "shop-db-1"), cv("shop", "redis-data", 18, "shop-redis-1"), cv("blog", "wp-content", 96, "blog-wordpress-1"),
            cv("blog", "mysql-data", 230, "blog-mysql-1"), cv("metrics", "prom-data", 1200, "metrics-prometheus-1"),
            volume("scratch", 4 * M, age=86400 * 30)]

def net(name, driver="bridge", subnet=None, gateway=None, members=(), age=86400 * 7, labels=None, scope="local"):
    return {"id": fid(name), "name": name, "driver": driver, "scope": scope, "subnet": subnet, "gateway": gateway, "internal": False,
            "containers": list(members), "created": ago(age), "labels": labels or {}}

def busy_networks(containers):
    def members(n): return [c["name"] for c in containers if n in c["networks"]]
    nets = [net("bridge", "bridge", "172.17.0.0/16", "172.17.0.1", members("bridge"), 86400 * 60), net("host", "host", age=86400 * 60),
            net("none", "null", age=86400 * 60)]
    projects = sorted({c["compose_project"] for c in containers if c["compose_project"]})
    keep = [p for p in projects if p == "shop"] if any(c["compose_project"] is None for c in containers) else projects
    for off, p in enumerate(keep):
        n = f"{p}_default"
        nets.append(net(n, "bridge", f"172.{18 + off}.0.0/16", f"172.{18 + off}.0.1", members(n),
                        labels={"com.docker.compose.project": p, "com.docker.compose.network": "default"}))
    return nets

def machine(name, status, cpus, mem, disk, socket=None, address=None, kubernetes=False):
    return {"name": name, "status": status, "arch": "aarch64", "cpus": cpus, "memory_bytes": mem * G, "disk_bytes": disk * G, "runtime": "docker",
            "vm_type": "vz", "mount_type": "virtiofs", "kubernetes": kubernetes, "docker_socket": socket, "address": address}

def config(name, cpus, mem, disk, **kw):
    c = {"name": name, "cpus": cpus, "memory_gib": float(mem), "disk_gib": disk, "root_disk_gib": 20, "vm_type": "vz", "runtime": "docker",
         "arch": "host", "kubernetes": False, "kubernetes_version": None, "vz_rosetta": False, "mounts": [], "mount_type": "virtiofs",
         "network_address": False, "dns": [], "env": {}, "hostname": None, "ssh_agent": False, "port_forwarder": "ssh", "activate": False}
    c.update(kw)
    return c

def sock(name): return f"/tmp/colima-desk-fake/{name}/docker.sock"

def node(m, cfg, containers=(), images=(), volumes=(), networks=(), pods=(), services=()):
    return {"machine": m, "config": cfg, "containers": list(containers), "images": list(images), "volumes": list(volumes),
            "networks": list(networks), "pods": list(pods), "services": list(services)}

def busy_machines():
    cs = busy_containers()
    main = node(machine("default", "running", 4, 8, 100, sock("default"), "192.168.106.2"), config("default", 4, 8, 100, network_address=True),
                cs, images_for(cs), busy_volumes(), busy_networks(cs))
    work = node(machine("work", "stopped", 2, 4, 60), config("work", 2, 4, 60))
    return [main, work]

def compose3():
    cs = [c for c in busy_containers() if c["compose_project"]]
    imgs = [i for i in images_for(cs) if i["tags"] and i["containers"] > 0]
    vols = [v for v in busy_volumes() if "com.docker.compose.project" in v["labels"]]
    return [node(machine("default", "running", 4, 8, 100, sock("default")), config("default", 4, 8, 100), cs, imgs, vols, busy_networks(cs))]

def k8s_pods():
    def pod(ns, name, phase="Running", ready=1, total=1, restarts=0, app=""):
        return {"namespace": ns, "name": name, "phase": phase, "ready": ready, "total": total, "restarts": restarts, "created": ago(86400),
                "node": "colima", "ip": f"10.42.0.{len(name)}", "containers": [app], "labels": {"app": app}}
    return [pod("kube-system", "coredns-ccb96694c-7xk2p", app="coredns"), pod("kube-system", "local-path-provisioner-5cf85fd84d-9wq4z", app="local-path-provisioner"),
            pod("kube-system", "metrics-server-5985cbc9d7-k8m2d", app="metrics-server"), pod("kube-system", "traefik-57b79cf995-hq9vl", app="traefik"),
            pod("kube-system", "helm-install-traefik-crd-6kq7v", "Succeeded", 0, app="helm-install-traefik-crd"),
            pod("kube-system", "helm-install-traefik-9xw2d", "Succeeded", 0, app="helm-install-traefik"),
            pod("default", "web-7d4b9c8f6d-2xkqj", app="web"), pod("default", "web-7d4b9c8f6d-q8w7n", app="web"),
            pod("default", "api-5f6c7b8d9-lm3np", "CrashLoopBackOff", 0, 1, 4, "api"), pod("default", "redis-0", app="redis")]

def svc(ns, name, kind="ClusterIP", cluster_ip=None, external_ip=None, ports=(), selector=None):
    return {"namespace": ns, "name": name, "type": kind, "cluster_ip": cluster_ip, "external_ip": external_ip, "ports": list(ports),
            "created": ago(86400), "selector": selector or {}}

def sp(port, target, name=None, node_port=None, proto="TCP"): return {"name": name, "port": port, "target_port": target, "node_port": node_port, "proto": proto}

def k8s_services():
    return [svc("default", "kubernetes", cluster_ip="10.43.0.1", ports=[sp(443, "6443", "https")]),
            svc("default", "web", "NodePort", "10.43.12.7", ports=[sp(80, "8080", node_port=30080)], selector={"app": "web"}),
            svc("default", "api", cluster_ip="10.43.40.2", ports=[sp(3000, "3000")], selector={"app": "api"}),
            svc("default", "redis", cluster_ip="None", ports=[sp(6379, "6379")], selector={"app": "redis"}),
            svc("kube-system", "kube-dns", cluster_ip="10.43.0.10", ports=[sp(53, "53", "dns", proto="UDP"), sp(53, "53", "dns-tcp")], selector={"k8s-app": "kube-dns"}),
            svc("kube-system", "traefik", "LoadBalancer", "10.43.88.1", "192.168.5.15", [sp(80, "web", "web", 31080)], {"app": "traefik"})]

def k8s_on():
    loose = [c for c in busy_containers() if not c["compose_project"]]
    imgs = [i for i in images_for(loose) if i["containers"] > 0]
    cs = loose + k8s_system_containers()
    return [node(machine("default", "running", 4, 8, 100, sock("default"), kubernetes=True),
                 config("default", 4, 8, 100, kubernetes=True, kubernetes_version="v1.33.4+k3s1"), cs, imgs, [], busy_networks([]), k8s_pods(), k8s_services())]

def all_stopped():
    ms = busy_machines()
    for n in ms:
        n["machine"]["status"] = "stopped"
        n["machine"]["docker_socket"] = None
        for c in n["containers"]:
            if c["state"] in ("running", "restarting"):
                c["state"], c["status"] = "exited", "Exited (0) 2 hours ago"
    return ms

B200_PROJECTS = ["shop", "blog", "metrics", "atlas", "billing", "cms", "docs", "edge", "mail", "queue", "search", "auth"]

def busy200_containers():
    services = [("web", "nginx:1.27"), ("api", "node:22-alpine"), ("db", "postgres:16"), ("redis", "redis:7"), ("worker", "python:3.12-slim"),
                ("cron", "alpine:3.20"), ("proxy", "nginx:1.27"), ("queue", "redis:7"), ("search", "node:22-alpine"), ("mail", "alpine:3.20"),
                ("auth", "node:22-alpine"), ("files", "nginx:1.27"), ("admin", "python:3.12-slim"), ("docs", "nginx:1.27")]
    out = []
    for p, project in enumerate(B200_PROJECTS):
        for i, (service, image) in enumerate(services):
            n = p * 14 + i
            state = "exited" if n % 17 == 5 else ("paused" if n % 31 == 7 else "running")
            health = ("unhealthy" if n % 3 == 0 else "healthy") if service == "db" else "none"
            out.append(container(f"{project}-{service}-1", image, state, [port(8000 + p, 80)] if service == "web" else [], health,
                                 age=86400 + n * 600, project=project, service=service))
    for i in range(1, 33):
        image = ["alpine:3.20", "ubuntu:24.04", "redis:7", "nginx:1.27"][i % 4]
        out.append(container(f"loose-{image.split(':')[0]}-{i}", image, "exited" if i % 5 == 0 else "running",
                             [port(9100 + i, 80)] if i % 4 == 3 else [], age=600 + i * 300))
    return out

def busy200():
    cs = busy200_containers()
    nets = busy_networks([c for c in cs if c["compose_project"]])
    for n in nets:
        if n["name"] == "bridge":
            n["containers"] = [c["name"] for c in cs if not c["compose_project"]]
    return [node(machine("default", "running", 4, 8, 100, sock("default"), "192.168.106.2"), config("default", 4, 8, 100, network_address=True),
                 cs, images_for(cs), busy_volumes(), nets)]

def two_running():
    ms = busy_machines()
    work = ms[1]
    work["machine"].update(status="running", docker_socket=sock("work"), address="192.168.106.3")
    def loose(name, image, state, ports=(), health="none", age=7200):
        return container("work-" + name.split("work-")[-1] if False else name, image, state, ports, health, age=age)
    cs = [loose("work-web", "nginx:1.27", "running", [port(8085, 80)], age=7200), loose("work-api", "node:22-alpine", "running", [port(4000, 4000)], age=7100),
          loose("work-db", "postgres:16", "running", health="healthy", age=7300), loose("work-queue", "redis:7", "running", age=7000),
          loose("work-job", "alpine:3.20", "exited", age=3000)]
    for c in cs:
        c["id"] = fid("work-" + c["name"])
    work["containers"] = cs
    work["images"] = [i for i in images_for(cs) if i["containers"] > 0]
    work["volumes"] = [volume("work-pgdata", 64 * M, ["work-db"], age=86400 * 3)]
    work["networks"] = busy_networks(cs)
    return ms

# ---- the new remote world ------------------------------------------------------------------------------------------------------------
def ssh_conn(name, alias, tags=(), group=None, fav=False, user=None, port=None):
    return {"name": name, "kind": {"kind": "docker", "endpoint": {"transport": "ssh", "destination": {"user": user, "host": alias, "port": port}, "socket": None}},
            "group": group, "tags": list(tags), "favourite": fav}

def kube_conn(context, tags=(), group=None, ns=None, fav=False):
    return {"name": context, "kind": {"kind": "kube", "kubeconfig": "~/.kube/config", "context": context, "namespace": ns}, "group": group, "tags": list(tags), "favourite": fav}

def engine(version, api, os_, kernel, cs, imgs):
    return {"version": version, "api_version": api, "os": os_, "kernel": kernel, "containers": len(cs), "running": sum(1 for c in cs if c["state"] == "running"), "images": len(imgs)}

def remote_content(prefix, spec, extra_vols=(), net_projects=True):
    cs = []
    for project, service, image, state, ports, health, restarts in spec:
        c = container(f"{project}-{service}-1" if project else service, image, state, ports, health, restarts, age=86400 * 4,
                      project=project, service=service)
        c["id"] = fid(prefix + c["name"])
        cs.append(c)
    sizes = {t: IMAGE_SIZES.get(t, 150) for t in sorted({c["image"] for c in cs})}
    imgs = images_for(cs, sizes)[:-1]
    for i in imgs:
        i["id"] = "sha256:" + fid(prefix + i["tags"][0])
    nets = busy_networks([c for c in cs if c["compose_project"]])
    return cs, imgs, list(extra_vols), nets

def remote_node(conn, reach, last_seen, cs, imgs, vols, nets, eng, pods=(), services=(), kube_version=None, namespaces=()):
    return {"connection": conn, "reachability": reach, "last_seen": last_seen, "engine_info": eng, "kube_version": kube_version,
            "namespaces": list(namespaces), "containers": cs, "images": imgs, "volumes": vols, "networks": nets, "pods": list(pods), "services": list(services)}

def err(code, message, recovery=None): return {"code": code, "message": message, "recovery": recovery}

def remote_world():
    ms = busy_machines()
    nodes = []
    # prod-1: reachable, Docker 29.1, 14 containers, 38 ms, tag prod
    spec = [("api", "web", "nginx:1.27", "running", [port(80, 80)], "none", 0), ("api", "app", "node:22-alpine", "running", [port(3000, 3000)], "healthy", 0),
            ("api", "db", "postgres:16", "running", [], "healthy", 0), ("api", "redis", "redis:7", "running", [], "none", 0),
            ("api", "worker", "python:3.12-slim", "running", [], "none", 1), ("api", "cron", "alpine:3.20", "running", [], "none", 0),
            ("billing", "web", "nginx:1.27", "running", [port(8081, 80)], "none", 0), ("billing", "app", "node:22-alpine", "running", [], "healthy", 0),
            ("billing", "db", "postgres:16", "running", [], "healthy", 0), ("billing", "queue", "redis:7", "running", [], "none", 0),
            ("metrics", "prometheus", "prom/prometheus:v3.0.0", "running", [port(9090, 9090)], "none", 0),
            ("metrics", "grafana", "grafana/grafana:11.3.0", "running", [port(3001, 3000)], "none", 0),
            (None, "edge-proxy", "nginx:1.27", "running", [port(443, 443)], "none", 0), (None, "migrate-old", "alpine:3.20", "exited", [], "none", 0)]
    cs, imgs, vols, nets = remote_content("prod-1", spec, [volume("api_db-data", 2100 * M, ["api-db-1"]), volume("billing_db-data", 880 * M, ["billing-db-1"])])
    nodes.append(remote_node(ssh_conn("prod-1", "prod-1", ["prod"], "Production", True, "deploy"), {"state": "reachable", "latency_ms": 38}, ago(0), cs, imgs, vols, nets,
                             engine("29.1.0", "1.52", "Ubuntu 24.04.3 LTS", "6.8.0-79-generic", cs, imgs)))
    # build-box: through a jump host, 6 containers, tag ci
    spec = [(None, "runner-1", "alpine:3.20", "running", [], "none", 0), (None, "runner-2", "alpine:3.20", "running", [], "none", 0),
            (None, "registry", "nginx:1.27", "running", [port(5000, 80)], "none", 0), (None, "cache", "redis:7", "running", [], "none", 0),
            (None, "buildkit", "node:22-alpine", "running", [], "none", 0), (None, "old-runner", "alpine:3.20", "exited", [], "none", 0)]
    cs, imgs, vols, nets = remote_content("build-box", spec)
    nodes.append(remote_node(ssh_conn("build-box", "build-box", ["ci"], "Build"), {"state": "reachable", "latency_ms": 71}, ago(0), cs, imgs, vols, nets,
                             engine("28.4.0", "1.51", "Debian GNU/Linux 12", "6.1.0-25-amd64", cs, imgs)))
    # staging-2: unreachable
    nodes.append(remote_node(ssh_conn("staging-2", "staging-2", ["staging"], "Staging"),
                             {"state": "unreachable", "error": err("timeout", "Connection timed out after 10 s", "Check that the host is on and reachable, then press Test"), "since": ago(7200)},
                             ago(7200), [], [], [], [], None))
    # lab-tls: TCP with TLS
    spec = [(None, "lab-db", "postgres:16", "running", [], "healthy", 0), (None, "lab-web", "nginx:1.27", "running", [port(8080, 80)], "none", 0), (None, "lab-test", "alpine:3.20", "exited", [], "none", 0)]
    cs, imgs, vols, nets = remote_content("lab-tls", spec)
    lab = {"name": "lab-tls", "kind": {"kind": "docker", "endpoint": {"transport": "tcp", "url": "tcp://lab-tls.local:2376", "tls": {"ca": "~/.docker/lab/ca.pem", "cert": "~/.docker/lab/cert.pem", "key": "~/.docker/lab/key.pem", "verify": True}}},
           "group": "Lab", "tags": ["lab"], "favourite": False}
    nodes.append(remote_node(lab, {"state": "reachable", "latency_ms": 12}, ago(0), cs, imgs, vols, nets, engine("27.5.1", "1.47", "Alpine Linux v3.21", "6.12.4-0-lts", cs, imgs)))
    # kubeconfig clusters
    def kpods(prefix, names):
        out = []
        for ns, name, phase, ready, restarts in names:
            out.append({"namespace": ns, "name": name, "phase": phase, "ready": ready, "total": 1, "restarts": restarts, "created": ago(86400 * 3), "node": prefix + "-node-1",
                        "ip": f"10.1.0.{len(name)}", "containers": [name.rsplit("-", 2)[0]], "labels": {"app": name.rsplit("-", 2)[0]}})
        return out
    eks = kpods("eks", [("default", "web-6d8f7c9b5-4xk2p", "Running", 1, 0), ("default", "web-6d8f7c9b5-9qw7n", "Running", 1, 0), ("default", "api-7c5d9b8f4-lm3np", "Running", 1, 1),
                        ("staging", "worker-5b7c8d9f6-k2m4n", "Running", 1, 0), ("kube-system", "coredns-5d78c9869d-7xk2p", "Running", 1, 0), ("kube-system", "aws-node-h8x2k", "Running", 1, 0)])
    eks_s = [svc("default", "web", "LoadBalancer", "10.100.12.7", "a1b2c3.eu-west-1.elb.amazonaws.com", [sp(80, "8080", node_port=30080)], {"app": "web"}),
             svc("default", "api", cluster_ip="10.100.40.2", ports=[sp(3000, "3000")], selector={"app": "api"})]
    nodes.append(remote_node(kube_conn("eks-staging", ["staging"], "Kubernetes"), {"state": "reachable", "latency_ms": 84}, ago(0), [], [], [], [], None, eks, eks_s, "v1.31.4-eks-aeac579", ["default", "kube-system", "staging"]))
    kind = kpods("kind", [("default", "hello-5f6c7b8d9-2xkqj", "Running", 1, 0), ("default", "redis-0", "Running", 1, 0), ("dev", "api-6b7c8d9f5-q8w7n", "CrashLoopBackOff", 0, 6),
                          ("kube-system", "coredns-668d6bf9bc-x2k9p", "Running", 1, 0), ("kube-system", "kindnet-4h7vl", "Running", 1, 0)])
    kind_s = [svc("default", "hello", cluster_ip="10.96.12.7", ports=[sp(80, "8080")], selector={"app": "hello"}), svc("dev", "api", cluster_ip="10.96.40.2", ports=[sp(3000, "3000")], selector={"app": "api"})]
    nodes.append(remote_node(kube_conn("kind-dev", [], "Kubernetes"), {"state": "reachable", "latency_ms": 4}, ago(0), [], [], [], [], None, kind, kind_s, "v1.32.0", ["default", "dev", "kube-system"]))
    nodes.append(remote_node(kube_conn("gke-prod", ["prod"], "Kubernetes"),
                             {"state": "unreachable", "error": err("kube-auth-expired", "The credentials for gke-prod have expired", "Sign in again with your cloud's command, then press Test"), "since": ago(10800)},
                             ago(10800), [], [], [], [], None, [], [], None, []))
    return ms, nodes

SSH_HOSTS = [{"alias": "prod-1", "hostname": "203.0.113.10", "user": "deploy", "port": None, "proxy_jump": None},
             {"alias": "build-box", "hostname": "10.20.0.8", "user": "ci", "port": 2222, "proxy_jump": "prod-1"},
             {"alias": "staging-2", "hostname": "198.51.100.22", "user": "deploy", "port": None, "proxy_jump": None},
             {"alias": "ci-runner-1", "hostname": "10.20.0.31", "user": "ci", "port": None, "proxy_jump": "prod-1"},
             {"alias": "nas", "hostname": "192.168.1.50", "user": "admin", "port": 22, "proxy_jump": None}]
KUBECONFIG = {"path": "~/.kube/config", "contexts": [
    {"name": "eks-staging", "cluster": "eks-staging.eu-west-1", "server": "https://A1B2C3.gr7.eu-west-1.eks.amazonaws.com", "namespace": "default", "is_current": True, "auth_expired": False},
    {"name": "kind-dev", "cluster": "kind-dev", "server": "https://127.0.0.1:40123", "namespace": None, "is_current": False, "auth_expired": False},
    {"name": "gke-prod", "cluster": "gke_acme_europe-west1_prod", "server": "https://34.79.12.5", "namespace": "default", "is_current": False, "auth_expired": True}]}
DOCKER_CONTEXTS = [{"name": "default", "endpoint": "unix:///var/run/docker.sock", "is_current": True},
                   {"name": "ci-ssh", "endpoint": "ssh://ci@ci-runner-1", "is_current": False},
                   {"name": "lab-tcp", "endpoint": "tcp://10.0.5.20:2376", "is_current": False}]

def world(name, description, machines=(), remote=(), colima=True, failing=False, ssh=False):
    w = {"name": name, "description": description, "now": ts(EPOCH), "colima_installed": colima, "failing": failing, "machines": list(machines), "remote": list(remote),
         "ssh_hosts": SSH_HOSTS if ssh else [], "kubeconfig": KUBECONFIG if ssh else {"path": "~/.kube/config", "contexts": []},
         "docker_contexts": [], "settings": None, "host": {"cpu_count": 10, "memory_bytes": 32 * G, "disk_free_bytes": 412 * G}}
    if ssh:
        w["docker_contexts"] = DOCKER_CONTEXTS
    return w

def main():
    here = os.path.dirname(os.path.abspath(__file__))
    rm, rn = remote_world()
    worlds = [
        world("busy-20", "default running with 20 containers (3 Compose projects and 6 loose), 12 images, 6 volumes, 4 networks; work stopped", busy_machines()),
        world("two-running", "default as in busy-20, and work running too with five containers of its own", two_running()),
        world("compose-3", "one machine with the three Compose projects blog, metrics and shop", compose3()),
        world("k8s-on", "one machine with Kubernetes on: k3s system containers, ten pods, six services", k8s_on()),
        world("all-stopped", "busy-20 with every machine and container stopped", all_stopped()),
        world("empty", "Colima installed, no machines", ()),
        world("no-colima", "Colima is not installed", (), colima=False),
        world("error", "busy-20 where every call fails", busy_machines(), failing=True),
        world("busy-200", "one machine with 200 containers: 12 Compose projects of 14 services and 32 loose", busy200()),
        world("remote", "busy-20 plus SSH hosts, a TCP/TLS host and Kubernetes clusters", rm, rn, ssh=True),
    ]
    for w in worlds:
        with open(os.path.join(here, w["name"] + ".json"), "w") as f:
            json.dump(w, f, indent=1)
            f.write("\n")
        print(w["name"], len(w["machines"]), "machines", len(w["remote"]), "remote")

main()
