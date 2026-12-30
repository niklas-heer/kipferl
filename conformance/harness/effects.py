"""What does a difference do to a program: another result, an error, or only another message?

An error is easy to notice. Another result is not, so STATUS.md and the website show those differences first and by themselves. The four sources
are the special methods (hooks.py), the causes of different names (differences.py), the known failures of cases, and the matrix.
"""

import re
from typing import NamedTuple

from . import hooks
from .compare import ACCEPTS, ERROR, MESSAGE, RESULT, UNKNOWN
from .differences import Cause, by_case, from_status, open_reasons
from .matrix_causes import COMMON

# Code inside a sentence. Without backticks, Markdown reads __del__ as bold text and MDX reads {} as a program.
CODE = re.compile(r"(?<![\w`])(?:(?:'[^' ]+'|\{\}|\w[\w.]*(?:\[\w*\])?)(?:\.\w+)*\((?:[^()]|\([^()]*\))*\)(?:\(\)|\.\w+)*|[\w.]*__\w+__(?:\.py)?|[\w.]*\w_\w+|\\N\{\w*\}|\{\}[\w.]*|<[^<>]+>|[\w.]*\w\.[a-zA-Z]\w+(?:\[\w*\])?|\w+\[(?:\w*|\.\.\.)\]|\w+=\w*|\*args|except\*|:=)")


class Row(NamedTuple):
    effect: str
    place: str  # hooks, names, cases or matrix
    about: str
    detail: str
    links: list[str] = []
    common: bool = False  # an ordinary script can meet it


def prose(text: str) -> str:
    return text if "`" in text else CODE.sub(lambda match: f"`{match[0]}`", text)


def of_case(known: dict) -> str:
    """The harness measured it, see compare.effect(). Without a measurement a case counts as the most dangerous kind."""
    return known.get("effect", RESULT)


def _code(text: str) -> str:
    return f"`` {text} ``" if "`" in text else f"`{text}`"


def told(example: tuple[str, ...]) -> str:
    """The example of a cause as a sentence, without the lines that only import."""
    if not example:
        return ""
    code, theirs, ours = example
    lines = "; ".join(line for line in code.split("\n") if not line.startswith("import "))
    raises = re.compile(r"\w+(?:Error|Exception|Operation)\b")
    if raises.match(ours):
        return f"{_code(lines)} raises {_code(ours)}" + (f" instead of {_code(theirs)}" if raises.match(theirs) else "")
    return f"{_code(lines)} gives {_code(ours)} instead of {_code(theirs)}"


def _shown(known: dict) -> str:
    line = lambda text: f"`` {text[:110]} ``"
    return f"{line(known['wrong_before'])}, then {line(known['fails_as'])}" if known.get("wrong_before") else line(known["fails_as"])


def rows(status: dict, causes: dict[str, Cause]) -> list[Row]:
    found, told_by = [], set()
    failures = {name: entry.get("known_failures", {}) for name, entry in status["cases"].items()}
    hooked = set()
    matrix = status.get("matrix", {}).get("causes", {}).values()
    met = {name for cause in matrix if cause["likely"] == COMMON for name in cause["cases"]}
    for effect in (RESULT, ERROR):
        for about, names, cases in hooks.by_reason(status.get("hooks", {}), hooks.DIFFERENT if effect == RESULT else hooks.REFUSED):
            told_by |= set(cases)
            hooked |= {(name, effect) for name in names}
            found.append(Row(effect, "hooks", about, ", ".join(f"`{name}`" for name in names), cases))
    different = from_status(status)
    for cause in causes.values():
        names = sorted(name.removeprefix("builtins.") for name, reasons in cause.names.items() if set(reasons) & set(different.get(name, [])))
        if names:
            shown = ", ".join(f"`{name}`" for name in names[:3]) + (f" and {len(names) - 3} more" if len(names) > 3 else "")
            # A case that shows the same needs no line of its own, unless it is worse.
            cases = [name for name in cause.cases if {of_case(known) for known in failures.get(name, {}).values()} == {cause.effect}]
            told_by |= set(cases)
            found.append(Row(cause.effect, "names", cause.about, f"{shown}. {told(cause.example)}" if cause.example else shown, cases, cause.common))
    for name, entry in sorted(failures.items()):
        for tags, known in entry.items():
            where = "" if tags == "all" else " (only in the Linux release files)" if tags == "musl" else f" (only {tags})"
            if name not in told_by:
                found.append(Row(of_case(known), "cases", known["reason"] + where, _shown(known), [name], name in met))
    for cause in matrix:
        effect = cause["example"].get("effect", RESULT)
        # Often a case or a special method says the same. It may stand for this cause only if it is as bad.
        cases = {of_case(known) for name in cause["cases"] for known in failures.get(name, {}).values()}
        if effect not in cases and (cause.get("hook", ""), effect) not in hooked:
            lines = [line for line in cause["example"]["code"].split("\n") if line]
            found.append(Row(effect, "matrix", cause["about"], "<br>".join(f"`` {line} ``" for line in lines), common=cause["likely"] == COMMON))
    merged: dict[tuple, Row] = {}  # several cases can have one reason
    for row in found:
        first = merged.setdefault(row[:3], row)
        merged[row[:3]] = first._replace(links=list(dict.fromkeys([*first.links, *row.links])), common=first.common or row.common)
    return list(merged.values())


def total(found: list[Row]) -> dict[str, int]:
    return {effect: sum(row.effect == effect for row in found) for effect in (RESULT, ERROR, MESSAGE)}


TITLES = {
    RESULT: ("Gives another result", ["These raise no error: a program goes on with another value than under CPython. Read this list before you port a script."]),
    ERROR: ("Not supported, raises an error", ["A program stops here with an error, and everything it printed before is right."]),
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


AREAS = "Special methods", "The language and its built-in types", "Modules"
FIRST = "What an ordinary script can meet"


def _line(row: Row) -> tuple[str, str]:
    """The part of the list and the line of one difference."""
    text = f"{for_mdx(prose(row.about)).replace('](#', f']({PAGE_URL}#')}."
    if row.place == "hooks":
        return AREAS[0], f"- {row.detail}: {text}"
    modules = sorted({name.partition("/")[0] for name in row.links})
    if row.place == "matrix" or row.place == "cases" and {"builtins", "language"} & set(modules):
        return AREAS[1], f"- {re.sub('^[a-z]+(?= )', lambda word: word[0].capitalize(), text)}"
    if row.place == "names":
        return AREAS[2] if "." in row.detail.partition(". ")[0] else AREAS[1], f"- {row.detail.partition('. ')[0]}: {text}"
    return AREAS[2], f"- {', '.join(f'`{name}`' for name in modules)}: {text}"


def block(status: dict, causes: dict[str, Cause]) -> str:
    """The same two groups in short, for the website. See claims.py."""
    everything, lines = rows(status, causes), []
    for effect in (RESULT, ERROR):
        lines += [f"**{TITLES[effect][0]}.** {TITLES[effect][1][0]}", ""]
        found = [(FIRST if row.common else _line(row)[0], _line(row)[1]) for row in everything if row.effect == effect]
        for area in (FIRST, *AREAS):
            if here := sorted((line for place, line in found if place == area), key=lambda line: line.replace("`", "").lower()):
                lines += [f"{area}:", "", *here, ""]
    return "\n".join(lines).strip()
