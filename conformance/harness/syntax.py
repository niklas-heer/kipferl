"""The syntax part of the matrix: which programs there are, and the proof that they cover Python's grammar.

CPython describes its own grammar in the documentation of the `ast` classes, for example
"FunctionDef(identifier name, arguments args, stmt* body, ...)". `?` marks an optional field and `*` a repeated one. `gaps()` reads it and
lists everything that no program uses. A node of a new Python version therefore fails the check until somebody adds a program.
"""

import ast
import re
from collections.abc import Iterator

from . import syntax_values as data

# What a program in a file cannot contain, or what has nothing to compare.
OTHER_MODES = {"Interactive", "Expression", "FunctionType", "TypeIgnore"}  # the prompt, eval() and type comments
IMPOSSIBLE = {
    **{f"{node}.type_comment present": "only a type checker reads it" for node in ("Assign", "AsyncFor", "AsyncFunctionDef", "AsyncWith", "For", "FunctionDef", "With", "arg")},
    **{f"Module.type_ignores {shape}": "only a type checker reads it" for shape in ("one", "many")},
    **{f"{field} none": "the grammar needs at least one" for field in (
        "Assign.targets", "Delete.targets", "Global.names", "Nonlocal.names", "Import.names", "ImportFrom.names", "BoolOp.values", "Compare.ops", "Compare.comparators", "Set.elts",
        "ListComp.generators", "SetComp.generators", "DictComp.generators", "GeneratorExp.generators", "With.items", "AsyncWith.items", "Match.cases", "MatchOr.patterns", "TryStar.handlers",
    )},
    **{f"{node}.body none": "a block is never empty" for node in ("AsyncFor", "AsyncFunctionDef", "AsyncWith", "ClassDef", "ExceptHandler", "For", "FunctionDef", "If", "Try", "TryStar", "While", "With", "match_case")},
    "Module.type_ignores TypeIgnore": "only a type checker reads it",
    "BoolOp.values one": "and needs two values", "MatchOr.patterns one": "| needs two patterns",
    "ImportFrom.level absent": "the parser always sets it", "Starred.ctx Del": "del *a is refused",
}  # fmt: skip
INT_FIELDS = {"AnnAssign.simple": (0, 1), "comprehension.is_async": (0, 1), "FormattedValue.conversion": (-1, 97, 114, 115)}
CONSTANTS = {"Constant.value": ("NoneType", "bool", "int", "float", "complex", "str", "bytes", "ellipsis"), "MatchSingleton.value": ("NoneType", "bool")}
# Places that never hold a free expression.
NO_EXPRESSION = {"JoinedStr.values", "FormattedValue.format_spec"}
INSIDE = {"FormattedValue": "JoinedStr"}  # kinds that only exist inside another one


def grammar() -> dict[str, list[tuple[str, str, str]]]:
    """Per node: its fields as (type, "", "?" or "*", name). Groups such as `operator` map to their members in `groups`."""
    found = {}
    for name in dir(ast):
        node = getattr(ast, name)
        text = getattr(node, "__doc__", None) or ""
        if not isinstance(node, type) or not issubclass(node, ast.AST) or name in OTHER_MODES or text.lower().startswith("deprecated") or " = " in text or not text:
            continue
        fields = re.match(r"\w+\((.*)\)$", text)
        found[name] = [(kind, mark, field) for kind, mark, field in re.findall(r"(\w+)([?*]?) (\w+)", fields[1])] if fields else []
    return found


def groups() -> dict[str, list[str]]:
    """The kinds of each abstract type, such as expr or operator."""
    found = {}
    for name in dir(ast):
        text = getattr(getattr(ast, name), "__doc__", None) or ""
        match = re.match(rf"{name} = (.*)$", text, re.DOTALL)
        if match and isinstance(getattr(ast, name), type):
            found[name] = re.findall(r"(?:^|\| )(\w+)", re.sub(r"\s+", " ", match[1]))
    return found


def _shape(value: object, mark: str) -> str:
    if mark == "?":
        return "absent" if value is None else "present"
    return ("none", "one", "many")[min(len(value), 2)]


def _required() -> set[str]:
    nodes, kinds = grammar(), groups()
    needed = set(nodes)
    for node, fields in nodes.items():
        for kind, mark, field in fields:
            place = f"{node}.{field}"
            if mark:
                needed |= {f"{place} {shape}" for shape in (("absent", "present") if mark == "?" else ("none", "one", "many"))}
            if kind == "int" and mark == "":
                needed |= {f"{place} {value}" for value in INT_FIELDS.get(place, ("of a new kind",))}
            if kind == "constant":
                needed |= {f"{place} {value}" for value in CONSTANTS.get(place, ("of a new kind",))}
            if kind in kinds and not any(nodes.get(member) for member in kinds[kind]):  # operators and contexts
                needed |= {f"{place} {member}" for member in kinds[kind]}
    return needed


def _used(source: str) -> set[str]:
    nodes, kinds = grammar(), groups()
    plain = {kind for kind, members in kinds.items() if not any(nodes.get(member) for member in members)}
    found = set()
    for node in ast.walk(ast.parse(source)):
        name = type(node).__name__
        found.add(name)
        for kind, mark, field in nodes[name]:
            value = getattr(node, field, None)
            place = f"{name}.{field}"
            if mark:
                found.add(f"{place} {_shape(value, mark)}")
            if kind == "int":
                found.add(f"{place} {value}")
            if kind == "constant":
                found.add(f"{place} {type(value).__name__}")
            if kind in plain:
                found |= {f"{place} {type(item).__name__}" for item in (value if isinstance(value, list) else [value])}
    return found


