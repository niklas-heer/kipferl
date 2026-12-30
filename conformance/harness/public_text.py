"""Which sentences do people read about Kipferl, and which of them talk about compatibility?

claims.py needs every such sentence, also one that is wrapped over lines, split by a tag, or spread over the attributes of a component. So each
kind of file is first turned into blocks of plain text: a paragraph, a list item, a table row, a tag with its attributes, or a string of a program.
"""

import ast
import html
import re
from collections.abc import Iterator
from pathlib import Path

from .case import ROOT

NOTES = ".github/release-notes"
SOURCES = (
    "README.md", "CHANGELOG.md", "website/content/**/*.mdx", "website/content/**/*.md", "website/src/**/*.tsx", "website/src/**/*.ts", "website/public/**/*.txt",
    "Cargo.toml", "crates/*/Cargo.toml", "website/package.json", "crates/kipferl-cli/src/**/*.rs", ".github/scripts/generate_release_notes.py",
)
# Posts about old versions keep what they said on their day. A new post is not in this list, so it is checked.
OLD_POSTS = tuple(f"website/src/app/blog/{name}/" for name in ("kipferl-0-6", "kipferl-0-7", "kipferl-0-7-rc-1", "rust-migration", "tree-shaken-builds"))
NOT_READ = re.compile(r"(?:^|/)tests?(?:/|\.\w+$|_)|\.test\.\w+$|/completions\.rs$")  # the completions repeat the help of each command
# A command in a block of code. A comment behind it is text.
COMMAND = re.compile(r"(?:\$ )?(?:python3?|mise|cargo|git|curl|cd|import|from|export|kipferl (?:run|new|init|dev|check|build|release|test|add|sync|deps|completions))\b[^#]*")

INLINE = {"a", "abbr", "b", "br", "code", "em", "i", "kbd", "Link", "mark", "small", "span", "strong", "sub", "sup", "u", "wbr"}
TAG = re.compile(r"<(/?)([A-Za-z][\w.]*)((?:[^<>\"'{}]|\"[^\"]*\"|'[^']*'|\{(?:[^{}]|\{(?:[^{}]|\{[^{}]*\})*\})*\})*)>")
STRING = re.compile(r"\"(?:[^\"\\\n]|\\.)*\"|'(?:[^'\\\n]|\\.)*'|`(?:[^`\\]|\\.)*`", re.S)
NOT_TEXT = re.compile(r"(?:class(?:Name)?|href|src|id|key|style|rel|target|type|viewBox|d|fill|stroke|xmlns)$")
SENTENCE = re.compile(r"(?<=[.!?])[\"')\]]*\s+(?=[\"'(\[]*[A-Z0-9`])|(?<=[.!?][\"')])\s+")


def _version(name: str) -> tuple[int, ...]:
    return tuple(int(part) for part in re.findall(r"\d+", name))


def paths(root: Path = ROOT) -> list[Path]:
    found = {path for pattern in SOURCES for path in root.glob(pattern) if path.is_file()}
    notes = sorted((root / NOTES).glob("v*.md"), key=lambda path: (*_version(path.stem)[:3], "-" not in path.stem, path.stem))
    name = lambda path: path.relative_to(root).as_posix()
    return sorted(path for path in {*found, *notes[-1:]} if not name(path).startswith(OLD_POSTS) and not NOT_READ.search(name(path)) and "node_modules" not in path.parts)


def plain(text: str) -> str:
    """Without the marks of Markdown and with single spaces."""
    text = re.sub(r"!?\[([^\]]*)\]\([^)]*\)", r"\1", text)
    text = html.unescape(re.sub(r"[*`]|(?<![\w_])_(?=[^\W_])|(?<=[^\W_])_(?![\w_])", "", text)).replace("\u00a0", " ")
    return re.sub(r"\bKipferl v?\d+\.\d+\.\d+(?:-[\w.]+)?", "Kipferl VERSION", " ".join(text.split()))  # a release changes no other word


def _attributes(text: str) -> str:
    """The texts of one tag together, because <Stat value="100%" label="CPython compatibility" /> says one thing."""
    found = [(name, value[1:-1]) for name, value in re.findall(r"([\w-]+)\s*=\s*\{?\s*(\"[^\"]*\"|'[^']*'|`[^`]*`)", text)]
    return " ".join(value for name, value in found if not NOT_TEXT.match(name))


