"""Mark every branch of a case, to see which way each runtime goes.

The marks are inserted as text, so the rest of the file stays as the author wrote it. Three questions are answered:
does every branch run under CPython, does Kipferl take the same path, and does the claimed symbol give the same kind of value?
"""

import ast
import itertools
import re

from .needs import needs_the_object

SAME_OUTPUT = "the output matches, but "
MARK = re.compile(r"\x1e(\d+)\x1f|\\x1e(\d+)\\x1f|\\u001e(\d+)\\u001f")
PLAIN = "('dict', 'list', 'tuple', 'str', 'bytes', 'bytearray', 'int', 'float', 'complex', 'bool', 'set', 'frozenset', 'NoneType')"
HELPER = '__kf_hit__ = lambda n: print(chr(30) + str(n) + chr(31), end="")'
KIND_MARK = re.compile(r"\x1e=(\w+)\x1f")
# A dict that stands in for an object is the classic way to look right, so plain data types are told apart from the rest.
HELPER += (
    "; __kf_kind__ = lambda value: (print(chr(30) + '=' + (type(value).__name__ if type(value).__name__ in "
    f"{PLAIN} else 'object') + chr(31), end=''), value)[1]"
)
# A function that the case stores or passes on keeps reporting what it returns, whatever name it is called by later. It reports plain
# data only, because a class in CPython may be a function in Kipferl, and a class cannot report anything.
HELPER += (
    f"; __kf_plain__ = lambda value: __kf_kind__(value) if type(value).__name__ in {PLAIN} else value"
    "; __kf_watch__ = lambda value: value if isinstance(value, type) else (lambda *items, **keywords: __kf_plain__(value(*items, **keywords))) if callable(value) else __kf_kind__(value)"
)
COMPOUND = (ast.If, ast.For, ast.While, ast.With, ast.Try, ast.TryStar, ast.Match, ast.FunctionDef, ast.ClassDef, ast.AsyncFunctionDef, ast.AsyncFor, ast.AsyncWith)


class _Marker:
    def __init__(self, source: bytes, claimed: set[str]):
        self.source = source
        self.claimed = claimed
        self.lines = source.splitlines(keepends=True)
        self.starts = [0]
        for line in self.lines:
            self.starts.append(self.starts[-1] + len(line))
        self.inserts: list[tuple[int, int, int, bytes]] = []
        self.points: list[tuple[int, str]] = []
        self.untouched: set[int] = set()  # nodes that need the object itself
        self.optional: set[int] = set()  # marks that CPython may miss

    def offset(self, line: int, column: int) -> int:
        return self.starts[line - 1] + column

    def insert(self, offset: int, text: str, after: bool = False) -> None:
        """Insert in the order of the calls. `after` puts text behind everything else there, the inner block first."""
        self.inserts.append((offset, int(after), -len(self.inserts) if after else len(self.inserts), text.encode()))

    def statement(self, node: ast.stmt, code: str) -> None:
        line, column = node.lineno, node.col_offset
        for decorator in getattr(node, "decorator_list", []):
            if (decorator.lineno, 0) < (line, 0):
                line = decorator.lineno
        if line != node.lineno:
            column = len(self.lines[line - 1]) - len(self.lines[line - 1].lstrip())
        elif getattr(node, "decorator_list", None):
            column = len(self.lines[line - 1]) - len(self.lines[line - 1].lstrip())
        if isinstance(node, COMPOUND):
            indent = self.lines[line - 1][:column].decode()
            self.insert(self.offset(line, column), f"{code}\n{indent}")
        else:
            self.insert(self.offset(line, column), f"{code}; ")

    def block(self, body: list[ast.stmt], description: str) -> None:
        first = body[0]
        if len(body) > 1 and isinstance(first, ast.Expr) and isinstance(first.value, ast.Constant) and isinstance(first.value.value, str):
            first = body[1]
        if isinstance(first, ast.If) and self.source.startswith(b"elif", self.offset(first.lineno, first.col_offset)):
            return  # its own branches carry the marks
        self.points.append((first.lineno, description))
        self.statement(first, f"__kf_hit__({len(self.points) - 1})")

    def end(self, body: list[ast.stmt], description: str) -> None:
        """Mark that the block ran to its end. Something around it may hide the exception that stopped it."""
        last = body[-1]
        if isinstance(last, ast.Return | ast.Raise | ast.Break | ast.Continue):
            return
        self.optional.add(len(self.points))
        self.points.append((last.lineno, description))
        line = self.lines[body[0].lineno - 1]
        code = f"__kf_hit__({len(self.points) - 1})"
        if body[0].lineno == last.lineno or not isinstance(last, COMPOUND):
            self.insert(self.offset(last.end_lineno, last.end_col_offset), f"; {code}", after=True)
        else:
            indent = line[: body[0].col_offset].decode()
            self.insert(self.offset(last.end_lineno, last.end_col_offset), f"\n{indent}{code}", after=True)

    def expression(self, node: ast.expr, description: str) -> None:
        self.points.append((node.lineno, description))
        self.insert(self.offset(node.lineno, node.col_offset), f"(__kf_hit__({len(self.points) - 1}) or (")
        self.insert(self.offset(node.end_lineno, node.end_col_offset), "))")

    def kind(self, node: ast.expr, helper: str = "__kf_kind__") -> None:
        self.insert(self.offset(node.lineno, node.col_offset), f"{helper}(")
        self.insert(self.offset(node.end_lineno, node.end_col_offset), ")")

    def names_claim(self, node: ast.AST) -> bool:
        name = node.attr if isinstance(node, ast.Attribute) else node.id if isinstance(node, ast.Name) else ""
        return name in self.claimed and isinstance(node.ctx, ast.Load)

    def visit(self, node: ast.AST) -> None:
        if isinstance(node, ast.pattern):
            return
        self.untouched |= {id(item) for item in needs_the_object(node)}
        if isinstance(node, ast.Call) and self.names_claim(node.func):
            self.kind(node)
            for child in (node.func.value if isinstance(node.func, ast.Attribute) else None, *node.args, *node.keywords):
                if child is not None:
                    self.visit(child)
            return
        if isinstance(node, ast.Attribute | ast.Name) and self.names_claim(node) and id(node) not in self.untouched:
            self.kind(node, "__kf_watch__")
        if isinstance(node, ast.If | ast.While | ast.For | ast.AsyncFor):
            self.block(node.body, f"the body of this {type(node).__name__.lower()}")
            if node.orelse:
                self.block(node.orelse, "this else branch")
        elif isinstance(node, ast.Try | ast.TryStar):
            if node.orelse:
                self.block(node.orelse, "the else branch of this try")
        elif isinstance(node, ast.With | ast.AsyncWith):
            self.end(node.body, "the end of this with block")
        elif isinstance(node, ast.ExceptHandler):
            self.block(node.body, "this except block")
        elif isinstance(node, ast.match_case):
            self.block(node.body, "this match case")
        elif isinstance(node, ast.FunctionDef | ast.AsyncFunctionDef):
            self.block(node.body, f"function {node.name}")
        elif isinstance(node, ast.Lambda):
            self.expression(node.body, "this lambda")
        elif isinstance(node, ast.IfExp):
            self.expression(node.body, "the value before if")
            self.expression(node.orelse, "the value after else")
        elif isinstance(node, ast.BoolOp):
            for value in node.values[1:]:
                self.expression(value, "this operand of and/or")
        elif isinstance(node, ast.Compare):
            for value in node.comparators[1:]:
                if any(isinstance(item, ast.Call | ast.NamedExpr) for item in ast.walk(value)):
                    self.expression(value, "this operand of a chained comparison")
        elif isinstance(node, ast.ListComp | ast.SetComp | ast.GeneratorExp):
            self.expression(node.elt, "the element of this comprehension")
        elif isinstance(node, ast.DictComp):
            self.expression(node.value, "the value of this comprehension")
        for child in ast.iter_child_nodes(node):
            self.visit(child)


