#!/usr/bin/env python3
"""Makes the picture pairs of mac5: the Swift app on the left, the Rust app (SF Symbols) on the right, light and dark.

  python3 findings/mac5/pairs.py          (from the repo root, after `swift build --product CastleUIRender` and
                                           `cargo build -p colima_desk --features pictures`)
Swift: CastleUIRender --surface <id> --scenario <world> (its own size, 2x). Rust: colima_desk --shoot (same size, 2x).
"""
import os, subprocess, sys
from PIL import Image, ImageDraw

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
OUT = os.path.join(ROOT, "findings", "mac5")
SWIFT = os.path.join(ROOT, ".build", "debug", "CastleUIRender")
RUST = os.path.join(os.environ.get("CARGO_TARGET_DIR", os.path.join(ROOT, "target")), "debug", "colima_desk")

# Where the Rust picture is cut (points: x, y, w, h) when it is not the same frame as Swift's (a sheet floats in the window).
RUST_CROP = {"sheet": (344, 96, 480, 760), "menubar-menu": (0, 0, 400, 380)}

# name, swift surface, world, size, rust page, rust state, crop (x, y, w, h in points; None: the whole picture), extra env
PAIRS = [
    ("sidebar", "shell.busy", "busy-20", (1040, 680), "containers", "list", (0, 0, 280, 680), {}),
    ("containers-toolbar-rows", "containers.list", "busy-20", (1040, 680), "containers", "list", (0, 0, 1040, 680), {}),
    ("detail-pane", "containers.selected", "busy-20", (1040, 680), "containers", "selected", (0, 0, 1040, 680), {}),
    ("sheet", "containers.new-filled", "busy-20", (480, 760), "containers", "new-filled", None, {}),
    ("machines", "machines.list", "busy-20", (872, 628), "machines", "list", None, {}),
    ("monitor", "monitor.selected", "busy-20", (1040, 680), "monitor", "selected", None, {}),
    ("images", "images.list-selected", "busy-20", (1040, 680), "images", "list-selected", None, {}),
    ("pods", "kubernetes.pod-selected", "k8s-on", (1040, 680), "pods", "pod-selected", None, {}),
    ("menubar-menu", "menubar.list", "busy-20", (400, 380), "containers", None, None, {"COLIMA_DESK_SHOOT_PANEL": "1"}),
]


def run(cmd, env=None):
    e = dict(os.environ)
    e.update(env or {})
    subprocess.run(cmd, check=True, env=e, stdout=subprocess.DEVNULL)


def main():
    only = [a for a in sys.argv[1:] if a != "toolbar-buttons"]
    if sys.argv[1:] and not only:
        return
    for name, surface, world, (w, h), page, state, crop, env in PAIRS:
        if only and name not in only:
            continue
        for look in ("light", "dark"):
            tmp = os.path.join("/tmp", "mac5-" + name + "-" + look)
            run([SWIFT, "--surface", surface, "--scenario", world, "--appearance", look, "--out", tmp])
            swift_png = os.path.join(tmp, surface, f"{world}-{look}-{w}x{h}.png")
            rust_png = os.path.join(tmp, "rust.png")
            cmd = [RUST, "--shoot", rust_png, "--page", page, "--world", world, "--appearance", look, "--size", f"{max(w, 900)}x{max(h, 600) + (100 if name == 'sheet' else 0)}", "--scale", "2"]
            if state:
                cmd += ["--state", state]
            run(cmd, env)
            a = Image.open(swift_png).convert("RGB")
            b = Image.open(rust_png).convert("RGB")
            if crop:
                x, y, cw, ch = (int(v * 2) for v in crop)
                a, b = a.crop((x, y, x + cw, y + ch)), b.crop((x, y, x + cw, y + ch))
            elif name in RUST_CROP:
                x, y, cw, ch = (int(v * 2) for v in RUST_CROP[name])
                b = b.crop((x, y, x + cw, y + ch))
            else:
                b = b.crop((0, 0, min(b.width, a.width), min(b.height, a.height)))
            H = max(a.height, b.height)
            sheet = Image.new("RGB", (a.width + b.width + 24, H + 48), (255, 255, 255) if look == "light" else (20, 20, 20))
            sheet.paste(a, (0, 48))
            sheet.paste(b, (a.width + 24, 48))
            d = ImageDraw.Draw(sheet)
            ink = (0, 0, 0) if look == "light" else (255, 255, 255)
            d.text((8, 14), f"Swift  {surface}", fill=ink)
            d.text((a.width + 32, 14), f"Rust  {page} {state or ''} (SF Symbols)", fill=ink)
            path = os.path.join(OUT, f"{name}-{look}.png")
            sheet.save(path)
            print(path)


main()


def buttons():
    """The page toolbar's glass buttons: Swift at rest | Rust at rest | Rust pressed (the mouse held on Refresh)."""
    for look in ("light", "dark"):
        tmp = os.path.join("/tmp", "mac5-buttons-" + look)
        run([SWIFT, "--surface", "containers.list", "--scenario", "busy-20", "--appearance", look, "--out", tmp])
        a = Image.open(os.path.join(tmp, "containers.list", f"busy-20-{look}-1040x680.png")).convert("RGB").crop((510, 0, 940, 130))
        shots = []
        for press in (None, "595,25"):
            out = os.path.join(tmp, "rust-%s.png" % (press or "rest"))
            run([RUST, "--shoot", out, "--page", "containers", "--state", "list", "--world", "busy-20", "--appearance", look, "--size", "1040x680", "--scale", "2"],
                {"COLIMA_DESK_SHOOT_PRESS": press} if press else {})
            shots.append(Image.open(out).convert("RGB").crop((1040, 0, 1470, 130)))
        sheet = Image.new("RGB", (430 * 3 + 48, 130 + 40), (255, 255, 255) if look == "light" else (20, 20, 20))
        d = ImageDraw.Draw(sheet)
        ink = (0, 0, 0) if look == "light" else (255, 255, 255)
        for i, (img, label) in enumerate(zip([a] + shots, ["Swift, at rest (ToolbarIconButtonStyle: 15 pt regular)", "Rust, at rest (SF Symbols)", "Rust, pressed on Refresh"])):
            sheet.paste(img, (i * 454, 40))
            d.text((i * 454 + 6, 14), label, fill=ink)
        path = os.path.join(OUT, f"toolbar-buttons-{look}.png")
        sheet.save(path)
        print(path)


if not sys.argv[1:] or "toolbar-buttons" in sys.argv[1:]:
    buttons()
