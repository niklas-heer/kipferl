"""Keep compatibility claims in public text equal to the generated data.

Text may contain generated blocks. Everything between the two markers is replaced and checked:

    <!-- conformance:summary -->     or, in MDX,   {/* conformance:summary */}
    <!-- /conformance -->                          {/* /conformance */}
"""

import re
import subprocess
import tomllib
from pathlib import Path

from . import differences, effects
from .case import ROOT

PLACES = ("docs", "website/content", "website/src", "website/public", "stubs", "examples", "crates", "scripts")
# Every other Markdown file, manifest and shell script counts too, except vendored text and the text that explains this check.
NOT_OURS = ("pocketpy/", "conformance/")
EVERYWHERE = ("*.md", "*.mdx", "*Cargo.toml", "*pyproject.toml", "*package.json", "*.sh", "mise.toml")
SUFFIXES = {".md", ".mdx", ".tsx", ".ts", ".jsx", ".js", ".mjs", ".html", ".txt", ".json", ".xml", ".svg", ".py", ".pyi", ".rs", ".toml", ".yml", ".yaml", ".sh", ".rb"}
SKIP = {"node_modules", "target", ".next", "out", ".source", "__pycache__"}
ALLOWED = ROOT / "conformance" / "allowed-claims.toml"

BLOCK = re.compile(r"(?P<open>(?:<!--|\{/\*)\s*conformance:(?P<kind>[a-z-]+)\s*(?:-->|\*/\}))(?P<body>.*?)(?P<close>(?:<!--|\{/\*)\s*/conformance\s*(?:-->|\*/\}))", re.S)
TOPIC = r"(?:c?python|stdlib|standard[ -]library|compatib\w*|parity|conformance|modules?|behaviou?rs?|checks?|tests?)"
WORDS = re.compile(
    r"(?:\b(?:fully|completely|totally|entirely|perfectly|100\s?%|full|complete|total|perfect|universal)[\s-]+(?:c?python[\s-]+|stdlib[\s-]+|standard[\s-]library[\s-]+)?(?:compatib\w+|parity|conforman\w+|support for (?:the )?(?:python|standard library)))"
    r"|\bcompatible with (?:all|every|any) (?:c?python|python|of)|\bdrop[\s-]?in replacement for (?:c?python|python)|\b(?:runs|supports|works with) (?:all|any|every)(?: \w+)? python\b"
    r"|\b(?:behaves?|works?|acts?|runs?) (?:exactly |just |precisely )?(?:like|as|the same as) (?:c?python)\b|\bperfect match for (?:c?python)|\b(?:supports?|covers?|implements?) (?:everything|all of|the (?:whole|entire|complete|full))[^.\n]{0,30}\b(?:c?python|standard[ -]library|stdlib)"
    r"|\b(?:the )?(?:whole|entire|complete|full) (?:c?python )?(?:standard[ -]library|stdlib)\b|\ball (?:of the )?(?:standard[ -]library|stdlib) modules\b|\b(?:any|every|all) (?:c?python )(?:scripts?|programs?|code)\b[^.\n]{0,20}\b(?:works?|runs?)\b"
    r"|\b(?:zero|no) incompatibilit\w+|\b(?:\w+ (?:out of|in) \w+|most|all|every|any|your(?: existing)?) (?:python )?(?:scripts?|programs?)\b[^.\n]{0,30}\b(?:unchanged|without (?:any )?(?:changes?|modifications?))|\b\d+ percent (?:c?python[ -])?compatible"
    r"|\bidentical to (?:c?python)\b|\ball (?:c?python|compatibility|conformance) tests? pass|\bpasses (?:all|every)(?: \w+)? (?:tests?|checks?)",
    re.I,
)
# A negation excuses a claim in the same clause only: "No dependencies, full compatibility" is a claim. "No" and "without" belong to the
# next noun, so they have to stand right in front of the claim or of a word such as "promise".
CLAUSE = re.compile(r"[.!?,;:()|\u2013\u2014\u2026]|\s-+\s|\b(?:and|but|yet|while|plus|with|so)\b", re.I)
NEGATED = re.compile(
    r"\b(?:(?:not|never|cannot|nor|rather than|\w+n['\u2019]t)\b(?! (?:only|just|merely|need|require|have to|worry))"
    r"|(?:no|without)(?: (?:claims?|promises?|guarantees?|proof|evidence|hope|sign)(?: (?:of|for|that))?(?: [\w-]+){0,2})?\s*$)",
    re.I,
)
NUMBERS = (
    re.compile(rf"(?<![-\w/])\d[\d,]*\s*(?:/|of|out of)\s*(?:the\s+)?\d[\d,]*\b(?!/)[^.\n]{{0,60}}\b{TOPIC}", re.I),
    re.compile(rf"\b{TOPIC}\b[^.\n]{{0,60}}\b\d[\d,]*\s*(?:/|of|out of)\s*(?:the\s+)?\d[\d,]*\b", re.I),
    re.compile(rf"\b\d[\d,.]*\s?%[^.\n]{{0,60}}\b(?:c?python|stdlib|standard[ -]library|compatib\w*|parity|conformance)", re.I),
    re.compile(r"\b(?:c?python|stdlib|standard[ -]library|compatib\w*|parity|conformance)\b[^.\n]{0,60}\b\d[\d,.]*\s?%", re.I),
    re.compile(r"\b\d[\d,]*\+?\s+(?:compatibility|conformance|parity)\s+(?:checks?|tests?|cases?)", re.I),
    re.compile(r"\b\d[\d,]*\+?\s+(?:\w+\s+)?(?:behaviou?rs?|checks?|tests?)\s+(?:that\s+)?(?:pass\w*|match\w*|verified)", re.I),
)


