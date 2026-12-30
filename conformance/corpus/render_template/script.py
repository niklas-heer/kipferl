#!/usr/bin/env python3
"""Render text templates with ${name} placeholders from JSON or key=value data."""

import argparse
import json
import os
import re
import stat
import sys
import tempfile
from collections import ChainMap
from datetime import date
from pathlib import Path
from string import Template


class DottedTemplate(Template):
    """Allow ${user.name} and filters such as ${title|upper}."""

    braceidpattern = r"[a-z_][\w.]*(?:\|[a-z]+)*"
    flags = re.IGNORECASE


FILTERS = {
    "upper": str.upper,
    "lower": str.lower,
    "title": str.title,
    "slug": lambda s: re.sub(r"[^a-z0-9]+", "-", s.lower()).strip("-"),
    "json": json.dumps,
}


class Lookup(dict):
    def __missing__(self, expression: str) -> str:
        name, *filters = expression.split("|")
        value = dict(self)
        for part in name.split("."):
            try:
                value = value[int(part)] if isinstance(value, list) else value[part]
            except (KeyError, IndexError, ValueError, TypeError):
                raise KeyError(name) from None
        text = value if isinstance(value, str) else json.dumps(value)
        for name in filters:
            if name not in FILTERS:
                raise ValueError(f"unknown filter {name}")
            text = FILTERS[name](text)
        return text


def expand_loops(text: str, data: dict) -> str:
    """Repeat the lines between '%for x in list' and '%end'."""
    pattern = re.compile(r"^%for (\w+) in ([\w.]+)\n(.*?)^%end\n", re.M | re.S)

    def repeat(match: re.Match[str]) -> str:
        name, source, body = match.groups()
        items = data
        for part in source.split("."):
            items = items[part]
        return "".join(
            DottedTemplate(body).safe_substitute(Lookup({**data, name: item, "index": i})) for i, item in enumerate(items, 1)
        )

    return pattern.sub(repeat, text)


def write_atomic(path: Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    fd, name = tempfile.mkstemp(dir=path.parent, prefix=f".{path.name}.")
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as f:
            f.write(text)
        os.chmod(name, stat.S_IRUSR | stat.S_IWUSR | stat.S_IRGRP | stat.S_IROTH)
        os.replace(name, path)
    except BaseException:
        os.unlink(name)
        raise


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("template", type=Path)
    parser.add_argument("values", nargs="*", metavar="KEY=VALUE")
    parser.add_argument("-d", "--data", type=Path, help="JSON file with values")
    parser.add_argument("-o", "--output", type=Path)
    parser.add_argument("--keep-unknown", action="store_true", help="leave unknown placeholders alone")
    args = parser.parse_args()

    try:
        cli = dict(item.split("=", 1) for item in args.values)
    except ValueError:
        parser.error("values must look like KEY=VALUE")
    data = json.loads(args.data.read_text(encoding="utf-8")) if args.data else {}
    values = dict(ChainMap(cli, data, {"today": date.today().isoformat()}))

    try:
        template = DottedTemplate(expand_loops(args.template.read_text(encoding="utf-8"), values))
        render = template.safe_substitute if args.keep_unknown else template.substitute
        text = render(Lookup(values))
    except KeyError as err:
        print(f"{args.template}: no value for {err}", file=sys.stderr)
        return 1
    except ValueError as err:
        print(f"{args.template}: {err}", file=sys.stderr)
        return 1
    if args.output:
        write_atomic(args.output, text)
        print(f"wrote {args.output}")
    else:
        sys.stdout.write(text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
