#!/usr/bin/env python3
"""Enforce the target layering of Colima Desk (copied from Castle's check-layering.py, cut down to this repo).

Every target in Package.swift may depend on (in Package.swift) and import (in its sources) only the targets and products its rule allows:

  Feature*          -> DeskKit, CastleDesign, DeskTerminal, DeskFiles, ComposableArchitecture
  DeskKit           -> ComposableArchitecture
  DeskFakes         -> DeskKit, ComposableArchitecture
  DeskEngine        -> DeskKit
  DeskBackend       -> DeskKit, DeskEngine, ComposableArchitecture
  DeskCLI           -> DeskKit, DeskBackend, ArgumentParser
  DeskTerminal      -> DeskKit, CastleDesign, SwiftTerm
  DeskFiles         -> DeskKit, CastleDesign, ComposableArchitecture
  CastleDesign      -> nothing
  DeskCLIMain       -> DeskCLI (and what DeskCLI may use)
  ColimaDesk        -> every app-side target (never a Fake* target), Sparkle (the updater, T10)
  CastleUIRender    -> Feature*, CastleDesign, DeskTerminal, DeskFiles, DeskFakes, DeskKit, ComposableArchitecture
  FakeDockerEngine, FakeColimaMain, FakeDockerdMain, FakeKubectlMain -> nothing app-side (FakeDockerdMain may use FakeDockerEngine)
  <Name>Tests       -> <Name> and what <Name> may use, plus DeskKit, DeskFakes and ComposableArchitecture

An unknown target (no rule) fails, so a new target comes with its rule here.

  Scripts/check-layering.py [--package-json FILE]
"""
import argparse
import json
import os
import pathlib
import re
import subprocess
import sys

root = pathlib.Path(__file__).resolve().parent.parent
TCA = "ComposableArchitecture"
SYSTEM = {"Foundation", "CryptoKit", "Security", "ServiceManagement", "Network", "SwiftUI", "AppKit", "Combine", "Observation", "Testing", "XCTest", "Darwin", "Dispatch", "OSLog", "os",
          "ServiceManagement", "UniformTypeIdentifiers", "Network", "Security", "CoreGraphics", "QuartzCore", "Charts", "System",
          "IOKit", "CoreServices", "Synchronization", "_Concurrency", "Glibc", "Cocoa", "ImageIO", "CoreText", "CoreImage", "AVFoundation"}
# Modules that come with an allowed product (TCA re-exports its own packages).
TCA_FAMILY = {TCA, "Dependencies", "DependenciesMacros", "CasePaths", "IdentifiedCollections", "Sharing", "CustomDump", "ConcurrencyExtras",
              "Clocks", "IssueReporting", "SwiftNavigation", "SwiftUINavigation", "Perception", "OrderedCollections", "ComposableArchitectureMacros"}
APP_SIDE = {"CastleDesign", "DeskKit", "DeskFakes", "DeskEngine", "DeskBackend", "DeskCLI", "DeskTerminal", "DeskFiles"}
FAKES = {"FakeDockerEngine", "FakeColimaMain", "FakeDockerdMain", "FakeKubectlMain"}


def rules(features):
    r = {
        "CastleDesign": set(),
        "DeskKit": {TCA},
        "DeskFakes": {"DeskKit", TCA},
        "DeskEngine": {"DeskKit"},
        "DeskBackend": {"DeskKit", "DeskEngine", TCA},
        "DeskCLI": {"DeskKit", "DeskBackend", "ArgumentParser"},
        "DeskTerminal": {"DeskKit", "CastleDesign", "SwiftTerm"},
        "DeskFiles": {"DeskKit", "CastleDesign", TCA},
        "DeskCLIMain": {"DeskCLI", "DeskKit", "DeskBackend", "ArgumentParser"},
        "ColimaDesk": APP_SIDE | set(features) | {TCA, "Sparkle"},
        "CastleUIRender": set(features) | {"CastleDesign", "DeskTerminal", "DeskFiles", "DeskFakes", "DeskKit", TCA},
        "FakeDockerEngine": set(),
        "FakeColimaMain": {"FakeDockerEngine"},
        "FakeDockerdMain": {"FakeDockerEngine"},
        "FakeKubectlMain": set(),
    }
    for f in features:
        r[f] = {"DeskKit", "CastleDesign", "DeskTerminal", "DeskFiles", TCA}
    return r


IMPORT = re.compile(r"^\s*(?:@testable\s+|@_exported\s+|@preconcurrency\s+|public\s+|internal\s+|private\s+)*import\s+(?:(?:struct|class|enum|protocol|func|var|let|typealias)\s+)?([A-Za-z_][\w]*)", re.M)


def load_package(path):
    if path:
        return json.loads(pathlib.Path(path).read_text())
    env = {**os.environ}
    env.setdefault("DEVELOPER_DIR", "/Applications/Xcode.app/Contents/Developer")
    r = subprocess.run(["swift", "package", "dump-package"], cwd=root, capture_output=True, text=True, env=env)
    if r.returncode != 0:
        print("check-layering: swift package dump-package failed:\n" + r.stderr, file=sys.stderr)
        sys.exit(2)
    return json.loads(r.stdout)


def edges(target):
    out = set()
    for dep in target.get("dependencies", []):
        for key in ("target", "byName", "product"):
            if key in dep:
                out.add(dep[key][0])
    return out


def imports(folder):
    found = {}
    for path in sorted(folder.rglob("*.swift")):
        for m in IMPORT.finditer(path.read_text(errors="replace")):
            found.setdefault(m.group(1), path.relative_to(root).as_posix())
    return found


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--package-json")
    a = ap.parse_args()
    pkg = load_package(a.package_json)
    targets = {t["name"]: t for t in pkg["targets"]}
    features = sorted(n for n in targets if n.startswith("Feature") and targets[n]["type"] != "test")
    allowed = rules(features)
    problems = []
    for name, t in sorted(targets.items()):
        is_test = t["type"] == "test"
        base = name[:-5] if is_test and name.endswith("Tests") else name
        if base not in allowed:
            problems.append(f"{name}: no layering rule (add one to Scripts/check-layering.py)")
            continue
        ok = set(allowed[base])
        if is_test:
            ok |= {base, "DeskKit", "DeskFakes", TCA}
        for dep in sorted(edges(t) - ok):
            problems.append(f"{name}: depends on {dep} in Package.swift; allowed: {', '.join(sorted(ok)) or 'nothing'}")
        if base in FAKES and not is_test:
            for dep in edges(t) & APP_SIDE:
                problems.append(f"{name}: a fake depends on app-side {dep}")
        folder = root / ("Tests" if is_test else "Sources") / name
        if folder.is_dir():
            ok_imports = ok | {name} | SYSTEM
            if ok & {TCA}:
                ok_imports |= TCA_FAMILY
            for module, where in sorted(imports(folder).items()):
                if module not in ok_imports:
                    problems.append(f"{where}: imports {module}; {name} may import: {', '.join(sorted(ok)) or 'nothing app-side'}")
    for line in problems:
        print("check-layering: " + line)
    if problems:
        print(f"check-layering: FAILED ({len(problems)})")
        return 1
    print(f"check-layering: ok, {len(targets)} targets")
    return 0


if __name__ == "__main__":
    sys.exit(main())
