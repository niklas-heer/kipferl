"""Does the Python source inside Kipferl use a name that exists nowhere?

`argparse` used `warnings` in three functions and never imported it. Nothing noticed, because Python looks for such a name when the function
runs. So this reads the source of every module that is written in Python, collects the global names of each function and the attributes of
imported modules (`warnings._deprecated`), and asks the build for each one. The build has to answer, because Rust adds many names.

A name inside `try` with a handler for ImportError, AttributeError or NameError, and one that the file asks for with hasattr or getattr, may be missing.
"""

import ast
import re
import symtable
from pathlib import Path
from typing import Iterator, NamedTuple

from .case import ROOT, Case
from .execute import Program, run

MODULES = ROOT / "crates" / "kipferl-runtime" / "src" / "modules"
POCKETPY = ROOT / "pocketpy" / "vendor" / "pocketpy.c"
# Files that do not have the name of their module.
MODULE_OF = {
    "builtins_compat": ("builtins",), "collections_abc": ("collections.abc",), "http_client": ("http.client",), "struct_module": ("struct",),
    "deflate": ("_deflate",), "inspect_signatures": ("inspect",), "json_decoder": ("json.decoder",), "json_encoder": ("json.encoder",), "structseq": ("_structseq",), "toml_core": ("toml", "tomllib"), "urllib_parse": ("urllib.parse",), "xml_etree": ("xml.etree.ElementTree",), "element_tree": ("xml.etree.ElementTree",), "element_path": ("xml.etree.ElementPath",),
}
# `file: name`, and why the name may be missing.
ALLOWED = {
    "fileinput.py: bz2": "Kipferl has no bz2, so hook_compressed raises ImportError for such a file",
    "fileinput.py: bz2.BZ2File": "the same",
}
# Strings of pocketpy.c that never run, because Kipferl has its own module with that name in both profiles.
REPLACED = {"dataclasses", "datetime", "heapq"}
GUARDS = {"ImportError", "ModuleNotFoundError", "AttributeError", "NameError", "Exception", "BaseException"}
FUNCTIONS = ast.FunctionDef | ast.AsyncFunctionDef | ast.Lambda


class Source(NamedTuple):
    file: str  # for people
    modules: tuple[str, ...]
    text: str
    line: int = 0  # lines before the text in the file


class Use(NamedTuple):
    file: str
    line: int
    module: str  # where to look, or the module to import
    path: tuple[str, ...]  # a global name of it, or a chain of attributes. Empty: only the module itself
    is_global: bool


def _modules(stem: str) -> tuple[str, ...]:
    return MODULE_OF.get(stem, (stem,))


def _is_python(text: str) -> bool:
    try:
        return any(isinstance(node, (ast.FunctionDef, ast.ClassDef, ast.Import, ast.ImportFrom)) for node in ast.parse(text).body)
    except (SyntaxError, ValueError):
        return False


def sources(modules: Path = MODULES, pocketpy: Path = POCKETPY) -> list[Source]:
    """Python files, raw strings with Python in the Rust files next to them, and the strings of pocketpy.c."""
    found = [Source(path.name, _modules(path.stem), path.read_text()) for path in sorted((modules / "python").glob("*.py"))]
    for path in sorted(modules.glob("**/*.rs")):
        text = path.read_text()
        for match in re.finditer(r'^[^\n/]*?: &str = r(#*)"(.*?)"\1;', text, re.M | re.S):
            if _is_python(match[2]):
                found.append(Source(path.name, _modules(path.stem), match[2], text.count("\n", 0, match.start(2))))
    for match in re.finditer(r'^const char kPythonLibs_(\w+)\[\] = (".*");$', pocketpy.read_text(), re.M):
        found.append(Source(f"pocketpy.c, {match[1]}", (match[1],), ast.literal_eval(match[2])))
    return found


