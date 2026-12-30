"""Reject cases that look at the runtime, accept alternatives or state their own expectations.

These rules read the file. prove.py adds the checks that need to run it.
"""

import ast
import functools
import json
import re
from dataclasses import replace

from .case import ROOT, Case, sentence

# Reading any of these tells the case which runtime it is on.
RUNTIME_FACTS = {
    "sys": {"version", "version_info", "implementation", "hexversion", "api_version", "platform", "executable", "modules", "flags", "copyright", "builtin_module_names", "stdlib_module_names", "_git", "base_prefix", "prefix", "exec_prefix", "gettrace", "getrefcount", "getsizeof", "_getframe", "settrace", "setprofile"},
    "os": {"name", "uname", "_exit"},
}
MODULES = {"platform", "inspect", "importlib", "sysconfig", "ctypes", "gc", "dis", "site", "imp", "pkgutil", "runpy", "__main__", "builtins", "timeit", "code", "codeop", "doctest", "trace", "pdb", "bdb", "profile", "cProfile", "zipimport", "marshal", "ansi", "args", "tui", "term", "input", "kdl", "yaml", "toml", "kipferl"}
BRANCHES = (ast.If, ast.IfExp, ast.BoolOp, ast.Try, ast.TryStar, ast.Match, ast.While)
CALLS = {"hasattr", "exec", "eval", "compile", "__import__", "globals", "locals", "vars", "dir", "breakpoint", "help"}
# These lead around the names that the harness watches.
DETOURS = {"__getattribute__", "__globals__", "__code__", "__builtins__", "__subclasses__", "__loader__", "__spec__"}
BROAD = {"Exception", "BaseException", "ImportError", "ModuleNotFoundError", "AttributeError", "NotImplementedError", "NameError", "SyntaxError"}


def check(case: Case) -> list[str]:
    """Lint the case and the modules it brings along."""
    problems = _check(case) + _about(case)
    for name, content in case.files.items():
        if not name.endswith(".py"):
            continue
        try:
            tree = ast.parse(content)
        except SyntaxError:
            continue  # it cannot run, so it cannot hide anything
        problems += [f"{name}: {problem}" for problem in _check(replace(case, source=content))]
        for node in ast.walk(tree):
            main_guard = isinstance(node, ast.If) and isinstance(node.test, ast.Compare) and isinstance(node.test.left, ast.Name) and node.test.left.id == "__name__"
            if isinstance(node, BRANCHES) and not main_guard:
                problems.append(f"{name}: line {node.lineno}: a helper module may not branch, because nobody checks which way it goes. Move this into the case")
    return problems


# What an error message says is missing: a name, a module or an attribute.
MISSING = re.compile(r"name '(\w+)' is not defined|No module named '([\w.]+)'|has no attribute '(\w+)'")
CALLED = re.compile(r"(?<![\w.])([A-Za-z_][\w.]*)\(\)")


@functools.cache
def _python_names() -> frozenset[str]:
    """Every name that CPython offers, from the generated list."""
    return frozenset(json.loads((ROOT / "conformance/surface/cpython-3.12-linux.json").read_text()))


def _about(case: Case) -> list[str]:
    """`kipferl check` repeats the reason of a known failure for the names it is about, so it must not blame another name."""
    problems = []
    for tags, known in case.known.items():
        header = f"known-about[{','.join(tags)}]" if tags else "known-about"
        unknown = [name for name in known.about if name not in _python_names() and name not in case.symbols]
        if unknown:
            problems.append(f"{header}: CPython has no {', '.join(unknown)}. Write full names such as builtins.oct or syntax.ClassDef")
        if known.about:
            continue
        parts = {part for symbol in case.symbols for part in (*symbol.split("."), *(symbol[: index.start()] for index in re.finditer(r"\.", symbol)))}
        mentioned = [next(filter(None, found)) for found in MISSING.findall(known.signature)] + [name.rpartition(".")[2] for name in CALLED.findall(known.reason)]
        others = sorted(set(mentioned) - parts)
        if len(case.symbols) > 1:
            problems.append(f"the case claims {len(case.symbols)} names. Say which of them the known failure is about with '# {header}: NAME, NAME'")
        elif others:
            problems.append(f"the known failure speaks of {', '.join(others)}, and the case claims {case.symbols[0]}. Say what it is about with '# {header}: NAME, NAME'")
    return problems