def _tags(text: str) -> str:
    """Words around <a> or <strong> belong together. Any other tag ends a block."""

    def replace(match: re.Match) -> str:
        said = _attributes(match[3])
        if match[2] in INLINE:
            return f"\n\n{said}\n\n" if said and match[2] not in ("a", "Link", "span", "code") else "\n" if match[2] == "br" else ""
        return f"\n\n{said}\n\n"

    before = None
    while before != text:  # a tag may stand in an attribute of another one
        before, text = text, TAG.sub(replace, text)
    return text


def _markdown(text: str) -> list[str]:
    text = re.sub(r"<!--.*?-->|\{/\*.*?\*/\}|^import [^;\n]* from [^\n]*$", "", text, flags=re.S | re.M)
    blocks, current, fenced = [], [], False
    for line in _tags(text).split("\n"):
        stripped = line.strip()
        fence = stripped.startswith(("```", "~~~"))
        starts = fenced or fence or not stripped or re.match(r"[-*+] |\d+[.)] |#+ |\||>|---$|[\w-]+: ", stripped)
        if starts and current:
            blocks.append(" ".join(current))
            current = []
        if fence:
            fenced = not fenced
        elif stripped:
            current.append(COMMAND.sub("", stripped, count=1) if fenced else re.sub(r"^(?:[-*+] |\d+[.)] |#+ |> ?)+", "", stripped).strip("|"))
    return [*blocks, " ".join(current)]


CODE = re.compile(r"=>|===|&&|\|\||\?\.|\w\(|\w\[|\w: \w+[;,]|^\s*[)}\]]|\b(?:const|let|function|type|interface) \w+")


def _script(text: str, jsx: bool) -> list[str]:
    """TypeScript with JSX: strings, attributes and the text between tags."""
    text = re.sub(r"/\*.*?\*/|(?<![:\"'`\w/])//[^\n]*", "", text, flags=re.S)
    text = re.sub(r"^\s*(?:import|export) [^;]*? from .*$", "", text, flags=re.M)
    text = re.sub(r"\{\s*(\"[^\"]*\"|'[^']*'|`[^`]*`)\s*\}", lambda match: match[1][1:-1], _tags(text))  # {" "} and {"text"} between tags
    text = re.sub(r"([\"'`])\s*\+\s*([\"'`])", "", text)
    strings = [re.sub(r"\$\{[^{}]*\}", "0", match[0][1:-1]) for match in STRING.finditer(text)]
    if not jsx:
        return strings
    # A value between words, often a number. A tag became an empty line, so the braces around text with tags are a function and not a value.
    text = re.sub(r"\{(?:(?!\n\s*\n)[^{}<>])*\}", " 0 ", text)
    return [*strings, *(block for block in re.split(r"\n\s*\n", text) if not CODE.search(block))]


def _rust(text: str) -> list[str]:
    """The strings and the documentation comments, which clap shows as help."""
    text = re.split(r"#\[cfg\(test\)\]", text)[0]
    # Only the comments of a command, an argument or a value are help. Those of a function are for programmers.
    comments = re.findall(r"((?:^[ \t]*///[^\n]*\n)+)(?:[ \t]*#\[[^\n]*\n)*(?![ \t]*(?:pub(?:\([\w ]+\))? )?(?:(?:const |async |unsafe )*fn|struct|impl|const|static|mod|trait|type|use)\b)", text, re.M) if "clap" in text else []
    code = re.sub(r"^[ \t]*//[^\n]*$", "", text, flags=re.M)
    strings = [match[1] or match[2] or "" for match in re.finditer(r"r#\"(.*?)\"#|\"((?:[^\"\\]|\\.)*)\"", code, re.S)]
    lines = lambda string: re.split(r"\n\s*\n|\\n", re.sub(r"\\\n\s*", "", string))
    return [re.sub(r"^[ \t]*///", "", block, flags=re.M) for block in comments] + [part for string in strings for part in lines(string)]


def _python(text: str) -> list[str]:
    found = []
    for node in ast.walk(ast.parse(text)):
        if isinstance(node, ast.JoinedStr):
            found.append("".join(part.value if isinstance(part, ast.Constant) else "0" for part in node.values))
        elif isinstance(node, ast.Constant) and isinstance(node.value, str):
            found.append(node.value)
    return [block for string in found for block in _markdown(string)]


def _changelog(text: str) -> str:
    """What is not released yet, and the newest version. Older parts are history."""
    parts = re.split(r"^(?=## )", text, flags=re.M)
    newest = next((index for index, part in enumerate(parts) if re.match(r"## \[?v?\d", part)), len(parts) - 1)
    return "".join(parts[: newest + 1])


