#!/usr/bin/env python3
"""Show the structural difference between two JSON documents."""

from __future__ import annotations

import argparse
import json
import os
import sys
from collections.abc import Iterator
from dataclasses import dataclass
from enum import Enum, auto
from typing import Any


class Kind(Enum):
    ADDED = auto()
    REMOVED = auto()
    CHANGED = auto()


STYLE = {Kind.ADDED: ("+", "\033[32m"), Kind.REMOVED: ("-", "\033[31m"), Kind.CHANGED: ("~", "\033[33m")}
RESET = "\033[0m"


@dataclass(frozen=True)
class Change:
    kind: Kind
    path: str
    old: Any = None
    new: Any = None

    def render(self, color: bool) -> str:
        match self:
            case Change(Kind.ADDED, path, new=new):
                text = f"{path}: {dumps(new)}"
            case Change(Kind.REMOVED, path, old=old):
                text = f"{path}: {dumps(old)}"
            case Change(path=path, old=old, new=new):
                text = f"{path}: {dumps(old)} -> {dumps(new)}"
        sign, code = STYLE[self.kind]
        return f"{code}{sign} {text}{RESET}" if color else f"{sign} {text}"


def dumps(value: Any, limit: int = 60) -> str:
    text = json.dumps(value, ensure_ascii=False, sort_keys=True)
    return text if len(text) <= limit else text[: limit - 3] + "..."


def join(path: str, key: str | int) -> str:
    match key:
        case int():
            return f"{path}[{key}]"
        case str() if key.isidentifier():
            return f"{path}.{key}"
        case _:
            return f"{path}[{json.dumps(key)}]"


def diff(old: Any, new: Any, path: str = "$") -> Iterator[Change]:
    match old, new:
        case dict(), dict():
            for key in sorted(old.keys() | new.keys()):
                where = join(path, key)
                if key not in new:
                    yield Change(Kind.REMOVED, where, old=old[key])
                elif key not in old:
                    yield Change(Kind.ADDED, where, new=new[key])
                else:
                    yield from diff(old[key], new[key], where)
        case list(), list():
            for i, (a, b) in enumerate(zip(old, new)):
                yield from diff(a, b, join(path, i))
            for i, item in enumerate(old[len(new):], start=len(new)):
                yield Change(Kind.REMOVED, join(path, i), old=item)
            for i, item in enumerate(new[len(old):], start=len(old)):
                yield Change(Kind.ADDED, join(path, i), new=item)
        case _ if type(old) is not type(new) or old != new:
            yield Change(Kind.CHANGED, path, old, new)


def load(name: str) -> Any:
    try:
        with sys.stdin if name == "-" else open(name, encoding="utf-8") as f:
            return json.load(f)
    except json.JSONDecodeError as err:
        raise SystemExit(f"json_diff: {name}:{err.lineno}:{err.colno}: {err.msg}")
    except OSError as err:
        raise SystemExit(f"json_diff: {name}: {err.strerror}")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("old")
    parser.add_argument("new")
    parser.add_argument("--color", choices=("auto", "always", "never"), default="auto")
    parser.add_argument("-q", "--quiet", action="store_true", help="only set the exit status")
    args = parser.parse_args()

    use_color = args.color == "always" or (
        args.color == "auto" and sys.stdout.isatty() and "NO_COLOR" not in os.environ
    )
    changes = list(diff(load(args.old), load(args.new)))
    if not args.quiet:
        for change in changes:
            print(change.render(use_color))
        counts = {kind: sum(c.kind is kind for c in changes) for kind in Kind}
        print(", ".join(f"{n} {kind.name.lower()}" for kind, n in counts.items()))
    sys.exit(bool(changes))


if __name__ == "__main__":
    main()
