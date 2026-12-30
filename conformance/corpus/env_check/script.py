#!/usr/bin/env python3
"""Check a .env file against .env.example."""

import argparse
import re
import sys
from dataclasses import dataclass
from enum import IntEnum
from pathlib import Path

NAME = re.compile(r"^[A-Za-z_][A-Za-z0-9_]*$")
REFERENCE = re.compile(r"\$\{(\w+)\}")
SECRET_HINTS = ("SECRET", "PASSWORD", "TOKEN", "KEY")


class Level(IntEnum):
    INFO = 0
    WARNING = 1
    ERROR = 2


@dataclass(order=True)
class Problem:
    line: int
    level: Level
    message: str

    def __str__(self) -> str:
        where = f"line {self.line}" if self.line else "file"
        return f"{self.level.name.lower():<7} {where}: {self.message}"


def unquote(raw: str) -> str:
    match raw[:1], raw[-1:]:
        case ('"', '"') if len(raw) > 1:
            return raw[1:-1].replace("\\n", "\n").replace('\\"', '"')
        case ("'", "'") if len(raw) > 1:
            return raw[1:-1]
        case _:
            return raw.split(" #", 1)[0].rstrip()


def parse(text: str) -> tuple[dict[str, tuple[int, str]], list[Problem]]:
    values: dict[str, tuple[int, str]] = {}
    problems: list[Problem] = []
    for number, line in enumerate(text.splitlines(), 1):
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        name, sep, raw = line.removeprefix("export ").partition("=")
        name = name.rstrip()
        if not sep:
            problems.append(Problem(number, Level.ERROR, f"expected NAME=value, got {line!r}"))
        elif not NAME.fullmatch(name):
            problems.append(Problem(number, Level.ERROR, f"invalid name {name!r}"))
        else:
            if name in values:
                problems.append(Problem(number, Level.WARNING, f"{name} repeats line {values[name][0]}"))
            values[name] = (number, unquote(raw.strip()))
    return values, problems


def check(env: str, example: str) -> list[Problem]:
    values, problems = parse(env)
    wanted, _ = parse(example)
    for name in wanted.keys() - values.keys():
        problems.append(Problem(0, Level.ERROR, f"{name} is missing"))
    for name in values.keys() - wanted.keys():
        problems.append(Problem(values[name][0], Level.INFO, f"{name} is not in the example"))
    for name, (number, value) in values.items():
        for ref in REFERENCE.findall(value):
            if ref not in values:
                problems.append(Problem(number, Level.ERROR, f"{name} refers to unknown ${{{ref}}}"))
        if name in wanted and wanted[name][1] and not value:
            problems.append(Problem(number, Level.WARNING, f"{name} is empty"))
        if any(hint in name for hint in SECRET_HINTS) and value and value == wanted.get(name, (0, None))[1]:
            problems.append(Problem(number, Level.WARNING, f"{name} still has the example value"))
    return sorted(problems)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--env", type=Path, default=Path(".env"))
    parser.add_argument("--example", type=Path, default=Path(".env.example"))
    parser.add_argument("--strict", action="store_true", help="warnings fail the check too")
    args = parser.parse_args()
    try:
        problems = check(args.env.read_text(), args.example.read_text())
    except FileNotFoundError as err:
        print(f"env_check: {err.filename} not found", file=sys.stderr)
        return 2
    for problem in problems:
        print(problem)
    worst = max((p.level for p in problems), default=Level.INFO)
    failed = worst >= (Level.WARNING if args.strict else Level.ERROR)
    print("FAILED" if failed else "OK")
    return int(failed)


if __name__ == "__main__":
    sys.exit(main())
