"""Call the functions and methods of the library with random small values, and look for a crash, an unstable answer or another result.

The inventory compares which arguments a function takes, and says nothing about the answer. This finds what nobody thought of: `cmath.log10(-1)`
was wrong for years. It is no part of the gate, because a new seed can always find something new. The nightly job runs it.

Each call runs twice in both runtimes, the second time in the opposite order. If Kipferl ends or changes its answer and CPython does not, the call
runs again in a program of its own, alone and behind some calls that leave values in memory. An answer that still changes comes from memory
that nobody passed. That and a crash are bugs of the engine. Another result without an error is a difference, and `KNOWN_CALLS` in
surface_config.py has a reason for each that is accepted. An error in one of the two is only counted, because it does not go unnoticed.
"""

import ast
import concurrent.futures
import random
from collections import Counter
from pathlib import Path
from typing import NamedTuple

from .case import Case
from .execute import Program, run
from .inventory import _imports, _module, _owner
from .returned import RETURNED
from .surface_config import FILE_NUMBERS, KNOWN_CALLS, NEVER_CALL, NEVER_RANDOM, NOT_RANDOM, SAFE_CALLS, SAMPLES

VALUES = ("''", "'a'", "'b a'", "'1'", "b''", "b'a'", "0", "1", "-1", "30", "2.5", "-0.5", "1e-10", "None", "True", "[]", "[2, 1]", "('a', 1)", "{'a': 1}", "{1, 2}", "1j", "3-4j", "len", "object")
SMALL = 40  # calls of one program, so that a crash costs little

PRELUDE = '''
def show(value, deep=0):
    if value is None or isinstance(value, (bool, int, bytes, bytearray)): return repr(value)
    if isinstance(value, str): return repr(str(value))
    if isinstance(value, float): return "%.9e" % (value + 0.0)
    if type(value).__name__ == "complex": return "%.9e%+.9ej" % (value.real + 0.0, value.imag + 0.0)
    if deep < 3 and type(value) in (list, tuple): return type(value).__name__ + "(" + ", ".join([show(item, deep + 1) for item in value]) + ")"
    if deep < 3 and isinstance(value, dict): return "dict(" + ", ".join([show(key, deep + 1) + ": " + show(item, deep + 1) for key, item in value.items()]) + ")"
    if isinstance(value, (set, frozenset)): return "set(" + ", ".join(sorted([show(item, deep + 1) for item in value])) + ")"
    if deep == 0 and hasattr(value, "__next__"):
        found = []
        for item in value:
            found.append(show(item, 1))
            if len(found) > 5: break
        return "iterator(" + ", ".join(found) + ")"
    return "an object"
def call(number, make, source):
    try:
        item = make()
        answer = show(source(item))
        if isinstance(item, (list, dict, set, bytearray)): answer += ", then " + show(item)
    except BaseException as error:
        answer = "!" + type(error).__name__ + ": " + ("" if " at 0x" in str(error) else str(error))
    print("\\x1eC|" + str(number) + "|" + repr(answer[:300]), flush=True)
'''


# Leaves other values behind the arguments of the next call. It uses no library, so that it changes nothing else.
NOISE = '''
def leave(*values):
    return len(values) and leave(*values[1:])
leave("a", 1, [2], ("b", None), {"c": 3}, 4.5, b"d", leave, "a")
'''


class Call(NamedTuple):
    name: str
    make: str
    source: str


class Found(NamedTuple):
    kind: str  # crash, unstable or result
    call: Call
    python: str
    kipferl: str


def callables(surface: dict) -> dict[str, tuple[str, str]]:
    """Every name that is safe to call with anything: how to make the object, and the call itself."""
    found = {}
    for name, entry in surface.items():
        module = _module(name)
        if entry["kind"] not in ("function", "method", "class-method", "class") or "same_as" in entry or name in NEVER_CALL | NEVER_RANDOM or name.endswith(".fileno") or module in NOT_RANDOM and name not in SAFE_CALLS:
            continue
        owner, last = _owner(name, surface)
        if owner and entry["kind"] == "method":
            make = SAMPLES.get(owner) or surface[owner].get("instance")
            if make:
                found[name] = make, f"it.{last}"
        elif owner not in RETURNED:
            found[name] = "None", name.removeprefix("builtins.")
    return found


