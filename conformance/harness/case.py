"""Read a conformance case: an ordinary Python file with a comment header."""

import ast
import hashlib
import re
import shlex
from dataclasses import dataclass, field
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CASES = ROOT / "conformance" / "cases"

# Closed list on purpose: a free regular expression could hide any difference.
VOLATILE = {
    "traceback": "the frames in a traceback on stderr; chained exceptions and each class and message still count",
    "cwd": "the absolute path of the sandbox directory",
    "address": "object addresses such as the number in <object at 0x7f12ab34cd56>",
}
TAGS = {"core", "full", "raw", "run", "built", "linux", "macos", "musl"}
MODES = ("raw", "run", "built")
# Behaviour of the program as a whole, which has no Python symbol to point at.
RUNTIME_TOPICS = {"traceback", "exit-status", "argv", "stdin", "stdout", "stderr", "signals", "imports"}

BEHAVIOUR = re.compile(r"[A-Za-z_][A-Za-z0-9_-]*(\.[A-Za-z_][A-Za-z0-9_-]*)*\.[a-z0-9_]+(-[a-z0-9_]+)+")
HEADER_LINE = re.compile(r"#\s?([A-Za-z-]+)(?:\[([a-z,]+)\])?:\s*(.*)")
SINGLE = {"argv", "stdin", "timeout", "targets", "profiles", "modes", "note"}
KNOWN_KEYS = {"known-failure": "reason", "known-signature": "signature", "known-about": "about", "known-when": "when", "known-words": "words"}
KNOWN_LINE = re.compile(rb"#\s?known-(failure|signature|about|when|words)")
MULTI = {"behaviour", "file", "env", "volatile", *KNOWN_KEYS}


class CaseError(ValueError):
    """The header or the file itself is not a valid case."""


@dataclass
class Known:
    reason: str = ""
    signature: str = ""
    about: list[str] = field(default_factory=list)  # the names that the reason is about; empty means the one name that the case claims
    when: str = ""  # what has to happen before a program meets it, for `kipferl check`; empty means that any use can meet it
    words: list[str] = field(default_factory=list)  # keywords or attributes without which a program cannot meet it


@dataclass
class Case:
    path: Path
    name: str
    source: bytes
    behaviours: list[str] = field(default_factory=list)
    argv: list[str] = field(default_factory=list)
    stdin: bytes = b""
    files: dict[str, bytes] = field(default_factory=dict)
    env: dict[str, str] = field(default_factory=dict)
    volatile: list[str] = field(default_factory=list)
    timeout: float = 10.0
    targets: list[str] = field(default_factory=lambda: ["linux", "macos"])
    profiles: list[str] = field(default_factory=lambda: ["core", "full"])
    modes: list[str] = field(default_factory=lambda: list(MODES))
    known: dict[tuple[str, ...], Known] = field(default_factory=dict)

    @property
    def area(self) -> str:
        return self.name.rpartition("/")[0]

    @property
    def symbols(self) -> list[str]:
        return sorted({symbol_of(behaviour) for behaviour in self.behaviours})

    @property
    def program(self) -> bytes:
        """What runs: the file without its known-failure lines. Listing a failure must not move a line number that the program prints."""
        header, body = split_header(self.source)
        return b"".join(line for line in header if not KNOWN_LINE.match(line)) + body

    @property
    def hidden_lines(self) -> int:
        return self.source.count(b"\n") - self.program.count(b"\n")

    def blamed(self, known: Known) -> list[str]:
        """The names that a known failure says something about."""
        return known.about or self.symbols

    def fingerprint(self) -> str:
        """Hash of everything that defines the case. The known-failure lines do not count."""
        header, body = split_header(self.source)
        kept = [line for line in header if not KNOWN_LINE.match(line)]
        return hashlib.sha256(b"".join(kept) + b"\0" + body).hexdigest()

    def known_for(self, tags: set[str]) -> Known | None:
        """The most specific known failure whose tags all apply."""
        matches = [key for key in self.known if set(key) <= tags]
        return self.known[max(matches, key=len)] if matches else None


def split_header(source: bytes) -> tuple[list[bytes], bytes]:
    """The comment lines at the top, and the rest."""
    lines = source.splitlines(keepends=True)
    end = next((index for index, line in enumerate(lines) if not line.startswith(b"#")), len(lines))
    return lines[:end], b"".join(lines[end:])


def sentence(text: str) -> bool:
    """People have to say why. One letter, or one word four times, says nothing."""
    return len({word.lower() for word in re.findall(r"[^\W\d_]{2,}", text)}) >= 4


def condition_problem(when: str, words: list[str] | tuple[str, ...]) -> str:
    """`kipferl check` prints "This matters only when ...", so the condition has to end that sentence."""
    if when and (not sentence(when) or when[0].isupper() and not when.startswith("Kipferl") or when.endswith(".")):
        return f"the condition {when!r} has to go on after 'only when', such as 'a number has more than 64 bits'"
    if words and not when:
        return "words without a condition: say when the difference shows"
    return "" if all(word.isidentifier() for word in words) else f"{', '.join(words)}: the words are names of keywords or attributes"


