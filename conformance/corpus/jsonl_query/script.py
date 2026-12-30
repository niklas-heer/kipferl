#!/usr/bin/env python3
"""Filter, sort and aggregate JSON lines.

Examples:
    jsonl_query.py events.jsonl --where 'status>=500' --select time,path
    jsonl_query.py events.jsonl --group-by user.name --agg count --agg avg:ms
"""

from __future__ import annotations

import argparse
import fileinput
import json
import operator
import re
import sys
from abc import ABC, abstractmethod
from collections.abc import Callable
from functools import partial
from typing import Any, ClassVar

MISSING = object()
OPERATORS: dict[str, Callable[[Any, Any], bool]] = {
    "==": operator.eq,
    "!=": operator.ne,
    ">=": operator.ge,
    "<=": operator.le,
    ">": operator.gt,
    "<": operator.lt,
    "=~": lambda value, pattern: re.search(str(pattern), str(value)) is not None,
}
CONDITION = re.compile(r"\s*([\w.]+)\s*(==|!=|>=|<=|=~|>|<)\s*(.*?)\s*")


def lookup(record: Any, path: str, default: Any = MISSING) -> Any:
    for key in path.split("."):
        try:
            record = record[int(key)] if isinstance(record, list) else record[key]
        except (KeyError, IndexError, TypeError, ValueError):
            return default
    return record


def literal(text: str) -> Any:
    try:
        return json.loads(text)
    except json.JSONDecodeError:
        return text


def condition(text: str) -> Callable[[dict], bool]:
    if not (match := CONDITION.fullmatch(text)):
        raise argparse.ArgumentTypeError(f"cannot parse condition {text!r}")
    path, symbol, raw = match.groups()
    compare, expected = OPERATORS[symbol], literal(raw)

    def check(record: dict) -> bool:
        value = lookup(record, path)
        if value is MISSING:
            return False
        try:
            return compare(value, expected)
        except TypeError:
            return False

    return check


class Aggregate(ABC):
    registry: ClassVar[dict[str, type[Aggregate]]] = {}

    def __init_subclass__(cls, /, name: str, **kwargs: Any) -> None:
        super().__init_subclass__(**kwargs)
        cls.registry[name] = cls

    def __init__(self) -> None:
        self.values: list[float] = []

    def add(self, value: Any) -> None:
        if isinstance(value, (int, float)):
            self.values.append(value)

    @abstractmethod
    def result(self) -> Any: ...


class Count(Aggregate, name="count"):
    n = 0

    def add(self, value: Any) -> None:
        self.n += 1

    def result(self) -> int:
        return self.n


class Sum(Aggregate, name="sum"):
    def result(self) -> float:
        return sum(self.values)


class Average(Aggregate, name="avg"):
    def result(self) -> float | None:
        return round(sum(self.values) / len(self.values), 3) if self.values else None


class Maximum(Aggregate, name="max"):
    def result(self) -> float | None:
        return max(self.values, default=None)


def aggregate_spec(text: str) -> tuple[str, str, type[Aggregate]]:
    name, _, path = text.partition(":")
    if name not in Aggregate.registry:
        raise argparse.ArgumentTypeError(f"unknown aggregate {name!r}, use {', '.join(Aggregate.registry)}")
    if name != "count" and not path:
        raise argparse.ArgumentTypeError(f"{name} needs a field, for example {name}:ms")
    return text, path, Aggregate.registry[name]


def group(records: list[dict], path: str, specs) -> list[dict]:
    groups: dict[str, list[Aggregate]] = {}
    for record in records:
        key = lookup(record, path, None)
        aggregates = groups.setdefault(json.dumps(key), [cls() for _, _, cls in specs])
        for aggregate, (_, field, _) in zip(aggregates, specs):
            aggregate.add(lookup(record, field, None))
    return [
        {path: json.loads(key)} | {label: a.result() for a, (label, _, _) in zip(aggregates, specs)}
        for key, aggregates in groups.items()
    ]


def sort_key(path: str, record: dict) -> tuple:
    value = lookup(record, path, None)
    return (value is None, isinstance(value, str), value if value is not None else 0)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("files", nargs="*")
    parser.add_argument("-w", "--where", type=condition, action="append", default=[], metavar="EXPR")
    parser.add_argument("-s", "--select", type=lambda s: s.split(","), metavar="FIELDS")
    parser.add_argument("--group-by", metavar="FIELD")
    parser.add_argument("--agg", type=aggregate_spec, action="append", metavar="NAME[:FIELD]")
    parser.add_argument("--sort", metavar="FIELD", help="prefix with - for descending order")
    parser.add_argument("--limit", type=int)
    args = parser.parse_intermixed_args()

    records, bad = [], 0
    try:
        with fileinput.input(args.files, encoding="utf-8") as lines:
            for line in lines:
                try:
                    record = json.loads(line)
                except json.JSONDecodeError as err:
                    bad += 1
                    print(f"{lines.filename()}:{lines.filelineno()}: {err.msg}", file=sys.stderr)
                    continue
                if all(check(record) for check in args.where):
                    records.append(record)
    except OSError as err:
        print(f"jsonl_query: {err}", file=sys.stderr)
        return 1

    if args.group_by:
        records = group(records, args.group_by, args.agg or [aggregate_spec("count")])
    if args.sort:
        records.sort(key=partial(sort_key, args.sort.lstrip("-")), reverse=args.sort.startswith("-"))
    for record in records[: args.limit]:
        if args.select:
            record = {path: lookup(record, path, None) for path in args.select}
        print(json.dumps(record, ensure_ascii=False))
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
