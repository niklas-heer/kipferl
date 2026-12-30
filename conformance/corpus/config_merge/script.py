#!/usr/bin/env python3
"""Merge configuration files (TOML, JSON, INI) and print the result.

Later files win. Values can be overridden with --set section.key=value.
"""

from __future__ import annotations

import argparse
import configparser
import json
import os
import sys
import tomllib
from collections.abc import Mapping
from functools import reduce
from pathlib import Path
from typing import Any

type Config = dict[str, Any]


def guess(text: str) -> Any:
    try:
        return json.loads(text)
    except ValueError:
        return text


def load_ini(path: Path) -> Config:
    parser = configparser.ConfigParser(interpolation=configparser.BasicInterpolation())
    with path.open() as f:
        parser.read_file(f)
    return {section: {key: guess(value) for key, value in parser[section].items()} for section in parser.sections()}


LOADERS = {
    ".toml": lambda path: tomllib.loads(path.read_text(encoding="utf-8")),
    ".json": lambda path: json.loads(path.read_text(encoding="utf-8")),
    ".ini": load_ini,
    ".cfg": load_ini,
}


def deep_merge(base: Mapping[str, Any], extra: Mapping[str, Any]) -> Config:
    merged = dict(base)
    for key, value in extra.items():
        if isinstance(value, Mapping) and isinstance(merged.get(key), Mapping):
            merged[key] = deep_merge(merged[key], value)
        elif key.endswith("+") and isinstance(value, list):
            # "plugins+" extends the list instead of replacing it
            merged[key[:-1]] = [*merged.get(key[:-1], []), *value]
        else:
            merged[key] = value
    return merged


def nested(dotted: str, value: Any) -> Config:
    return reduce(lambda inner, key: {key: inner}, reversed(dotted.split(".")), value)


def from_env(prefix: str) -> Config:
    result: Config = {}
    for name, value in sorted(os.environ.items()):
        if name.startswith(prefix + "__"):
            path = name[len(prefix) + 2:].lower().replace("__", ".")
            result = deep_merge(result, nested(path, guess(value)))
    return result


def flatten(config: Mapping[str, Any], prefix: str = ""):
    for key, value in config.items():
        name = f"{prefix}{key}"
        if isinstance(value, Mapping) and value:
            yield from flatten(value, name + ".")
        else:
            yield name, value


def assignment(text: str) -> tuple[str, Any]:
    key, sep, value = text.partition("=")
    if not sep or not all(key.split(".")):
        raise argparse.ArgumentTypeError(f"expected key=value, got {text!r}")
    return key, guess(value)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    parser.add_argument("files", nargs="+", type=Path)
    parser.add_argument("--set", dest="overrides", action="append", type=assignment, default=[], metavar="KEY=VALUE")
    parser.add_argument("--env-prefix", metavar="PREFIX", help="read PREFIX__SECTION__KEY variables")
    parser.add_argument("--flat", action="store_true", help="print one key per line")
    parser.add_argument("--get", metavar="KEY", help="print a single value")
    args = parser.parse_args()

    config: Config = {}
    for path in args.files:
        loader = LOADERS.get(path.suffix.lower())
        if loader is None:
            parser.error(f"unsupported file type: {path.name}")
        try:
            config = deep_merge(config, loader(path))
        except (tomllib.TOMLDecodeError, json.JSONDecodeError, configparser.Error) as err:
            print(f"{path}: {type(err).__name__}: {err}", file=sys.stderr)
            return 1
        except OSError as err:
            print(f"{path}: {err.strerror}", file=sys.stderr)
            return 1
    if args.env_prefix:
        config = deep_merge(config, from_env(args.env_prefix))
    for key, value in args.overrides:
        config = deep_merge(config, nested(key, value))

    if args.get:
        try:
            print(reduce(lambda node, key: node[key], args.get.split("."), config))
        except (KeyError, TypeError):
            print(f"no such key: {args.get}", file=sys.stderr)
            return 1
    elif args.flat:
        for key, value in flatten(config):
            print(f"{key} = {json.dumps(value, default=str)}")
    else:
        print(json.dumps(config, indent=2, default=str, sort_keys=True))
    return 0


if __name__ == "__main__":
    sys.exit(main())
