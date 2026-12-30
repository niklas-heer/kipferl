#!/usr/bin/env python3
"""Turn a CSV export of bank transactions into a monthly report."""

import argparse
import csv
import re
import sys
from collections import defaultdict
from dataclasses import dataclass
from datetime import date, datetime
from decimal import ROUND_HALF_UP, Decimal, InvalidOperation
from pathlib import Path
from typing import Iterable

CENT = Decimal("0.01")
RULES = [
    (re.compile(r"rent|landlord", re.I), "Housing"),
    (re.compile(r"market|bakery|grocer", re.I), "Food"),
    (re.compile(r"\b(train|bus|taxi)\b", re.I), "Transport"),
    (re.compile(r"salary", re.I), "Income"),
]


@dataclass(frozen=True)
class Transaction:
    day: date
    text: str
    amount: Decimal

    @property
    def month(self) -> str:
        return self.day.strftime("%Y-%m")

    @property
    def category(self) -> str:
        return next((name for rule, name in RULES if rule.search(self.text)), "Other")


def parse_amount(text: str) -> Decimal:
    """Accept 1,234.50 as well as 1.234,50 and a trailing currency sign."""
    cleaned = text.strip().rstrip("€$ ").replace(" ", "")
    if re.search(r",\d{1,2}$", cleaned):
        cleaned = cleaned.replace(".", "").replace(",", ".")
    try:
        return Decimal(cleaned.replace(",", ""))
    except InvalidOperation:
        raise ValueError(f"invalid amount {text!r}") from None


def parse_day(text: str) -> date:
    for fmt in ("%Y-%m-%d", "%d.%m.%Y", "%m/%d/%Y"):
        try:
            return datetime.strptime(text, fmt).date()
        except ValueError:
            continue
    raise ValueError(f"invalid date {text!r}")


def read(path: Path) -> list[Transaction]:
    transactions = []
    with open(path, newline="", encoding="utf-8") as f:
        sample = f.read(1024)
        f.seek(0)
        dialect = csv.Sniffer().sniff(sample, delimiters=",;\t")
        for row in csv.DictReader(f, dialect=dialect):
            try:
                transactions.append(Transaction(parse_day(row["date"]), row["text"].strip(), parse_amount(row["amount"])))
            except ValueError as err:
                print(f"{path.name}: skipped row: {err}", file=sys.stderr)
    return transactions


def money(value: Decimal) -> str:
    return f"{value.quantize(CENT, rounding=ROUND_HALF_UP):>12,}"


def report(transactions: Iterable[Transaction], budget: dict[str, Decimal]) -> bool:
    months: dict[str, dict[str, Decimal]] = defaultdict(lambda: defaultdict(Decimal))
    for t in transactions:
        months[t.month][t.category] += t.amount
    within_budget = True
    for month, categories in sorted(months.items()):
        print(f"{datetime.strptime(month, '%Y-%m'):%B %Y}")
        for name, total in sorted(categories.items(), key=lambda kv: kv[1]):
            mark = ""
            if name in budget and -total > budget[name]:
                within_budget = False
                mark = f"  over budget by {-total - budget[name]:.2f}"
            print(f"  {name:<10}{money(total)}{mark}")
        income = sum((v for v in categories.values() if v > 0), Decimal())
        balance = sum(categories.values(), Decimal(0))
        rate = f" ({balance / income:.1%} saved)" if income else ""
        print(f"  {'Balance':<10}{money(balance)}{rate}\n")
    return within_budget


def budget_item(text: str) -> tuple[str, Decimal]:
    name, _, limit = text.partition("=")
    try:
        return name.capitalize(), Decimal(limit)
    except InvalidOperation:
        raise argparse.ArgumentTypeError(f"{text!r} should look like Food=200")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("files", nargs="+", type=Path)
    parser.add_argument("--budget", type=budget_item, action="extend", nargs="+", default=[], metavar="NAME=LIMIT")
    parser.add_argument("--largest", type=int, metavar="N", help="also show the N largest expenses")
    args = parser.parse_args()

    transactions = [t for path in args.files for t in read(path)]
    if not transactions:
        print("No transactions.", file=sys.stderr)
        return 1
    ok = report(transactions, dict(args.budget))
    if args.largest:
        print("Largest expenses")
        for t in sorted(transactions, key=lambda t: (t.amount, t.day))[: args.largest]:
            print(f"  {t.day:%d %b}  {money(t.amount)}  {t.text:.20}")
    return 0 if ok else 3


if __name__ == "__main__":
    raise SystemExit(main())
