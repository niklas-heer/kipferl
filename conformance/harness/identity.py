"""Is a public class or function the same object, with the same name and the same bases, as in CPython?

`except binascii.Error` catches every ValueError if both names are one class, and no result shows it. So one program asks both runtimes the
same: the names that a class gives itself, the names in its `__mro__`, and which public names are one object. For a function it asks only
for `__name__` and the object. A wrong base or a wrong object of an exception fails the gate without a reason. Everything else is counted.
"""

import ast
from collections.abc import Callable
from pathlib import Path
from typing import NamedTuple

from .case import Case
from .execute import Program, run
from .surface_config import DETAILED, EXCEPTIONS

PROBE = '''
seen = {}
def ask(name, get, is_class):
    try:
        value = get()
    except Exception:
        return
    if isinstance(value, type) != is_class:
        print("\\x1eI|" + name + "|{}")  # the inventory says so too, but such an exception cannot be caught
        return
    answer = {}
    for what in ("__name__", "__qualname__", "__module__") if is_class else ("__name__",):
        try:
            answer[what] = str(getattr(value, what))
        except AttributeError:
            answer[what] = "missing"
    if is_class:
        try:
            answer["__mro__"] = " ".join([item.__name__ for item in value.__mro__])
        except AttributeError:
            answer["__mro__"] = "missing"
        answer["exception"] = issubclass(value, BaseException)
    # Not every runtime has a stable id() for every value, so `is` decides.
    number = id(value)
    for other, first in seen.setdefault(number, []):
        if other is value:
            answer["same"] = first
            break
    else:
        seen[number].append((value, name))
        answer["same"] = name
    print("\\x1eI|" + name + "|" + repr(answer))
'''


class Difference(NamedTuple):
    name: str
    what: str  # object, bases, __name__, __qualname__ or __module__
    text: str
    exception: bool

    @property
    def grave(self) -> bool:
        """Such a class catches too much or too little."""
        return self.exception and self.what in ("object", "bases")


def names(surface: dict) -> list[str]:
    return [name for name, entry in sorted(surface.items()) if entry["kind"] in ("class", "function")]


def ask(program: Program, surface: dict) -> dict[str, dict]:
    """What the runtime says about each name that it has."""
    lines = [f"try:\n    import {module}\nexcept Exception:\n    pass\n" for module in DETAILED if module != "builtins"]
    lines += [f"ask({name!r}, lambda: {name.removeprefix('builtins.')}, {surface[name]['kind'] == 'class'})\n" for name in names(surface)]
    source = "import builtins\n" + PROBE + "".join(lines) + 'print("\\x1eI|end|{}")\n'
    observed, _ = run(Case(Path("identity"), "identity", source.encode(), timeout=20), program, prefix="kfc-identity-")
    found = {}
    for line in observed.stdout.split("\n"):
        if "\x1eI|" in line:
            name, _, answer = line.partition("\x1eI|")[2].partition("|")
            found[name] = ast.literal_eval(answer)
    if "end" not in found:
        raise SystemExit(f"the identity probe did not finish: {observed.status} {observed.stderr[-400:]}")
    del found["end"]
    return found


def compare(python: dict[str, dict], kipferl: dict[str, dict]) -> list[Difference]:
    """The names that both have. A missing name is the task of the inventory."""
    found = []
    # A built-in name first, and the real name before another name for it, so that the text says "is builtins.OSError".
    both = sorted((name for name in python if kipferl.get(name)), key=lambda name: (not name.startswith("builtins."), name.rpartition(".")[2] != python[name]["__name__"], name))
    first_there: dict[str, str] = {}  # for each object of CPython, the first name that Kipferl has too
    first_here: dict[str, str] = {}
    for name in both:
        ours, theirs = kipferl[name], python[name]
        exception = theirs.get("exception", False)
        add = lambda what, text: found.append(Difference(name, what, text, exception))
        there, here = first_there.setdefault(theirs["same"], name), first_here.setdefault(ours["same"], name)
        if kipferl[there]["same"] != ours["same"]:
            add("object", f"is not {there}")
        if python[here]["same"] != theirs["same"]:
            add("object", f"is {here}")
        if theirs.get("__mro__") != ours.get("__mro__"):
            add("bases", f"{ours['__mro__']} instead of {theirs['__mro__']}")
        for what in ("__name__", "__qualname__", "__module__"):
            if theirs.get(what) != ours.get(what):
                add(what, f"{ours[what]} instead of {theirs[what]}")
    found += [Difference(name, "object", "is no class", True) for name in python if python[name].get("exception") and kipferl.get(name) == {}]
    return sorted(found, key=lambda item: item[:2])


def measure(python: Program, kipferl: Program, surface: dict) -> list[Difference]:
    return compare(ask(python, surface), ask(kipferl, surface))


def unexplained(found: list[Difference], known: dict[str, str], chosen: Callable[[str], bool] = lambda name: True) -> list[str]:
    """Exception classes that differ without a reason, and reasons that nothing needs any more."""
    grave = [item for item in found if item.grave and chosen(item.name)]
    problems = [f"{item.name}: {said(item)}" for item in grave if item.name not in known]
    return problems + [f"{name} is right now. Remove it from EXCEPTIONS in harness/surface_config.py" for name in known if chosen(name) and name not in {item.name for item in grave}]


def said(item: Difference) -> str:
    return item.text if item.what == "object" else f"{item.what} {item.text}"


def section(found: list[Difference]) -> dict[str, dict[str, str]]:
    """The part of status.json: per name what differs and how."""
    entries: dict[str, dict[str, str]] = {}
    for item in found:
        entry = entries.setdefault(item.name, {"exception": True} if item.exception else {})
        entry[item.what] = f"{entry[item.what]} and {item.text}" if item.what in entry else item.text
    return entries


def total(entries: dict) -> dict[str, int]:
    exceptions = [name for name, entry in entries.items() if is_grave(entry)]
    return {"exceptions": len(exceptions), "others": len(entries) - len(exceptions)}


def is_grave(entry: dict) -> bool:
    return "exception" in entry and ("object" in entry or "bases" in entry)


def render(entries: dict) -> list[str]:
    """The part of STATUS.md."""
    counts = total(entries)
    lines = [
        "## Identity and bases of classes",
        "",
        "Two names for one exception class make `except` catch too much, and a missing base makes it catch too little. So both runtimes say for",
        "each public class what it is called, what its bases are, and which other public name is the same object. For a function they say its name",
        "and the object.",
        "",
        f"### Exception classes that `except` treats differently ({counts['exceptions']})",
        "",
        *(f"- `{name}`: {'; '.join(said(Difference(name, what, entry[what], True)) for what in ('object', 'bases') if what in entry)}. Reason: {EXCEPTIONS.get(name, 'none yet')}" for name, entry in sorted(entries.items()) if is_grave(entry)),
        "",
        f"### Other differences ({counts['others']} names)",
        "",
        "`isinstance()` can still be right where the list of bases differs. `python3 conformance/run.py identity json` shows the details for a module.",
        "",
    ]
    titles = {"object": "Another object", "bases": "Other bases", "__name__": "Another `__name__`", "__qualname__": "Another `__qualname__`", "__module__": "Another `__module__`"}
    for what, title in titles.items():
        names = [name for name, entry in sorted(entries.items()) if what in entry and not is_grave(entry)]
        if names:
            lines.append(f"- {title} ({len(names)}): " + ", ".join(f"`{name}`" for name in names) + ".")
    return lines
