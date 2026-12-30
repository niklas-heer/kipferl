#!/usr/bin/env python3
"""Check local links and anchors in Markdown files. External URLs are only counted."""

import argparse
import re
import sys
import unicodedata
from functools import lru_cache
from pathlib import Path
from typing import NamedTuple
from urllib.parse import unquote, urlsplit

INLINE = re.compile(r"!?\[(?:[^\[\]]|\[[^\]]*\])*\]\(\s*<?([^)\s>]+)>?(?:\s+\"[^\"]*\")?\s*\)")
REFERENCE = re.compile(r"^\s{0,3}\[([^\]]+)\]:\s*(\S+)", re.MULTILINE)
HEADING = re.compile(r"^#{1,6}\s+(.+?)\s*#*$")
FENCE = re.compile(r"^\s*(```+|~~~+)")
INLINE_CODE = re.compile(r"`[^`]*`")


class Link(NamedTuple):
    file: Path
    line: int
    target: str


def visible_lines(text: str):
    """Yield (number, line) outside of fenced code blocks."""
    fence = None
    for number, line in enumerate(text.splitlines(), 1):
        if match := FENCE.match(line):
            marker = match[1]
            if fence is None:
                fence = marker[:3]
            elif marker.startswith(fence):
                fence = None
            continue
        if fence is None:
            yield number, line


def slugify(heading: str) -> str:
    heading = re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", heading)
    heading = unicodedata.normalize("NFC", heading).lower()
    kept = "".join(c for c in heading if c.isalnum() or c in " -_")
    return kept.strip().replace(" ", "-")


@lru_cache(maxsize=None)
def anchors(path: Path) -> frozenset[str]:
    seen: dict[str, int] = {}
    found = set()
    for _, line in visible_lines(path.read_text(encoding="utf-8")):
        if match := HEADING.match(line):
            slug = slugify(match[1])
            count = seen.setdefault(slug, 0)
            found.add(f"{slug}-{count}" if count else slug)
            seen[slug] += 1
    return frozenset(found)


def links(path: Path):
    for number, line in visible_lines(path.read_text(encoding="utf-8")):
        line = INLINE_CODE.sub("", line)
        for match in INLINE.finditer(line):
            yield Link(path, number, match[1])
        if match := REFERENCE.match(line):
            yield Link(path, number, match[2])


def problem(link: Link, root: Path) -> str | None:
    url = urlsplit(link.target)
    path = unquote(url.path)
    if not path:
        target = link.file
    elif path.startswith("/"):
        target = root / path.lstrip("/")
    else:
        target = link.file.parent / path
    if not target.exists():
        return "file not found"
    if url.fragment and target.suffix == ".md" and unquote(url.fragment) not in anchors(target):
        return f"no heading for #{url.fragment}"
    return None


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("paths", nargs="*", type=Path, default=[Path(".")])
    parser.add_argument("--root", type=Path, default=Path("."), help="base for links that start with /")
    args = parser.parse_args()

    files: list[Path] = []
    for path in args.paths:
        if path.is_dir():
            files.extend(sorted(path.rglob("*.md")))
        elif path.is_file():
            files.append(path)
        else:
            parser.error(f"no such file or directory: {path}")

    broken = checked = external = 0
    for file in files:
        for link in links(file):
            if urlsplit(link.target).scheme:
                external += 1
                continue
            checked += 1
            if reason := problem(link, args.root):
                broken += 1
                print(f"{link.file}:{link.line}: {link.target} ({reason})")
    print(f"{len(files)} files, {checked} local links, {external} external, {broken} broken")
    return 1 if broken else 0


if __name__ == "__main__":
    sys.exit(main())
