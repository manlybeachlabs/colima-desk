#!/usr/bin/env python3
"""The review sheet: one HTML file with every surface and scenario in light and dark, each beside the OrbStack picture.

  Scripts/sheet/build.py [--snaps tmp/snaps] [--out tmp/sheet] [--refs <ops repo>/refs/orbstack] [--allow-blank]

Pictures are linked by relative path (the sheet is written to <out>/index.html; the PNGs stay where CastleUIRender wrote them).
A reference is matched by surface id: a file in --refs (or a folder named like the surface) whose name starts with the id, preferring the
one that says `light` or `dark` for the appearance shown. A surface with no reference says so. A blank snapshot fails the build (exit 1).
"""
import argparse
import html
import os
import pathlib
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import snaplib  # noqa: E402


def references(refs):
    """{surface id: [paths]}: every picture under refs, keyed by every id prefix it could match (resolved at lookup)."""
    if not refs:
        return []
    return sorted(p for p in pathlib.Path(refs).rglob("*") if p.suffix.lower() in (".png", ".jpg", ".jpeg"))


def reference_for(files, surface, appearance):
    def belongs(path):
        stem = path.stem
        return stem == surface or stem.startswith(surface + "-") or stem.startswith(surface + "_") or stem.startswith(surface + ".") or path.parent.name == surface
    mine = [p for p in files if belongs(p)]
    exact = [p for p in mine if appearance in p.stem.lower()]
    other = [p for p in mine if "light" not in p.stem.lower() and "dark" not in p.stem.lower()]
    return (exact or other or mine or [None])[0]


def build(snaps, out, refs=None, allow_blank=False):
    entries = snaplib.scan(snaps)
    if not entries:
        print(f"FAIL: no snapshots under {snaps} (swift run CastleUIRender --surface all --appearance both --out {snaps})")
        return 1
    blank = [] if allow_blank else snaplib.blanks(entries)
    for entry in blank:
        print(f"FAIL: blank snapshot {entry['path']}")
    stuck = [] if allow_blank else snaplib.loading_only(entries)
    for entry in stuck:
        print(f"FAIL: loading-only snapshot {entry['path']} (identical to the loading surface of its page)")
    texty = [] if allow_blank else snaplib.loading_text_only(entries)
    for entry in texty:
        print(f"FAIL: loading-text-only snapshot {entry['path']} (its only visible text is a loading line)")
    blank = blank + stuck + [e for e in texty if e not in stuck]
    out = pathlib.Path(out)
    out.mkdir(parents=True, exist_ok=True)
    files = references(refs)

    def rel(path):
        return html.escape(os.path.relpath(path, out))

    surfaces = {}
    for entry in entries:
        surfaces.setdefault(entry["surface"], {}).setdefault(entry["scenario"], {}).setdefault(entry["appearance"], []).append(entry)
    parts = ["<!doctype html><meta charset=utf-8><title>Colima Desk review sheet</title>",
             "<style>body{font:13px -apple-system,sans-serif;margin:24px;background:#f4f4f6}h2{margin-top:40px}h3{margin:18px 0 6px}"
             ".row{display:flex;gap:12px;align-items:flex-start;flex-wrap:wrap}figure{margin:0}figcaption{color:#555;margin-bottom:4px}"
             "img{max-width:520px;border:1px solid #ccc;background:#fff}.missing{padding:40px;border:1px dashed #aaa;color:#888}.bad{outline:3px solid #d33}</style>",
             f"<h1>Review sheet</h1><p>{len(surfaces)} surfaces, {len(entries)} pictures, "
             f"{'references from ' + html.escape(str(refs)) if refs else 'no references (--refs not given)'}.</p>"]
    blank_paths = {str(e["path"]) for e in blank}
    for surface in sorted(surfaces):
        parts.append(f"<h2 id='{html.escape(surface)}'>{html.escape(surface)}</h2>")
        for scenario in sorted(surfaces[surface]):
            parts.append(f"<h3>{html.escape(scenario)}</h3><div class=row>")
            for appearance in ("light", "dark"):
                for entry in surfaces[surface][scenario].get(appearance, []):
                    bad = " class=bad" if str(entry["path"]) in blank_paths else ""
                    parts.append(f"<figure><figcaption>ours · {appearance} · {entry['width']}x{entry['height']}</figcaption><img{bad} src='{rel(entry['path'])}' loading=lazy></figure>")
                    if refs:
                        ref = reference_for(files, surface, appearance)
                        parts.append(f"<figure><figcaption>OrbStack · {appearance}</figcaption>" +
                                     (f"<img src='{rel(ref)}' loading=lazy>" if ref else "<div class=missing>no reference for this surface id</div>") + "</figure>")
            parts.append("</div>")
    (out / "index.html").write_text("\n".join(parts))
    print(f"{'FAIL' if blank else 'OK'}: sheet {out / 'index.html'} ({len(surfaces)} surfaces, {len(entries)} pictures, {len(blank)} blank)")
    return 1 if blank else 0


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--snaps", default=str(snaplib.REPO / "tmp/snaps"))
    parser.add_argument("--out", default=str(snaplib.REPO / "tmp/sheet"))
    parser.add_argument("--refs", help="the ops repo's refs/orbstack folder")
    parser.add_argument("--allow-blank", action="store_true")
    args = parser.parse_args(argv)
    return build(args.snaps, args.out, args.refs, args.allow_blank)


if __name__ == "__main__":
    sys.exit(main())
