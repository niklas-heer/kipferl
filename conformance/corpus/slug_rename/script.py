#!/usr/bin/env python3
"""Rename files to clean, URL friendly names. Can undo the last run."""

import argparse
import json
import re
import string
import sys
import unicodedata
from pathlib import Path

JOURNAL = ".slug_rename.json"
SPECIAL = str.maketrans({"ä": "ae", "ö": "oe", "ü": "ue", "ß": "ss", "æ": "ae", "ø": "o", "&": " and "})
ALLOWED = set(string.ascii_lowercase + string.digits + "-_.")


def slugify(name: str, separator: str = "-") -> str:
    text = unicodedata.normalize("NFC", name).lower().translate(SPECIAL)
    text = unicodedata.normalize("NFKD", text)
    text = re.sub(r"[\s,;()\[\]]+", separator, text)
    text = "".join(c for c in text if c in ALLOWED)
    text = re.sub(rf"{re.escape(separator)}{{2,}}", separator, text)
    return text.strip(separator + ".")


def plan(folder: Path, separator: str) -> dict[str, str]:
    names = sorted(p.name for p in folder.iterdir() if p.is_file() and not p.name.startswith("."))
    taken = set(names)
    result: dict[str, str] = {}
    for name in names:
        path = Path(name)
        stem = slugify(path.stem, separator) or "unnamed"
        suffix = path.suffix.lower()
        new = stem + suffix
        if new == name:
            continue
        number = 2
        while new in taken:
            new = f"{stem}{separator}{number}{suffix}"
            number += 1
        taken.add(new)
        result[name] = new
    return result


def undo(folder: Path) -> int:
    journal = folder / JOURNAL
    try:
        renames = json.loads(journal.read_text(encoding="utf-8"))
    except FileNotFoundError:
        print("Nothing to undo.", file=sys.stderr)
        return 1
    for old, new in reversed(renames.items()):
        (folder / new).rename(folder / old)
        print(f"{new} -> {old}")
    journal.unlink()
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    parser.add_argument("-n", "--dry-run", action="store_true")
    parser.add_argument("-s", "--separator", default="-", choices=["-", "_"])
    parser.add_argument("--undo", action="store_true", help="revert the last run")
    args = parser.parse_args()

    if not args.folder.is_dir():
        parser.exit(2, f"{args.folder} is not a directory\n")
    if args.undo:
        return undo(args.folder)

    renames = plan(args.folder, args.separator)
    width = max((len(repr(old)) for old in renames), default=0)
    for old, new in renames.items():
        print(f"{old!r:{width}} -> {new}")
    if renames and not args.dry_run:
        for old, new in renames.items():
            (args.folder / old).rename(args.folder / new)
        (args.folder / JOURNAL).write_text(json.dumps(renames, ensure_ascii=False, indent=1), encoding="utf-8")
    print(f"{len(renames)} files {'would be ' if args.dry_run else ''}renamed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
