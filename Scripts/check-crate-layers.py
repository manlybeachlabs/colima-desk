#!/usr/bin/env python3
"""Enforce the crate layering of the Rust workspace (the Rust counterpart of check-layering.py).

The allowed arrows are the table "The Rust workspace" in the v0.3 strategy, in ALLOWED below. A workspace crate may depend on
(normal, build or dev) only the workspace crates its row lists; dev-dependencies may also use DEV_EXTRA (the fake world and the types,
so reducer tests need no other crate). Also checked:
  - GPUI (gpui, gpui-pre, gpui_platform, gpui-base ...) only in GPUI_CRATES: castle_*, desk_ui, castle_render and the app;
  - `cfg(target_os ...)` (in sources or in a Cargo.toml) only in desk_platform.
An unknown workspace crate fails: a new crate comes with its row here.

  Scripts/check-crate-layers.py [--root DIR]
Exit 0 clean, 1 findings.
"""
import argparse
import json
import pathlib
import re
import subprocess
import sys

REPO = pathlib.Path(__file__).resolve().parent.parent
ALL = ["desk_model", "desk_proto", "desk_core", "desk_fakes", "desk_state", "castle_tokens", "castle_kit", "castle_render",
       "desk_ui", "desk_platform", "deskd", "cdesk", "castle_xrun", "colima_desk"]
ALLOWED = {
    "desk_model": [],                                       # domain types: depends on nothing of ours
    "desk_proto": ["desk_model"],
    "desk_core": ["desk_model", "desk_proto"],        # the agent client speaks desk_proto
    "desk_fakes": ["desk_model"],
    "desk_state": ["desk_model", "desk_core"],              # the client traits live in desk_core or desk_model
    "castle_tokens": [],                                    # GPUI only
    "castle_kit": ["castle_tokens"],                        # GPUI and the tokens
    "castle_render": ["castle_kit", "castle_tokens", "desk_ui", "desk_state", "desk_model", "desk_fakes"],   # the headless picture tool
    "desk_ui": ["desk_state", "castle_kit", "castle_tokens", "desk_model"],
    "desk_platform": [],                                    # the OS; the only crate with cfg(target_os)
    "deskd": ["desk_core", "desk_proto", "desk_model"],
    "cdesk": ["desk_core", "desk_model"],
    "castle_xrun": [],                                      # the UI scenario runner: talks to the app over a socket, links none of it
    "desk_update": [],                                      # self-update: no crate of ours
    "colima_desk": ALL + ["desk_update"],                   # the app binary: everything, and the updater
    "colima_desk_demo": ["colima_desk", "castle_kit", "castle_tokens", "desk_fakes", "desk_ui"],   # the demo app, built apart
}
DEV_EXTRA = ["desk_fakes", "desk_model"]
GPUI_CRATES = {"castle_tokens", "castle_kit", "castle_render", "desk_ui", "colima_desk", "colima_desk_demo"}
GPUI_NAMES = re.compile(r"^gpui([-_].*)?$")
TARGET_OS = re.compile(r"\bcfg(?:_attr)?!?\s*\(.*\btarget_os\b")
PLATFORM = "desk_platform"


def metadata(root):
    out = subprocess.run(["cargo", "metadata", "--format-version", "1", "--no-deps", "--manifest-path", str(root / "Cargo.toml")],
                         capture_output=True, text=True)
    if out.returncode != 0:
        print(out.stderr.strip())
        print("check-crate-layers: FAILED: cargo metadata did not run")
        sys.exit(1)
    return json.loads(out.stdout)


def target_os_lines(directory):
    hits = []
    for path in sorted(directory.rglob("*")):
        if path.suffix not in (".rs", ".toml") or "target" in path.relative_to(directory).parts[:1]:
            continue
        for number, line in enumerate(path.read_text(errors="replace").splitlines(), 1):
            if TARGET_OS.search(line):
                hits.append((path, number))
    return hits


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--root", default=str(REPO))
    root = pathlib.Path(ap.parse_args().root).resolve()
    packages = metadata(root)["packages"]
    names = {p["name"] for p in packages}
    found = []
    for package in sorted(packages, key=lambda p: p["name"]):
        name = package["name"]
        directory = pathlib.Path(package["manifest_path"]).parent
        shown = directory.relative_to(root).as_posix() if directory.is_relative_to(root) else str(directory)
        if name not in ALLOWED:
            found.append(f"{shown}: crate {name} has no row in Scripts/check-crate-layers.py (add it to ALLOWED with the strategy's table)")
            continue
        for dep in package["dependencies"]:
            dep_name = dep["name"]
            if GPUI_NAMES.match(dep_name):
                if name not in GPUI_CRATES:
                    found.append(f"{shown}: {name} may not use GPUI ({dep_name}); only {', '.join(sorted(GPUI_CRATES))} may")
                continue
            if dep_name not in names:
                continue   # a third-party crate; licences and bans are cargo deny's job
            allowed = set(ALLOWED[name]) | (set(DEV_EXTRA) if dep["kind"] == "dev" else set())
            if dep_name not in allowed:
                kind = "dev-depends" if dep["kind"] == "dev" else "depends"
                found.append(f"{shown}: wrong crate arrow: {name} {kind} on {dep_name} (allowed: {', '.join(sorted(allowed)) or 'nothing of ours'})")
        if name != PLATFORM:
            for path, number in target_os_lines(directory):
                found.append(f"{path.relative_to(root).as_posix()}:{number}: cfg(target_os) outside {PLATFORM} (crate {name})")
    for line in found:
        print("check-crate-layers: " + line)
    if found:
        print(f"check-crate-layers: FAILED ({len(found)})")
        return 1
    print(f"check-crate-layers: ok, {len(packages)} crates")
    return 0


if __name__ == "__main__":
    sys.exit(main())
