#!/usr/bin/env python3
"""Format CSV, TSV or JSON lines from stdin or a file as a text table."""

import argparse
import csv
import json
import shutil
import sys
import textwrap
import unicodedata
from itertools import zip_longest

STYLES = {
    "plain": dict(left="", mid="  ", right="", rule=None),
    "grid": dict(left="| ", mid=" | ", right=" |", rule=("+-", "-+-", "-+", "-")),
    "box": dict(left="│ ", mid=" │ ", right=" │", rule=("├─", "─┼─", "─┤", "─")),
    "markdown": dict(left="| ", mid=" | ", right=" |", rule=("| ", " | ", " |", "-")),
}


def width(text: str) -> int:
    """Number of terminal cells, wide characters count twice."""
    return sum(
        0 if unicodedata.combining(c) else 2 if unicodedata.east_asian_width(c) in "WF" else 1 for c in text
    )


def pad(text: str, size: int, align: str) -> str:
    gap = " " * (size - width(text))
    if align == "right":
        return gap + text
    if align == "center":
        half = len(gap) // 2
        return gap[:half] + text + gap[half:]
    return text + gap


def is_number(text: str) -> bool:
    try:
        float(text.replace(",", ""))
    except ValueError:
        return False
    return True


def read_rows(stream, fmt: str) -> list[list[str]]:
    if fmt == "jsonl":
        records = [json.loads(line) for line in stream if line.strip()]
        header = list(dict.fromkeys(key for record in records for key in record))
        rows = [["" if (v := record.get(key)) is None else str(v) for key in header] for record in records]
        return [header, *rows]
    return list(csv.reader(stream, dialect="excel-tab" if fmt == "tsv" else "excel"))


def render(rows: list[list[str]], style: str, max_width: int):
    columns = [list(column) for column in zip_longest(*rows, fillvalue="")]
    sizes = [min(max(width(line) for cell in column for line in cell.split("\n")), max_width) for column in columns]
    aligns = ["right" if all(map(is_number, filter(None, column[1:]))) and any(column[1:]) else "left" for column in columns]
    look = STYLES[style]

    def line(cells, alignments):
        body = look["mid"].join(pad(c, s, a) for c, s, a in zip(cells, sizes, alignments))
        return (look["left"] + body + look["right"]).rstrip()

    for index, row in enumerate(zip(*columns)):
        wrapped = [
            [part for text in cell.split("\n") for part in textwrap.wrap(text, size) or [""]]
            for cell, size in zip(row, sizes)
        ]
        for parts in zip_longest(*wrapped, fillvalue=""):
            yield line(parts, ["center"] * len(parts) if index == 0 else aligns)
        if index == 0 and look["rule"]:
            start, middle, end, dash = look["rule"]
            yield start + middle.join(dash * size for size in sizes) + end


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("file", nargs="?", type=argparse.FileType("r", encoding="utf-8"), default=sys.stdin)
    parser.add_argument("-f", "--format", choices=["csv", "tsv", "jsonl"], default="csv")
    parser.add_argument("-s", "--style", choices=STYLES, default="plain")
    parser.add_argument("-w", "--max-width", type=int, default=shutil.get_terminal_size().columns // 2)
    args = parser.parse_args()
    try:
        rows = read_rows(args.file, args.format)
    except (csv.Error, json.JSONDecodeError) as exc:
        parser.exit(1, f"{parser.prog}: cannot read input: {exc}\n")
    if not rows:
        parser.exit(1, f"{parser.prog}: no input\n")
    print(*render(rows, args.style, args.max_width), sep="\n")


if __name__ == "__main__":
    main()