def _check(case: Case) -> list[str]:
    tree = ast.parse(case.source)
    symbols = set(case.symbols)
    problems: list[str] = []

    def report(node: ast.AST, text: str) -> None:
        problems.append(f"line {node.lineno}: {text}")

    def claimed(*names: str) -> bool:
        return any(symbol == name or symbol.startswith(name + ".") for symbol in symbols for name in names)

    problems += [f"known-failure needs a sentence that says what is missing, not {known.reason!r}" for known in case.known.values() if not sentence(known.reason)]
    if len(case.behaviours) > 8:
        problems.append("a case claims at most 8 behaviours; split it")
    if len(set(case.behaviours)) != len(case.behaviours):
        problems.append("the header names a behaviour twice")

    modules: dict[str, str] = {}  # local name -> module
    for node in ast.walk(tree):
        if isinstance(node, ast.Import):
            for alias in node.names:
                modules[alias.asname or alias.name.partition(".")[0]] = alias.name if alias.asname else alias.name.partition(".")[0]
                if alias.name.partition(".")[0] in MODULES and not claimed(alias.name.partition(".")[0]):
                    report(node, f"import {alias.name} reveals the runtime or exists only in one of them")
        elif isinstance(node, ast.ImportFrom):
            root = (node.module or "").partition(".")[0]
            if root in MODULES and not claimed(root):
                report(node, f"import from {node.module} reveals the runtime or exists only in one of them")
            for alias in node.names:
                if alias.name == "*" and not claimed("syntax.ImportFrom", node.module or ""):
                    report(node, "import * hides which names the case uses")
                if alias.name in RUNTIME_FACTS.get(root, ()) and not claimed(f"{root}.{alias.name}"):
                    report(node, f"{root}.{alias.name} reveals the runtime")
                if (root, alias.name) == ("contextlib", "suppress") and not claimed("contextlib.suppress"):
                    report(node, "contextlib.suppress hides which exception was raised")

    imported = {alias.asname or alias.name.partition(".")[0] for node in ast.walk(tree) if isinstance(node, ast.Import | ast.ImportFrom) for alias in node.names}
    for node in ast.walk(tree):
        # An assertion on a tuple is always true, so it states nothing. CPython warns about it.
        if isinstance(node, ast.Assert) and not claimed("syntax.Assert") and not (isinstance(node.test, ast.Tuple) and node.test.elts):
            report(node, "assert states the expected value by hand; print the value and let CPython decide")
        elif isinstance(node, ast.Attribute):
            if node.attr in DETOURS and not any(symbol.endswith(f".{node.attr}") for symbol in symbols):
                report(node, f"{node.attr} hides which names the case uses")
            if node.attr == "__dict__" and isinstance(node.value, ast.Name) and node.value.id in imported:
                report(node, f"write the names of {node.value.id} out; __dict__ hides which ones the case uses")
            module = modules.get(node.value.id, "") if isinstance(node.value, ast.Name) else ""
            if node.attr in RUNTIME_FACTS.get(module, ()) and not claimed(f"{module}.{node.attr}"):
                report(node, f"{module}.{node.attr} reveals the runtime")
            if (module, node.attr) == ("contextlib", "suppress") and not claimed("contextlib.suppress"):
                report(node, "contextlib.suppress hides which exception was raised")
            if node.attr in ("assertRaises", "assertRaisesRegex", "skipTest", "skip", "skipIf", "skipUnless", "expectedFailure") and not claimed("unittest"):
                report(node, f"{node.attr} hides or skips a result")
        elif isinstance(node, ast.Name):
            if node.id in ("__builtins__", "__loader__", "__spec__"):
                report(node, f"{node.id} reveals the runtime")
            elif node.id in CALLS and isinstance(node.ctx, ast.Load) and not claimed(f"builtins.{node.id}"):
                report(node, f"{node.id} can probe the runtime or hide code from the lint")
            elif node.id in ("getattr", "isinstance", "issubclass") and not claimed(f"builtins.{node.id}") and not _called(tree, node):
                report(node, f"call {node.id} directly; a second name for it hides what the case does")
        elif isinstance(node, ast.Call):
            _call(node, report, claimed)
            function = node.func.attr if isinstance(node.func, ast.Attribute) else getattr(node.func, "id", "")
            if function in ("getattr", "attrgetter", "methodcaller"):
                for item in node.args:
                    if isinstance(item, ast.Constant) and isinstance(item.value, str) and set(item.value.split(".")) & {symbol.rpartition(".")[2] for symbol in symbols}:
                        report(node, f"{item.value!r} is the claimed name as text, so nobody can watch what it gives. Write it as a name")
        elif isinstance(node, ast.Compare):
            for operator, right in zip(node.ops, node.comparators):
                if isinstance(operator, ast.In | ast.NotIn) and isinstance(right, ast.Tuple | ast.List | ast.Set) and not claimed("builtins.tuple", "builtins.list", "builtins.set", "syntax.In", "syntax.NotIn"):
                    report(node, "a membership test accepts several values; print the value itself")
                if isinstance(operator, ast.In | ast.NotIn) and _is_text_of(right):
                    report(node, "searching in str() or repr() of an object hides its type; print the attribute you mean")
        elif isinstance(node, ast.ExceptHandler):
            _handler(node, report)
        elif isinstance(node, ast.Constant) and isinstance(node.value, str) and any(word in node.value.lower() for word in ("pocketpy", "kipferl")):
            report(node, "the case names the runtime")
    return sorted(set(problems), key=lambda text: int(text.partition(":")[0].removeprefix("line ") if text.startswith("line ") else 0))


