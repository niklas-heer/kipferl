"""Why is a name different, or why could nobody compare it? A person has written down a cause for every one.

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
from .inventory import A_VALUE, TOO_FEW

FILE = ROOT / "conformance" / "differences.toml"
HEAD = """# Why names are different, by cause. harness/differences.py explains it. `about`, `effect` and `wrong_result` are written by people. The
# names and texts come from: python3 conformance/run.py differences --cause NAME-OF-THE-CAUSE [name ...]
# `effect` is one of: result (another result without an error, `wrong_result` has an example), error (it raises), accepts-more (only calls that
# CPython refuses), unknown (nobody could compare the names).
"""
RESULT, ERROR, ACCEPTS, UNKNOWN = EFFECTS = "result", "error", "accepts-more", "unknown"
NO_CAUSE = "no inventory entry; the behaviours are the only evidence"


class Cause(NamedTuple):
    about: str
    effect: str
    wrong_result: str
    names: dict[str, list[str]]


def load(path: Path = FILE) -> dict[str, Cause]:
    causes = {}
    for key, entry in tomllib.loads(path.read_text()).items():
        if not set(entry) <= {"about", "effect", "wrong_result", "names"} or len(entry.get("about", "").split()) < 5 or entry.get("effect") not in EFFECTS:
            raise SystemExit(f"{path.name}: {key} needs `about` in words and an `effect` of {', '.join(EFFECTS)}, and may have `wrong_result` and `names`")
        if (entry["effect"] == RESULT) != ("wrong_result" in entry):
            raise SystemExit(f"{path.name}: {key} needs an example in `wrong_result` if its effect is {RESULT}, and only then")
        causes[key] = Cause(entry["about"], entry["effect"], entry.get("wrong_result", ""), entry.get("names", {}))
    return causes


def dump(causes: dict[str, Cause]) -> str:
    text = lambda value: json.dumps(value, ensure_ascii=False)
    parts = [HEAD]
    for key, cause in sorted(causes.items()):
        parts.append(f"[{key}]\nabout = {text(cause.about)}\neffect = {text(cause.effect)}\n" + (f"wrong_result = {text(cause.wrong_result)}\n" if cause.wrong_result else ""))
        if cause.names:
            parts.append(f"[{key}.names]\n" + "".join(f"{text(name)} = {text(sorted(reasons))}\n" for name, reasons in sorted(cause.names.items())))
    return "\n".join(parts)


def from_status(status: dict) -> dict[str, list[str]]:
    """The reasons that need a cause, for each name that is different or unknown. A reason of a case already comes from a person.

    An unknown name with a passing case is not unknown to the reader: the case shows what it does.
    """
    written = {known["reason"] for entry in status["cases"].values() for known in entry.get("known_failures", {}).values()}
    found = {}
    for name, entry in status["symbols"].items():
        if entry["status"] == "different" or entry["status"] == "unknown" and "passing" not in entry:
            reasons = entry.get("reasons", [])
            by_a_case = "failing" in entry or not written.isdisjoint(reasons)
            found[name] = [reason for reason in reasons if reason not in written and (reason != NO_CAUSE or entry["status"] == "unknown" and not by_a_case)] or ([] if by_a_case else ["gives no reason"])
    return found


def by_case(status: dict) -> list[str]:
    """Names that are different only because of a case."""
    return sorted(name for name, reasons in from_status(status).items() if not reasons and status["symbols"][name]["status"] == "different")


def open_reasons(found: dict[str, list[str]], causes: dict[str, Cause]) -> list[tuple[str, str]]:
    known = {(name, reason) for cause in causes.values() for name, reasons in cause.names.items() for reason in reasons}
    return [(name, reason) for name, reasons in sorted(found.items()) for reason in reasons if (name, reason) not in known]


def needless(found: dict[str, list[str]], causes: dict[str, Cause]) -> list[tuple[str, str, str]]:
    return [(key, name, reason) for key, cause in causes.items() for name, reasons in cause.names.items() for reason in reasons if reason not in found.get(name, [])]


def problems(found: dict[str, list[str]], causes: dict[str, Cause]) -> list[str]:
    fatal = [(name, reason) for name, reasons in sorted(found.items()) for reason in reasons if reason.startswith(TOO_FEW) and reason.endswith(A_VALUE)]
    lines = [f"{name}: {reason}. Fix it, no cause can excuse that" for name, reason in fatal]
    lines += [f"{name}: {reason}. No cause" for name, reason in open_reasons(found, causes) if (name, reason) not in fatal]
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
