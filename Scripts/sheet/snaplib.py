"""Shared by build.py and the tests: the snapshot folder layout and the blank-picture check (Scripts/sheet/pngstat.swift)."""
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
