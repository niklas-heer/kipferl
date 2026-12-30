"""Why is a name different? A person has written down a cause for every one.

"different" is a large bucket, and a dangerous difference can hide in it: `binascii.Error` was the same class as `ValueError`, the inventory
said so, and nobody read it. So `conformance/differences.toml` groups the names by cause. It holds the exact text of each reason. A new name,
or a new text for a name, has no cause yet and fails the gate, and so does a line that nothing needs any more.

A name can also be different because of a known failure of a case. There the case has the reason.
"""

import json
import tomllib
from pathlib import Path
from typing import NamedTuple

from .case import ROOT

FILE = ROOT / "conformance" / "differences.toml"
HEAD = """# Why names are different, by cause. harness/differences.py explains it. `about` and `wrong_result` are written by people. The names and texts
# come from: python3 conformance/run.py differences --cause NAME-OF-THE-CAUSE [name ...]
# `wrong_result` is an example of a wrong result without an error. A cause without it always raises, or only concerns calls that CPython refuses.
"""
NO_CAUSE = "no inventory entry; the behaviours are the only evidence"


class Cause(NamedTuple):
    about: str
    wrong_result: str
    names: dict[str, list[str]]


def load(path: Path = FILE) -> dict[str, Cause]:
    causes = {}
    for key, entry in tomllib.loads(path.read_text()).items():
        if not set(entry) <= {"about", "wrong_result", "names"} or len(entry.get("about", "").split()) < 5:
            raise SystemExit(f"{path.name}: {key} needs `about` in words, and may have `wrong_result` and `names`")
        causes[key] = Cause(entry["about"], entry.get("wrong_result", ""), entry.get("names", {}))
    return causes


def dump(causes: dict[str, Cause]) -> str:
    text = lambda value: json.dumps(value, ensure_ascii=False)
    parts = [HEAD]
    for key, cause in sorted(causes.items()):
        parts.append(f"[{key}]\nabout = {text(cause.about)}\n" + (f"wrong_result = {text(cause.wrong_result)}\n" if cause.wrong_result else ""))
        if cause.names:
            parts.append(f"[{key}.names]\n" + "".join(f"{text(name)} = {text(sorted(reasons))}\n" for name, reasons in sorted(cause.names.items())))
    return "\n".join(parts)


def from_status(status: dict) -> dict[str, list[str]]:
    """The reasons that need a cause, for each name that is different. A reason of a case already comes from a person."""
    written = {known["reason"] for entry in status["cases"].values() for known in entry.get("known_failures", {}).values()}
    found = {}
    for name, entry in status["symbols"].items():
        if entry["status"] == "different":
            reasons = entry.get("reasons", [])
            by_a_case = "failing" in entry or not written.isdisjoint(reasons)
            found[name] = [reason for reason in reasons if reason not in written and reason != NO_CAUSE] or ([] if by_a_case else ["gives no reason"])
    return found


def by_case(status: dict) -> list[str]:
    """Names that are different only because of a case."""
    return sorted(name for name, reasons in from_status(status).items() if not reasons)


def open_reasons(found: dict[str, list[str]], causes: dict[str, Cause]) -> list[tuple[str, str]]:
    known = {(name, reason) for cause in causes.values() for name, reasons in cause.names.items() for reason in reasons}
    return [(name, reason) for name, reasons in sorted(found.items()) for reason in reasons if (name, reason) not in known]


def needless(found: dict[str, list[str]], causes: dict[str, Cause]) -> list[tuple[str, str, str]]:
    return [(key, name, reason) for key, cause in causes.items() for name, reasons in cause.names.items() for reason in reasons if reason not in found.get(name, [])]


def problems(found: dict[str, list[str]], causes: dict[str, Cause]) -> list[str]:
    lines = [f"{name}: {reason}. No cause" for name, reason in open_reasons(found, causes)]
    lines += [f"{name}: '{reason}' is no longer true. Remove it from {key}" for key, name, reason in needless(found, causes)]
    owner: dict[tuple[str, str], str] = {}
    for key, cause in causes.items():
        for name, reasons in cause.names.items():
            lines += [f"{name}: '{reason}' stands in {owner[name, reason]} and in {key}" for reason in reasons if owner.setdefault((name, reason), key) != key]
    return lines


def assign(found: dict[str, list[str]], causes: dict[str, Cause], key: str, names: list[str]) -> dict[str, Cause]:
    """Put the open reasons of these names under a cause."""
    if key not in causes:
        raise SystemExit(f"{FILE.name} has no cause {key}. Write it first: [{key}] with about = \"...\"")
    added = {name: list(reasons) for name, reasons in causes[key].names.items()}
    for name, reason in open_reasons(found, causes):
        if not names or name.removeprefix("builtins.") in names or name in names:
            added.setdefault(name, []).append(reason)
    return causes | {key: causes[key]._replace(names=added)}


def prune(found: dict[str, list[str]], causes: dict[str, Cause]) -> dict[str, Cause]:
    """Without the reasons that are no longer true, and without causes that explain nothing any more."""
    kept = {key: cause._replace(names={name: left for name, reasons in cause.names.items() if (left := [reason for reason in reasons if reason in found.get(name, [])])}) for key, cause in causes.items()}
    return {key: cause for key, cause in kept.items() if cause.names}


def render(status: dict, causes: dict[str, Cause]) -> list[str]:
    """The part of STATUS.md. The dangerous causes come first."""
    found = from_status(status)
    cell = lambda text: text.replace("|", "\\|")
    counted = {key: sorted(name for name, reasons in cause.names.items() if set(reasons) & set(found.get(name, []))) for key, cause in causes.items()}
    total = sum(entry["status"] == "different" for entry in status["symbols"].values())
    missing = sorted({name for name, _ in open_reasons(found, causes)})
    lines = [
        f"## Why {total} names are different",
        "",
        "Each name has a cause that a person has written down. The gate fails for a name without one. A name can have two causes.",
        "",
        "| Cause | Names | Wrong result without an error | Examples |",
        "| --- | --- | --- | --- |",
    ]
    for key in sorted(counted, key=lambda key: (not causes[key].wrong_result, -len(counted[key]), key)):
        examples = ", ".join(f"`{name.removeprefix('builtins.')}`" for name in counted[key][:3])
        lines.append(f"| {cell(causes[key].about)} | {len(counted[key])} | {cell(causes[key].wrong_result) or 'no'} | {examples} |")
    cases = by_case(status)
    lines.append(f"| A case shows the difference, see [Known differences](#known-differences) | {len(cases)} | see there | {', '.join(f'`{name}`' for name in [item.removeprefix('builtins.') for item in cases][:3])} |")
    if missing:
        lines += ["", f"Without a cause ({len(missing)}): " + ", ".join(f"`{name}`" for name in missing) + "."]
    return lines
