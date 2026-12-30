"""What does a difference do to a program: another result, an error, or only another message?

An error is easy to notice. Another result is not, so STATUS.md and the website show those differences first and by themselves. The four sources
are the special methods (hooks.py), the causes of different names (differences.py), the known failures of cases, and the matrix.
"""

import re
from typing import NamedTuple

from . import hooks
from .differences import ACCEPTS, ERROR, RESULT, UNKNOWN, Cause, by_case, from_status, open_reasons

MESSAGE = "message"
RAISES = re.compile(r"[\w.]*(?:Error|Exception|Exit|Interrupt|Iteration)\b")
# Code inside a sentence. Without backticks, Markdown reads __del__ as bold text and MDX reads {} as a program.
CODE = re.compile(r"(?<![\w`])(?:(?:'[^' ]+'|\{\}|\w[\w.]*(?:\[\w*\])?)(?:\.\w+)*\((?:[^()]|\([^()]*\))*\)(?:\(\)|\.\w+)*|[\w.]*__\w+__(?:\.py)?|[\w.]*\w_\w+|\\N\{\w*\}|\{\}[\w.]*|<[^<>]+>|[\w.]*\w\.[a-zA-Z]\w+|\w+\[\w*\]|\w+=\w*|\*args|except\*|:=)")


class Row(NamedTuple):
    effect: str
    place: str  # hooks, names, cases or matrix
    about: str
    detail: str
    links: list[str] = []


def prose(text: str) -> str:
    return text if "`" in text else CODE.sub(lambda match: f"`{match[0]}`", text)


def of_case(fails_as: str) -> str:
    """The recorded signature starts with the exception if one stopped the case."""
    return ERROR if RAISES.match(fails_as) else MESSAGE if fails_as.startswith("stderr ") else RESULT


def of_matrix(example: dict) -> str:
    raises = lambda text: RAISES.match(text) or "then NameError" in text or "only when the result is read" in text
    return ERROR if raises(example["kipferl"]) else ACCEPTS if raises(example["cpython"]) else RESULT


def rows(status: dict, causes: dict[str, Cause]) -> list[Row]:
    found, told = [], set()
    for effect in (RESULT, ERROR):
        for about, names, cases in hooks.by_reason(status.get("hooks", {}), hooks.DIFFERENT if effect == RESULT else hooks.REFUSED):
            told |= set(cases)
            found.append(Row(effect, "hooks", about, ", ".join(f"`{name}`" for name in names), cases))
    different = from_status(status)
    for cause in causes.values():
        names = sorted(name.removeprefix("builtins.") for name, reasons in cause.names.items() if set(reasons) & set(different.get(name, [])))
        if names:
            shown = ", ".join(f"`{name}`" for name in names[:3]) + (f" and {len(names) - 3} more" if len(names) > 3 else "")
            found.append(Row(cause.effect, "names", cause.about, f"{shown}. {prose(cause.wrong_result)}" if cause.wrong_result else shown))
    for name, entry in sorted(status["cases"].items()):
        for tags, known in entry.get("known_failures", {}).items():
            where = "" if tags == "all" else " (only in the Linux release files)" if tags == "musl" else f" (only {tags})"
            if name not in told:
                found.append(Row(of_case(known["fails_as"]), "cases", known["reason"] + where, f"`` {known['fails_as'][:110]} ``", [name]))
    for cause in status.get("matrix", {}).get("causes", {}).values():
        if not cause["cases"]:  # otherwise the case is in the list already
            lines = [line for line in cause["example"]["code"].split("\n") if line]
            found.append(Row(of_matrix(cause["example"]), "matrix", cause["about"], "<br>".join(f"`` {line} ``" for line in lines)))
    merged: dict[tuple, Row] = {}  # several cases can have one reason
    for row in found:
        first = merged.setdefault(row[:3], row)
        merged[row[:3]] = first._replace(links=list(dict.fromkeys([*first.links, *row.links])))
    return list(merged.values())


def total(found: list[Row]) -> dict[str, int]:
    return {effect: sum(row.effect == effect for row in found) for effect in (RESULT, ERROR, MESSAGE)}


TITLES = {
    RESULT: ("Gives another result", ["These raise no error: a program goes on with another value than under CPython. Read this list before you port a script."]),
    ERROR: ("Not supported, raises an error", ["A program stops here, so nobody gets a wrong result."]),
    MESSAGE: ("Shows another message", ["The program does the same. A warning or a traceback reads differently."]),
    ACCEPTS: ("Accepts more than CPython", ["CPython refuses these calls, so a script that works under CPython cannot notice."]),
    UNKNOWN: ("Not compared", ["The harness could not decide whether these names are the same. Each group has a reason."]),
}
PLACES = {
    "hooks": ("Special methods that a class defines", "Special methods"),
    "names": ("Names of modules and built-in names", "Names"),
    "cases": ("Behaviours", "It shows as"),
    "matrix": ("The core of the language", "Example"),
}


def render(status: dict, causes: dict[str, Cause]) -> list[str]:
    """The first part of STATUS.md after the summary."""
    everything, lines = rows(status, causes), []
    cell = lambda text: text.replace("|", "\\|")
    for effect, (title, about) in TITLES.items():
        chosen = [row for row in everything if row.effect == effect]
        if not chosen:
            continue
        lines += [f"## {title}", "", *about, ""]
        for place, (heading, column) in PLACES.items():
            here = [row for row in chosen if row.place == place]
            if here:
                lines += [f"### {heading}", "", f"| What differs | {column} | Case |", "| --- | --- | --- |"]
                lines += [f"| {cell(prose(row.about))} | {cell(row.detail)} | {', '.join(f'[{name.rpartition("/")[2]}](cases/{name}.py)' for name in row.links)} |" for row in here]
                lines.append("")
    different, cases = [name for name, entry in status["symbols"].items() if entry["status"] == "different"], by_case(status)
    lines += [f"{len(different)} names are `different`. {len(cases)} of them only because of a behaviour above, the others have a cause in [differences.toml](differences.toml).", ""]
    if missing := sorted({name for name, _ in open_reasons(from_status(status), causes)}):
        lines += [f"Without a cause ({len(missing)}): " + ", ".join(f"`{name}`" for name in missing) + ".", ""]
    return lines[:-1]


PAGE_URL = "https://github.com/niklas-heer/kipferl/blob/main/conformance/STATUS.md"


def for_mdx(text: str) -> str:
    """Outside of code, `<` starts a tag in MDX and `{` starts an expression."""
    parts = re.split(r"(`+[^`]*`+)", text)
    return "".join(part if place % 2 else re.sub(r"[<{]", r"\\\g<0>", part) for place, part in enumerate(parts))


def block(status: dict, causes: dict[str, Cause]) -> str:
    """The same two groups in short, for the website. See claims.py."""
    everything, lines = rows(status, causes), []
    for effect in (RESULT, ERROR):
        lines += [f"**{TITLES[effect][0]}.** {TITLES[effect][1][0]}", ""]
        for row in everything:
            if row.effect == effect:
                area = {"hooks": row.detail, "names": row.detail.partition(". ")[0], "matrix": "language"}.get(row.place) or row.links[0].partition("/")[0].replace("builtins", "language")
                lines.append(f"- {area}: {for_mdx(prose(row.about)).replace('](#', f']({PAGE_URL}#')}.")
        lines.append("")
    return "\n".join(lines).strip()
