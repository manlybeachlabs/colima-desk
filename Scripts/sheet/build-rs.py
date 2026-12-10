#!/usr/bin/env python3
"""Builds tmp/sheet-rs/index.html: each picture of the Rust app beside the Swift 0.2.3 picture of the same page, world and appearance.

  cargo run -p castle_render --features pictures -- --page all --world busy-20 --appearance both --size 1280x800 --scale 2 --out tmp/snaps
  python3 Scripts/sheet/build-rs.py [--snaps tmp/snaps] [--refs <ops repo>/refs/swift-0.2.3] [--out tmp/sheet-rs]

Rust pictures are <snaps>/<page>[.<state>]/<world>-<light|dark>-<w>x<h>.png (castle_render). The Swift side is refs/swift-0.2.3/index.json
(`rust_page`, `surface`, `scenario`, `appearance`, `size`, `file`). Where no Swift picture matches, the cell says "no reference yet".
"""
import argparse
import html
import json
import os
import pathlib
import re
import shutil
import sys

REPO = pathlib.Path(__file__).resolve().parent.parent.parent
DEFAULT_REFS = pathlib.Path(os.environ.get("COLIMA_DESK_OPS", os.path.expanduser("~/code/colima-desk-ops"))) / "refs" / "swift-0.2.3"
# The Rust page id as the Swift index names it (`rust_page`).
SWIFT_PAGE = {"pods": "kube.pods", "services": "kube.services"}
# The Swift surface a whole page is compared with, in order of preference.
PREFERRED = ("list", "default", "{page}", "pods", "services", "overview", "about")
NAME = re.compile(r"^(?P<world>.+)-(?P<look>light|dark)-(?P<size>\d+x\d+)\.png$")


def rust_pictures(snaps):
    """[(page, state or None, world, look, size, path)] sorted."""
    found = []
    for folder in sorted(p for p in snaps.iterdir() if p.is_dir()) if snaps.is_dir() else []:
        page, _, state = folder.name.partition(".")
        for png in sorted(folder.glob("*.png")):
            m = NAME.match(png.name)
            if m:
                found.append((page, state or None, m["world"], m["look"], m["size"], png))
    return found


def pick_swift(index, page, state, world, look, size):
    """The Swift entry beside a Rust picture, or None."""
    want = SWIFT_PAGE.get(page, page)
    pool = [e for e in index if e["scenario"] == world and e["appearance"] == look]
    if state:
        exact = [e for e in pool if e["surface"] in (f"{page}.{state}", f"{want}.{state}")]
        if exact:
            return sorted(exact, key=lambda e: e["size"] != size)[0]
        return None
    pool = [e for e in pool if e["rust_page"] == want]
    if not pool:
        return None
    same_size = [e for e in pool if e["size"] == size] or pool
    for name in PREFERRED:
        suffix = name.format(page=page)
        for e in sorted(same_size, key=lambda e: len(e["surface"])):
            if e["surface"].split(".", 1)[-1] == suffix:
                return e
    return sorted(same_size, key=lambda e: (len(e["surface"]), e["surface"]))[0]


def cell(title, src, note):
    if src is None:
        return f'<div class="cell"><div class="cap">{html.escape(title)}</div><div class="none">{html.escape(note)}</div></div>'
    return f'<div class="cell"><div class="cap">{html.escape(title)}</div><a href="{html.escape(src)}"><img loading="lazy" src="{html.escape(src)}"></a></div>'


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--snaps", default=str(REPO / "tmp" / "snaps"))
    ap.add_argument("--refs", default=str(DEFAULT_REFS))
    ap.add_argument("--out", default=str(REPO / "tmp" / "sheet-rs"))
    a = ap.parse_args()
    snaps, refs, out = pathlib.Path(a.snaps), pathlib.Path(a.refs), pathlib.Path(a.out)
    pictures = rust_pictures(snaps)
    if not pictures:
        print(f"build-rs: no Rust pictures in {snaps}; run castle_render first", file=sys.stderr)
        return 1
    index, why = [], "no reference yet"
    index_file = refs / "index.json"
    if index_file.is_file():
        index = json.loads(index_file.read_text())
    else:
        print(f"build-rs: no Swift index at {index_file}; the Swift side stays empty", file=sys.stderr)
    shutil.rmtree(out, ignore_errors=True)
    (out / "rust").mkdir(parents=True)
    (out / "swift").mkdir()
    body, matched = [], 0
    current = None
    for page, state, world, look, size, png in pictures:
        key = f"{page}.{state}" if state else page
        if key != current:
            current = key
            body.append(f'<h2 id="{html.escape(key)}">{html.escape(key)}</h2>')
        rust_rel = f"rust/{key}-{world}-{look}-{size}.png"
        shutil.copyfile(png, out / rust_rel)
        e = pick_swift(index, page, state, world, look, size)
        swift_rel = None
        if e and (refs / e["file"]).is_file():
            swift_rel = f"swift/{e['surface']}-{world}-{look}-{e['size']}.png"
            shutil.copyfile(refs / e["file"], out / swift_rel)
            matched += 1
        body.append(
            '<div class="row">'
            + cell(f"Rust: {key}, {world}, {look}, {size}", rust_rel, "")
            + cell(f"Swift 0.2.3: {e['surface']}, {e['size']}" if swift_rel else "Swift 0.2.3", swift_rel, why)
            + "</div>"
        )
    page_html = f"""<!doctype html><meta charset="utf-8"><title>Colima Desk: Rust beside Swift</title>
<style>body{{font:14px -apple-system,sans-serif;margin:24px;background:#f4f4f6;color:#1d1d1f}}
.row{{display:flex;gap:16px;margin:0 0 24px}}.cell{{flex:1;min-width:0}}.cap{{font-weight:600;margin:0 0 6px}}
img{{width:100%;border:1px solid #d0d0d4;border-radius:6px}}.none{{padding:48px;border:1px dashed #b0b0b6;border-radius:6px;color:#6e6e73;text-align:center}}
h2{{margin:32px 0 12px}}</style>
<h1>Colima Desk: the Rust app beside the Swift app 0.2.3</h1>
<p>{len(pictures)} Rust pictures, {matched} with a Swift picture beside them.</p>
{''.join(body)}"""
    (out / "index.html").write_text(page_html)
    print(f"build-rs: {out / 'index.html'}: {len(pictures)} Rust pictures, {matched} with a Swift picture")
    return 0


if __name__ == "__main__":
    sys.exit(main())
