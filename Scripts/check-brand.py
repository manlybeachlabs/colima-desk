#!/usr/bin/env python3
"""The brand and privacy gate: no company name, internal host name, private home path or e-mail address in any tracked file.

Castle names are allowed (Colima Desk is built on the Castle GUI framework). Checked: every file git tracks (text files only).
An e-mail address is allowed only for the generic forms of ALLOWED_EMAILS (commit trailers, licence texts of third parties).

  Scripts/check-brand.py            # exit 1 with file:line for each finding
  Scripts/check-brand.py FILE...    # check these files only (the unit tests use it)
"""
import pathlib
import re
import subprocess
import sys

root = pathlib.Path(__file__).resolve().parent.parent
# Written split, so this file does not trip itself.
WORDS = ["Bee" + "keting", "shop" + "base", "q" + "mini", "q16" + "m", "tail" + "2f65ae"]
WORD = re.compile("|".join(re.escape(w) for w in WORDS), re.I)
HOME = re.compile(r"/Users/(?!\.\.\.|Shared\b|<|\$|\{|name\b|you\b|me\b|runner\b|USER\b)[A-Za-z0-9._-]+")
EMAIL = re.compile(r"\b[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}\b")
ALLOWED_EMAILS = {"noreply@anthropic.com", "noreply@github.com", "user@example.com", "you@example.com"}
SKIP_SUFFIX = {".png", ".jpg", ".jpeg", ".gif", ".icns", ".pdf", ".zip", ".tiff"}
SKIP_FILES = {"Package.resolved"}
# Generated from third parties' own licence files (Scripts/notices.py): their authors' addresses stay as written. Names and paths are still checked.
EMAIL_EXEMPT = {"THIRD-PARTY-NOTICES.md"}


def tracked():
    out = subprocess.run(["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard"], cwd=root, capture_output=True, text=True).stdout
    return [root / p for p in out.split("\0") if p and not p.startswith("third_party/")]   # vendored upstream code keeps its authors' own addresses


def check(path):
    found = []
    if path.suffix.lower() in SKIP_SUFFIX or path.name in SKIP_FILES or not path.is_file():
        return found
    try:
        text = path.read_text()
    except (UnicodeDecodeError, OSError):
        return found
    rel = path.relative_to(root).as_posix() if path.is_relative_to(root) else str(path)
    for number, line in enumerate(text.splitlines(), 1):
        for m in WORD.finditer(line):
            found.append(f"{rel}:{number}: private name {m.group(0)!r}")
        for m in HOME.finditer(line):
            found.append(f"{rel}:{number}: private home path {m.group(0)!r} (write ~ or /Users/<name>)")
        for m in EMAIL.finditer(line) if rel not in EMAIL_EXEMPT else ():
            if m.group(0).lower() not in ALLOWED_EMAILS and not m.group(0).lower().endswith("@example.com"):
                found.append(f"{rel}:{number}: e-mail address {m.group(0)!r}")
    return found


def main(argv):
    paths = [pathlib.Path(p).resolve() for p in argv] if argv else tracked()
    found = [line for p in paths for line in check(p)]
    for line in found:
        print("check-brand: " + line)
    if found:
        print(f"check-brand: FAILED ({len(found)})")
        return 1
    print(f"check-brand: ok, {len(paths)} files")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
