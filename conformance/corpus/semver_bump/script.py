#!/usr/bin/env python3
"""Bump the version in pyproject.toml, package.json or a VERSION file."""

import argparse
import re
import sys
from dataclasses import dataclass, replace
from functools import total_ordering
from pathlib import Path

SEMVER = re.compile(
    r"(?P<major>0|[1-9]\d*)\.(?P<minor>0|[1-9]\d*)\.(?P<patch>0|[1-9]\d*)"
    r"(?:-(?P<pre>[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*))?(?:\+(?P<build>[0-9A-Za-z.-]+))?"
)
PATTERNS = {
    "pyproject.toml": re.compile(r'(?m)^(version\s*=\s*")([^"]+)(")'),
    "package.json": re.compile(r'("version"\s*:\s*")([^"]+)(")'),
    "VERSION": re.compile(r"(\A\s*)(\S+)(\s*\Z)"),
}


@total_ordering
@dataclass(frozen=True)
class Version:
    major: int
    minor: int
    patch: int
    pre: tuple[str, ...] = ()
    build: str = ""

    @classmethod
    def parse(cls, text: str) -> "Version":
        match = SEMVER.fullmatch(text.strip())
        if match is None:
            raise ValueError(f"{text!r} is not a semantic version")
        major, minor, patch, pre, build = match.groups()
        return cls(int(major), int(minor), int(patch), tuple(pre.split(".")) if pre else (), build or "")

    def __str__(self) -> str:
        text = f"{self.major}.{self.minor}.{self.patch}"
        if self.pre:
            text += "-" + ".".join(self.pre)
        return f"{text}+{self.build}" if self.build else text

    def _key(self):
        identifiers = tuple((0, int(p), "") if p.isdigit() else (1, 0, p) for p in self.pre)
        return (self.major, self.minor, self.patch, not self.pre, identifiers)

    def __lt__(self, other: object) -> bool:
        if not isinstance(other, Version):
            return NotImplemented
        return self._key() < other._key()

    def bump(self, part: str, label: str = "rc") -> "Version":
        base = replace(self, pre=(), build="")
        match part:
            case "major":
                return base if self.pre and not (self.minor or self.patch) else Version(self.major + 1, 0, 0)
            case "minor":
                return base if self.pre and not self.patch else Version(self.major, self.minor + 1, 0)
            case "patch":
                return base if self.pre else replace(base, patch=self.patch + 1)
            case "pre":
                match self.pre:
                    case (name, number) if name == label and number.isdigit():
                        return replace(base, pre=(name, str(int(number) + 1)))
                    case ():
                        return replace(base, patch=self.patch + 1, pre=(label, "1"))
                    case _:
                        return replace(base, pre=(label, "1"))
            case _:
                return Version.parse(part)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", metavar="COMMAND")
    bump = sub.add_parser("bump", help="change the version in files")
    bump.add_argument("part", help="major, minor, patch, pre or an exact version")
    bump.add_argument("files", nargs="+", type=Path)
    bump.add_argument("--label", default="rc")
    bump.add_argument("-n", "--dry-run", action="store_true")
    order = sub.add_parser("sort", help="sort versions from stdin")
    order.add_argument("-r", "--reverse", action="store_true")
    args = parser.parse_args()

    if args.command is None:
        parser.print_help()
        return 2
    try:
        if args.command == "sort":
            for version in sorted(map(Version.parse, sys.stdin.read().split()), reverse=args.reverse):
                print(version)
            return 0
        for path in args.files:
            pattern = PATTERNS.get(path.name)
            if pattern is None:
                raise ValueError(f"don't know how to update {path}")
            text = path.read_text(encoding="utf-8")
            if not (match := pattern.search(text)):
                raise ValueError(f"no version found in {path}")
            old = Version.parse(match[2])
            new = old.bump(args.part, args.label)
            if new <= old:
                raise ValueError(f"{path}: {new} is not newer than {old}")
            if not args.dry_run:
                path.write_text(pattern.sub(lambda m: f"{m[1]}{new}{m[3]}", text, count=1), encoding="utf-8")
            print(f"{path}: {old} -> {new}")
    except (ValueError, OSError) as err:
        print(f"error: {err}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
