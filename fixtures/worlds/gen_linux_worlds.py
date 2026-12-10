#!/usr/bin/env python3
"""Writes fixtures/worlds/<name>-linux.json from the Mac worlds next to it: the same content, on a Linux host.
What changes (a Linux host runs Colima with QEMU on x86_64; there is no Apple Virtualization, no virtiofs and no Rosetta):
  machines: arch aarch64 -> x86_64, vm_type vz -> qemu, mount_type virtiofs -> sshfs, no Rosetta; images: arm64 -> amd64;
  paths: /Users/<name>/ -> /home/<name>/; the name and description say Linux.
Usage: python3 -I gen_linux_worlds.py   (reads and writes next to itself; run again after the Mac worlds change)"""
import json, os

WORLDS = ["busy-20", "two-running", "compose-3", "k8s-on", "all-stopped", "empty", "no-colima", "error", "busy-200", "remote"]


def convert(value, key=None):
    if isinstance(value, dict):
        return {k: convert(v, k) for k, v in value.items()}
    if isinstance(value, list):
        return [convert(v, key) for v in value]
    if isinstance(value, str):
        if key == "arch" and value == "aarch64":
            return "x86_64"
        if key == "architecture" and value == "arm64":
            return "amd64"
        if key == "vm_type" and value == "vz":
            return "qemu"
        if key == "mount_type" and value == "virtiofs":
            return "sshfs"
        return value.replace("/Users/<name>/", "/home/<name>/")
    if isinstance(value, bool) and key == "vz_rosetta":
        return False
    return value


def main():
    here = os.path.dirname(os.path.abspath(__file__))
    for name in WORLDS:
        with open(os.path.join(here, name + ".json")) as f:
            world = convert(json.load(f))
        world["name"] = name + "-linux"
        world["linux_host"] = True
        world["description"] = world["description"] + " (a Linux host: QEMU machines on x86_64)"
        with open(os.path.join(here, name + "-linux.json"), "w") as f:
            json.dump(world, f, indent=1)
            f.write("\n")
        print(world["name"])


main()
