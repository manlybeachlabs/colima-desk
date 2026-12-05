#!/usr/bin/env python3
"""The one safe way to delete scratch paths in this repository (copied from Castle's clean.py, cut down to this repo).

It refuses everything outside this checkout's scratch places, so a session never needs `rm -rf`:

  python3 Scripts/clean.py rm PATH...     delete files or folders under an allowed place; a path that is not there is fine
  python3 Scripts/clean.py fresh PATH     delete PATH and make it again, empty
  python3 Scripts/clean.py build          delete .build (the next build starts clean)
  python3 Scripts/clean.py check PATH...  say whether PATH may be deleted and why (exit 0: yes; 1: no)
  add --dry-run to rm/fresh/build to only print what would go

ALLOWED: inside this checkout only: .build/, build/, tmp/, any __pycache__. Never anything git tracks, never .git, never outside the checkout.
A symbolic link is judged by where the link is, and removing it removes the link, never what it points to.
"""
import argparse
import os
import pathlib
import shutil
import subprocess
import sys

root = pathlib.Path(__file__).resolve().parent.parent
SCRATCH = (".build", "build", "tmp")


def verdict(path):
    p = pathlib.Path(os.path.abspath(path))
    parent = p.parent.resolve()
    full = parent / p.name
    try:
        rel = full.relative_to(root)
    except ValueError:
        return False, "outside this checkout"
    parts = rel.parts
    if not parts:
        return False, "the checkout itself"
    if ".git" in parts:
        return False, "inside .git"
    if not (parts[0] in SCRATCH or "__pycache__" in parts):
        return False, f"not a scratch place ({', '.join(SCRATCH)}, __pycache__)"
    tracked = subprocess.run(["git", "ls-files", "--", str(rel)], cwd=root, capture_output=True, text=True).stdout.strip()
    if tracked:
        return False, "holds files git tracks"
    return True, f"scratch ({parts[0]})"


def remove(path, dry):
    p = pathlib.Path(os.path.abspath(path))
    if not (p.exists() or p.is_symlink()):
        return
    print(("would remove " if dry else "remove ") + str(p))
    if dry:
        return
    if p.is_symlink() or p.is_file():
        p.unlink()
    else:
        shutil.rmtree(p)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("command", choices=["rm", "fresh", "build", "check"])
    ap.add_argument("paths", nargs="*")
    ap.add_argument("--dry-run", action="store_true")
    a = ap.parse_args()
    paths = [str(root / ".build")] if a.command == "build" else a.paths
    status = 0
    for path in paths:
        ok, why = verdict(path)
        if a.command == "check":
            print(f"{path}: {'yes' if ok else 'no'}: {why}")
            status |= 0 if ok else 1
            continue
        if not ok:
            print(f"clean: refused {path}: {why}", file=sys.stderr)
            status = 1
            continue
        remove(path, a.dry_run)
        if a.command == "fresh" and not a.dry_run:
            pathlib.Path(path).mkdir(parents=True, exist_ok=True)
    return status


if __name__ == "__main__":
    sys.exit(main())
