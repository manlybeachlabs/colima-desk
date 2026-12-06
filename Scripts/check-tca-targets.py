#!/usr/bin/env python3
"""The TCA targets check (copied from Castle's check-tca-targets.py, cut down; docs/tca-conventions.md).

* Package.swift declares The Composable Architecture with `from:` on its 1.x line, and Package.resolved (when present) is 1.x at or above MIN_TCA.
* Only the targets of ALLOWED (and test targets) link TCA in Package.swift or import it in their sources.
* No shipping executable (ColimaDesk, DeskCLIMain) depends on a Fake* target.

  Scripts/check-tca-targets.py
"""
import json
import pathlib
import re
import sys

root = pathlib.Path(__file__).resolve().parent.parent
MIN_TCA = (1, 26, 0)
ALLOWED_PREFIX = ("Feature",)
ALLOWED = {"DeskKit", "DeskFakes", "DeskBackend", "DeskFiles", "ColimaDesk", "CastleUIRender"}
SHIPPING = {"ColimaDesk", "DeskCLIMain"}
TCA_IMPORT = re.compile(r"^\s*(?:@\w+\s+)*import\s+ComposableArchitecture\b", re.M)


def main():
    problems = []
    package = (root / "Package.swift").read_text()
    m = re.search(r'swift-composable-architecture"\s*,\s*(\w+)\s*:\s*"([^"]+)"', package)
    if not m or m.group(1) != "from" or not m.group(2).startswith("1."):
        problems.append('Package.swift: TCA must be declared with from: "1.x"')
    resolved = root / "Package.resolved"
    if resolved.is_file():
        pins = {p["identity"]: p["state"].get("version") for p in json.loads(resolved.read_text())["pins"]}
        v = pins.get("swift-composable-architecture")
        if not v:
            problems.append("Package.resolved: no swift-composable-architecture pin")
        else:
            parts = tuple(int(x) for x in v.split(".")[:3])
            if parts[0] != 1 or parts < MIN_TCA:
                problems.append(f"Package.resolved: TCA {v} is not 1.x at or above {'.'.join(map(str, MIN_TCA))}")
    # Target declarations: `.target(name: "X", dependencies: [..., tca])` or the feature map (allowed by prefix).
    for decl in re.finditer(r'\.(?:target|executableTarget)\(name:\s*"([^"]+)"([^\n]*)', package):
        name, rest = decl.group(1), decl.group(2)
        if re.search(r"\btca\b|ComposableArchitecture", rest) and name not in ALLOWED and not name.startswith(ALLOWED_PREFIX):
            problems.append(f"Package.swift: {name} links TCA; only {', '.join(sorted(ALLOWED))} and Feature* may")
        if name in SHIPPING and re.search(r'"Fake\w*"', rest):
            problems.append(f"Package.swift: shipping executable {name} depends on a fake target")
    for folder in sorted((root / "Sources").iterdir()):
        if not folder.is_dir() or folder.name in ALLOWED or folder.name.startswith(ALLOWED_PREFIX):
            continue
        for path in sorted(folder.rglob("*.swift")):
            if TCA_IMPORT.search(path.read_text(errors="replace")):
                problems.append(f"{path.relative_to(root)}: imports ComposableArchitecture; {folder.name} may not")
    for line in problems:
        print("check-tca-targets: " + line)
    if problems:
        print(f"check-tca-targets: FAILED ({len(problems)})")
        return 1
    print("check-tca-targets: ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())