def _called(tree: ast.AST, name: ast.Name) -> bool:
    return any(isinstance(node, ast.Call) and node.func is name for node in ast.walk(tree))


def _is_text_of(node: ast.AST) -> bool:
    if isinstance(node, ast.JoinedStr):
        return any(isinstance(part, ast.FormattedValue) for part in node.values)
    return isinstance(node, ast.Call) and isinstance(node.func, ast.Name) and node.func.id in ("str", "repr", "format", "ascii")


def _call(node: ast.Call, report, claimed) -> None:
    function = node.func.id if isinstance(node.func, ast.Name) else ""
    if function == "getattr" and len(node.args) + len(node.keywords) > 2 and not claimed("builtins.getattr"):
        report(node, "getattr with a default accepts a missing attribute")
    if function in ("isinstance", "issubclass") and not claimed(f"builtins.{function}"):
        kind = node.args[1] if len(node.args) > 1 else None
        if isinstance(kind, ast.Tuple | ast.BinOp | ast.Name) and (not isinstance(kind, ast.Name) or kind.id == "object"):
            report(node, f"{function} with several types accepts alternatives; print type(x).__name__")
    if function in ("any", "all") and node.args and isinstance(node.args[0], ast.List | ast.Tuple) and not claimed(f"builtins.{function}"):
        report(node, f"{function} over fixed checks hides which one held; print each value")


def _handler(node: ast.ExceptHandler, report) -> None:
    if node.name is None:
        report(node, "name the exception with 'as error' and print its type and args, or any other failure looks the same")
        return
    shown = kind_shown = False
    for child in ast.walk(ast.Module(node.body, [])):
        if isinstance(child, ast.Call | ast.FormattedValue):
            for item in ast.walk(child):
                shown |= isinstance(item, ast.Name) and item.id == node.name
        if isinstance(child, ast.Call) and isinstance(child.func, ast.Name) and child.func.id in ("type", "repr"):
            kind_shown |= any(isinstance(item, ast.Name) and item.id == node.name for item in ast.walk(child))
        if isinstance(child, ast.FormattedValue) and child.conversion == ord("r"):
            kind_shown |= isinstance(child.value, ast.Name) and child.value.id == node.name
        if isinstance(child, ast.Attribute) and child.attr == "__class__":
            kind_shown |= isinstance(child.value, ast.Name) and child.value.id == node.name
    if not shown:
        report(node, f"print {node.name} or its args; a caught exception nobody looks at proves nothing")
        return
    kinds = node.type.elts if isinstance(node.type, ast.Tuple) else [node.type]
    names = {item.id if isinstance(item, ast.Name) else getattr(item, "attr", "") for item in kinds if item}
    if (len(kinds) > 1 or names & BROAD) and not kind_shown:
        report(node, f"this catches more than one kind of exception; also print type({node.name}).__name__")
