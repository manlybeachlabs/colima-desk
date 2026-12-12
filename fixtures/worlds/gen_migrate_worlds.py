#!/usr/bin/env python3
"""Writes the Migrate from Docker Desktop worlds next to busy-20.json: busy-20 plus a fake Docker Desktop (the Swift fake's `docker-desktop`
scenario: a Compose project `store` of two containers on its network, the volumes `store_db-data` and `uploads`, four images of which three
are also on busy-20's `default`, so the sheet lists them as already there, and a container with a folder of the Mac).
  migrate.json              Docker Desktop is running
  migrate-not-running.json  its context exists, its socket does not answer
  migrate-fail-one.json     running; the first copy of the volume `uploads` fails (the second works: Try Again)
Usage: python3 -I gen_migrate_worlds.py   (reads and writes next to itself; run again after busy-20 changes)"""
import json, os

HERE = os.path.dirname(os.path.abspath(__file__))
MiB = 1 << 20
DESKTOP = {
    "images": [
        {"id": "sha256:a1", "tags": ["nginx:1.27"], "size": 192 * MiB},
        {"id": "sha256:a2", "tags": ["postgres:16"], "size": 438 * MiB},
        {"id": "sha256:a3", "tags": ["acme/store-api:1.4"], "size": 96 * MiB},
        {"id": "sha256:a4", "tags": ["alpine:3.20"], "size": 8 * MiB},
    ],
    "volumes": [
        {"name": "store_db-data", "size": 54 * MiB, "labels": {"com.docker.compose.project": "store"}},
        {"name": "uploads", "size": 3 * MiB, "labels": {}},
    ],
    "containers": [
        {"id": "c1", "name": "store-web-1", "image": "nginx:1.27", "project": "store", "networks": ["store_default"]},
        {"id": "c2", "name": "store-db-1", "image": "postgres:16", "project": "store", "volumes": ["store_db-data"], "networks": ["store_default"]},
        {"id": "c3", "name": "scratchpad", "image": "alpine:3.20", "bind_paths": ["/Users/Shared/scratch"]},
    ],
}

def make(name, description, **desktop):
    world = json.load(open(os.path.join(HERE, "busy-20.json")))
    world["name"] = name
    world["description"] = description
    world["docker_desktop"] = {**DESKTOP, **desktop}
    with open(os.path.join(HERE, name + ".json"), "w") as f:
        json.dump(world, f, indent=2)
        f.write("\n")

make("migrate", "busy-20 with Docker Desktop running: 4 images (3 already on default), 2 volumes, 3 containers to copy.", status="running")
make("migrate-not-running", "busy-20 with Docker Desktop installed but not running.", status="not-running")
make("migrate-fail-one", "busy-20 with Docker Desktop running; the first copy of the volume uploads fails.", status="running", fail=["uploads"])
