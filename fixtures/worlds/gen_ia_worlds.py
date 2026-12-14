#!/usr/bin/env python3
"""Writes the worlds of the connection-centric redesign (docs/spec-connections-ia.md ia-S40) next to busy-20.json:
  desktop-only[-linux]    Docker Desktop runs (its context desktop-linux, current) and Colima is not installed: the manager is empty and offers
                          Docker Desktop as an engine found on this computer.
  orbstack-colima[-linux] OrbStack runs (context orbstack) beside two Colima machines, default running and work stopped (the busy day).
Usage: python3 -I gen_ia_worlds.py   (reads and writes next to itself; run again after busy-20.json or no-colima.json changes)"""
import copy, json, os

HERE = os.path.dirname(os.path.abspath(__file__))


def load(name):
    with open(os.path.join(HERE, name + ".json")) as f:
        return json.load(f)


def running_engine(name, path, os_name, version, busy, now):
    e = {
        "connection": {"name": name, "kind": {"kind": "docker", "endpoint": {"transport": "unix", "path": path}},
                       "group": None, "tags": [], "favourite": False},
        "reachability": {"state": "reachable", "latency_ms": 2},
        "last_seen": now,
        "engine_info": {"version": version, "api_version": "1.47", "os": os_name, "kernel": "6.10.14",
                        "containers": 4, "running": 3, "images": 5},
        "kube_version": None, "namespaces": [],
    }
    for key in ("containers", "images", "volumes", "networks"):
        e[key] = copy.deepcopy(busy[key][:4] if key == "containers" else busy[key][:5])
    e["pods"], e["services"] = [], []
    return e


def write(name, d):
    with open(os.path.join(HERE, name + ".json"), "w") as f:
        json.dump(d, f, indent=1)
        f.write("\n")
    print("wrote", name)


for linux in (False, True):
    sfx = "-linux" if linux else ""
    home = "/home/quin" if linux else "/Users/name"
    busy = load("busy-20" + sfx)
    machine = busy["machines"][0]

    d = load("no-colima" + sfx)
    name = "desktop-only" + sfx
    d["name"] = name
    d["description"] = "Docker Desktop runs and Colima is not installed" + (" (a Linux host)" if linux else "")
    path = f"{home}/.docker/desktop/docker.sock" if linux else f"{home}/.docker/run/docker.sock"
    d["docker_contexts"] = [{"name": "desktop-linux", "endpoint": f"unix://{path}", "is_current": True}]
    d["remote"] = [running_engine("desktop-linux", path, "Docker Desktop", "28.0.4", machine, d["now"])]
    write(name, d)

    d = copy.deepcopy(busy)
    name = "orbstack-colima" + sfx
    d["name"] = name
    d["description"] = "OrbStack runs beside two Colima machines, default running and work stopped" + (" (a Linux host)" if linux else "")
    path = f"{home}/.orbstack/run/docker.sock"
    d["docker_contexts"] = [
        {"name": "colima", "endpoint": f"unix://{home}/.colima/default/docker.sock", "is_current": True},
        {"name": "orbstack", "endpoint": f"unix://{path}", "is_current": False},
    ]
    d["remote"] = [running_engine("orbstack", path, "OrbStack", "27.5.1", machine, d["now"])]
    write(name, d)
