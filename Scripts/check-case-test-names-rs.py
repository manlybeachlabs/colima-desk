#!/usr/bin/env python3
"""The case-id lint on Rust test names (the Rust counterpart of check-case-test-names.py).

Every `#[test]` (also `#[tokio::test]` and the like) fn in crates/desk_state, crates/desk_ui and crates/desk_core is named
  - `case_<area>_<nn>_...`   matching `CASE-<AREA>-<nn>` in a docs/test-cases-*.md, or
  - `<spec>_s<nn>_...` or `s<nn>_...`   matching a brief id `<spec>-S<nn>` (spec with underscores for dashes), or
  - one of HELPERS below (names that are not cases).
Other crates are exempt.

  Scripts/check-case-test-names-rs.py [--root DIR]
Exit 0 clean, 1 findings.
"""
import argparse
import pathlib
import re
import sys

REPO = pathlib.Path(__file__).resolve().parent.parent
CRATES = ["desk_state", "desk_ui", "desk_core"]
HELPERS = set()   # test fn names allowed without a case id; add one here only with a reason in a comment
TEST_FN = re.compile(r"#\[(?:\w+::)*test(?:\([^\]]*\))?\](?:\s*#\[[^\]]*\])*\s*(?:pub\s+)?(?:async\s+)?fn\s+([A-Za-z_]\w*)")
CASE_ID = re.compile(r"\bCASE-([A-Z0-9]+)-(\d+[A-Za-z]?)\b")
SPEC_ID = re.compile(r"\b([a-z][a-z0-9]*(?:-[a-z0-9]+)*)-S(\d+)\b")
CASE_NAME = re.compile(r"^case_([a-z0-9]+)_(\d+[a-z]?)(?:_|$)")
SPEC_NAME = re.compile(r"^(?:([a-z][a-z0-9]*(?:_[a-z0-9]+)*)_)?s(\d+)(?:_|$)")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--root", default=str(REPO))
    root = pathlib.Path(ap.parse_args().root).resolve()
    files = sorted((root / "docs").glob("test-cases-*.md"))
    cases, specs = set(), set()
    for f in files:
        text = f.read_text(errors="replace")
        cases |= {(a.lower(), n.lower()) for a, n in CASE_ID.findall(text)}
        specs |= {(s, n) for s, n in SPEC_ID.findall(text)}
    found, count = [], 0
    for crate in CRATES:
        base = root / "crates" / crate
        for path in sorted(base.rglob("*.rs")) if base.is_dir() else []:
            if "target" in path.relative_to(base).parts[:1]:
                continue
            rel = path.relative_to(root).as_posix()
            text = path.read_text(errors="replace")
            for m in TEST_FN.finditer(text):
                name, count = m.group(1), count + 1
                line = text[: m.start()].count("\n") + 1
                if name in HELPERS:
                    continue
                case, spec = CASE_NAME.match(name), SPEC_NAME.match(name)
                if case:
                    if (case.group(1), case.group(2)) not in cases:
                        found.append(f"{rel}:{line}: {name}: unknown id CASE-{case.group(1).upper()}-{case.group(2)}: no docs/test-cases-*.md has it")
                elif spec:
                    wanted = spec.group(1).replace("_", "-") if spec.group(1) else None
                    if not any(n == spec.group(2) and (wanted is None or s == wanted) for s, n in specs):
                        found.append(f"{rel}:{line}: {name}: unknown id {(wanted or '*')}-S{spec.group(2)}: no docs/test-cases-*.md has it")
                else:
                    found.append(f"{rel}:{line}: {name}: test has no case id (name it case_<area>_<nn>_..., <spec>_s<nn>_... or s<nn>_..., "
                                 "from a docs/test-cases-*.md row, or add it to HELPERS)")
    for line in found:
        print("check-case-test-names-rs: " + line)
    if found:
        print(f"check-case-test-names-rs: FAILED ({len(found)})")
        return 1
    print(f"check-case-test-names-rs: ok, {count} tests in {', '.join(CRATES)}, {len(cases) + len(specs)} case ids known")
    return 0


if __name__ == "__main__":
    sys.exit(main())