def generate(surface: dict, seed: int, count: int) -> list[Call]:
    """The same seed gives the same calls. Each callable gets the same share."""
    source, known = random.Random(seed), sorted(callables(surface).items())
    wanted = []
    for index in range(count):
        name, (make, function) = known[index % len(known)]
        values = [value for value in VALUES if _module(name) not in FILE_NUMBERS or value not in ("0", "1", "True")]  # a file number would close our own output
        arguments = [source.choice(values) for _ in range(source.choice((0, 1, 1, 1, 2, 2, 3)))]
        if name.startswith("time.") and arguments[:1] in ([], ["None"]):
            continue  # it would read the clock, and a second can pass between the runtimes
        wanted.append(Call(name, make, f"{function}({', '.join(arguments)})"))
    return sorted(set(wanted))


def _answers(program: Program, wanted: list[Call], surface: dict, before: str = "") -> tuple[dict[Call, str], dict[Call, str]]:
    """What each call gives, and which call ended the program. The program starts again behind such a call."""
    answers, ended, rest = {}, {}, list(wanted)
    while rest:
        lines = [f"call({number}, lambda: {item.make}, lambda it: {item.source})\n" for number, item in enumerate(rest)]
        source = _imports(sorted({item.name for item in rest}), surface) + PRELUDE + before + "".join(lines) + 'print("\\x1eC|end|0", flush=True)\n'
        observed, _ = run(Case(Path("calls"), "calls", source.encode(), timeout=10, files={"probe-dir/a.txt": b"a\n"}), program, prefix="kfc-calls-")
        found = dict(line.partition("\x1eC|")[2].split("|", 1) for line in observed.stdout.split("\n") if "\x1eC|" in line)
        done = [number for number in range(len(rest)) if str(number) in found]
        answers |= {rest[number]: ast.literal_eval(found[str(number)]) for number in done}
        if "end" in found:
            break
        guilty = done[-1] + 1 if done else 0
        if guilty < len(rest):
            ended[rest[guilty]] = observed.status
        rest = rest[guilty + 1 :]
    return answers, ended


def compare(python: Program, kipferl: Program, surface: dict, wanted: list[Call], jobs: int = 4) -> tuple[list[Found], Counter, Counter]:
    groups: dict[str, list[Call]] = {}
    for item in wanted:
        groups.setdefault(_module(item.name), []).append(item)
    parts = [items[start : start + SMALL] for items in groups.values() for start in range(0, len(items), SMALL)]
    work = lambda part: [_answers(program, order, surface) for program in (python, kipferl) for order in (part, part[::-1])]
    found, counts, refused = [], Counter(), Counter()
    with concurrent.futures.ThreadPoolExecutor(jobs) as pool:
        for part, ((first, stops), (second, more), (ours, crashed), (again, crashed_again)) in zip(parts, pool.map(work, parts)):
            for item in part:
                right, crash = first.get(item), crashed.get(item) or crashed_again.get(item)
                if item in stops or item in more or right is None or second.get(item) != right:
                    counts["CPython ends or changes its answer"] += 1
                    continue
                answer = ours.get(item)
                if crash or answer != again.get(item):
                    (alone, end), (later, late_end) = (_answers(kipferl, [item], surface, before) for before in ("", NOISE))
                    answer = alone.get(item)
                    if end or late_end or str(crash).startswith("signal"):  # a signal counts even if it does not come again
                        found.append(Found("crash", item, right, str(end.get(item) or late_end.get(item) or crash)))
                        continue
                    if answer != later.get(item):
                        found.append(Found("unstable", item, right, f"{answer} and then {later.get(item)}"))
                        continue
                kind = lambda text: text.partition(":")[0] if text.startswith("!") else text  # the words of an error may differ from CPython
                if kind(answer) == kind(right):
                    counts["the same"] += 1
                elif answer.startswith("!"):
                    counts["another error" if right.startswith("!") else "an error only in Kipferl"] += 1
                    if not right.startswith("!"):
                        refused[item.name, answer] += 1
                elif right.startswith("!"):
                    counts["an error only in CPython"] += 1
                elif item.name in KNOWN_CALLS:
                    counts["a known difference"] += 1
                else:
                    found.append(Found("result", item, right, answer))
    return found, counts, refused