def _globals(source: Source, tree: ast.Module) -> Iterator[tuple[int, str]]:
    """Every global name that a function reads, and every name of the other code that the file does not define."""
    top = symtable.symtable(source.text, source.file, "exec")
    lines: dict[str, list[int]] = {}
    guarded = {id(item) for node in ast.walk(tree) if isinstance(node, ast.Try) and _guarded(node) for part in node.body for item in ast.walk(part)}
    for node in ast.walk(tree):
        if id(node) not in guarded and isinstance(node, ast.Name) and isinstance(node.ctx, ast.Load):
            lines.setdefault(node.id, []).append(node.lineno)
    defined = {item.get_name() for item in top.get_symbols() if item.is_assigned() or item.is_imported() or item.is_namespace()}
    later = set()  # names that a function defines with `global`

    def tables(table: symtable.SymbolTable, inside: bool) -> Iterator[tuple[symtable.SymbolTable, bool]]:
        inside = inside or table.get_type() == "function" and table.get_name() not in ("listcomp", "setcomp", "dictcomp", "genexpr")
        yield table, inside
        for child in table.get_children():
            yield from tables(child, inside)

    every = list(tables(top, False))
    for table, _ in every:
        later |= {item.get_name() for item in table.get_symbols() if item.is_declared_global() and item.is_assigned()}
    for table, inside in every:
        for item in table.get_symbols():
            name = item.get_name()
            if item.is_referenced() and (item.is_global() or table is top) and name not in later and (inside or name not in defined):
                line = next((line for line in sorted(lines.get(name, [])) if line >= table.get_lineno()), None)
                if line:
                    yield line, name


def _bound(node: ast.AST) -> set[str]:
    """Names that this node or anything inside it binds without an import. Too many is safe: then nobody checks them."""
    names = set()
    for item in ast.walk(node):
        if isinstance(item, ast.Name) and not isinstance(item.ctx, ast.Load):
            names.add(item.id)
        elif isinstance(item, ast.arg):
            names.add(item.arg)
        elif isinstance(item, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef, ast.ExceptHandler, ast.MatchAs, ast.MatchStar)) and item.name:
            names.add(item.name)
    return names


def _inside(node: ast.AST) -> Iterator[ast.AST]:
    """Everything in a function or a file, without the functions in it."""
    for child in ast.iter_child_nodes(node):
        yield child
        if not isinstance(child, FUNCTIONS):
            yield from _inside(child)


def _imports(nodes: list[ast.AST]) -> dict[str, tuple[str, ...]]:
    """Which module, or which name of a module, a name stands for. Not if two imports disagree."""
    found: dict[str, set[tuple[str, ...]]] = {}
    for node in nodes:
        if isinstance(node, ast.Import):
            for item in node.names:
                found.setdefault(item.asname or item.name.partition(".")[0], set()).add((item.name if item.asname else item.name.partition(".")[0],))
        elif isinstance(node, ast.ImportFrom) and node.module and not node.level:
            for item in node.names:
                found.setdefault(item.asname or item.name, set()).add((node.module, item.name))
    return {name: next(iter(ways)) for name, ways in found.items() if len(ways) == 1}


def _guarded(node: ast.Try) -> bool:
    names = {item.id for handler in node.handlers if handler.type for item in ast.walk(handler.type) if isinstance(item, ast.Name)}
    return bool(names & GUARDS) or any(handler.type is None for handler in node.handlers)


def _attributes(tree: ast.Module) -> Iterator[tuple[int, str, tuple[str, ...]]]:
    """Every import, and every attribute of an imported name."""
    asked = {node.args[1].value for node in ast.walk(tree) if isinstance(node, ast.Call) and isinstance(node.func, ast.Name) and node.func.id in ("hasattr", "getattr") and len(node.args) > 1 and isinstance(node.args[1], ast.Constant)}
    changed = {name for node in ast.walk(tree) if isinstance(node, ast.Global) for name in node.names}

    def visit(node: ast.AST, known: dict[str, tuple[str, ...]]) -> Iterator[tuple[int, str, tuple[str, ...]]]:
        if isinstance(node, ast.Try) and _guarded(node):
            for child in [*node.handlers, *node.orelse, *node.finalbody]:
                yield from visit(child, known)
            return
        if isinstance(node, FUNCTIONS):
            here = _imports(list(_inside(node)))
            bound = _bound(node)
            known = {name: way for name, way in (known | here).items() if name not in bound}
        if isinstance(node, ast.Import):
            yield from ((node.lineno, item.name, ()) for item in node.names)
        elif isinstance(node, ast.ImportFrom) and node.module and not node.level:
            yield from ((node.lineno, node.module, (item.name,)) for item in node.names if item.name != "*")
        elif isinstance(node, ast.Attribute):
            names, item = [], node if isinstance(node.ctx, ast.Load) else node.value
            while isinstance(item, ast.Attribute):
                names.insert(0, item.attr)
                item = item.value
            if isinstance(item, ast.Name) and item.id in known and names and not asked.intersection(names):
                module, *rest = known[item.id]
                yield node.lineno, module, (*rest, *names)
                return
        for child in ast.iter_child_nodes(node):
            yield from visit(child, known)

    top = [node for node in _inside(tree) if not isinstance(node, FUNCTIONS)]
    bound = {node.id for node in top if isinstance(node, ast.Name) and not isinstance(node.ctx, ast.Load)} | {node.name for node in tree.body if isinstance(node, (ast.FunctionDef, ast.ClassDef))}
    yield from visit(tree, {name: way for name, way in _imports(top).items() if name not in bound | changed})


