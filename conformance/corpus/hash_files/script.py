#!/usr/bin/env python3
"""Hash many files in parallel, and verify them later against a manifest."""

from __future__ import annotations

import argparse
import hashlib
import os
import sys
import threading
from collections import Counter
from concurrent.futures import ThreadPoolExecutor, as_completed
from enum import StrEnum
from pathlib import Path


class Status(StrEnum):
    OK = "ok"
    CHANGED = "changed"
    MISSING = "missing"
    NEW = "new"


class Progress:
    """Thread safe byte counter."""

    def __init__(self) -> None:
        self._lock = threading.Lock()
        self.files = 0
        self.bytes = 0

    def add(self, size: int) -> None:
        with self._lock:
            self.files += 1
            self.bytes += size


def file_hash(path: Path, algorithm: str, progress: Progress) -> str:
    with path.open("rb") as f:
        digest = hashlib.file_digest(f, algorithm)
        progress.add(f.tell())
    return digest.hexdigest()


def collect(paths: list[Path]) -> list[Path]:
    found: set[Path] = set()
    for path in paths:
        if path.is_dir():
            found.update(p for p in path.rglob("*") if p.is_file())
        else:
            found.add(path)
    return sorted(found)


def hash_all(files: list[Path], algorithm: str, workers: int, progress: Progress) -> tuple[dict[str, str], list[str]]:
    hashes: dict[str, str] = {}
    errors: list[str] = []
    with ThreadPoolExecutor(max_workers=workers, thread_name_prefix="hash") as pool:
        futures = {pool.submit(file_hash, path, algorithm, progress): path for path in files}
        for future in as_completed(futures):
            path = futures[future]
            if error := future.exception():
                errors.append(f"{path}: {getattr(error, 'strerror', None) or error}")
            else:
                hashes[path.as_posix()] = future.result()
    return dict(sorted(hashes.items())), sorted(errors)


def read_manifest(path: Path) -> dict[str, str]:
    entries = {}
    for number, line in enumerate(path.read_text().splitlines(), 1):
        digest, sep, name = line.partition("  ")
        if not sep:
            raise ValueError(f"{path}:{number}: malformed line")
        entries[name] = digest
    return entries


def compare(old: dict[str, str], new: dict[str, str]):
    for name in sorted(old | new):
        if name not in new:
            yield Status.MISSING, name
        elif name not in old:
            yield Status.NEW, name
        else:
            yield Status.OK if old[name] == new[name] else Status.CHANGED, name


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("paths", nargs="+", type=Path)
    parser.add_argument("-a", "--algorithm", default="sha256", choices=sorted(["md5", "sha1", "sha256", "blake2b", "sha3_256"]))
    parser.add_argument("-j", "--jobs", type=int, default=min(8, (os.cpu_count() or 1) + 4))
    parser.add_argument("-c", "--check", type=Path, metavar="MANIFEST")
    parser.add_argument("-o", "--output", type=Path)
    args = parser.parse_args()

    progress = Progress()
    hashes, errors = hash_all(collect(args.paths), args.algorithm, args.jobs, progress)
    for error in errors:
        print(f"error: {error}", file=sys.stderr)

    if args.check:
        try:
            manifest = read_manifest(args.check)
        except (OSError, ValueError) as err:
            sys.exit(f"error: {err}")
        counts: Counter[Status] = Counter()
        for status, name in compare(manifest, hashes):
            counts[status] += 1
            if status is not Status.OK:
                print(f"{status:<8} {name}")
        print(", ".join(f"{counts[status]} {status}" for status in Status))
        return int(counts.total() != counts[Status.OK] or bool(errors))

    text = "".join(f"{digest}  {name}\n" for name, digest in hashes.items())
    if args.output:
        args.output.write_text(text)
    else:
        sys.stdout.write(text)
    print(f"{progress.files} files, {progress.bytes} bytes", file=sys.stderr)
    return int(bool(errors))


if __name__ == "__main__":
    sys.exit(main())
