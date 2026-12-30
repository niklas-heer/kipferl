#!/usr/bin/env python3
"""Print an agenda from iCalendar files."""

from __future__ import annotations

import argparse
import sys
from collections.abc import Iterator
from dataclasses import dataclass, field
from datetime import date, datetime, time, timedelta, timezone
from itertools import groupby
from pathlib import Path
from zoneinfo import ZoneInfo, ZoneInfoNotFoundError

STEP = {"DAILY": timedelta(days=1), "WEEKLY": timedelta(weeks=1)}


@dataclass(order=True)
class Event:
    start: datetime
    end: datetime
    title: str = field(compare=False)
    location: str = field(default="", compare=False)
    all_day: bool = field(default=False, compare=False)


def unfold(text: str) -> Iterator[str]:
    """Join continuation lines, which start with a space or tab."""
    current = ""
    for line in text.splitlines():
        if line[:1] in (" ", "\t"):
            current += line[1:]
        else:
            if current:
                yield current
            current = line
    if current:
        yield current


def unescape(value: str) -> str:
    return value.replace("\\n", " ").replace("\\,", ",").replace("\\;", ";").replace("\\\\", "\\")


def parse_time(value: str, params: dict[str, str], zone: ZoneInfo) -> tuple[datetime, bool]:
    if params.get("VALUE") == "DATE" or len(value) == 8:
        day = datetime.strptime(value, "%Y%m%d").date()
        return datetime.combine(day, time.min, tzinfo=zone), True
    if value.endswith("Z"):
        moment = datetime.strptime(value, "%Y%m%dT%H%M%SZ").replace(tzinfo=timezone.utc)
    else:
        source = ZoneInfo(params["TZID"]) if "TZID" in params else zone
        moment = datetime.strptime(value, "%Y%m%dT%H%M%S").replace(tzinfo=source)
    return moment.astimezone(zone), False


def read_events(path: Path, zone: ZoneInfo) -> Iterator[tuple[Event, dict[str, str]]]:
    props: dict[str, tuple[dict[str, str], str]] | None = None
    for line in unfold(path.read_text(encoding="utf-8")):
        head, _, value = line.partition(":")
        name, *raw = head.split(";")
        params = dict(item.split("=", 1) for item in raw)
        match name.upper(), value:
            case "BEGIN", "VEVENT":
                props = {}
            case "END", "VEVENT":
                assert props is not None
                start, all_day = parse_time(props["DTSTART"][1], props["DTSTART"][0], zone)
                if "DTEND" in props:
                    end, _ = parse_time(props["DTEND"][1], props["DTEND"][0], zone)
                else:
                    end = start + timedelta(days=1 if all_day else 0)
                title = unescape(props.get("SUMMARY", ({}, "(no title)"))[1])
                location = unescape(props.get("LOCATION", ({}, ""))[1])
                rule = dict(part.split("=") for part in props["RRULE"][1].split(";")) if "RRULE" in props else {}
                yield Event(start, end, title, location, all_day), rule
                props = None
            case _ if props is not None:
                props[name.upper()] = (params, value)


def occurrences(event: Event, rule: dict[str, str], until: datetime) -> Iterator[Event]:
    if rule.get("FREQ") not in STEP:
        yield event
        return
    step = STEP[rule["FREQ"]] * int(rule.get("INTERVAL", 1))
    count = int(rule.get("COUNT", 1000))
    start, length = event.start, event.end - event.start
    while start < until and count > 0:
        yield Event(start, start + length, event.title, event.location, event.all_day)
        start += step
        count -= 1


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("files", nargs="+", type=Path)
    parser.add_argument("--from", dest="first", type=date.fromisoformat, default=date.today(), metavar="DATE")
    parser.add_argument("--days", type=int, default=7)
    parser.add_argument("--tz", default="UTC")
    args = parser.parse_args()
    try:
        zone = ZoneInfo(args.tz)
    except ZoneInfoNotFoundError:
        parser.error(f"unknown time zone {args.tz!r}")

    begin = datetime.combine(args.first, time.min, zone)
    finish = begin + timedelta(days=args.days)
    events = []
    for path in args.files:
        try:
            for event, rule in read_events(path, zone):
                events += [e for e in occurrences(event, rule, finish) if e.end > begin and e.start < finish]
        except (KeyError, ValueError) as err:
            print(f"{path}: cannot parse event: {err}", file=sys.stderr)
            return 1
    for day, group in groupby(sorted(events), key=lambda e: e.start.date()):
        print(f"{day:%A, %d %B %Y} (week {day.isocalendar().week})")
        for event in group:
            when = "all day    " if event.all_day else f"{event.start:%H:%M}-{event.end:%H:%M}"
            place = f" @ {event.location}" if event.location else ""
            print(f"  {when}  {event.title}{place}")
    print(f"{len(events)} events")
    return 0


if __name__ == "__main__":
    sys.exit(main())