def summary_block(status: dict) -> str:
    summary = status["summary"]
    targets = ", ".join(sorted({entry["target"] for entry in status["evidence"]}))
    return (
        f"Compared with CPython {status['python']} on {targets}, Kipferl passes {summary['behaviours']['passing']} named behaviours and is known to differ in "
        f"{summary['behaviours']['failing']}. {summary['corpus']['passing']} of {summary['corpus']['scripts']} ordinary scripts run unchanged. "
        "See [what is proven and what is not](https://github.com/niklas-heer/kipferl/blob/main/conformance/STATUS.md)."
    )


def differences_block(status: dict) -> str:
    return effects.block(status, differences.load())


BLOCKS = {"summary": summary_block, "differences": differences_block}


def files() -> list[Path]:
    listed = subprocess.run(["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard", *EVERYWHERE], cwd=ROOT, capture_output=True, text=True, check=True).stdout
    found = {ROOT / name for name in listed.split("\0") if name and not name.startswith(NOT_OURS)}
    for place in PLACES:
        found |= {item for item in (ROOT / place).rglob("*") if item.suffix in SUFFIXES}
    return sorted(item for item in found if item.is_file() and not SKIP & set(item.relative_to(ROOT).parts))


def allowed() -> list[dict]:
    if not ALLOWED.exists():
        return []
    entries = tomllib.loads(ALLOWED.read_text()).get("allowed", [])
    for entry in entries:
        if set(entry) != {"file", "text", "reason"} or len(entry["text"]) < 20 or len(entry["reason"].split()) < 4:
            raise SystemExit(f"{ALLOWED.name}: each entry needs file, at least 20 characters of the exact text, and a reason in words: {entry}")
    return entries


def corrected() -> dict[str, str]:
    """Old records that may keep their numbers, because a correction in the same file says that they are wrong."""
    entries = tomllib.loads(ALLOWED.read_text()).get("corrected", []) if ALLOWED.exists() else []
    for entry in entries:
        if set(entry) != {"file", "correction"} or len(entry["correction"]) < 40:
            raise SystemExit(f"{ALLOWED.name}: a corrected record needs file and at least 40 characters of its correction: {entry}")
    return {entry["file"]: entry["correction"] for entry in entries}


def check_record(name: str, text: str, correction: str, status: dict) -> list[str]:
    """Before the correction the usual rules apply. Without it they apply to the whole file."""
    before, found, _ = text.partition(correction)
    problems = check_text(name, before, status, [])
    return problems if found else [f"{name}: the correction named in {ALLOWED.name} is gone", *problems]


def negated(before: str) -> bool:
    """Is there a "not" between the start of the clause and the claim that follows `before`?"""
    return bool(NEGATED.search(CLAUSE.split(before)[-1]))


def _plain(text: str) -> str:
    """Remove markup that could split a claim, and keep the length of every line's position."""
    text = re.sub(r"[*_`]|</?(?:b|i|em|strong|span|code)\b[^>]*>", "", text)
    return text.replace("&nbsp;", " ").replace("\u00a0", " ").replace("&#37;", "%").replace("&percnt;", "%")


def check_text(name: str, text: str, status: dict, exceptions: list[dict]) -> list[str]:
    problems = []
    for match in BLOCK.finditer(text):
        kind = match["kind"]
        if kind not in BLOCKS:
            problems.append(f"{name}: unknown block conformance:{kind}; choose from {', '.join(BLOCKS)}")
        elif match["body"].strip() != BLOCKS[kind](status):
            problems.append(f"{name}: the block conformance:{kind} is out of date. Run: python3 conformance/run.py claims --write")
    outside = BLOCK.sub(lambda match: "\n" * match[0].count("\n"), text)
    for entry in exceptions:
        if entry["file"] == name:
            if entry["text"] not in outside:
                problems.append(f"{name}: allowed-claims.toml excuses text that is gone: {entry['text'][:60]!r}")
            outside = outside.replace(entry["text"], "\n" * entry["text"].count("\n"))
    lines = [_plain(line) for line in outside.split("\n")]
    for number, line in enumerate(lines, 1):
        # A claim may be wrapped onto the next line.
        following = lines[number].strip() if number < len(lines) else ""
        joined = f"{line.rstrip()} {following}" if line.strip() and following else line
        previous = lines[number - 2].strip() + " " if number > 1 else ""
        hits = {found[0] for found in WORDS.finditer(joined) if found.start() < len(line) and not negated(previous + joined[: found.start()])}
        hits |= {found[0] for pattern in NUMBERS for found in pattern.finditer(joined) if found.start() < len(line)}
        problems += [f"{name}:{number}: hand-written claim: {' '.join(hit.split())[:110]!r}" for hit in sorted(hits, key=len)[:1]]
    return problems


def check(status: dict) -> list[str]:
    exceptions, records = allowed(), corrected()
    problems = []
    for path in files():
        name = path.relative_to(ROOT).as_posix()
        text = path.read_text(encoding="utf-8", errors="replace")
        problems += check_record(name, text, records[name], status) if name in records else check_text(name, text, status, exceptions)
    present = {path.relative_to(ROOT).as_posix() for path in files()}
    problems += [f"allowed-claims.toml names a file that does not exist: {name}" for name in [*(entry["file"] for entry in exceptions), *records] if name not in present]
    return problems


def write(status: dict) -> list[str]:
    changed = []
    for path in files():
        text = path.read_text(encoding="utf-8", errors="replace")
        fresh = BLOCK.sub(lambda match: f"{match['open']}\n{BLOCKS[match['kind']](status)}\n{match['close']}" if match["kind"] in BLOCKS else match[0], text)
        if fresh != text:
            path.write_text(fresh, encoding="utf-8")
            changed.append(path.relative_to(ROOT).as_posix())
    return changed
