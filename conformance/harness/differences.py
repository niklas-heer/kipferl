"""Why is a name different, or why could nobody compare it? A person has written down a cause for every one.

"different" is a large bucket, and a dangerous difference can hide in it: `binascii.Error` was the same class as `ValueError`, the inventory
said so, and nobody read it. So `conformance/differences.toml` groups the names by cause. It holds the exact text of each reason. A new name,
or a new text for a name, has no cause yet and fails the gate, and so does a line that nothing needs any more.

A name can also be different because of a known failure of a case. There the case has the reason.

People write `about`. Nobody has to believe it: each cause has an example that examples.py runs in both programs, and the kind of each reason
says how bad it is at least. So nobody can file a wrong result under a harmless heading.
"""

import json
import tomllib
from pathlib import Path
from typing import NamedTuple

from .case import ROOT, condition_problem
from .compare import ACCEPTS, EFFECTS, ERROR, MESSAGE, RESULT, UNKNOWN
from .fuzz import GIVES_ANOTHER, RAISES, RAISES_ANOTHER
from .inventory import A_VALUE, ALSO_ACCEPTS, ANY_KEYWORD, LACKS, TOO_FEW

FILE = ROOT / "conformance" / "differences.toml"
HEAD = """# Why names are different, by cause. harness/differences.py explains it. The names and their texts come from:
# python3 conformance/run.py differences --cause NAME-OF-THE-CAUSE [name ...]
# People write the rest:
# `about`    one sentence that says no more than the example shows
# `effect`   result (another result without an error), error (it raises), accepts-more (only calls that CPython refuses), message (only the text
#            of an error differs), unknown (nobody could compare the names)
# `example`  a line of Python, its result in CPython and its result in Kipferl. `run.py examples` runs it in both and checks the effect.
#            Lines with an import may stand before it. Only the effect `unknown` needs none
# `common`   true if an ordinary script can meet it. The list of differences then has it first, and `kipferl check` always names it
# `when`     what has to happen before a program meets it. `kipferl check` prints "This matters only when ...". The short output
#            only counts it, unless the source shows that the program meets it. harness/differences.py and check/evidence.rs share the names
# `words`    keywords or attributes that hint at it. With one of them in the program, the short output of `kipferl check` shows it too
# `cases`    known failures that show the same, so that the list of differences has it only once
"""
NO_CAUSE = "no inventory entry; the behaviours are the only evidence"


class Cause(NamedTuple):
    about: str
    effect: str
    names: dict[str, list[str]]
    example: tuple[str, ...] = ()  # code, CPython's result, Kipferl's result
    cases: tuple[str, ...] = ()
    common: bool = False
    when: str = ""
    words: tuple[str, ...] = ()


def load(path: Path = FILE) -> dict[str, Cause]:
    causes = {}
    for key, entry in tomllib.loads(path.read_text()).items():
        if not set(entry) <= {"about", "effect", "example", "cases", "common", "when", "words", "names"} or len(entry.get("about", "").split()) < 5 or entry.get("effect") not in EFFECTS:
            raise SystemExit(f"{path.name}: {key} needs `about` in words and an `effect` of {', '.join(EFFECTS)}, and may have `example`, `cases`, `common`, `when`, `words` and `names`")
        if not isinstance(entry.get("words", []), list) or not all(isinstance(word, str) for word in entry.get("words", [])):
            raise SystemExit(f"{path.name}: {key} needs a list of texts as `words`")
        if problem := condition_problem(entry.get("when", ""), entry.get("words", [])):
            raise SystemExit(f"{path.name}: {key}: {problem}")
        example = entry.get("example", [])
        if entry["effect"] == UNKNOWN and example or entry["effect"] != UNKNOWN and (len(example) != 3 or not all(isinstance(part, str) and part for part in example)):
            raise SystemExit(f"{path.name}: {key} needs `example` with three texts, the code, the result in CPython and the result in Kipferl, unless its effect is {UNKNOWN}")
        causes[key] = Cause(entry["about"], entry["effect"], entry.get("names", {}), tuple(example), tuple(entry.get("cases", [])), entry.get("common") is True, entry.get("when", ""), tuple(entry.get("words", [])))
    return causes


def dump(causes: dict[str, Cause]) -> str:
    text = lambda value: json.dumps(value, ensure_ascii=False)
    parts = [HEAD]
    for key, cause in sorted(causes.items()):
        more = "".join(f"{name} = {text(value)}\n" for name, value in (("example", cause.example), ("cases", cause.cases), ("common", cause.common), ("when", cause.when), ("words", cause.words)) if value)
        parts.append(f"[{key}]\nabout = {text(cause.about)}\neffect = {text(cause.effect)}\n{more}")
        if cause.names:
            parts.append(f"[{key}.names]\n" + "".join(f"{text(name)} = {text(sorted(reasons))}\n" for name, reasons in sorted(cause.names.items())))
    return "\n".join(parts)


# What a reason says about the name. The harness writes these texts, so they show how bad the difference is at least.
SAYS = (
    (("is a ", "is an alias of ", "does not derive from ", "has type ", "has the value "), RESULT),
    (("rejects ", LACKS), ERROR),
    ((TOO_FEW,), MESSAGE),  # CPython raises an error too. A call that gives a value is a problem of its own, see problems()
    ((ALSO_ACCEPTS, ANY_KEYWORD), ACCEPTS),
)


def least(reason: str) -> str:
    """The smallest effect that a cause for this reason may have."""
    if reason.startswith("fuzzing: "):
        return next((effect for text, effect in ((GIVES_ANOTHER, RESULT), (RAISES_ANOTHER, MESSAGE), (RAISES, ERROR)) if reason.endswith(text)), RESULT)
    return next((effect for texts, effect in SAYS if reason.startswith(texts)), UNKNOWN)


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
            found[name] = [*entry.get("limits", [])] + [reason for reason in reasons if reason not in written and (reason != NO_CAUSE or entry["status"] == "unknown" and not by_a_case)] or ([] if by_a_case else ["gives no reason"])
        elif "limits" in entry:
            found[name] = list(entry["limits"])
    return found


def section(status: dict, causes: dict[str, Cause]) -> dict[str, dict]:
    """The section `causes` of status.json: the differences that a program can meet, in words. `kipferl check` shows these and not the reasons."""
    found, told = from_status(status), {}
    for key, cause in causes.items():
        names = {name: left for name, reasons in cause.names.items() if (left := [reason for reason in reasons if reason in found.get(name, [])])}
        if names and cause.effect in (RESULT, ERROR, MESSAGE):
            told[key] = {"about": cause.about, "effect": cause.effect, "names": names} | ({"common": True} if cause.common else {}) | ({"when": cause.when} if cause.when else {}) | ({"words": list(cause.words)} if cause.words else {})
    return told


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
    for key, cause in causes.items():
        for name, reasons in cause.names.items():
            lines += [f"{name}: '{reason}' is at least '{least(reason)}', and {key} says '{cause.effect}'. Put it under another cause" for reason in reasons if EFFECTS.index(least(reason)) < EFFECTS.index(cause.effect)]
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
