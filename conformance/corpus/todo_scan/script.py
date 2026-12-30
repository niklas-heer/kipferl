#!/usr/bin/env python3
"""List TODO, FIXME and similar comments in a source tree."""

from __future__ import annotations

import argparse
import fnmatch
import itertools
import json
import os
import re
import sys
from dataclasses import asdict, dataclass
from datetime import date
from pathlib import Path

COMMENT_STARTS = {
    ("#",): {".py", ".sh", ".toml", ".yml", ".yaml", ".rb"},
    ("//", "/*", "*"): {".js", ".ts", ".c", ".h", ".rs", ".go", ".java"},
    ("--",): {".sql", ".lua"},
    ("<!--",): {".html", ".md"},
}
BY_SUFFIX = {suffix: starts for starts, suffixes in COMMENT_STARTS.items() for suffix in suffixes}
TAG = re.compile(
    r"\b(?P<tag>TODO|FIXME|HACK|XXX)\b(?:\((?P<owner>[\w.@-]+)(?:,\s*(?P<due>\d{4}-\d\d-\d\d))?\))?:?\s*(?P<text>.*)"
)
SKIP_DIRS = {".git", ".venv", "node_modules", "target", "__pycache__"}


@dataclass
class Item:
    path: str
    line: int
    tag: str
    text: str
    owner: str | None = None
    due: date | None = None

    def overdue(self, today: date) -> bool:
        return self.due is not None and self.due < today


def scan_file(path: Path):
    starts = BY_SUFFIX[path.suffix]
    comment = re.compile("|".join(map(re.escape, starts)))
    with path.open(encoding="utf-8", errors="ignore") as lines:
        for number, line in enumerate(lines, 1):
            if not (start := comment.search(line)):
                continue
            if m := TAG.search(line, start.end()):
                text = re.sub(r"\s*(\*/|-->)\s*$", "", m["text"]).strip()
                due = date.fromisoformat(m["due"]) if m["due"] else None
                yield Item(str(path), number, m["tag"], text, m["owner"], due)


def scan(root: Path, exclude: list[str]):
    for folder, dirs, files in os.walk(root):
        dirs[:] = sorted(set(dirs) - SKIP_DIRS)
        for name in sorted(files):
            path = Path(folder) / name
            if path.suffix in BY_SUFFIX and not any(fnmatch.fnmatch(path.as_posix(), p) for p in exclude):
                yield from scan_file(path)


def print_grouped(items: list[Item], key: str, today: date) -> None:
    def group_key(item: Item) -> str:
        return getattr(item, key) or "(none)"

    for name, group in itertools.groupby(sorted(items, key=group_key), key=group_key):
        rows = list(group)
        print(f"{name} ({len(rows)})")
        for item in rows:
            flags = " OVERDUE" if item.overdue(today) else ""
            print(f"  {item.path}:{item.line}: {item.tag}{flags} {item.text or '(no text)'}")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", nargs="?", default=".", type=Path)
    parser.add_argument("--by", choices=("path", "tag", "owner"), default="path")
    parser.add_argument("--exclude", nargs="*", default=[], metavar="GLOB")
    parser.add_argument("--today", type=date.fromisoformat, default=date.today())
    parser.add_argument("--json", action="store_true")
    parser.add_argument("--max", type=int, help="fail when there are more items than this")
    args = parser.parse_args(argv)
    if not args.root.exists():
        parser.error(f"{args.root} does not exist")

    items = list(scan(args.root, args.exclude))
    if args.json:
        json.dump([asdict(i) for i in items], sys.stdout, indent=2, default=date.isoformat)
        print()
    else:
        print_grouped(items, args.by, args.today)
        overdue = sum(item.overdue(args.today) for item in items)
        print(f"{len(items)} items, {overdue} overdue")
    if args.max is not None and len(items) > args.max:
        print(f"too many items: {len(items)} > {args.max}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
