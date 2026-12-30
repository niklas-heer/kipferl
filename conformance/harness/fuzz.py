"""Try random small expressions in both runtimes. A seed always gives the same expressions.

A mismatch is shrunk to a small expression and can be written as an ordinary case.
"""

import ast
import concurrent.futures
import hashlib
import json
import math
import random
import re
from dataclasses import dataclass, replace
from pathlib import Path

from .case import CASES, Case
from .execute import Program, run

PRELUDE = """
import json, os.path, re
try:
    from pathlib import PurePosixPath
except ImportError:
    pass

def t(number, get):
    print("\\x1eB|" + str(number))
    try:
        text = repr(get())
    except BaseException as error:
        text = "!" + type(error).__name__ + " " + repr(error.args)
    print("\\x1eR|" + str(number) + "|" + text + "\\x1eE")

"""
WORDS = ["", "a", "ab", "Hello World", "  pad  ", "one,two,,three", "x=1;y=2", "123", "-7", "ß", "É", "ǆ", "İ", "日本", "a\tb\nc", "\r\n", "aaa", "MiXed", "a-b_c.d", "'quote\"", "\\", "{}", "%s", "ａ", "Σς"]


@dataclass(frozen=True)
class Item:
    symbol: str
    template: str  # with {0}, {1} for the arguments
    arguments: tuple

    @property
    def source(self) -> str:
        parts = re.split(r"\{(\d)\}", self.template)
        return "".join(literal(self.arguments[int(part)]) if index % 2 else part for index, part in enumerate(parts))


def literal(value) -> str:
    """Source text for a value, without escapes that only some lexers know."""
    if isinstance(value, float) and not math.isfinite(value):
        return f"float('{value}')"
    if isinstance(value, dict):
        return "{" + ", ".join(f"{literal(key)}: {literal(item)}" for key, item in value.items()) + "}"
    if isinstance(value, list):
        return "[" + ", ".join(map(literal, value)) + "]"
    return repr(value)


