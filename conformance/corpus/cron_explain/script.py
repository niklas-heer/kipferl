#!/usr/bin/env python3
"""Explain a cron expression and list its next run times."""

from __future__ import annotations

import argparse
import calendar
import sys
from dataclasses import dataclass
from datetime import datetime, timedelta

ALIASES = {
    "@hourly": "0 * * * *",
    "@daily": "0 0 * * *",
    "@weekly": "0 0 * * 0",
    "@monthly": "0 0 1 * *",
    "@yearly": "0 0 1 1 *",
}
MONTHS = {name.lower(): i for i, name in enumerate(calendar.month_abbr) if name}
DAYS = {name: i for i, name in enumerate(("sun", "mon", "tue", "wed", "thu", "fri", "sat"))}


class CronError(ValueError):
    pass


@dataclass(frozen=True)
class Field:
    name: str
    low: int
    high: int
    names: dict[str, int] | None = None

    def number(self, text: str) -> int:
        if self.names and text.lower() in self.names:
            return self.names[text.lower()]
        try:
            value = int(text)
        except ValueError:
            raise CronError(f"{self.name}: {text!r} is not a number") from None
        if not self.low <= value <= self.high:
            raise CronError(f"{self.name}: {value} is not between {self.low} and {self.high}")
        return value

    def parse(self, text: str) -> frozenset[int]:
        values: set[int] = set()
        for part in text.split(","):
            body, _, step_text = part.partition("/")
            step = int(step_text) if step_text.isdigit() and int(step_text) else 1
            if step_text and not step_text.isdigit():
                raise CronError(f"{self.name}: bad step {step_text!r}")
            if body == "*":
                start, end = self.low, self.high
            elif "-" in body:
                start, end = map(self.number, body.split("-", 1))
                if start > end:
                    raise CronError(f"{self.name}: range {body} is backwards")
            else:
                start = self.number(body)
                end = self.high if step_text else start
            values.update(range(start, end + 1, step))
        return frozenset(values)


FIELDS = (
    Field("minute", 0, 59),
    Field("hour", 0, 23),
    Field("day of month", 1, 31),
    Field("month", 1, 12, MONTHS),
    Field("day of week", 0, 7, DAYS),
)


class Cron:
    def __init__(self, expression: str) -> None:
        self.parts = ALIASES.get(expression.strip().lower(), expression).split()
        if len(self.parts) != 5:
            raise CronError(f"expected 5 fields, got {len(self.parts)}")
        self.minute, self.hour, self.dom, self.month, dow = (
            field.parse(part) for field, part in zip(FIELDS, self.parts, strict=True)
        )
        self.dow = frozenset(d % 7 for d in dow)

    def matches_day(self, moment: datetime) -> bool:
        dom_ok = moment.day in self.dom
        dow_ok = moment.isoweekday() % 7 in self.dow
        # When both day fields are restricted, cron runs if either matches.
        if self.parts[2] != "*" and self.parts[4] != "*":
            return dom_ok or dow_ok
        return dom_ok and dow_ok

    def upcoming(self, start: datetime):
        moment = start.replace(second=0, microsecond=0) + timedelta(minutes=1)
        limit = start + timedelta(days=366 * 5)
        while moment < limit:
            if moment.month not in self.month or not self.matches_day(moment):
                moment = moment.replace(hour=0, minute=0) + timedelta(days=1)
            elif moment.hour not in self.hour:
                moment = moment.replace(minute=0) + timedelta(hours=1)
            else:
                if moment.minute in self.minute:
                    yield moment
                moment += timedelta(minutes=1)

    def describe(self) -> str:
        def listing(values, render=str):
            items = [render(v) for v in sorted(values)]
            return items[0] if len(items) == 1 else f"{', '.join(items[:-1])} and {items[-1]}"

        minute, hour, dom, month, dow = self.parts
        if len(self.minute) == 1 and len(self.hour) <= 4:
            time = "at " + listing(self.hour, lambda h: f"{h:02d}:{min(self.minute):02d}")
        elif minute == "*" and hour == "*":
            time = "every minute"
        else:
            when = "every minute" if minute == "*" else f"at minute {listing(self.minute)}"
            time = when + (" of every hour" if hour == "*" else f" during hour {listing(self.hour)}")
        days = []
        if dom != "*":
            days.append(f"on day {listing(self.dom)} of the month")
        if dow != "*":
            days.append(f"on {listing(self.dow, lambda d: calendar.day_name[(d - 1) % 7])}")
        text = f"{time} {' or '.join(days)}".rstrip()
        if month != "*":
            text += f" in {listing(self.month, lambda m: calendar.month_name[m])}"
        return text[0].upper() + text[1:] + "."


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("expression", help='for example "*/15 9-17 * * mon-fri"')
    parser.add_argument("-n", "--count", type=int, default=3)
    parser.add_argument("--from", dest="start", type=datetime.fromisoformat, default=None)
    args = parser.parse_args()
    try:
        cron = Cron(args.expression)
    except CronError as err:
        print(f"Invalid expression: {err}", file=sys.stderr)
        return 2
    print(cron.describe())
    runs = cron.upcoming(args.start or datetime.now())
    for _, run in zip(range(args.count), runs):
        print(f"  {run:%a %Y-%m-%d %H:%M}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
