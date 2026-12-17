#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""One-off (and repeatable) export of the vendored GPUI patch series from git history (RUI-FIX4-RULES, GPUI-M2).

Each change below is one patch per crate it touches, written to third_party/patches/<crate>/NN-<name>.patch with paths relative to the
crate. The series applies in order on the pristine package (see tools/gpui/patches.sh). When a new change lands in third_party, add a row
to CHANGES with its commits and run this again, or write the patch by hand with `git diff --relative=third_party/<crate>`.
"""
import os, subprocess, sys, shutil, glob

ROOT = subprocess.check_output(["git", "rev-parse", "--show-toplevel"], text=True).strip()
os.chdir(ROOT)
CRATES = ["gpui-pre", "gpui-pre-wgpu", "gpui-pre-windows", "gpui-pre-apple", "gpui-pre-linux"]
# (number, name, [commits oldest first])  Windows patches 01..03 are cut from the registry copy by hand (see below).
CHANGES = [
    ("04", "windows-dpi-relayout-and-clipboard-followups", ["961e1ce"]),
    ("05", "windows-snap-layouts-nc-mouse-move", ["a4eb169"]),
    ("06", "glass-primitive", ["c3b3a64", "6cd3559", "0f1f88b", "543a3de", "3c310b2"]),
    ("07", "glass-textures-in-steps-and-blur-plan", ["05223a8"]),
    ("08", "typed-mouse-listeners-pr69", ["b7679ab"]),
    ("09", "continuous-corners", ["eee5953"]),
    ("10", "stale-hover-and-cached-window-controls", ["94d0b96"]),
    ("11", "one-font-run-across-colour-changes", ["6dc63c5"]),
    ("12", "with-pixel-snapping", ["2f0e6bf"]),
    ("13", "hide-cursor-while-typing", ["5b89934"]),
    ("14", "instance-buffer-shrink-and-repaint-tint", ["7c87c21", "f25b590", "ee53b1e"]),
    ("15", "paint-time-transform", ["acabed6"]),
    ("16", "draw-scale-of-the-window-being-drawn", ["5a1a94b"]),
]
EXTRA = os.path.join(ROOT, "tools/gpui/changes-after-split.txt")  # lines: NN name commit[,commit...]
if os.path.exists(EXTRA):
    for line in open(EXTRA):
        line = line.split("#")[0].strip()
        if line:
            n, name, commits = line.split()
            CHANGES.append((n, name, commits.split(",")))

def git(*a):
    return subprocess.check_output(["git", *a], text=True)

def full(c):
    return git("rev-parse", c).strip()

out_root = os.path.join(ROOT, "third_party/patches")
shutil.rmtree(out_root, ignore_errors=True)
for crate in CRATES:
    os.makedirs(os.path.join(out_root, crate))

def commit_patch(commit, crate):
    base = f"third_party/{crate}"
    return git("diff-tree", "-p", "--binary", "--no-renames", "--relative=" + base, "--root", commit, "--", base, f":(exclude){base}/src/window.rs.orig")

# Patches cut from the registry copy: 00 (gpui-pre packaging) and windows 01..03 (the three Zed PRs, one file each, as vendored in 2abd4de).
import glob, tempfile
reg = glob.glob(os.path.expanduser("~/.cargo/registry/src/*/gpui-pre-0.3.14"))[0].rsplit("/", 1)[0]

def file_diff(a_path, b_path, rel):
    r = subprocess.run(["diff", "-u", "--label", "a/" + rel, "--label", "b/" + rel, a_path, b_path], capture_output=True, text=True)
    return f"diff --git a/{rel} b/{rel}\n" + r.stdout

def blob(commit, path):
    t = tempfile.NamedTemporaryFile(delete=False)
    t.write(subprocess.check_output(["git", "show", f"{commit}:{path}"]))
    t.close()
    return t.name

open(os.path.join(out_root, "gpui-pre", "00-vendor-setup.patch"), "w").write(
    file_diff(f"{reg}/gpui-pre-0.3.14/Cargo.toml", blob("0634d01", "third_party/gpui-pre/Cargo.toml"), "Cargo.toml"))
for num, name, rel in [("01", "windows-clipboard-retry-pr67309", "src/clipboard.rs"), ("02", "windows-no-font-refresh-at-start-pr66001", "src/direct_write.rs"), ("03", "windows-window-on-target-monitor-pr65002", "src/window.rs")]:
    open(os.path.join(out_root, "gpui-pre-windows", f"{num}-{name}.patch"), "w").write(
        file_diff(f"{reg}/gpui-pre-windows-0.3.14/{rel}", blob("2abd4de", "third_party/gpui-pre-windows/" + rel), rel))

for num, name, commits in CHANGES:
    for crate in CRATES:
        text = "".join(commit_patch(full(c), crate) for c in commits)
        # `git diff-tree` prints the commit id first with --root; strip lines before the first diff
        lines = text.splitlines(keepends=True)
        keep, started = [], False
        for l in lines:
            if l.startswith("diff --git"):
                started = True
            if started:
                keep.append(l)
        if keep:
            p = os.path.join(out_root, crate, f"{num}-{name}.patch")
            open(p, "w").write("".join(keep))
            print(p, len(keep))
