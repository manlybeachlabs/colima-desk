#!/usr/bin/env python3
"""The case tables name real Rust tests (backlog SET-016).

Every backticked `case_<area>_<nn>_<words>` in a docs/test-cases-*.md row must be the name of a fn in crates/ or apps/.
A name with no words after the number (`case_fr1_12`, as in the range `case_fr1_12..case_fr1_21`) or with a `*` is a prefix:
it passes when any fn starts with it. A row that has no test says "gap: no test" in the cell instead of a name.

  Scripts/check-case-tables-rs.py [--root DIR]
Exit 0 clean, 1 findings.
"""
import argparse
import pathlib
import re
import sys

REPO = pathlib.Path(__file__).resolve().parent.parent
SOURCES = ["crates", "apps"]
FN = re.compile(r"\bfn\s+(case_[A-Za-z0-9_]+)\b")
TICKED = re.compile(r"`([^`\n]*)`")
CASE_TOKEN = re.compile(r"\bcase_[a-z0-9]+_\d+[a-z]?(?:_[A-Za-z0-9_]*)?\*?")
PREFIX_ONLY = re.compile(r"^case_[a-z0-9]+_\d+[a-z]?$")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--root", default=str(REPO))
    root = pathlib.Path(ap.parse_args().root).resolve()
    fns = set()
    for top in SOURCES:
        base = root / top
        for path in sorted(base.rglob("*.rs")) if base.is_dir() else []:
            if "target" in path.relative_to(base).parts[:1]:
                continue
            fns |= set(FN.findall(path.read_text(errors="replace")))
    found, checked = [], 0
    for doc in sorted((root / "docs").glob("test-cases-*.md")):
        for number, line in enumerate(doc.read_text(errors="replace").splitlines(), 1):
            for ticked in TICKED.findall(line):
                for token in CASE_TOKEN.findall(ticked):
                    checked += 1
                    if token.endswith("*") or PREFIX_ONLY.match(token):
                        prefix = token.rstrip("*")
                        ok = any(f.startswith(prefix) for f in fns)
                    else:
                        ok = token in fns
                    if not ok:
                        found.append(f"{doc.relative_to(root).as_posix()}:{number}: `{token}` is no test fn in crates/ or apps/ "
                                     "(rename it to the real test, or write \"gap: no test\" in the cell)")
    for line in found:
        print("check-case-tables-rs: " + line)
    if found:
        print(f"check-case-tables-rs: FAILED ({len(found)})")
        return 1
    print(f"check-case-tables-rs: ok, {checked} test names in docs/test-cases-*.md, {len(fns)} case_ fns")
    return 0


if __name__ == "__main__":
    sys.exit(main())
