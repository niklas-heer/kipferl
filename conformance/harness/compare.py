"""Compare two observations. Everything counts unless the case declares it volatile."""

import base64
import difflib
import re
from dataclasses import dataclass

from .execute import Observation

TRACEBACK = "Traceback (most recent call last):"
# Kipferl's own closing line below or above a traceback.
RUNTIME_NOTE = re.compile(r"^error: Python execution failed\n?", re.M)


@dataclass
class Difference:
    field: str
    expected: str
    actual: str


def split_traceback(stderr: str) -> tuple[str, str]:
    """Return the text before an uncaught traceback, and the exception's class and message."""
    before, marker, after = stderr.rpartition(TRACEBACK + "\n")
    if not marker:
        return stderr, ""
    # A chained traceback has several blocks. Only the last one names the exception that ended the program.
    before = before.partition(TRACEBACK)[0]
    lines = after.splitlines(keepends=True)
    start = next((index for index, line in enumerate(lines) if not line.startswith((" ", "error: Python execution failed"))), len(lines))
    return before, "".join(lines[start:])


def normalise(observation: Observation, volatile: list[str], work: str) -> Observation:
    stdout, stderr, files = observation.stdout, observation.stderr, dict(observation.files)
    if "traceback" in volatile:
        before, error = split_traceback(stderr)
        if error or TRACEBACK in stderr:
            stderr = RUNTIME_NOTE.sub("", before) + "<traceback>\n" + RUNTIME_NOTE.sub("", error)

    def replace(text: str) -> str:
        if "cwd" in volatile:
            text = text.replace(work.encode().decode("latin-1"), "<cwd>").replace(work.rpartition("/")[0], "<sandbox>")
        if "tmp-names" in volatile:
            text = re.sub(r"tmp[a-z0-9_]{8}(?![a-z0-9_])", "<tmp>", text)
        if "address" in volatile:
            text = re.sub(r"0x[0-9a-fA-F]{6,16}", "<address>", text)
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


def signature(differences: list[Difference], actual: Observation, work: str) -> str:
    """One stable line that says how the case fails today."""
    status = next((item for item in differences if item.field == "status"), None)
    _, error = split_traceback(actual.stderr)
    first = RUNTIME_NOTE.sub("", error).partition("\n")[0]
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
            expected, got = _text(item.expected).splitlines(), _text(item.actual).splitlines()
            index = next((i for i, (a, b) in enumerate(zip(expected, got)) if a != b), min(len(expected), len(got)))
            pick = lambda lines: repr(lines[index]) if index < len(lines) else "nothing"
            text = f"{item.field} line {index + 1}: expected {pick(expected)}, got {pick(got)}"
    text = text.replace(work, "<cwd>")
    text = re.sub(r"0x[0-9a-fA-F]{6,16}", "<address>", text)
    text = "".join(char if char.isprintable() else char.encode("unicode_escape").decode() for char in _text(text) if char != "\n")
    return text[:197] + "..." if len(text) > 200 else text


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