def _claimed_names(tree: ast.AST, symbols: list[str]) -> set[str]:
    """How the case may write the symbols it claims."""
    names = {symbol.rpartition(".")[2] for symbol in symbols if not symbol.startswith(("syntax.", "runtime.", "__future__."))}
    for node in ast.walk(tree):
        if isinstance(node, ast.ImportFrom):
            names |= {alias.asname for alias in node.names if alias.asname and alias.name in names}
    return names


class Points(list):
    """For each mark, its line and what it stands for."""

    optional: set[int] = set()


def instrument(source: bytes, symbols: list[str]) -> tuple[bytes, Points]:
    """Return the marked source and its marks."""
    tree = ast.parse(source)
    marker = _Marker(source, _claimed_names(tree, symbols))
    body = [
        node
        for index, node in enumerate(tree.body)
        if not (index == 0 and isinstance(node, ast.Expr) and isinstance(node.value, ast.Constant)) and not (isinstance(node, ast.ImportFrom) and node.module == "__future__")
    ]
    if body:
        marker.statement(body[0], HELPER)
    marker.visit(tree)
    result = bytearray()
    position = 0
    for offset, _, _, text in sorted(marker.inserts):
        result += source[position:offset] + text
        position = offset
    points = Points(marker.points)
    points.optional = marker.optional
    # The marked copy must not say which case it is, so that no runtime can answer from a list.
    return re.sub(rb"(?m)^# behaviour:.*$", b"#", bytes(result + source[position:])), points


def other_kind(expected: str, actual: str, unordered: bool = False) -> str:
    wanted, found = KIND_MARK.findall(expected), KIND_MARK.findall(actual)
    if unordered:
        wanted, found = sorted(wanted), sorted(found)
    for left, right in itertools.zip_longest(wanted, found, fillvalue="no plain value"):
        if left != right:
            return f"{SAME_OUTPUT}the claimed symbol gives {left} in CPython and {right} in Kipferl"
    return ""


def without_marks(stdout: str) -> str:
    """What the case itself printed. Marks may stand elsewhere, because CPython holds text back while bytes go out at once."""
    return MARK.sub("", KIND_MARK.sub("", stdout))


def path(stdout: str) -> list[int]:
    return [int(next(group for group in match.groups() if group)) for match in MARK.finditer(stdout)]


def unreached(points: Points, taken: list[int], hidden: int = 0) -> list[str]:
    missing = sorted(set(range(len(points))) - set(taken) - points.optional)
    return [f"line {points[index][0] + hidden}: {points[index][1]} never runs under CPython" for index in missing]


def divergence(points: list[tuple[int, str]], expected: list[int], actual: list[int], unordered: bool, hidden: int = 0) -> str:
    if unordered:
        expected, actual = sorted(expected), sorted(actual)
    if expected == actual:
        return ""
    index = next((i for i, (a, b) in enumerate(zip(expected, actual)) if a != b), min(len(expected), len(actual)))
    say = lambda taken: f"line {points[taken[index]][0] + hidden}, {points[taken[index]][1]}" if index < len(taken) and taken[index] < len(points) else "the end"
    return f"{SAME_OUTPUT}Kipferl takes another path: step {index + 1} is {say(expected)} in CPython and {say(actual)} in Kipferl"
