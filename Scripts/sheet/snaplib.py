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
OCR_SOURCE = pathlib.Path(__file__).with_name("ocr.swift")
OCR_BINARY = REPO / "tmp" / "bin" / "ocr"
LOADING_LINE = re.compile(r"^\s*Loading\b[\w\s.,…’'-]*$", re.IGNORECASE)
NAME = re.compile(r"^(?P<scenario>.+)-(?P<appearance>light|dark)-(?P<w>\d+)x(?P<h>\d+)\.png$")


def compiled(binary, source):
    if not binary.exists() or binary.stat().st_mtime < source.stat().st_mtime:
        binary.parent.mkdir(parents=True, exist_ok=True)
        building = binary.with_name(f"{binary.name}.{time.time_ns()}.building")
        subprocess.run(["swiftc", "-O", "-o", str(building), str(source)], check=True, capture_output=True)
        building.replace(binary)
    return binary


def binary():
    return compiled(BINARY, SOURCE)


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


def read_text(files):
    """{path: [text lines]} read with Apple Vision (Scripts/sheet/ocr.swift; on device)."""
    files = [str(f) for f in files]
    result = {}
    tool = str(compiled(OCR_BINARY, OCR_SOURCE))
    for start in range(0, len(files), 100):
        done = subprocess.run([tool, *files[start:start + 100]], capture_output=True, text=True, timeout=500)
        for line in done.stdout.splitlines():
            if line.strip():
                entry = json.loads(line)
                result[entry["file"]] = entry.get("lines", [])
    return result


def is_loading_text(lines):
    """True when the picture's only readable text is loading lines (at least one; stray marks of one character are ignored)."""
    lines = [l.strip() for l in lines if len(l.strip()) > 1]
    return bool(lines) and all(LOADING_LINE.match(l) for l in lines)


def loading_text_only(entries):
    """The entries not named `*.loading` whose only visible text is a loading line ("Loading…", "Loading containers…")."""
    todo = [e for e in entries if e["surface"].rpartition(".")[2] != "loading"]
    text = read_text([e["path"] for e in todo])
    return [e for e in todo if is_loading_text(text.get(str(e["path"]), []))]
