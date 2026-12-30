"""Compare two sets of matrix answers and print the differences by cause."""

import collections
import re
from typing import NamedTuple

from . import matrix, matrix_causes
from .compare import ADDRESS
from .matrix_causes import Difference

KINDS = {"S": "raises", "E": "raises", "C": "compile", "V": "novalue", "K": "dies"}


class Found(NamedTuple):
    row: matrix.Row
    column: int
    cause: str
    difference: Difference


def kind_of(python: str, kipferl: str) -> str | None:
    """How the second answer differs, or None.

    The type of an exception is compared, its text is not. The texts differ so often that they would bury every wrong result. other_texts()
    finds them, status.json counts them, and `matrix --texts` lists them.
    """
    if python[0] == "X":  # not tried, see matrix.excluded()
        return None
    (left, _, left_text), (right, _, right_text) = python.partition("\x1d"), kipferl.partition("\x1d")
    if right[0] == "K":
        return "dies"
    if left[0] == right[0] == "R":
        if ADDRESS.sub("", left_text) != ADDRESS.sub("", right_text):
            return "value"
        return None if left == right else "type"
    if left[0] == "R":
        return KINDS[right[0]]
    if right[0] == "R":
        return "accepts"
    if right[0] == "V" != left[0]:
        return "novalue"
    if left[1:] != right[1:]:
        return "other error"
    return "later" if {left[0], right[0]} == {"E", "S"} else None


def same_exception(python: str, kipferl: str) -> bool:
    return python[0] in "ECS" and python.partition("\x1d")[0] == kipferl.partition("\x1d")[0]


def other_texts(tables: list[matrix.Table], python: dict, kipferl: dict) -> tuple[int, dict[tuple[str, str], list[Difference]]]:
    """How many combinations raise the same type of exception, and those of them whose text differs, grouped by the wording."""
    wording = lambda text: re.sub(r"'[^']*'|\d+", "_", text)
    count, groups = 0, collections.defaultdict(list)
    for row, expected in python.items():
        for column, (left, right) in enumerate(zip(expected, kipferl[row])):
            if same_exception(left, right):
                count += 1
                one, two = ADDRESS.sub("", left.partition("\x1d")[2]), ADDRESS.sub("", right.partition("\x1d")[2])
                if one != two:
                    template = "; ".join(tables[row.table].template.split("\n"))
                    groups[wording(one), wording(two)].append(Difference(template, tuple(tables[row.table].labels(row.index, column)), "text", readable(left), readable(right)))
    return count, groups


def report_texts(count: int, groups: dict[tuple[str, str], list[Difference]], limit: int) -> list[str]:
    different = sum(map(len, groups.values()))
    lines = [f"{count:,} combinations raise the same type of exception. The text differs in {different:,} of them, in {len(groups):,} wordings."]
    for items in sorted(groups.values(), key=len, reverse=True)[:limit]:
        first = items[0]
        values = ", ".join(f"{letter} = {label}" for letter, label in zip("xyzw", first.labels))
        lines += [f"\n{len(items):,} combinations, such as {first.labels[0] if first.template == 'CALL' else f'{first.template}   with {values}'}", f"      CPython  {first.python}", f"      Kipferl  {first.kipferl}"]
    return lines


def readable(answer: str) -> str:
    kind, _, text = answer.partition("\x1d")
    text = ADDRESS.sub("0x...", text)
    if kind[0] == "R":
        return f"{kind[1:]}: {text}"
    return f"{kind[1:]} {text}".strip() + (", but only when the result is read" if kind[0] == "S" else "")


def compare(tables: list[matrix.Table], python: dict, kipferl: dict) -> list[Found]:
    found = []
    for row, expected in python.items():
        table = tables[row.table]
        if len(expected) != len(kipferl[row]):
            raise SystemExit(f"the two runs gave a different number of answers for {table.template!r}")
        for column, (left, right) in enumerate(zip(expected, kipferl[row])):
            kind = kind_of(left, right)
            if kind:
                labels = tuple(table.labels(row.index, column))
                template = "; ".join(table.template.split("\n"))
                difference = Difference(template, labels, kind, left.replace("\x1d", " "), right.replace("\x1d", " "))
                found.append(Found(row, column, matrix_causes.cause_of(difference), difference._replace(python=readable(left), kipferl=readable(right))))
    return found


def select(tables: list[matrix.Table], forms: list[str], value: str | None) -> list[matrix.Table]:
    """The tables whose construct contains one of the forms, reduced to the values that contain a text."""
    found = []
    for table in tables:
        if table.template == "CALL":
            labels = tuple(label for label in table.axes[0] if (not forms or any(form in label for form in forms)) and (not value or value in label))
            if labels:
                found.append(table._replace(axes=(labels,)))
        elif not forms or any(form in table.template for form in forms):
            if not value:
                found.append(table)
                continue
            for index, axis in enumerate(table.axes):  # the value at each place, with every partner
                labels = tuple(label for label in axis if value in label)
                if labels:
                    found.append(table._replace(axes=(*table.axes[:index], labels, *table.axes[index + 1 :])))
    return found


def report(found: list[Found], examples: int, only: str | None = None) -> list[str]:
    """The differences by cause, with examples from different constructs. Values that the runtime cannot make come last, in one line each."""
    groups: dict[str, list[Difference]] = collections.defaultdict(list)
    no_value: collections.Counter = collections.Counter()
    for item in found:
        if item.difference.kind == "novalue" and item.cause != only:
            no_value[item.cause] += 1
        else:
            groups[item.cause].append(item.difference)
    order = [matrix_causes.NEW, *(cause.key for likely in matrix_causes.LIKELY for cause in matrix_causes.CAUSES if cause.likely == likely)]
    lines = []
    for key in order:
        if key not in groups or only and key != only:
            continue
        cause = matrix_causes.cause(key)
        about = f"{cause.about} [{cause.likely}]" if cause else "NOT EXPLAINED YET: no rule in harness/matrix_causes.py knows these"
        lines.append(f"\n{key}: {about}")
        lines.append(f"  {len(groups[key])} combinations; " + (f"recorded in {', '.join(cause.cases)}" if cause and cause.cases else "no case records it"))
        shown: collections.Counter = collections.Counter()
        for difference in groups[key]:
            if shown[difference.template] or sum(shown.values()) == examples:
                continue
            shown[difference.template] += 1
            values = ", ".join(f"{letter} = {label}" for letter, label in zip("xyzw", difference.labels))
            if ": " in difference.template and difference.kind != "novalue" or difference.template == "program":
                values = ", ".join(difference.labels)
            lines.append("  " + (difference.labels[0] if difference.template == "CALL" else difference.template + (f"   with {values}" if values else "")))
            lines.append(f"      CPython  {difference.python[:140]}\n      Kipferl  {difference.kipferl[:140]}")
    if no_value and not only:
        lines.append("\nNot comparable, because Kipferl cannot make one of the values:")
        lines += [f"  {count} combinations: {cause.about if (cause := matrix_causes.cause(key)) else 'not explained yet'}" for key, count in no_value.most_common()]
    return lines
