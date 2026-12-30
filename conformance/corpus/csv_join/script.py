#!/usr/bin/env python3
"""Join two CSV files on one or more columns.

Examples:
    csv_join.py users.csv orders.csv --on id=user_id
    csv_join.py a.csv b.csv --on id --how left -o joined.csv
"""

import argparse
import csv
import sys
from collections import defaultdict
from contextlib import nullcontext
from enum import Enum
from pathlib import Path


class How(str, Enum):
    INNER = "inner"
    LEFT = "left"
    OUTER = "outer"

    def __str__(self) -> str:
        return self.value


class JoinError(Exception):
    """A problem with the input that the user can fix."""


def parse_key(text: str) -> tuple[str, str]:
    left, sep, right = text.partition("=")
    if not left or (sep and not right):
        raise argparse.ArgumentTypeError(f"invalid join key: {text!r}")
    return left, right or left


def read_table(path: Path, delimiter: str) -> tuple[list[str], list[dict[str, str]]]:
    with path.open(newline="", encoding="utf-8-sig") as f:
        reader = csv.DictReader(f, delimiter=delimiter)
        rows = list(reader)
        if reader.fieldnames is None:
            raise JoinError(f"{path} is empty")
        return list(reader.fieldnames), rows


def join(left, right, keys, how: How):
    left_fields, left_rows = left
    right_fields, right_rows = right
    for name, fields, index in (("left", left_fields, 0), ("right", right_fields, 1)):
        if missing := [key[index] for key in keys if key[index] not in fields]:
            raise JoinError(f"{name} file has no column {', '.join(missing)}")

    right_keys = {key for _, key in keys}
    renamed = {
        field: f"{field}_right" if field in left_fields else field
        for field in right_fields
        if field not in right_keys
    }
    lookup = defaultdict(list)
    for index, row in enumerate(right_rows):
        lookup[tuple(row[k] for _, k in keys)].append((index, row))

    header = [*left_fields, *renamed.values()]
    matched = set()

    def generate():
        for row in left_rows:
            partners = lookup.get(tuple(row[k] for k, _ in keys), [])
            for index, partner in partners:
                matched.add(index)
                yield row | {new: partner[old] for old, new in renamed.items()}
            if not partners and how is not How.INNER:
                yield row
        if how is How.OUTER:
            for index, row in enumerate(right_rows):
                if index not in matched:
                    yield {k: row[r] for k, r in keys} | {new: row[old] for old, new in renamed.items()}

    return header, generate()


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    parser.add_argument("left", type=Path)
    parser.add_argument("right", type=Path)
    parser.add_argument("--on", type=parse_key, action="append", required=True, metavar="COL[=COL]")
    parser.add_argument("--how", type=How, choices=list(How), default=How.INNER)
    parser.add_argument("-d", "--delimiter", default=",")
    parser.add_argument("-o", "--output", type=Path)
    args = parser.parse_args(argv)

    try:
        left = read_table(args.left, args.delimiter)
        right = read_table(args.right, args.delimiter)
        header, rows = join(left, right, args.on, args.how)
        target = args.output.open("w", newline="", encoding="utf-8") if args.output else nullcontext(sys.stdout)
        with target as f:
            writer = csv.DictWriter(f, header, restval="", lineterminator="\n")
            writer.writeheader()
            count = 0
            for count, row in enumerate(rows, 1):
                writer.writerow(row)
    except (JoinError, FileNotFoundError) as err:
        print(f"csv_join: {err}", file=sys.stderr)
        return 1
    print(f"{count} rows", file=sys.stderr)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
