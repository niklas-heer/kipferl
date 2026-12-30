"""Compare two observations. Everything counts unless the case declares it volatile.

Every replacement here hides something, so each one has a reason next to it, and tests/test_normalisation.py shows what still counts.
"""

import base64
import difflib
import re
from dataclasses import dataclass

from .execute import Observation

TRACEBACK = "Traceback (most recent call last):"
# A syntax error names its place and then itself. Only a program that was running has a header above.
SYNTAX_ERROR = re.compile(r'^  File "[^"\n]+", line \d+\n(?:    .*\n)*(\w+Error: [\s\S]*)', re.M)
# The lines of a traceback that name files, lines and source text. A frame in the standard library can never be the same: CPython runs its
# own Python files there, and Kipferl runs other code. The cases for runtime.traceback compare the frames of the program itself.
# The title, at least one frame, chained exceptions, and the class and the whole message of each exception still count.
FRAMES = re.compile(r"^(Traceback \(most recent call last\):\n)(?: .*\n)+", re.M)
# No two runs put an object at the same address. Only the form that CPython prints counts as one, so that `hex(2**40)` is still compared.
ADDRESS = re.compile(r"(?<= at )0x[0-9a-f]{6,16}(?![0-9a-zA-Z])")


# What a difference does to a program: it goes on with another result, an error stops it, only a message reads differently, a call works that
# CPython refuses, or nobody could compare it. The first two stand on the website, the most dangerous one first.
RESULT, ERROR, UNKNOWN, MESSAGE, ACCEPTS = EFFECTS = "result", "error", "unknown", "message", "accepts-more"


def worst(effects) -> str:
    return min(effects, key=EFFECTS.index)


@dataclass
class Difference:
    field: str
    expected: str
    actual: str


def split_traceback(stderr: str) -> tuple[str, str]:
    """Return the text before an uncaught traceback, and the exception's class and message."""
    before, marker, after = stderr.rpartition(TRACEBACK + "\n")
    if not marker:
        # A syntax error in the program itself has no frames, and so no header.
        place = SYNTAX_ERROR.search(stderr)
        return (stderr[: place.start()], place[1]) if place else (stderr, "")
    # A chained traceback has several blocks. Only the last one names the exception that ended the program.
    before = before.partition(TRACEBACK)[0]
    lines = after.splitlines(keepends=True)
    start = next((index for index, line in enumerate(lines) if not line.startswith(" ")), len(lines))
    return before, "".join(lines[start:])


def normalise(observation: Observation, volatile: list[str], work: str) -> Observation:
    stdout, stderr, files = observation.stdout, observation.stderr, dict(observation.files)
    if "traceback" in volatile:
        stderr = FRAMES.sub(r"\1  <frames>\n", stderr)

    def replace(text: str) -> str:
        if "cwd" in volatile:  # every run gets a new sandbox, so its path is random. What stands behind the path still counts.
            text = text.replace(work.encode().decode("latin-1"), "<cwd>").replace(work.rpartition("/")[0], "<sandbox>")
        if "address" in volatile:
            text = ADDRESS.sub("<address>", text)
        return text

    def replace_file(description: str) -> str:
        head, marker, data = description.partition(" base64 ")
        if not marker:
            return replace(description)
        text = replace(base64.b64decode(data).decode("latin-1"))
        return f"{head} base64 {base64.b64encode(text.encode('latin-1')).decode()}"

    return Observation(observation.status, replace(stdout), replace(stderr), {replace(name): replace_file(value) for name, value in files.items()})


def compare(expected: Observation, actual: Observation) -> list[Difference]:
    found = []
    for field in ("status", "stdout", "stderr"):
        left, right = getattr(expected, field), getattr(actual, field)
        if left != right:
            found.append(Difference(field, left, right))
    for name in sorted(expected.files.keys() | actual.files.keys()):
        left, right = expected.files.get(name, "unchanged"), actual.files.get(name, "unchanged")
        if left != right:
            found.append(Difference(f"file {name}", left, right))
    return found


def _text(latin: str) -> str:
    return latin.encode("latin-1", "replace").decode("utf-8", "backslashreplace")


def _readable(description: str) -> str:
    head, marker, data = description.partition(" base64 ")
    return f"{head}: {base64.b64decode(data).decode('utf-8', 'backslashreplace')!r}" if marker else description


