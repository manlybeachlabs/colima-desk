#!/usr/bin/env python3
"""Generates THIRD-PARTY-NOTICES.md: the code adapted from other projects, the bundled fonts and icons, and every Rust crate the app
ships with its licence texts. The Mac .app and the Linux packages carry this file.

  python3 Scripts/notices.py           # write THIRD-PARTY-NOTICES.md
  python3 Scripts/notices.py --check   # exit 1 when the file is not what the script would write (Scripts/gate.sh runs it)
  python3 Scripts/notices.py --audit   # list files that name a source but carry no MIT line (a warning list, exit 0)

The crates are the ones `colima_desk` links (normal dependencies, not dev or build ones) on Linux and macOS, x86_64 and arm64, read
from `cargo metadata --locked` (the same for every host). Each crate's own licence and notice files are copied from its source folder
(the cargo registry, or third_party/ for the vendored GPUI); identical texts are printed once with the crates that carry them, and
the many copies of the Apache-2.0 terms are printed once. A crate that ships no licence file gets the standard text of its licence
from packaging/licenses/ with its authors as the holder. `cargo deny check licenses` (deny.toml) keeps the set of licences permissive.
"""
import hashlib
import json
import pathlib
import re
import subprocess
import sys

root = pathlib.Path(__file__).resolve().parent.parent
OUT = root / "THIRD-PARTY-NOTICES.md"

# The platforms the app ships on: the crate list is the union of their dependency graphs.
TARGETS = ["x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu", "aarch64-apple-darwin", "x86_64-apple-darwin"]
APP = "colima_desk"
LICENCE_FILE = re.compile(r"^(LICEN[CS]E|COPYING|NOTICE|COPYRIGHT|UNLICENSE)", re.I)
APACHE_TERMS = re.compile(r"Apache License\s+Version 2\.0, January 2004", re.I)
FALLBACK = root / "packaging" / "licenses"
FONTS = [
    ("Inter", "SIL Open Font License 1.1", "crates/castle_kit/assets/fonts/OFL-Inter.txt"),
    ("JetBrains Mono", "SIL Open Font License 1.1", "crates/castle_kit/assets/fonts/OFL-JetBrainsMono.txt"),
]
ICONS = [("Lucide icons", "ISC (some icons MIT, from Feather)", "crates/castle_kit/assets/icons/LICENSE-LUCIDE.txt")]