class Generator:
    def __init__(self, seed: int):
        self.random = random.Random(seed)

    def text(self, limit: int = 10) -> str:
        choose = self.random
        if choose.random() < 0.6:
            return choose.choice(WORDS)
        return "".join(choose.choice("abcAB 01.,-_/%äß日") for _ in range(choose.randint(0, limit)))

    def integer(self) -> int:
        choose = self.random
        return choose.choice([0, 1, -1, 7, -10, 255, 1000, 1234567, -99999, 2**31, 2**53, choose.randint(-(10**6), 10**6)])

    def decimal(self) -> float:
        choose = self.random
        return choose.choice([0.0, -0.0, 1.0, 0.1, -2.5, 1e16, 1e-5, 123456.789, 1e22, 5e-324, 1.7976931348623157e308, float("inf"), float("-inf"), float("nan"), 0.5, 1.5, 2.675, choose.uniform(-1000, 1000), choose.random() * 10 ** choose.randint(-20, 20)])

    def spec(self, kind: str) -> str:
        choose = self.random
        fill = choose.choice(["", "", "", "*", "0", "é"])
        align = choose.choice("<>^=") if fill or choose.random() < 0.5 else ""
        sign = choose.choice(["", "", "+", "-", " "])
        alternate = choose.choice(["", "", "", "#"])
        width = choose.choice(["", "", "5", "12", "05", "1"])
        comma = choose.choice(["", "", "", ",", "_"])
        precision = choose.choice(["", "", ".0", ".2", ".5", ".12"])
        types = {"int": "bcdoxXneEfFgG%", "float": "eEfFgGn%", "str": "s"}[kind]
        return fill + align + sign + alternate + width + comma + precision + choose.choice(["", *types])

    def pattern(self, depth: int = 2) -> str:
        choose = self.random
        atoms = ["a", "b", "ab", ".", r"\d", r"\w", r"\s", "[ab]", "[^a]", "[a-c0-2]", r"\b", "^", "$", r"\.", "é"]
        parts = []
        for _ in range(choose.randint(1, 3)):
            if depth and choose.random() < 0.4:
                inner = self.pattern(depth - 1)
                part = choose.choice(["({})", "(?:{})", "(?P<n%d>{})" % choose.randint(1, 9), "(?={})", "(?!{})"]).format(inner)
            else:
                part = choose.choice(atoms)
            if choose.random() < 0.35 and part not in ("^", "$", r"\b") and not part.startswith(("(?=", "(?!")):
                part += choose.choice(["*", "+", "?", "{1,2}", "{2}", "*?", "+?", "??"])
            parts.append(part)
        found = "".join(parts)
        return found + "|" + choose.choice(atoms) if choose.random() < 0.15 else found

    def value(self, depth: int = 2):
        choose = self.random
        kind = choose.randint(0, 7 if depth else 4)
        if kind <= 1:
            return self.text()
        if kind == 2:
            return self.integer()
        if kind == 3:
            return self.decimal()
        if kind == 4:
            return choose.choice([True, False, None])
        if kind <= 5:
            return [self.value(depth - 1) for _ in range(choose.randint(0, 3))]
        return {self.text(4): self.value(depth - 1) for _ in range(choose.randint(0, 3))}

    def path(self) -> str:
        choose = self.random
        return choose.choice(["", "/", "//", "."]) + "/".join(choose.choice(["a", "b.txt", "..", ".", "", ".hidden", "c.tar.gz", "x.", "日", " "]) for _ in range(choose.randint(0, 4)))

    def item(self, domain: str) -> Item:
        choose = self.random
        if domain == "format":
            kind = choose.choice(["int", "float", "str"])
            value = {"int": self.integer, "float": self.decimal, "str": self.text}[kind]()
            if choose.random() < 0.3:
                percent = "%" + choose.choice(["", "-", "0", "+", " ", "#"]) + choose.choice(["", "6", "3"]) + choose.choice(["", ".2", ".0"]) + choose.choice({"int": "dixXo", "float": "eEfFgG", "str": "sr"}[kind])
                return Item("builtins.str.__mod__", "{0} % ({1},)", (percent, value))
            return Item("builtins.format", "format({0}, {1})", (value, self.spec(kind)))
        if domain == "str":
            name, count = choose.choice(STR_METHODS)
            arguments = [self.text()]
            for shape in count:
                arguments.append(self.text(3) if shape == "s" else choose.randint(-4, 14))
            names = ", ".join(f"{{{index}}}" for index in range(1, len(arguments)))
            return Item(f"builtins.str.{name}", f"{{0}}.{name}({names})", tuple(arguments))
        if domain == "number":
            form = choose.randint(0, 7)
            digits = choose.choice([str(self.integer()), repr(self.decimal()), " 12 ", "1_000", "0x1f", "1__0", "٣", "1e5", "+5", "", "0b11", "z9", ".5", "5.", "1e", "nan", "-inf"])
            if form == 0:
                return Item("builtins.int", "int({0})", (digits,))
            if form == 1:
                return Item("builtins.int", "int({0}, {1})", (digits, choose.choice([0, 2, 8, 10, 16, 36, 1])))
            if form == 2:
                return Item("builtins.float", "float({0})", (digits,))
            if form == 3:
                return Item("builtins.float.__repr__", "{0}", (self.decimal(),))
            if form == 4:
                return Item("builtins.round", "round({0}, {1})", (self.decimal(), choose.randint(-3, 5)))
            if form == 5:
                return Item("builtins.divmod", "divmod({0}, {1})", (choose.choice([self.integer(), self.decimal()]), choose.choice([3, -3, 0, 2.5, -0.5])))
            if form == 6:
                name = choose.choice(["hex", "oct", "bin"])
                return Item(f"builtins.{name}", f"{name}({{0}})", (self.integer(),))
            return Item("builtins.int.__pow__", "{0} ** {1}", (choose.randint(-9, 9), choose.randint(-3, 9)))
        if domain == "re":
            text = "".join(choose.choice("aabb01 .é\n") for _ in range(choose.randint(0, 9)))
            name = choose.choice(["search", "match", "fullmatch"])
            form = choose.randint(0, 4)
            if form == 0:
                return Item("re.findall", "re.findall({0}, {1})", (self.pattern(), text))
            if form == 1:
                return Item("re.split", "re.split({0}, {1})", (self.pattern(), text))
            if form == 2:
                return Item("re.sub", "re.sub({0}, {1}, {2})", (self.pattern(), choose.choice(["-", "", r"\g<0>!", r"[\1]"]), text))
            return Item(f"re.{name}", f"(lambda m: m and (m.span(), m.groups(), m.groupdict()))(re.{name}({{0}}, {{1}}))", (self.pattern(), text))
        if domain == "json":
            if choose.random() < 0.5:
                options = choose.choice(["", ", indent=2", ", sort_keys=True", ", ensure_ascii=False", ", separators=(',', ':')", ", indent=0"])
                return Item("json.dumps", "json.dumps({0}" + options + ")", (self.value(),))
            text = json.dumps(self.value(), ensure_ascii=choose.random() < 0.5)
            if choose.random() < 0.5 and text:  # break it somewhere
                where = choose.randrange(len(text))
                text = text[:where] + choose.choice(["", ",", "}", "]", '"', " ", "0", "\\", "x"]) + text[where + 1 :]
            return Item("json.loads", "json.loads({0})", (text,))
        if domain == "path":
            name = choose.choice(["normpath", "split", "splitext", "basename", "dirname", "isabs", "join", "commonprefix", "commonpath"])
            if name == "join":
                return Item("os.path.join", "os.path.join({0}, {1})", (self.path(), self.path()))
            if name.startswith("common"):
                return Item(f"os.path.{name}", f"os.path.{name}([{{0}}, {{1}}])", (self.path(), self.path()))
            if choose.random() < 0.4:
                attribute = choose.choice(["parts", "name", "stem", "suffix", "suffixes", "parent"])
                shown = "str(PurePosixPath({0}).parent)" if attribute == "parent" else "PurePosixPath({0})." + attribute
                return Item(f"pathlib.PurePosixPath.{attribute}", shown, (self.path(),))
            return Item(f"os.path.{name}", f"os.path.{name}({{0}})", (self.path(),))
        raise ValueError(domain)