def uses(source: Source) -> set[Use]:
    tree = ast.parse(source.text)
    found = {Use(source.file, line + source.line, module, (name,), True) for line, name in _globals(source, tree) for module in source.modules}
    return found | {Use(source.file, line + source.line, module, path, False) for line, module, path in _attributes(tree)}


# An attribute of an object can appear later, so the chain ends at the first value that is neither a module nor a class.
PROBE = '''
import builtins
def ask(number, module, path, is_global):
    value = module
    for name in path:
        if not hasattr(value, name) and not (is_global and hasattr(builtins, name)):
            print("\\x1eU|" + str(number) + "|" + name)
            return
        if is_global: return
        value = getattr(value, name)
        if type(value) is not type(builtins) and not isinstance(value, type): return
'''


def missing(program: Program, wanted: list[Use]) -> list[tuple[Use, str]]:
    """The uses that the build does not know, each with the part that is missing."""
    lines, groups = [PROBE], {}
    for number, use in enumerate(wanted):
        groups.setdefault(use.module, []).append((number, use))
    for module, items in groups.items():
        # `import a.b as c` fails for a name of `a` that is no module, so a submodule has its own import.
        lines += [f"try:\n    import {module} as module\nexcept ImportError:\n    print('\\x1eU|{','.join(str(number) for number, _ in items)}|{module}')\nelse:\n    pass"]
        lines += [f"    ask({number}, module, {use.path!r}, {use.is_global})" for number, use in items]
    observed, _ = run(Case(Path("undefined"), "undefined", ("\n".join(lines) + "\nprint('\\x1eU|end|')\n").encode(), timeout=30), program, prefix="kfc-undefined-")
    found, ended = [], False
    for line in observed.stdout.split("\n"):
        numbers, _, name = line.partition("\x1eU|")[2].partition("|")
        ended = ended or numbers == "end"
        found += [(wanted[int(number)], name) for number in numbers.split(",") if number.isdigit()]
    if not ended:
        raise SystemExit(f"the program that asks for the names ended early:\n{observed.stderr[-1000:]}")
    return found


def problems(program: Program, found: list[Source], allowed: dict[str, str] = ALLOWED) -> list[str]:
    replaced = [source for source in found if source.file.startswith("pocketpy.c, ") and source.modules[0] in REPLACED]
    wanted = sorted({use for source in found if source not in replaced for use in uses(source)})
    lines, needed = [], set()
    own = [Use(source.file, 0, source.modules[0], (item.get_name(),), True) for source in replaced for item in symtable.symtable(source.text, source.file, "exec").get_symbols() if item.is_assigned() or item.is_imported()]
    gone = {use.file for use, _ in missing(program, own)}
    lines += [f"{source.file} runs, because the module has everything that it defines. Remove it from REPLACED" for source in replaced if source.file not in gone]
    for use, name in missing(program, wanted):
        if use.is_global and name == use.module:
            lines.append(f"{use.file}: Kipferl has no module {name}. Say in MODULE_OF in conformance/harness/undefined.py which module this file is")
            continue
        key = f"{use.file}: {'.'.join(use.path) if use.is_global else '.'.join((use.module, *use.path))}"
        needed.add(key)
        if key not in allowed:
            lines.append(f"{use.file}:{use.line}: " + (f"{use.module} has no global name {name}" if use.is_global else f"{'.'.join((use.module, *use.path))}: there is no {name}"))
    return sorted(set(lines)) + [f"{key} exists or is gone. Remove it from ALLOWED" for key in allowed if key not in needed]