def blocks(name: str, text: str) -> list[str]:
    suffix = name.rpartition(".")[2]
    if name == "CHANGELOG.md":
        text = _changelog(text)
    if suffix in ("tsx", "ts", "jsx", "js"):
        return _script(text, suffix.endswith("x"))
    if suffix == "rs":
        return _rust(text)
    if suffix == "py":
        return _python(text)
    if suffix in ("toml", "json"):
        return re.findall(r"^\s*\"?description\"?\s*[=:]\s*\"((?:[^\"\\]|\\.)*)\"", text, re.M)
    return _markdown(text)


def sentences(name: str, text: str) -> Iterator[str]:
    seen = set()
    for block in blocks(name, text):
        for sentence in SENTENCE.split(plain(block)):
            if sentence and sentence not in seen and sum(bool(re.search(r"[^\W\d_]{2,}", word)) for word in sentence.split()) >= 2:
                seen.add(sentence)
                yield sentence


THINGS = r"(?:behaviou?rs?|tests?|checks?|cases?|scripts?|programs?|modules?|differences?|incompatibilit\w+)"
COMPARES = re.compile(
    r"\bc-?python\b|\bpython 3(?:\.\d+)?\b|\bpython3\.\d+\b|\bpython (?:language|standard|specification|semantics)\b|\bstandard python\b|\b(?:in)?compatib\w*|\bparity\b|\bconform\w*|\bdrop[\s-]?in\b"
    r"|\bdifferen(?:ce|t|tly)s?\b[^.]*\b(?:python|kipferl)\b|\b(?:python|kipferl)\b[^.]*\bdifferen(?:ce|t|tly)s?\b|\bdiffers?\b|\bstandard[\s-]library\b|\bstdlib\b"
    r"|\b(?:same|identical|exactly|just|works?|behaves?|runs?) (?:\w+ )?(?:as|to|like|in) (?:\w+ )?python\b"
    rf"|\b\d[\d,.]*\s*(?:%|percent)?\+?\s*(?:(?:of|/|out of)\s*)?(?:[\w-]+\s+){{0,3}}{THINGS}\b|\b{THINGS}\b[^.]{{0,40}}\b\d[\d,]*\s*(?:/|of|out of)\s*\d"
    r"|\b(?:all|any|every|most|existing|unmodified) (?:[\w-]+ ){0,2}(?:scripts?|programs?|python)\b|\b(?:zero|no|only|few) (?:[\w-]+ ){0,2}(?:differences?|incompatibilit\w+)\b|\b(?:unchanged|unmodified|without (?:any )?(?:changes?|modifications?|rewrit\w+))\b",
    re.I,
)
SUPPORTS = re.compile(r"\b(?:supports?|supported|includes?|provides?|offers?|ships?|comes? with|works? with|has|have|implements?|covers?|contains?|bundles?|built[\s-]in)\b", re.I)


# These names of modules are also ordinary words, so they count only next to the word "module".
ORDINARY = set("binary calendar cmd code commands copy email formatter glob html keyword locale logging math numbers operator parser pipes platform profile queue random resource secrets select selectors signal site stat statistics string struct symbol test textwrap this time token trace types warnings".split())


def modules_in(sentence: str, modules: list[str]) -> list[str]:
    """Modules of CPython whose name stands in the sentence."""
    words = set(re.findall(r"(?<![\w./-])[a-z_][\w]*(?:\.[a-z_]\w*)*(?![\w/-]|\.\w)", sentence))
    return sorted(word for word in words & set(modules) if word not in ORDINARY or re.search(rf"\b{word} modules?\b|\bmodules? {word}\b", sentence))


NEGATED = re.compile(r"\b(?:no|not|never|cannot|without|missing|unsupported|lacks?|instead of|\w+n['\u2019]t)\b", re.I)


def supports_missing(sentence: str, modules: list[str], missing: set[str]) -> list[str]:
    """Modules that Kipferl does not have, in a sentence that offers them."""
    return [name for name in modules_in(sentence, modules) if name in missing] if SUPPORTS.search(sentence) and not NEGATED.search(sentence) else []


def about_compatibility(sentence: str, modules: list[str]) -> bool:
    return bool(COMPARES.search(sentence) or SUPPORTS.search(sentence) and modules_in(sentence, modules))