def shipped_crates():
    """{(name, version): package} for every crate outside this repository that the app links on a target it ships for."""
    found = {}
    for target in TARGETS:
        out = subprocess.run(["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", target],
                             cwd=root, capture_output=True, text=True)
        if out.returncode != 0:
            sys.exit(f"notices: cargo metadata failed for {target}:\n{out.stderr}")
        meta = json.loads(out.stdout)
        packages = {p["id"]: p for p in meta["packages"]}
        nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
        start = next(p["id"] for p in meta["packages"] if p["name"] == APP and p["source"] is None)
        seen, stack = set(), [start]
        while stack:
            node = stack.pop()
            if node in seen:
                continue
            seen.add(node)
            stack += [d["pkg"] for d in nodes[node]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
        for node in seen:
            p = packages[node]
            folder = pathlib.Path(p["manifest_path"]).parent
            ours = p["source"] is None and not folder.resolve().is_relative_to(root / "third_party")
            if not ours:
                found[(p["name"], p["version"])] = p
    return found


def holder(package):
    authors = [re.sub(r"\s*<[^>]*>", "", a).strip() for a in package.get("authors") or []]
    authors = [a for a in authors if a]
    return ", ".join(authors) if authors else f"the {package['name']} authors"


def licence_texts(package):
    """[(file name, text)] of a crate: its own licence files, or the standard texts of its licence with its authors."""
    folder = pathlib.Path(package["manifest_path"]).parent
    own = []
    for f in sorted(folder.iterdir(), key=lambda f: f.name):
        if f.is_file() and LICENCE_FILE.match(f.name):
            text = f.read_text(errors="replace").replace("\r\n", "\n").strip("\n")
            # A crate that offers GPL as one choice (self_cell: Apache-2.0 OR GPL-2.0-only) is used under the other one.
            if re.match(r"\s*GNU (LESSER |AFFERO )?GENERAL PUBLIC LICENSE", text):
                continue
            own.append((f.name, text))
    if own:
        return own
    expression = package.get("license") or ""
    ids = [i for i in ("MIT", "Apache-2.0", "Zlib") if re.search(rf"(?<![\w-]){re.escape(i)}(?![\w-])", expression)]
    if not ids:
        sys.exit(f"notices: {package['name']} {package['version']} ships no licence file and its licence {expression!r} has no standard text here")
    return [(f"{i}.txt (standard text)", (FALLBACK / f"{i}.txt").read_text().replace("{holder}", holder(package)).strip("\n")) for i in ids]


def fence(text):
    return ["````text", text, "````"]


def crate_sections():
    crates = shipped_crates()
    rows = ["| crate | version | licence |", "|---|---|---|"]
    groups = {}   # normalised text -> (text, [crate@version])
    apache = []
    for (name, version), package in sorted(crates.items()):
        rows.append(f"| {name} | {version} | {package.get('license') or package.get('license_file') or '(see its files)'} |")
        for _, text in licence_texts(package):
            label = f"{name} {version}"
            if APACHE_TERMS.search(text) and len(text) > 8000 and not re.search(r"^\s*NOTICE", text):
                apache.append(label)
                continue
            key = hashlib.sha1(re.sub(r"\s+", " ", text).strip().encode()).hexdigest()
            groups.setdefault(key, (text, []))[1].append(label)
    lines = ["", "## Rust crates", "",
             f"Colima Desk links the {len(crates)} crates below (Linux and macOS builds; the crates of this repository are MIT and not listed). "
             "Each keeps its own licence; where a crate offers a choice (MIT OR Apache-2.0), Colima Desk uses it under the first permissive one "
             "and both texts are printed. Their licence texts follow the table.", ""]
    lines += rows
    lines += ["", "## Crate licence texts", "", "### Apache License 2.0", "",
              "The crates below carry the Apache License, Version 2.0 (their copies differ only in the appendix's example line):", "",
              ", ".join(sorted(set(apache))), ""]
    lines += fence((FALLBACK / "Apache-2.0.txt").read_text().strip("\n"))
    for text, labels in sorted(groups.values(), key=lambda g: (sorted(g[1])[0], g[0])):
        lines += ["", f"### {', '.join(sorted(set(labels)))}", ""] + fence(text)
    return lines


def asset_sections():
    lines = ["", "## Fonts and icons", "", "| what | licence | text |", "|---|---|---|"]
    for name, lic, path in FONTS + ICONS:
        lines.append(f"| {name} | {lic} | below |")
    for name, _, path in FONTS + ICONS:
        lines += ["", f"### {name}", ""] + fence((root / path).read_text().replace("\r\n", "\n").strip("\n"))
    return lines


# Code copied or adapted from other projects (not crate dependencies).
COPIED = [
    ("colima-desktop", "https://github.com/mx0r/colima-desktop", "MIT", "the colima-desktop authors",
     "Colima CLI client and parser, VM usage probe, process runner, unix-socket HTTP, Docker client and payload models, exec session, log decoding and colour parsing, containers list rules and helpers, machine lifecycle rules, login item, settings store, status icon renderer (all adapted)."),
]

# Ideas only: nothing was copied, so no licence text is carried. Listed so the debt is visible.
IDEAS = [
    ("ColimaUI", "polling tiers and the shape of the machine list (idea only, no code copied)"),
    ("colimabar", "a small menu bar launcher for Colima (idea only, no code copied)"),
]

# A source file that names one of these is copied or adapted; it must say MIT (and the holder) in its comment.
SOURCE_MARKS = re.compile(r"colima-desktop|colima-ui|colimaui|colimabar", re.I)
FROM_CASTLE = re.compile(r"\b(copied|adapted)\b.{0,40}\bCastle\b|\bCastle\b.{0,60}\b(copied|adapted)\b", re.I)


def scan_sources():
    """(path, source name, has MIT line) for every tracked Rust file under crates/ and apps/ that names a source it came from."""
    names = subprocess.run(["git", "ls-files", "-z", "crates", "apps"], cwd=root, capture_output=True, text=True).stdout.split("\0")
    found = []
    for name in sorted(n for n in names if n.endswith(".rs")):
        text = (root / name).read_text(errors="replace")
        marks = [l for l in text.splitlines() if re.match(r"\s*(//|///|\*)", l) and SOURCE_MARKS.search(l) and re.search(r"copied|adapted|from|after|idea", l, re.I)]
        if marks:
            found.append((name, "colima-desktop", bool(re.search(r"\bMIT\b|THIRD-PARTY-NOTICES", "\n".join(marks)))))
        elif any(FROM_CASTLE.search(l) for l in text.splitlines() if l.lstrip().startswith("//")):
            found.append((name, "Castle", True))
    return found


def render():
    lines = [
        "# Third-party notices",
        "",
        "Colima Desk is MIT licensed (see [LICENSE](LICENSE)). It uses or adapts the software below; each keeps its own licence.",
        "This file is generated by `Scripts/notices.py`; do not edit it by hand.",
        "",
        "Contents: code adapted from other projects, Castle, fonts and icons, the Rust crates, the crates' licence texts.",
    ]
    lines += ["", "## Code adapted from other projects", "", "| project | licence | copyright | what | source |", "|---|---|---|---|---|"]
    for name, url, lic, holder, what in COPIED:
        lines.append(f"| {name} | {lic} | {holder} | {what} | {url} |")
    lines += ["", "## Ideas and references (no code copied)", "", "| project | what |", "|---|---|"]
    for name, what in IDEAS:
        lines.append(f"| {name} | {what} |")
    lines += [
        "",
        "## Castle",
        "",
        "Colima Desk is built on the Castle GUI framework (castle_kit and castle_tokens: components, forms, windows and navigation). Castle is by the same owner; "
        "a few views here were copied in shape from Castle and keep Castle's names. They are covered by this repository's MIT licence.",
    ]
    files = scan_sources()
    lines += ["", "## Files copied or adapted", "", "Each file below names its origin in a comment. Files from colima-desktop are MIT, Copyright (c) 2026 Miro Hudak.", ""]
    for source in ("colima-desktop", "Castle"):
        lines += [f"**{source}**", ""] + [f"- `{name}`" for name, src, _ in files if src == source] + [""]
    lines += [
        "## Licence of the adapted code",
        "",
        "**MIT**: Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files "
        "(the \"Software\"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, "
        "distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the "
        "following conditions: The above copyright notice and this permission notice shall be included in all copies or substantial portions of the "
        "Software. THE SOFTWARE IS PROVIDED \"AS IS\", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF "
        "MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY "
        "CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE "
        "SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.",
    ]
    lines += asset_sections()
    lines += crate_sections()
    return "\n".join(lines) + "\n"


def audit():
    gaps = [name for name, src, has_mit in scan_sources() if not has_mit]
    for name in gaps:
        print(f"notices: {name} names its source but has no MIT line in its comment")
    print(f"notices: audit done, {len(gaps)} gap(s)")
    return 0


def main():
    if "--audit" in sys.argv[1:]:
        return audit()
    text = render()
    if "--check" in sys.argv[1:]:
        current = OUT.read_text() if OUT.is_file() else ""
        if current != text:
            print("notices: THIRD-PARTY-NOTICES.md is out of date: run python3 Scripts/notices.py")
            return 1
        print("notices: ok")
        return 0
    OUT.write_text(text)
    print(f"notices: wrote {OUT.name}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