STR_METHODS = [
    ("upper", ""), ("lower", ""), ("title", ""), ("capitalize", ""), ("swapcase", ""), ("casefold", ""), ("strip", ""), ("strip", "s"), ("lstrip", "s"), ("rstrip", "s"),
    ("split", ""), ("split", "s"), ("split", "si"), ("rsplit", "si"), ("splitlines", ""), ("partition", "s"), ("rpartition", "s"), ("replace", "ss"), ("replace", "ssi"),
    ("find", "s"), ("find", "si"), ("rfind", "s"), ("index", "s"), ("count", "s"), ("startswith", "s"), ("endswith", "s"), ("center", "i"), ("ljust", "i"), ("rjust", "i"),
    ("zfill", "i"), ("expandtabs", ""), ("isalpha", ""), ("isdigit", ""), ("isalnum", ""), ("isspace", ""), ("isupper", ""), ("islower", ""), ("istitle", ""),
    ("isidentifier", ""), ("isprintable", ""), ("isdecimal", ""), ("isnumeric", ""), ("removeprefix", "s"), ("removesuffix", "s"), ("join", "s"), ("encode", ""),
]
DOMAINS = ("format", "str", "number", "re", "json", "path")


def evaluate(program: Program, items: list[Item]) -> list[str]:
    """Run the items in one process. A crash or a syntax error costs only the item that caused it."""
    if not items:
        return []
    source = PRELUDE + "".join(f"t({number}, lambda: {item.source})\n" for number, item in enumerate(items)) + 'print("\\x1eDONE")\n'
    observed, _ = run(Case(Path("fuzz"), "fuzz", source.encode(), timeout=6), program, prefix="kfc-fuzz-")
    output = observed.stdout.encode("latin-1").decode("utf-8", "backslashreplace")
    found = {int(match[1]): match[2] for match in re.finditer(r"\x1eR\|(\d+)\|(.*?)\x1eE\n", output, re.S)}
    if "\x1eDONE" in output:
        return [found.get(number, "?no answer") for number in range(len(items))]
    begun = [int(number) for number in re.findall(r"\x1eB\|(\d+)", output)]
    if not begun:
        if len(items) == 1:
            last = observed.stderr.strip().splitlines()
            return [f"?does not start: {last[-1] if last else observed.status}"]
        middle = len(items) // 2
        return evaluate(program, items[:middle]) + evaluate(program, items[middle:])
    guilty = begun[-1]
    answers = [found.get(number, "?no answer") for number in range(guilty)] + [f"?{observed.status}"]
    return answers + evaluate(program, items[guilty + 1 :])


