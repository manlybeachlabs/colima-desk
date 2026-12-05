#!/usr/bin/env python3
"""The case-id lint on test names (copied from Castle's check-case-test-names.py, cut down).

When docs/test-cases-*.md files exist, every test under Tests/ must start its name with a case id that one of them has:
a Swift `func ...` in a test file (`@Test` on the line above or on the same line), or an `@Test("...")` string. The id reads `CASE-CTR-01`,
`CASE_CTR_01_...` or `testCASE_CTR_01_...`; a brief's id `<spec>-S<nn>` (e.g. `images-engine-S01`) reads `<spec_with_underscores>_S<nn>_...`
or `S<nn>_...` (then any case file's `-S<nn>` id).
A test file opts out while its task has no case file yet only by not existing in a folder named in a case file's `Folders:` line
(each docs/test-cases-<area>.md may carry a line `Folders: FeatureContainersTests, DeskEngineTests` naming the test folders it covers).
With no case files, or a folder no case file names, the folder is not linted; the backend folders and the merged Feature folders (ALWAYS) are linted always.

  Scripts/check-case-test-names.py [--root DIR]
Exit 0 clean, 1 findings.
"""
import argparse
import pathlib
import re
import sys

REPO = pathlib.Path(__file__).resolve().parent.parent
NAME = re.compile(r"""(?:@Test(?:\s*\((?:\s*"([^"]*)")?[^\n]*)?\s+(?:@\w+\s+)*(?:func\s+([A-Za-z_]\w*))|\bfunc\s+(test[A-Za-z_]\w*)\s*\()""")
ID_IN_NAME = re.compile(r"^(?:test)?CASE[_\- ]([A-Za-z0-9]+)[_\- ](\d+[A-Za-z]?)(?![A-Za-z0-9])")
CASE_ID = re.compile(r"\bCASE-[A-Z0-9]+-\d+[A-Za-z]?\b")
SPEC_ID = re.compile(r"\b([a-z][a-z0-9]*(?:-[a-z0-9]+)*)-(S\d+)\b")
SPEC_IN_NAME = re.compile(r"^(?:test)?(?:([a-z][a-z0-9]*(?:_[a-z0-9]+)*)_)?(S\d+)(?:_|$)")
ALWAYS = ["DeskEngineTests", "DeskBackendTests", "DeskCLITests"]
# The Feature test folders of the merged pages (Images and Kubernetes join when their page jobs land).
FEATURES = ["FeatureShellTests", "FeatureContainersTests", "FeatureMachinesTests", "FeatureVolumesTests", "FeatureNetworksTests",
          "FeatureMonitorTests", "FeatureCommandsTests", "FeatureSettingsTests", "FeatureFirstRunTests", "FeatureMenuBarTests"]
FOLDERS = re.compile(r"^Folders:\s*(.+)$", re.M)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--root", default=str(REPO))
    a = ap.parse_args()
    root = pathlib.Path(a.root).resolve()
    files = sorted((root / "docs").glob("test-cases-*.md"))
    if not files:
        print("check-case-test-names: ok, no docs/test-cases-*.md yet (nothing to lint)")
        return 0
    texts = [f.read_text(errors="replace") for f in files]
    # A backend folder waits for its case files (on the GUI track it still holds the phase 0 placeholder tests).
    ids, folders, spec_ids = set(), {x for x in ALWAYS if any(x in t for t in texts)} | set(FEATURES), set()
    for f, text in zip(files, texts):
        ids |= set(CASE_ID.findall(text))
        spec_ids |= {(spec, number) for spec, number in SPEC_ID.findall(text)}
        for m in FOLDERS.finditer(text):
            folders |= {x.strip() for x in m.group(1).split(",") if x.strip()}
    found, count = [], 0
    for folder in sorted(folders):
        base = root / "Tests" / folder
        if not base.is_dir():
            continue
        for path in sorted(base.rglob("*.swift")):
            rel = path.relative_to(root).as_posix()
            text = path.read_text(errors="replace")
            for m in NAME.finditer(text):
                name = m.group(1) or m.group(2) or m.group(3)
                count += 1
                line = text[: m.start()].count("\n") + 1
                idm = ID_IN_NAME.match(name)
                spec = SPEC_IN_NAME.match(name) if not idm else None
                if spec:
                    wanted = spec.group(1).replace("_", "-") if spec.group(1) else None
                    if not any(n == spec.group(2) and (wanted is None or s == wanted) for s, n in spec_ids):
                        found.append(f"{rel}:{line}: {name}: unknown id {(wanted or '*') + '-' + spec.group(2)}: no docs/test-cases-*.md has it")
                    continue
                if not idm:
                    found.append(f"{rel}:{line}: {name}: does not start with a case id (CASE-<AREA>-<n>, CASE_<AREA>_<n>_..., <spec>_S<nn>_... or S<nn>_...)")
                    continue
                case = f"CASE-{idm.group(1).upper()}-{idm.group(2)}"
                if case not in ids:
                    found.append(f"{rel}:{line}: {name}: unknown id {case}: no docs/test-cases-*.md has it")
    for line in found:
        print("check-case-test-names: " + line)
    if found:
        print(f"check-case-test-names: FAILED ({len(found)})")
        return 1
    print(f"check-case-test-names: ok, {count} tests in {len(folders)} folders, {len(ids) + len(spec_ids)} case ids known")
    return 0


if __name__ == "__main__":
    sys.exit(main())
