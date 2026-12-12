#!/usr/bin/env python3
"""Writes the first-run engine worlds next to busy-20.json (owner round 4, job fr1): the owner's computer, with several Docker engines.
  engines-kiri[-linux]     Docker contexts default (/var/run, nothing answers), arcbox and orbstack (nothing answers) and kiri (running,
                           27.5.1, with a few containers); Colima installed with `default` stopped. First run opens on kiri's Containers.
  engines-stopped[-linux]  the same, nothing runs: first run stays and says what to do (Start default, and Open OrbStack, then Check Again).
Usage: python3 -I gen_engine_worlds.py   (reads and writes next to itself; run again after busy-20.json changes)"""
import copy, json, os

HERE = os.path.dirname(os.path.abspath(__file__))


def load(name):
    with open(os.path.join(HERE, name + ".json")) as f:
        return json.load(f)


def world(base_name, linux, kiri_running):
    d = load("busy-20-linux" if linux else "busy-20")
    home = "/home/quin" if linux else "/Users/name"
    name = "engines-" + ("kiri" if kiri_running else "stopped") + ("-linux" if linux else "")
    d["name"] = name
    d["description"] = ("The owner's computer: Docker contexts default, arcbox, kiri and orbstack, Colima default stopped; "
                        + ("kiri is running" if kiri_running else "nothing runs") + (" (a Linux host)" if linux else ""))
    # Colima: default stopped, no `work`; a stopped machine holds nothing the page shows.
    machine = copy.deepcopy(d["machines"][0])
    machine["machine"]["status"] = "stopped"
    machine["machine"]["docker_socket"] = None
    for key in ("containers", "images", "volumes", "networks", "pods", "services"):
        machine[key] = []
    d["machines"] = [machine]
    kiri_path = f"{home}/.kiri/run/docker.sock"
    d["docker_contexts"] = [
        {"name": "default", "endpoint": "unix:///var/run/docker.sock", "is_current": True},
        {"name": "arcbox", "endpoint": f"unix://{home}/.arcbox/run/docker.sock", "is_current": False},
        {"name": "kiri", "endpoint": f"unix://{kiri_path}", "is_current": False},
        {"name": "orbstack", "endpoint": f"unix://{home}/.orbstack/run/docker.sock", "is_current": False},
    ]
    d["remote"] = []
    if kiri_running:
        busy = load("busy-20-linux" if linux else "busy-20")["machines"][0]
        kiri = {
            "connection": {"name": "kiri", "kind": {"kind": "docker", "endpoint": {"transport": "unix", "path": kiri_path}},
                           "group": None, "tags": [], "favourite": False},
            "reachability": {"state": "reachable", "latency_ms": 2},
            "last_seen": d["now"],
            "engine_info": {"version": "27.5.1", "api_version": "1.47", "os": "Kiri", "kernel": "6.12.0",
                            "containers": 4, "running": 3, "images": 5},
            "kube_version": None, "namespaces": [],
        }
        for key in ("containers", "images", "volumes", "networks"):
            kiri[key] = busy[key][:5] if key != "containers" else busy[key][:4]
        kiri["pods"], kiri["services"] = [], []
        d["remote"] = [kiri]
    return name, d


for linux in (False, True):
    for running in (True, False):
        name, d = world("busy-20", linux, running)
        with open(os.path.join(HERE, name + ".json"), "w") as f:
            json.dump(d, f, indent=1)
            f.write("\n")
        print("wrote", name)