def _places(sources: list[str], hit) -> set[str]:
    """The fields that hold a node for which `hit` is true."""
    found = set()
    for source in sources:
        try:
            tree = ast.parse(source)
        except SyntaxError:
            continue
        for node in ast.walk(tree):
            for field, value in ast.iter_fields(node):
                if any(hit(item) for item in (value if isinstance(value, list) else [value])):
                    found.add(f"{type(node).__name__}.{field}")
    return found


def gaps() -> list[str]:
    """What Python's grammar has and the programs do not use."""
    nodes, kinds = grammar(), groups()
    needed = _required()
    used = set().union(*(_used(source) for source in data.SNIPPETS.values()))
    missing = [f"no program in SNIPPETS uses {item}" for item in sorted(needed - used - set(IMPOSSIBLE))]
    missing += [f"IMPOSSIBLE lists {item}, but a program uses it or it does not exist" for item in sorted(set(IMPOSSIBLE) - (needed - used))]

    def marked(node: object) -> bool:
        return isinstance(node, ast.Name) and node.id == "MARK" or isinstance(node, ast.Attribute) and marked(node.value)

    found = {
        "expr": _places([place_source(text, value) for text in data.POSITIONS.values() for value in ("MARK", "MARK.x")], marked),
        "stmt": _places([block_source(text, "MARK") for text in data.BLOCKS.values()], lambda node: isinstance(node, ast.Expr) and marked(node.value)),
        "pattern": _places([pattern_source(text, "MARK") for text in data.PATTERN_POSITIONS.values()], lambda node: isinstance(node, ast.MatchAs) and node.name == "MARK"),
    }
    for kind, name in (("expr", "POSITIONS"), ("stmt", "BLOCKS"), ("pattern", "PATTERN_POSITIONS")):
        places = {f"{node}.{field}" for node, fields in nodes.items() for type_, _, field in fields if type_ == kind} - NO_EXPRESSION
        missing += [f"no entry in {name} puts something at {place}" for place in sorted(places - found[kind])]
    filled = {
        "expr": (data.EXPRESSIONS, lambda text: ast.walk(ast.parse(f"async def f(): x[{text}]" if text == "0:1" else f"async def f(): (0, {text})" if text.startswith("*") else f"async def f(): ({text})"))),
        "stmt": (data.STATEMENTS, lambda text: ast.walk(ast.parse(f"async def f():\n def g():\n  for i in x:\n   {statement(text, '   ')}" if "nonlocal" not in text else text))),
        "pattern": (data.PATTERNS, lambda text: ast.walk(ast.parse(pattern_source("[@]" if text.startswith("*") else "@", text)))),
    }
    for kind, (texts, walk) in filled.items():
        seen: set[str] = set()
        for text in texts.values():
            try:
                seen |= {type(node).__name__ for node in walk(text)}
            except SyntaxError:
                if kind != "pattern":  # some patterns are wrong on purpose
                    raise
        missing += [f"no example of {kind} is a {member}" for member in kinds[kind] if member not in seen and INSIDE.get(member) not in seen]
    return missing


def place_source(place: str, expression: str) -> str:
    return place.replace("@@", "\0@").replace("@", expression).replace("\0", "@")


def statement(text: str, indent: str) -> str:
    return text.replace("\n@", f"\n{indent}")


def block_source(block: str, text: str) -> str:
    lines = []
    for line in block.split("\n"):
        indent = line[: len(line) - len(line.lstrip())]
        lines.append(indent + statement(text, indent) if line.strip() == "@" else line)
    return "\n".join(lines)


def pattern_source(place: str, pattern: str) -> str:
    return (
        "class Q:\n    __match_args__ = ('attr',)\n    attr = 1\n"
        f"for s in {data.SUBJECTS}:\n    p = q = rest = r = whole = None\n    match s:\n        case {place.replace('@', pattern)}: log(s, p, q, rest, r, whole)"
    )


def scope_source(scope: str, source: str) -> str:
    text = data.SCOPES[scope]
    return text.replace("{}", source if text == "{}" else "\n".join(f"    {line}" for line in source.split("\n")))


def axes() -> Iterator[tuple[str, tuple[tuple[str, ...], ...]]]:
    """The tables: a name and the labels."""
    yield "program", (tuple(data.SNIPPETS),)
    for place in data.POSITIONS:
        yield f"place: {place}", (tuple(data.SCOPES), tuple(data.EXPRESSIONS))
    for block in data.BLOCKS:
        yield f"block: {block}", (tuple(data.STATEMENTS),)
    for place in data.PATTERN_POSITIONS:
        yield f"pattern: {place}", (tuple(data.PATTERNS),)


def source(table: str, labels: list[str] | tuple[str, ...]) -> str:
    """The program behind a table and its labels."""
    kind, _, name = table.partition(": ")
    if kind == "program":
        return data.SNIPPETS[labels[0]]
    if kind == "place":
        return scope_source(labels[0], place_source(data.POSITIONS[name], data.EXPRESSIONS[labels[1]]))
    if kind == "block":
        return block_source(data.BLOCKS[name], data.STATEMENTS[labels[0]])
    return pattern_source(data.PATTERN_POSITIONS[name], data.PATTERNS[labels[0]])