def _first(item: Difference) -> str:
    """The first line of an output that differs."""
    expected, got = _text(item.expected).splitlines(), _text(item.actual).splitlines()
    index = next((i for i, (a, b) in enumerate(zip(expected, got)) if a != b), min(len(expected), len(got)))
    pick = lambda lines: repr(lines[index]) if index < len(lines) else "nothing"
    return f"{item.field} line {index + 1}: expected {pick(expected)}, got {pick(got)}"


def _one_line(text: str, work: str) -> str:
    text = text.replace(work, "<cwd>")  # a random path or address would change the line on every run
    text = ADDRESS.sub("<address>", text)
    text = "".join(char if char.isprintable() else char.encode("unicode_escape").decode() for char in _text(text) if char != "\n")
    return text[:197] + "..." if len(text) > 200 else text


def _content(description: str) -> bytes | None:
    return base64.b64decode(description.partition(" base64 ")[2]) if " base64 " in description else None


def wrong_before(differences: list[Difference], work: str) -> str:
    """The first wrong thing that a program wrote before an error ended it, or nothing if all of it is the start of what CPython writes.

    An error tells the user that something is missing. A wrong line above it does not, so such a program gives another result.
    """
    for item in differences:
        if item.field == "stdout" and not item.expected.startswith(item.actual):
            return _one_line(_first(item), work)
        if item.field == "stderr":
            warned = split_traceback(item.actual)[0]
            if not item.expected.startswith(warned):
                return _one_line(_first(Difference("stderr", item.expected, warned)), work)
        # Of a large file only the size and a hash are known, so a wrong one is never the start of the right one.
        if item.field.startswith("file ") and item.actual and ((written := _content(item.actual)) is None or not (_content(item.expected) or b"").startswith(written)):
            return _one_line(f"{item.field}: expected {_readable(item.expected)}, got {_readable(item.actual)}", work)
    return ""


def effect(expected: Observation, actual: Observation, differences: list[Difference], work: str) -> tuple[str, str]:
    """What the difference does to the program, and the wrong output before the error if there is any."""
    kind = lambda observation: split_traceback(observation.stderr)[1].partition("\n")[0].partition(":")[0]
    stopped = actual.status not in (expected.status, "exit:0") or kind(actual) and kind(actual) != kind(expected)
    if stopped:
        wrong = wrong_before(differences, work)
        return (RESULT, wrong) if wrong else (ERROR, "")
    return (MESSAGE if all(item.field == "stderr" for item in differences) else RESULT), ""


def signature(differences: list[Difference], actual: Observation, work: str) -> str:
    """One stable line that says how the case fails today. It only recognises a known failure, and never decides whether a case passes."""
    status = next((item for item in differences if item.field == "status"), None)
    _, error = split_traceback(actual.stderr)
    first = error.partition("\n")[0]
    # An exception that CPython raises too does not say what is wrong.
    if not status and first == split_traceback(next((item.expected for item in differences if item.field == "stderr"), ""))[1].partition("\n")[0]:
        first = ""
    if status and (status.actual == "timeout" or status.actual.startswith("signal:")):
        text = f"{status.expected} became {status.actual}"
    elif first and any(item.field in ("status", "stderr") for item in differences):
        text = first
    elif status:
        text = f"{status.expected} became {status.actual}"
    else:
        item = differences[0]
        if item.field.startswith("file "):
            text = f"{item.field}: expected {_readable(item.expected)}, got {_readable(item.actual)}"
        else:
            text = _first(item)
    return _one_line(text, work)


def render(differences: list[Difference], limit: int = 24) -> str:
    """A short diff: `-` is CPython, `+` is Kipferl."""
    lines = []
    for item in differences:
        if item.field in ("stdout", "stderr"):
            lines.append(f"  {item.field}:")
            left, right = _text(item.expected).splitlines(), _text(item.actual).splitlines()
            delta = [line for line in difflib.unified_diff(left, right, lineterm="", n=1) if not line.startswith(("---", "+++"))]
            if not delta:  # only line endings or invisible bytes differ
                delta = [f"-{item.expected!r}", f"+{item.actual!r}"]
            lines += [f"    {line[:160]}" for line in delta]
        else:
            show = _readable if item.field.startswith("file ") else str
            lines += [f"  {item.field}:", f"    -{show(item.expected)[:160]}", f"    +{show(item.actual)[:160]}"]
    if len(lines) > limit:
        lines = [*lines[:limit], f"    ... {len(lines) - limit} more lines"]
    return "\n".join(lines)
