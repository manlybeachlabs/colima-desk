#!/usr/bin/env python3
"""Colima Desk shows only Colima's state (owner's rule, T7/T8): no string the app can show names another Docker app.

Scans the Swift string literals of the app's sources (comments skipped) for OrbStack, Docker Desktop, Kiri, ArcBox and Rancher Desktop.
Allowed (the owner's exceptions): File > Migrate from Docker Desktop and its page (FeatureMigrate, the migration engine), the sentences
explaining how Colima differs (About Colima's words, first run's DeskTools.lead), the About page's independence line, and the fakes.

  Scripts/check-other-apps.py [--root DIR]
Exit 0 clean, 1 findings.
"""
import argparse
import pathlib
import re
import sys

NAMES = re.compile(r"OrbStack|Docker Desktop|Kiri|ArcBox|Rancher Desktop")
LITERAL = re.compile(r'"(?:[^"\\]|\\.)*"')
SKIP_DIRS = ("Sources/FakeColimaMain/", "Sources/FakeDockerdMain/", "Sources/FakeKubectlMain/", "Sources/FakeDockerEngine/", "Sources/DeskFakes/",
             "Sources/FeatureMigrate/", "Sources/DeskEngine/Docker/Migration/")
# file: a word that marks the allowed line
ALLOWED = {
    "Sources/DeskKit/Domain/DeskTools.swift": "public static let lead",
    "Sources/FeatureAbout/AboutWords.swift": "",                 # About Colima's sentence and the independence line (owner's exception)
    "Sources/ColimaDesk/RootMenus.swift": "Migrate from Docker Desktop",
    "Sources/FeatureContainers/ContainersView.swift": "Migrate from Docker Desktop",
    "Sources/DeskKit/Domain/Migration.swift": "",
}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--root", default=str(pathlib.Path(__file__).resolve().parent.parent))
    root = pathlib.Path(ap.parse_args().root)
    findings = []
    for path in sorted((root / "Sources").rglob("*.swift")):
        rel = path.relative_to(root).as_posix()
        if rel.startswith(SKIP_DIRS):
            continue
        for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
            code = line.split("//", 1)[0] if not line.lstrip().startswith("//") else ""
            for literal in LITERAL.findall(code):
                if not NAMES.search(literal):
                    continue
                allowed = ALLOWED.get(rel)
                if allowed is not None and (allowed == "" or allowed in line):
                    continue
                findings.append(f"{rel}:{number}: {literal[:100]}")
    for finding in findings:
        print(f"check-other-apps: another app named in shown text: {finding}")
    if findings:
        return 1
    print("check-other-apps: ok, no shown text names another Docker app outside Migrate and the owner's two sentences")
    return 0


if __name__ == "__main__":
    sys.exit(main())
