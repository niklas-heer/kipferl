#!/usr/bin/env python3
"""Summarize a web server access log in combined format."""

from __future__ import annotations

import argparse
import json
import re
import statistics
import sys
from collections import Counter, defaultdict
from collections.abc import Iterable, Iterator
from dataclasses import asdict, dataclass
from datetime import datetime
from pathlib import Path

LINE_RE = re.compile(
    r'(?P<host>\S+) \S+ (?P<user>\S+) \[(?P<time>[^\]]+)\] '
    r'"(?P<method>[A-Z]+) (?P<path>\S+) [^"]*" (?P<status>\d{3}) (?P<size>\d+|-)'
    r'(?: "[^"]*" "(?P<agent>[^"]*)")?(?: (?P<duration>\d+\.\d+))?'
)


@dataclass(frozen=True, slots=True)
class Entry:
    host: str
    time: datetime
    method: str
    path: str
    status: int
    size: int
    duration: float | None

    @property
    def is_error(self) -> bool:
        return self.status >= 500


@dataclass
class Summary:
    requests: int
    skipped: int
    first: str
    last: str
    unique_hosts: int
    bytes_sent: int
    status_classes: dict[str, int]
    top_paths: list[tuple[str, int]]
    error_paths: list[tuple[str, int]]
    per_hour: dict[str, int]
    median_ms: float | None
    p95_ms: float | None


def parse(lines: Iterable[str], skipped: list[int]) -> Iterator[Entry]:
    for number, line in enumerate(lines, start=1):
        if not (match := LINE_RE.match(line)):
            if line.strip():
                skipped.append(number)
            continue
        yield Entry(
            host=match["host"],
            time=datetime.strptime(match["time"], "%d/%b/%Y:%H:%M:%S %z"),
            method=match["method"],
            path=match["path"].partition("?")[0],
            status=int(match["status"]),
            size=0 if match["size"] == "-" else int(match["size"]),
            duration=float(match["duration"]) if match["duration"] else None,
        )


def summarize(entries: list[Entry], skipped: int, top: int) -> Summary:
    per_hour: defaultdict[str, int] = defaultdict(int)
    for entry in entries:
        per_hour[f"{entry.time:%Y-%m-%d %H}:00"] += 1
    durations = [e.duration * 1000 for e in entries if e.duration is not None]
    return Summary(
        requests=len(entries),
        skipped=skipped,
        first=min(e.time for e in entries).isoformat(),
        last=max(e.time for e in entries).isoformat(),
        unique_hosts=len({e.host for e in entries}),
        bytes_sent=sum(e.size for e in entries),
        status_classes=dict(sorted(Counter(f"{e.status // 100}xx" for e in entries).items())),
        top_paths=Counter(e.path for e in entries).most_common(top),
        error_paths=Counter(e.path for e in entries if e.is_error).most_common(top),
        per_hour=dict(sorted(per_hour.items())),
        median_ms=round(statistics.median(durations), 1) if durations else None,
        p95_ms=round(statistics.quantiles(durations, n=20)[-1], 1) if len(durations) > 1 else None,
    )


def human_size(size: float) -> str:
    for unit in ("B", "KiB", "MiB"):
        if size < 1024:
            return f"{size:.0f} {unit}" if unit == "B" else f"{size:.1f} {unit}"
        size /= 1024
    return f"{size:.1f} GiB"


def print_report(summary: Summary) -> None:
    print(f"Requests:     {summary.requests:,} ({summary.skipped} lines skipped)")
    print(f"Period:       {summary.first} to {summary.last}")
    print(f"Unique hosts: {summary.unique_hosts}")
    print(f"Sent:         {human_size(summary.bytes_sent)}")
    if summary.median_ms is not None:
        print(f"Latency:      median {summary.median_ms} ms, p95 {summary.p95_ms} ms")
    print("\nStatus")
    for name, count in summary.status_classes.items():
        print(f"  {name}  {count:>5}  {count / summary.requests:6.1%}")
    for title, rows in (("Top paths", summary.top_paths), ("Server errors", summary.error_paths)):
        if rows:
            print(f"\n{title}")
            for path, count in rows:
                print(f"  {count:>5}  {path}")
    print("\nRequests per hour")
    peak = max(summary.per_hour.values())
    for hour, count in summary.per_hour.items():
        print(f"  {hour}  {'█' * round(count / peak * 30)} {count}")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("logfile", nargs="?", type=Path, help="log file (default: stdin)")
    parser.add_argument("-n", "--top", type=int, default=5, metavar="N", help="rows per ranking (default: %(default)s)")
    parser.add_argument("--json", action="store_true", help="print machine readable output")
    args = parser.parse_args()

    skipped: list[int] = []
    try:
        if args.logfile:
            with args.logfile.open(encoding="utf-8", errors="replace") as f:
                entries = list(parse(f, skipped))
        else:
            entries = list(parse(sys.stdin, skipped))
    except OSError as err:
        print(f"error: {err.strerror}: {err.filename}", file=sys.stderr)
        return 1
    if not entries:
        print("error: no log entries found", file=sys.stderr)
        return 1

    summary = summarize(entries, len(skipped), args.top)
    if args.json:
        print(json.dumps(asdict(summary), indent=2))
    else:
        print_report(summary)
    return 0


if __name__ == "__main__":
    sys.exit(main())
