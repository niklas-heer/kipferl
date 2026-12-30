#!/usr/bin/env python3
"""Print a directory as a tree, similar to the tree command."""

import argparse
import fnmatch
import os
import stat
import sys
from dataclasses import dataclass, field
from pathlib import Path

PIPE, TEE, ELBOW, SPACE = "│   ", "├── ", "└── ", "    "


@dataclass
class Counts:
    dirs: int = 0
    files: int = 0
    size: int = 0


@dataclass
class Options:
    depth: int | None = None
    show_hidden: bool = False
    dirs_only: bool = False
    show_size: bool = False
    ignore: list[str] = field(default_factory=list)


def visible(entry: os.DirEntry, options: Options) -> bool:
    if not options.show_hidden and entry.name.startswith("."):
        return False
    if options.dirs_only and not entry.is_dir():
        return False
    return not any(fnmatch.fnmatch(entry.name, pattern) for pattern in options.ignore)


def label(entry: os.DirEntry, options: Options) -> str:
    name = entry.name
    if entry.is_symlink():
        name += f" -> {os.readlink(entry.path)}"
    elif entry.is_dir():
        name += "/"
    elif entry.stat().st_mode & stat.S_IXUSR:
        name += "*"
    if options.show_size and entry.is_file(follow_symlinks=False):
        name = f"[{entry.stat().st_size:>6}]  {name}"
    return name


def tree(directory: Path, options: Options, counts: Counts, prefix: str = "", level: int = 1):
    with os.scandir(directory) as it:
        entries = sorted(
            (e for e in it if visible(e, options)),
            key=lambda e: (not e.is_dir(), e.name.casefold(), e.name),
        )
    for index, entry in enumerate(entries):
        last = index == len(entries) - 1
        yield prefix + (ELBOW if last else TEE) + label(entry, options)
        if entry.is_dir(follow_symlinks=False):
            counts.dirs += 1
            if options.depth is None or level < options.depth:
                yield from tree(entry.path, options, counts, prefix + (SPACE if last else PIPE), level + 1)
        else:
            counts.files += 1
            counts.size += entry.stat(follow_symlinks=False).st_size


def plural(count: int, noun: str) -> str:
    if count == 1:
        return f"1 {noun}"
    return f"{count} {noun[:-1]}ies" if noun.endswith("y") else f"{count} {noun}s"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", nargs="?", type=Path, default=Path("."))
    parser.add_argument("-L", "--level", type=int, help="maximum depth")
    parser.add_argument("-a", "--all", action="store_true", help="include hidden files")
    parser.add_argument("-d", "--dirs-only", action="store_true")
    parser.add_argument("-s", "--size", action="store_true")
    parser.add_argument("-I", "--ignore", action="append", default=[], metavar="PATTERN")
    args = parser.parse_args()

    if args.level is not None and args.level < 1:
        parser.error("level must be at least 1")
    if not args.directory.is_dir():
        print(f"{args.directory}: not a directory", file=sys.stderr)
        return 1
    options = Options(args.level, args.all, args.dirs_only, args.size, args.ignore)
    counts = Counts()
    print(args.directory)
    for line in tree(args.directory, options, counts):
        print(line)
    summary = [plural(counts.dirs, "directory")]
    if not options.dirs_only:
        summary.append(plural(counts.files, "file"))
    if options.show_size:
        summary.append(f"{counts.size:,} bytes")
    print("\n" + ", ".join(summary))
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except BrokenPipeError:
        sys.exit(141)
