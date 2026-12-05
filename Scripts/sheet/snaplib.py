"""Shared by build.py and the tests: the snapshot folder layout and the blank-picture check (Scripts/sheet/pngstat.swift)."""
import hashlib
import json
import pathlib
import re
import subprocess
import time

REPO = pathlib.Path(__file__).resolve().parents[2]
SOURCE = pathlib.Path(__file__).with_name("pngstat.swift")
BINARY = REPO / "tmp" / "bin" / "pngstat"
NAME = re.compile(r"^(?P<scenario>.+)-(?P<appearance>light|dark)-(?P<w>\d+)x(?P<h>\d+)\.png$")


def binary():
    if not BINARY.exists() or BINARY.stat().st_mtime < SOURCE.stat().st_mtime:
        BINARY.parent.mkdir(parents=True, exist_ok=True)
        building = BINARY.with_name(f"pngstat.{time.time_ns()}.building")
        subprocess.run(["swiftc", "-O", "-o", str(building), str(SOURCE)], check=True, capture_output=True)
        building.replace(BINARY)
    return BINARY


def stats(files):
    files = [str(f) for f in files]
    out = []
    for start in range(0, len(files), 200):
        done = subprocess.run([str(binary()), *files[start:start + 200]], capture_output=True, text=True, timeout=300)
        out += [json.loads(line) for line in done.stdout.splitlines() if line.strip()]
    return out


def scan(snaps):
    """[{surface, scenario, appearance, width, height, path}] for tmp/snaps/<surface>/<scenario>-<appearance>-<w>x<h>.png."""
    entries = []
    for path in sorted(pathlib.Path(snaps).glob("*/*.png")):
        match = NAME.match(path.name)
        if match:
            entries.append({"surface": path.parent.name, "scenario": match["scenario"], "appearance": match["appearance"],
                            "width": int(match["w"]), "height": int(match["h"]), "path": path})
    return entries


def blanks(entries):
    """The entries whose picture is blank or unreadable."""
    result = stats([e["path"] for e in entries])
    return [e for e, s in zip(entries, result) if s.get("blank")]


def loading_only(entries):
    """The entries whose picture is byte-identical to the `<page>.loading` surface of the same scenario, appearance and size
    (a surface that never left the loading state shows nothing of its page). Only pages that have a `.loading` surface are checked."""
    def digest(path):
        return hashlib.sha256(pathlib.Path(path).read_bytes()).hexdigest()
    loading = {}
    for e in entries:
        page, _, name = e["surface"].rpartition(".")
        if name == "loading" and page:
            loading[(page, e["scenario"], e["appearance"], e["width"], e["height"])] = digest(e["path"])
    result = []
    for e in entries:
        page, _, name = e["surface"].rpartition(".")
        key = (page, e["scenario"], e["appearance"], e["width"], e["height"])
        if name != "loading" and key in loading and digest(e["path"]) == loading[key]:
            result.append(e)
    return result