def symbol_of(behaviour: str) -> str:
    return behaviour.rpartition(".")[0]


def _literal(text: str, where: str) -> bytes:
    try:
        value = ast.literal_eval(text)
    except (ValueError, SyntaxError) as error:
        raise CaseError(f"{where}: expected a Python string literal, got {text!r}") from error
    if isinstance(value, str):
        return value.encode("utf-8")
    if isinstance(value, bytes):
        return value
    raise CaseError(f"{where}: expected a string, got {type(value).__name__}")


def _choices(value: str, allowed: tuple[str, ...], where: str) -> list[str]:
    chosen = [part.strip() for part in value.split(",") if part.strip()]
    if not chosen or set(chosen) - set(allowed):
        raise CaseError(f"{where}: choose from {', '.join(allowed)}")
    return chosen


def parse(source: bytes, path: Path, name: str) -> Case:
    case = Case(path=path, name=name, source=source)
    try:
        text = source.decode("utf-8")
    except UnicodeDecodeError as error:
        raise CaseError(f"{name}: cases are UTF-8 files") from error
    seen: set[str] = set()
    for number, line in enumerate(text.splitlines(), 1):
        if not line.startswith("#"):
            break
        match = HEADER_LINE.fullmatch(line.rstrip())
        if not match:
            continue
        key, tags, value = match.group(1), match.group(2), match.group(3)
        where = f"{name}:{number}"
        if key not in SINGLE | MULTI:
            raise CaseError(f"{where}: unknown header {key!r}; known headers: {', '.join(sorted(SINGLE | MULTI))}")
        if key in SINGLE and key in seen:
            raise CaseError(f"{where}: {key} may appear once")
        if tags and not key.startswith("known-"):
            raise CaseError(f"{where}: only known-failure takes [tags]")
        seen.add(key)
        if key == "behaviour":
            if not BEHAVIOUR.fullmatch(value):
                raise CaseError(f"{where}: {value!r} is not symbol.behaviour-in-kebab-case, such as subprocess.run.text-decodes-output")
            case.behaviours.append(value)
        elif key == "argv":
            case.argv = shlex.split(value)
        elif key == "stdin":
            case.stdin = _literal(value, where)
        elif key == "file":
            relative, _, literal = value.partition(" ")
            if relative.startswith("/") or ".." in Path(relative).parts or relative == "case.py":
                raise CaseError(f"{where}: files live inside the sandbox")
            case.files[relative] = _literal(literal.strip(), where)
        elif key == "env":
            variable, separator, content = value.partition("=")
            if not separator:
                raise CaseError(f"{where}: expected NAME=value")
            case.env[variable] = content
        elif key == "volatile":
            if value not in VOLATILE:
                raise CaseError(f"{where}: volatile must be one of {', '.join(VOLATILE)}")
            case.volatile.append(value)
        elif key == "timeout":
            try:
                case.timeout = float(value)
            except ValueError as error:
                raise CaseError(f"{where}: timeout is a number of seconds") from error
            if not 0 < case.timeout <= 30:
                raise CaseError(f"{where}: timeout is at most 30 seconds")
        elif key == "targets":
            case.targets = _choices(value, ("linux", "macos"), where)
        elif key == "profiles":
            case.profiles = _choices(value, ("core", "full"), where)
        elif key == "modes":
            case.modes = _choices(value, MODES, where)
        elif key.startswith("known-"):
            selector = tuple(sorted(tags.split(","))) if tags else ()
            if set(selector) - TAGS:
                raise CaseError(f"{where}: unknown tag; choose from {', '.join(sorted(TAGS))}")
            if not value:
                raise CaseError(f"{where}: {key} needs text")
            entry = case.known.setdefault(selector, Known())
            attribute = KNOWN_KEYS[key]
            if getattr(entry, attribute):
                raise CaseError(f"{where}: {key} appears twice for the same tags")
            setattr(entry, attribute, [name.strip() for name in value.split(",") if name.strip()] if attribute in ("about", "words") else value)
    if not case.behaviours:
        raise CaseError(f"{name}: the header names no behaviour")
    for selector, entry in case.known.items():
        if not (entry.reason and entry.signature):
            raise CaseError(f"{name}: a known failure needs both a reason and a signature; use --record-known (tags: {selector or 'none'})")
        if problem := condition_problem(entry.when, entry.words):
            raise CaseError(f"{name}: {problem}")
    try:
        ast.parse(source)
    except SyntaxError as error:
        raise CaseError(f"{name}:{error.lineno}: not valid Python 3.12: {error.msg}") from error
    return case


def load(path: Path, root: Path = CASES) -> Case:
    name = path.resolve().relative_to(root.resolve()).with_suffix("").as_posix()
    return parse(path.read_bytes(), path, name)


def discover(root: Path = CASES) -> list[Path]:
    return sorted(path for path in root.rglob("*.py") if "__pycache__" not in path.parts)
