"""Does Kipferl call the special methods that a class of the user defines?

If `__setattr__` is never called, a class that checks its values runs without the checks, and no error says so. The inventory cannot see that:
it lists what the public classes of CPython have. So hook_checks.py has a small program for each hook and each way to reach it. Both runtimes
run it and say which hooks ran and what came out. A hook is `called` as in CPython, `refused` with an error, or `different`, which is the
dangerous one. The last two need a reason in `KNOWN`.

The list of hooks comes from the data model of the pinned CPython, which has the text of its reference inside, and from the library documentation.
"""

import ast
import re
import subprocess
from pathlib import Path
from typing import NamedTuple

from .case import Case
from .execute import Program, run
from .hook_checks import FILES, KNOWN, LIBRARY, NO_HOOKS, PROGRAMS, SIMPLE

CALLED, REFUSED, DIFFERENT = "called", "refused", "different"

PRELUDE = '''
import copy, functools, math, operator, os, pathlib, pickle, sys
log = []
def hit(*what):
    log.append(" ".join([str(item) for item in what]))
def made(hook, value):
    def method(self, *args, **named):
        hit(hook, len(args))
        return value
    return type("H", (), {hook: method})
WAYS = [("copy", copy.copy), ("deepcopy", copy.deepcopy), ("pickle", lambda item: pickle.loads(pickle.dumps(item)))]
def check(number, source):
    global result
    del log[:]
    result, error = None, ""
    try:
        exec(compile(source, "check", "exec"), globals())
        text = repr(result)
    except BaseException as problem:
        text, error = str(problem)[:120], type(problem).__name__
    print("\\x1eH|" + repr([number, log, error, "an object" if " at 0x" in text or "object at" in text else text]))
'''


class Check(NamedTuple):
    hook: str
    way: str
    source: str


class Result(NamedTuple):
    check: Check
    state: str
    python: str
    kipferl: str


def checks() -> list[Check]:
    found = []
    for line in SIMPLE.strip().split("\n"):
        hook, value, ways = line.split(" ", 2)
        for way in ways.split(" ;; "):
            shown = f"{way} (it returns {value})" if any(item.hook == hook and item.way == way for item in found) else way
            found.append(Check(hook, shown, f"o = made({hook!r}, {value})()\nresult = {way}\n"))
    return found + [Check(hook, way, source) for (hook, way), source in PROGRAMS.items()]


def documented(python: str) -> set[str]:
    """Every special name in the data model of this CPython."""
    code = "import re; from pydoc_data.topics import topics; print(*{name for text in topics.values() for name in re.findall(r'\\b__[a-z_]+__\\b', text)})"
    return set(subprocess.run([python, "-I", "-c", code], capture_output=True, text=True, check=True).stdout.split()) - NO_HOOKS | set(LIBRARY)


def ask(program: Program, wanted: list[Check]) -> dict[int, tuple[list[str], str, str]]:
    source = PRELUDE + "".join(f"check({number}, {check.source!r})\n" for number, check in enumerate(wanted))
    observed, _ = run(Case(Path("hooks"), "hooks", source.encode(), timeout=20, files=FILES), program, prefix="kfc-hooks-")
    found = {}
    for line in observed.stdout.split("\n"):
        if "\x1eH|" in line:
            number, *answer = ast.literal_eval(line.partition("\x1eH|")[2])
            found[number] = tuple(answer)
    if len(found) != len(wanted):
        raise SystemExit(f"the hook program ended after {len(found)} of {len(wanted)} checks: {observed.status} {observed.stderr[-400:]}")
    return found


def _said(answer: tuple[list[str], str, str]) -> str:
    log, error, text = answer
    return f"{error}: {text}" if error else f"{text}, ran: {', '.join(log) or 'nothing'}"


def _state(theirs: tuple, ours: tuple) -> str:
    if ours[:2] == theirs[:2] and (theirs[1] or ours[2] == theirs[2]):  # the text of an error is not the question here
        return CALLED
    return REFUSED if ours[1] and ours[1] != theirs[1] else DIFFERENT


def measure(python: Program, kipferl: Program) -> list[Result]:
    wanted = checks()
    theirs, ours = ask(python, wanted), ask(kipferl, wanted)
    return [Result(check, _state(theirs[number], ours[number]), _said(theirs[number]), _said(ours[number])) for number, check in enumerate(wanted)]


def section(found: list[Result]) -> dict[str, dict]:
    """The part of status.json: per hook its worst state, how many ways lead to it, and each way that differs."""
    entries: dict[str, dict] = {}
    for item in found:
        entry = entries.setdefault(item.check.hook, {"state": CALLED, "ways": 0})
        entry["ways"] += 1
        if item.state != CALLED:
            entry.setdefault("differs", {})[item.check.way] = {"state": item.state, "python": item.python, "kipferl": item.kipferl}
            entry["state"] = item.state if entry["state"] != DIFFERENT else DIFFERENT
    return entries


def _covers(line: str, hook: str, way: str) -> bool:
    return line in (hook, f"{hook}: {way}")


def reason(hook: str, way: str, state: str, known: list = KNOWN) -> str:
    return next((text for expected, text, lines, *_ in known if expected == state and any(_covers(line, hook, way) for line in lines)), "")


def differing(entries: dict[str, dict]) -> list[tuple[str, str, dict]]:
    return [(hook, way, entry) for hook, found in sorted(entries.items()) for way, entry in found.get("differs", {}).items()]


def problems(entries: dict[str, dict], documented: set[str], known: list = KNOWN) -> list[str]:
    lines = [f"{hook}: CPython documents it, and no program in hook_checks.py tries it" for hook in sorted(documented - set(entries))]
    lines += [f"{hook}: nobody documents it. Is the name right?" for hook in sorted(set(entries) - documented)]
    found = differing(entries)
    lines += [f"{hook}: {way} is {entry['state']}: {entry['kipferl']} instead of {entry['python']}" for hook, way, entry in found if not reason(hook, way, entry["state"], known)]
    for state, _, names, *_ in known:
        lines += [f"{line} is not {state} any more. Remove it from KNOWN" for line in names if not any(entry["state"] == state and _covers(line, hook, way) for hook, way, entry in found)]
    return lines


def total(entries: dict[str, dict]) -> dict[str, int]:
    return {state: sum(entry["state"] == state for entry in entries.values()) for state in (CALLED, REFUSED, DIFFERENT)}


def by_reason(entries: dict[str, dict], state: str, known: list = KNOWN) -> list[tuple[str, list[str], list[str]]]:
    """For each reason, in the order of KNOWN: the hooks, and the cases that show it."""
    groups: dict[str, list[str]] = {}
    for hook, way, entry in differing(entries):
        if entry["state"] == state:
            groups.setdefault(reason(hook, way, state, known), []).append(hook)
    order = [entry[1] for entry in known] + [""]
    cases = {text: found for _, text, _, *more in known for found in more}
    return [(text or "nobody gave a reason yet", list(dict.fromkeys(groups[text])), cases.get(text, [])) for text in sorted(groups, key=order.index)]
