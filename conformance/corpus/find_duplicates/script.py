#!/usr/bin/env python3
"""Find files with identical content below one or more directories."""

import argparse
import hashlib
import os
import sys
from collections import defaultdict
from itertools import groupby
from operator import attrgetter
from pathlib import Path
from typing import Iterator, NamedTuple

CHUNK = 1 << 16


class FileInfo(NamedTuple):
    path: Path
    size: int


def walk(roots: list[Path], min_size: int, exclude: set[str]) -> Iterator[FileInfo]:
    for root in roots:
        for directory, subdirs, names in os.walk(root):
            subdirs[:] = sorted(d for d in subdirs if d not in exclude)
            for name in sorted(names):
                path = Path(directory, name)
                if path.is_symlink() or not path.is_file():
                    continue
                if (size := path.stat().st_size) >= min_size:
                    yield FileInfo(path, size)


def digest(path: Path, limit: int | None = None) -> str:
    h = hashlib.blake2b(digest_size=16)
    with open(path, "rb") as f:
        if limit is not None:
            h.update(f.read(limit))
        else:
            for chunk in iter(lambda: f.read(CHUNK), b""):
                h.update(chunk)
    return h.hexdigest()


def split(files: list[FileInfo], key) -> Iterator[list[FileInfo]]:
    groups = defaultdict(list)
    for info in files:
        groups[key(info)].append(info)
    yield from (group for group in groups.values() if len(group) > 1)


def duplicates(files: list[FileInfo]) -> list[list[FileInfo]]:
    """Compare size first, then the first kilobyte, then everything."""
    result = []
    by_size = attrgetter("size")
    for _, same_size in groupby(sorted(files, key=by_size), key=by_size):
        for same_head in split(list(same_size), lambda i: digest(i.path, 1024)):
            result.extend(split(same_head, lambda i: digest(i.path)))
    return sorted(result, key=lambda g: (-g[0].size * (len(g) - 1), g[0].path))


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("roots", nargs="+", type=Path, metavar="DIR")
    parser.add_argument("--min-size", type=int, default=1)
    parser.add_argument("--exclude", action="append", default=[".git", "node_modules"])
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--delete", action="store_true", help="keep the first file, delete the others")
    mode.add_argument("--link", action="store_true", help="replace duplicates with hard links")
    args = parser.parse_args()

    for root in args.roots:
        if not root.is_dir():
            parser.error(f"not a directory: {root}")

    groups = duplicates(list(walk(args.roots, args.min_size, set(args.exclude))))
    wasted = 0
    for number, group in enumerate(groups, 1):
        keep, *others = group
        wasted += keep.size * len(others)
        print(f"[{number}] {len(group)} files, {keep.size} bytes each")
        print(f"    {keep.path}")
        for info in others:
            action = ""
            if args.delete or args.link:
                info.path.unlink()
                action = " (deleted)"
            if args.link:
                info.path.hardlink_to(keep.path)
                action = " (linked)"
            print(f"    {info.path}{action}")
    if not groups:
        print("No duplicates found.")
    else:
        print(f"\n{len(groups)} groups, {wasted} bytes {'freed' if args.delete or args.link else 'wasted'}")
    sys.exit(1 if groups and not (args.delete or args.link) else 0)


if __name__ == "__main__":
    main()
