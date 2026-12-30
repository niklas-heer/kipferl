#!/usr/bin/env python3
"""Create a compressed backup of a directory and delete old backups.

Backups are named NAME-YYYYmmdd-HHMMSS.tar.gz. The newest backup of each of
the last DAYS days and of each of the last MONTHS months is kept.
"""

from __future__ import annotations

import argparse
import logging
import re
import shutil
import sys
import tarfile
import tempfile
from datetime import datetime
from pathlib import Path

STAMP = "%Y%m%d-%H%M%S"
logger = logging.getLogger(__name__)


class Backup:
    def __init__(self, path: Path, when: datetime) -> None:
        self.path = path
        self.when = when

    def __repr__(self) -> str:
        return f"<Backup {self.path.name}>"

    @classmethod
    def find(cls, folder: Path, name: str) -> list[Backup]:
        pattern = re.compile(re.escape(name) + r"-(\d{8}-\d{6})\.tar\.gz")
        found = [
            cls(path, datetime.strptime(match[1], STAMP))
            for path in folder.iterdir()
            if (match := pattern.fullmatch(path.name))
        ]
        return sorted(found, key=lambda b: b.when, reverse=True)


def create(source: Path, folder: Path, now: datetime, exclude: list[str]) -> tuple[Path, int]:
    target = folder / f"{source.name}-{now:{STAMP}}.tar.gz"
    if target.exists():
        raise FileExistsError(f"{target} already exists")
    count = 0

    def keep(info: tarfile.TarInfo) -> tarfile.TarInfo | None:
        nonlocal count
        if any(Path(info.name).match(pattern) for pattern in exclude):
            logger.debug("excluded %s", info.name)
            return None
        info.uid = info.gid = 0
        info.uname = info.gname = ""
        count += info.isfile()
        return info

    with tempfile.TemporaryDirectory(dir=folder) as tmp:
        partial = Path(tmp) / "partial.tar.gz"
        with tarfile.open(partial, "w:gz", compresslevel=6) as archive:
            archive.add(source, arcname=source.name, filter=keep)
        shutil.move(partial, target)
    return target, count


def to_delete(backups: list[Backup], days: int, months: int) -> list[Backup]:
    keep: set[Path] = set()
    for limit, fmt in ((days, "%Y-%m-%d"), (months, "%Y-%m")):
        newest: dict[str, Backup] = {}
        for backup in backups:
            newest.setdefault(backup.when.strftime(fmt), backup)
        keep |= {backup.path for backup in list(newest.values())[:limit]}
    return [backup for backup in backups if backup.path not in keep]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("source", type=Path)
    parser.add_argument("folder", type=Path, help="where backups are stored")
    parser.add_argument("--days", type=int, default=7)
    parser.add_argument("--months", type=int, default=6)
    parser.add_argument("--exclude", action="append", default=[])
    parser.add_argument("--dry-run", action=argparse.BooleanOptionalAction, default=False)
    parser.add_argument("--now", type=lambda s: datetime.strptime(s, STAMP), default=datetime.now(), help=argparse.SUPPRESS)
    parser.add_argument("--verbose", "-v", action="store_true")
    args = parser.parse_args()
    logging.basicConfig(level=logging.DEBUG if args.verbose else logging.INFO, format="%(levelname).1s %(message)s", stream=sys.stdout)

    if not args.source.is_dir():
        logger.error("%s is not a directory", args.source)
        return 1
    args.folder.mkdir(parents=True, exist_ok=True)
    if args.dry_run:
        logger.info("would back up %s", args.source)
    else:
        try:
            target, count = create(args.source, args.folder, args.now, args.exclude)
        except OSError as err:
            logger.error("backup failed: %s", err)
            return 1
        logger.info("created %s with %d files", target.name, count)

    for backup in to_delete(Backup.find(args.folder, args.source.name), args.days, args.months):
        if args.dry_run:
            logger.info("would delete %r", backup)
        else:
            backup.path.unlink()
            logger.info("deleted %s", backup.path.name)
    return 0


if __name__ == "__main__":
    sys.exit(main())
