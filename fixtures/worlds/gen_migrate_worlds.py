#!/usr/bin/env python3
"""Writes the Migrate from Docker Desktop worlds next to busy-20.json: busy-20 plus a fake Docker Desktop (the Swift fake's `docker-desktop`
scenario: a Compose project `store` of two containers on its network, the volumes `store_db-data` and `uploads`, four images of which three
are also on busy-20's `default`, so the sheet lists them as already there, and a container with a folder of the Mac).
  migrate.json              Docker Desktop is running
  migrate-not-running.json  its context exists, its socket does not answer
  migrate-fail-one.json     running; the first copy of the volume `uploads` fails (the second works: Try Again)
The Linux ones (ia-S55..S60, the demo's Migration scenarios) start from busy-20-linux:
  migrate-linux.json            Docker Desktop runs with things default has none of: everything is copied
  migrate-skipped-linux.json    the Mac set: three images and the container `cache` are already on default, so they are skipped
  migrate-low-disk-linux.json   migrate-linux, but default has 200 MB free: the sheet says the copy does not fit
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

FRESH = {
    "images": [
        {"id": "sha256:b1", "tags": ["acme/store-api:1.4"], "size": 96 * MiB},
        {"id": "sha256:b2", "tags": ["mariadb:11.4"], "size": 402 * MiB},
        {"id": "sha256:b3", "tags": ["httpd:2.4"], "size": 148 * MiB},
    ],
    "volumes": [
        {"name": "store_db-data", "size": 54 * MiB, "labels": {"com.docker.compose.project": "store"}},
        {"name": "uploads", "size": 3 * MiB, "labels": {}},
    ],
    "containers": [
        {"id": "c1", "name": "store-web-1", "image": "httpd:2.4", "project": "store", "networks": ["store_default"]},
        {"id": "c2", "name": "store-api-1", "image": "acme/store-api:1.4", "project": "store", "networks": ["store_default"]},
        {"id": "c3", "name": "store-db-1", "image": "mariadb:11.4", "project": "store", "volumes": ["store_db-data"], "networks": ["store_default"]},
    ],
}
SKIPPED = {**DESKTOP, "containers": DESKTOP["containers"] + [{"id": "c4", "name": "cache", "image": "alpine:3.20"}]}

def make(name, description, base="busy-20", inventory=DESKTOP, **desktop):
    world = json.load(open(os.path.join(HERE, base + ".json")))
    world["name"] = name
    world["description"] = description
    world["docker_desktop"] = {**inventory, **desktop}
    with open(os.path.join(HERE, name + ".json"), "w") as f:
        json.dump(world, f, indent=2)
        f.write("\n")

make("migrate", "busy-20 with Docker Desktop running: 4 images (3 already on default), 2 volumes, 3 containers to copy.", status="running")
make("migrate-not-running", "busy-20 with Docker Desktop installed but not running.", status="not-running")
make("migrate-fail-one", "busy-20 with Docker Desktop running; the first copy of the volume uploads fails.", status="running", fail=["uploads"])
make("migrate-linux", "busy-20-linux with Docker Desktop running: 3 images, 2 volumes and 3 containers, none of them on default yet.",
     base="busy-20-linux", inventory=FRESH, status="running")
make("migrate-skipped-linux", "busy-20-linux with Docker Desktop running: 3 images and the container cache are already on default and are skipped.",
     base="busy-20-linux", inventory=SKIPPED, status="running")
make("migrate-low-disk-linux", "migrate-linux, but default has 200 MB of disk free: the copy does not fit.",
     base="busy-20-linux", inventory=FRESH, status="running", free_bytes=200 * MiB)
