#!/usr/bin/env python3
"""Fail when a relative markdown link or anchor in the docs points at nothing.

  Scripts/check-doc-links.py                 # the repository this script lives in; exit 1 when a link is broken
  Scripts/check-doc-links.py <repo>          # another repository (the unit tests use a temporary one)
  Scripts/check-doc-links.py --list          # also print the number of links checked per file

Checked: `docs/**/*.md`, `README.md`, `AGENTS.md`, `CLAUDE.md`, `.agents/**/*.md` (not `node_modules` or build output). A link is `[text](target)`, an image, or a
reference definition `[name]: target`. Not checked: links with a scheme (`https:`, `mailto:` ...) and absolute paths (`/Users/...` are other places on one Mac) and relative paths that leave the repository (`../refs/`), text inside
fenced code blocks and inline code. A target with `#anchor` must exist as a heading (GitHub's slug rules, duplicates numbered `-1`, `-2`) or an explicit `id`/`name` in the
target file when that file is markdown. Each broken link is printed as `file:line: the link and why`.

`Scripts/doc-link-waivers.txt` (optional) lists `file: target` lines that are known broken and only reported; a link not in it fails. Part of Scripts/gate.sh.
"""
import os
import pathlib
import re
import sys
import urllib.parse

ROOTS = ("docs", ".agents")
TOP_FILES = ("README.md", "AGENTS.md", "CLAUDE.md")
SKIP_DIRS = {"node_modules", ".build", "build", ".git", "__pycache__"}
SCHEME = re.compile(r"^[A-Za-z][A-Za-z0-9+.-]*:")
INLINE_CODE = re.compile(r"(`+)(.+?)\1")
# [text](destination "title"): the destination is <...> or text with balanced parentheses and no spaces.
INLINE_LINK = re.compile(r"!?\[(?P<text>(?:[^\[\]]|\[[^\]]*\])*)\]\(\s*(?P<dest><[^>]*>|(?:[^()\s]|\([^()\s]*\))*)(?:\s+(?:\"[^\"]*\"|'[^']*'))?\s*\)")
REFERENCE = re.compile(r"^\s{0,3}\[(?P<text>[^\]]+)\]:\s*(?P<dest><[^>]*>|\S+)")
HEADING = re.compile(r"^\s{0,3}(#{1,6})\s+(.*?)\s*#*\s*$")
EXPLICIT_ANCHOR = re.compile(r"""<a\s+[^>]*?(?:id|name)\s*=\s*["']([^"']+)["']""", re.I)
FENCE = re.compile(r"^\s{0,3}(`{3,}|~{3,})")


def markdown_files(repo):
    repo = pathlib.Path(repo)
    files = [repo / name for name in TOP_FILES if (repo / name).is_file()]
    for root in ROOTS:
        base = repo / root
        if base.is_dir():
            files += [p for p in sorted(base.rglob("*.md")) if not SKIP_DIRS & set(p.relative_to(repo).parts)]
    return files


def lines_outside_code(text):
    """(line number, line, line with inline code blanked) for each line outside a fenced block; a link written as an example is in the blanked text no more."""
    fence = None
    for number, line in enumerate(text.splitlines(), 1):
        opening = FENCE.match(line)
        if fence is None:
            if opening:
                fence = opening.group(1)[0], len(opening.group(1))
                continue
        else:
            if opening and opening.group(1)[0] == fence[0] and len(opening.group(1)) >= fence[1] and not line.strip().strip(fence[0]):
                fence = None
            continue
        yield number, line, INLINE_CODE.sub(lambda m: " " * len(m.group(0)), line)


def slugify(heading):
    """GitHub's anchor of a heading: formatting dropped, lower case, punctuation removed, spaces become hyphens."""
    text = re.sub(r"!?\[([^\]]*)\]\([^)]*\)", r"\1", heading)       # a link keeps its text
    text = re.sub(r"<[^>]+>", "", text)
    text = text.replace("`", "")
    text = text.replace("*", "").replace("~", "")
    slug = text.strip().lower()
    slug = re.sub(r"[^\w\- ]", "", slug, flags=re.UNICODE)
    return slug.replace(" ", "-")