def mismatches(cpython: Program, kipferl: Program, items: list[Item]) -> list[tuple[str, str] | None]:
    expected, actual = evaluate(cpython, items), evaluate(kipferl, items)
    broken = [item.source for item, answer in zip(items, expected) if answer.startswith("?") and answer != "?timeout"]
    if broken:
        raise SystemExit(f"the fuzzer wrote an expression that CPython cannot run: {broken[0]}")
    # An expression that is too slow for CPython itself says nothing. Kipferl alone being too slow is a difference.
    return [None if left == right or left == "?timeout" else (left, right) for left, right in zip(expected, actual)]


def _smaller(value) -> list:
    if isinstance(value, bool) or value is None:
        return []
    if isinstance(value, int):
        return [item for item in dict.fromkeys((0, 1, value // 10 if value > 0 else -(-value // 10), abs(value))) if item != value and abs(item) <= abs(value)]
    if isinstance(value, float):
        return [item for item in (0.0, 1.0, 1.5) if item != value] if value not in (0.0, 1.0, 1.5) else []
    if isinstance(value, str):
        cuts = [value[: len(value) // 2], value[len(value) // 2 :]] if len(value) > 1 else [""] if value else []
        cuts += [value[:index] + value[index + 1 :] for index in range(len(value))]
        cuts += [value[:index] + "a" + value[index + 1 :] for index in range(len(value)) if value[index] != "a"] if len(value) <= 6 else []
        return list(dict.fromkeys(cuts))
    if isinstance(value, list):
        return [*value, *(value[:index] + value[index + 1 :] for index in range(len(value))), *(value[:index] + [small] + value[index + 1 :] for index in range(len(value)) for small in _smaller(value[index]))]
    if isinstance(value, dict):
        pairs = list(value.items())
        return [*value.values(), *(dict(pairs[:index] + pairs[index + 1 :]) for index in range(len(pairs))), *({**value, key: small} for key, item in pairs for small in _smaller(item))]
    return []


def _kind(pair: tuple[str, str]) -> str:
    """Keep shrinking towards the same problem: a crash stays a crash, a missing error stays one."""
    shape = lambda text: text.split(" ")[0] if text[:1] in "!?" else "value"
    return f"{shape(pair[0])}/{shape(pair[1])}"


def _silent(pair: tuple[str, str]) -> bool:
    """Both give a value, so no error warns the program. Or only CPython raises one."""
    return pair[1][:1] not in "!?"


GIVES_ANOTHER, RAISES, RAISES_ANOTHER = "gives another result", "raises an error", "raises an error with another type or text"


def what(example: dict[str, str]) -> str:
    if _silent((example["cpython"], example["kipferl"])):
        return GIVES_ANOTHER
    return RAISES_ANOTHER if example["cpython"].startswith("!") and example["kipferl"].startswith("!") else RAISES


def _size(item: Item) -> tuple[int, str]:
    return len(item.source), item.source


def shrink(cpython: Program, kipferl: Program, item: Item, pair: tuple[str, str]) -> tuple[Item, tuple[str, str]]:
    for _ in range(25):
        candidates = [replace(item, arguments=item.arguments[:index] + (small,) + item.arguments[index + 1 :]) for index, value in enumerate(item.arguments) for small in _smaller(value)]
        candidates = sorted({candidate for candidate in map(_Hashable, candidates)}, key=lambda wrapped: _size(wrapped.item))[:80]
        items = [wrapped.item for wrapped in candidates]
        for candidate, found in zip(items, mismatches(cpython, kipferl, items)):
            if found and _kind(found) == _kind(pair) and _size(candidate) != _size(item):
                item, pair = candidate, found
                break
        else:
            break
    return item, pair


class _Hashable:
    """Items may hold lists, so compare them by their source text."""

    def __init__(self, item: Item):
        self.item = item

    def __hash__(self) -> int:
        return hash(self.item.source)

    def __eq__(self, other) -> bool:
        return self.item.source == other.item.source


def fuzz(cpython: Program, kipferl: Program, seed: int, count: int, domains: tuple[str, ...] = DOMAINS, jobs: int = 4, minimise: bool = True) -> dict[str, dict]:
    """Return, for each symbol, how many expressions were tried and how many differ, with the smallest example."""
    batches = []
    for domain in domains:
        generator = Generator(int.from_bytes(hashlib.sha256(f"{seed} {domain}".encode()).digest()[:8]))
        items = [generator.item(domain) for _ in range(count)]
        batches += [items[start : start + 250] for start in range(0, count, 250)]
    results: dict[str, dict] = {}
    with concurrent.futures.ThreadPoolExecutor(max(1, jobs)) as pool:
        for items, found in zip(batches, pool.map(lambda batch: mismatches(cpython, kipferl, batch), batches)):
            for item, pair in zip(items, found):
                entry = results.setdefault(item.symbol, {"tried": 0, "different": 0, "failures": []})
                entry["tried"] += 1
                if pair:
                    entry["different"] += 1
                    entry["failures"].append((item, pair))
        failing = [entry for entry in results.values() if entry["failures"]]
        for entry in failing:
            entry["failures"].sort(key=lambda failure: (not _silent(failure[1]), _size(failure[0])))  # the dangerous one is the example
        smallest = list(pool.map(lambda entry: shrink(cpython, kipferl, *entry["failures"][0]) if minimise else entry["failures"][0], failing))
    for entry, (item, pair) in zip(failing, smallest):
        entry["example"] = {"source": item.source, "cpython": pair[0][:160], "kipferl": pair[1][:160]}
        entry["item"] = item
    return {symbol: results[symbol] for symbol in sorted(results)}


def write_case(entry: dict, symbol: str, folder: Path = CASES / "fuzz") -> Path:
    """Write the smallest example as a case that follows the rules in README.md."""
    source, expected = entry["item"].source, entry["example"]["cpython"]
    mark = hashlib.sha256(source.encode()).hexdigest()[:8]
    imports = [line for word, line in (("json.", "import json"), ("os.path.", "import os.path"), ("re.", "import re"), ("PurePosixPath", "from pathlib import PurePosixPath")) if re.search(rf"(?<![\w.]){re.escape(word)}", source)]
    if symbol == "builtins.float.__repr__":
        body = f"print(repr({source}))\n"
    elif expected.startswith("!"):
        kind = expected[1:].partition(" ")[0]
        kind = {"JSONDecodeError": "json.JSONDecodeError", "error": "re.error", "PatternError": "re.error"}.get(kind, kind)
        body = f"try:\n    print(repr({source}))\nexcept {kind} as error:\n    print(type(error).__name__, error.args)\n"
    else:
        body = f"print(repr({source}))\n"
    text = f"# behaviour: {symbol}.fuzz-{mark}\n# Found by the fuzzer.\n" + "".join(f"{line}\n" for line in imports) + ("\n" if imports else "") + body
    ast.parse(text)
    folder.mkdir(parents=True, exist_ok=True)
    path = folder / f"{symbol.replace('.', '_').strip('_')}_{mark}.py"
    path.write_text(text, encoding="utf-8")
    return path