def anchors_of(text):
    seen, found = {}, set()
    for _, line, _ in lines_outside_code(text):   # a heading keeps its code: `cdesk machines list` is part of its anchor
        match = HEADING.match(line)
        if match:
            base = slugify(match.group(2))
            count = seen.get(base, 0)
            seen[base] = count + 1
            found.add(base if count == 0 else f"{base}-{count}")
        found.update(EXPLICIT_ANCHOR.findall(line))
    return found


def links_of(text):
    """(line, link text, destination) for every inline link, image and reference definition outside code."""
    for number, _, line in lines_outside_code(text):
        for match in INLINE_LINK.finditer(line):
            yield number, match.group("text"), match.group("dest")
        reference = REFERENCE.match(line)
        if reference:
            yield number, reference.group("text"), reference.group("dest")


def problem_of(source, dest, repo, anchor_cache):
    """None when the link is fine or not ours to check, else why it is broken."""
    dest = dest.strip()
    if dest.startswith("<") and dest.endswith(">"):
        dest = dest[1:-1].strip()
    if not dest or SCHEME.match(dest) or dest.startswith("/"):
        return None
    path_part, _, fragment = dest.partition("#")
    path_part, fragment = urllib.parse.unquote(path_part), urllib.parse.unquote(fragment)
    target = source if not path_part else pathlib.Path(os.path.normpath(source.parent / path_part))
    # A link that leaves the repository (the sibling `../refs/` checkouts of AGENTS.md, another worktree's layout) is not ours to check: the same text is right in
    # one checkout and wrong in another.
    if repo not in target.parents and target != repo:
        return None
    if not target.exists():
        return f"no such file or folder: {path_part or source.name}"
    resolved = target.resolve()
    if fragment and resolved.is_file() and resolved.suffix.lower() == ".md":
        if resolved not in anchor_cache:
            anchor_cache[resolved] = anchors_of(resolved.read_text(encoding="utf-8", errors="replace"))
        if fragment.lower() not in {a.lower() for a in anchor_cache[resolved]}:
            return f"{resolved.name} has no heading #{fragment}"
    return None


def broken_links(repo):
    """[(relative file, line, destination, text, reason)] of every broken link under `repo`."""
    repo = pathlib.Path(repo).resolve()
    cache, found, checked = {}, [], {}
    for source in markdown_files(repo):
        source = source.resolve()
        count = 0
        for line, text, dest in links_of(source.read_text(encoding="utf-8", errors="replace")):
            count += 1
            reason = problem_of(source, dest, repo, cache)
            if reason:
                found.append((str(source.relative_to(repo)), line, dest.strip("<> "), text, reason))
        checked[str(source.relative_to(repo))] = count
    return found, checked


def waivers(repo):
    file = pathlib.Path(repo) / "Scripts" / "doc-link-waivers.txt"
    entries = set()
    if file.exists():
        for raw in file.read_text().splitlines():
            line = raw.split("  #")[0].strip()
            if line and not line.startswith("#") and ": " in line:
                path, _, dest = line.partition(": ")
                entries.add((path.strip(), dest.strip()))
    return entries


def main(argv):
    arguments = [a for a in argv[1:] if not a.startswith("--")]
    repo = pathlib.Path(arguments[0]) if arguments else pathlib.Path(__file__).resolve().parent.parent
    found, checked = broken_links(repo)
    waived = waivers(repo)
    failing = [f for f in found if (f[0], f[2]) not in waived]
    for path, line, dest, text, reason in failing:
        print(f"{path}:{line}: broken link [{text[:40]}]({dest}): {reason}")
    if "--list" in argv:
        for path, count in sorted(checked.items()):
            print(f"  {count:4d} links  {path}")
    kept = len(found) - len(failing)
    note = f", {kept} known broken (Scripts/doc-link-waivers.txt)" if kept else ""
    if failing:
        print(f"\nDOC LINKS FAILED ({len(failing)} broken of {sum(checked.values())} links in {len(checked)} files{note})")
        return 1
    print(f"doc links ok: {sum(checked.values())} links in {len(checked)} files{note}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
