"""Run a case under CPython with one symbol recorded or broken. Started by prove.py as a script.

usage: sabotage_driver.py CONFIG_JSON [case arguments]
"""

import ast
import functools
import json
import os
import sys
import types


def _start():
    config = json.loads(sys.argv[1])
    sys.argv = ["case.py", *sys.argv[2:]]
    harness = sys.path[0]
    import atexit
    import hashlib
    import importlib
    import io
    import inspect

    sys.path[0] = config["harness"]
    from needs import needs_the_object
    from returned import RETURNED, modules_for

    del sys.modules["returned"], sys.modules["needs"]
    sys.path[0] = ""
    assert harness

    symbol, mode = config["symbol"], config["mode"]
    record = {"used": 0, "parameters": [], "forms": [], "all_parameters": [], "kind": "", "foreign": [], "unwatched": 0}
    # These functions look at their caller, so a wrapper would change them.
    caller_sensitive = {"locals", "globals", "vars", "dir", "super", "eval", "exec", "_getframe"}

    def save():
        with open(config["record"], "w") as handle:
            json.dump(record, handle)

    folder, driver = os.getcwd(), os.path.abspath(__file__)

    def look_at(place):
        """Note a source file that neither CPython nor the case brought along."""
        place = os.path.abspath(place)
        if place.startswith(os.path.realpath(sys.base_prefix) + os.sep) or place.startswith(sys.base_prefix + os.sep) or place in (path, driver):
            return
        name = os.path.relpath(place, folder)
        try:
            with io.open(place, "rb") as handle:
                same = hashlib.sha256(handle.read()).hexdigest() == config["files"].get(name)
        except OSError:
            same = False
        if not same and name not in record["foreign"]:
            record["foreign"].append(name)
            save()

    def audit(event, details):
        if event == "exec" and not details[0].co_filename.startswith("<"):
            look_at(details[0].co_filename)

    def finish():
        sys.setprofile(None)
        for module in list(sys.modules.values()):
            place = getattr(module, "__file__", None)
            if isinstance(place, str) and getattr(module, "__name__", "") != "__main__":
                look_at(place)
        save()

    def missing():
        record["kind"] = "missing"
        save()
        sys.exit()

    def resolve():
        """Return (owner, attribute name, value or None)."""
        for alias in RETURNED:
            if symbol == alias or symbol.startswith(alias + "."):
                scope = {name: importlib.import_module(name) for name in modules_for(alias)}
                owner = type(eval(RETURNED[alias], scope))
                rest = symbol[len(alias) + 1 :]
                return owner, rest, None
        parts = symbol.split(".")
        for end in range(len(parts) - 1, 0, -1):
            try:
                owner = importlib.import_module(".".join(parts[:end]))
            except ImportError:
                continue
            for part in parts[end:-1]:
                owner = getattr(owner, part, None) or missing()
            if inspect.ismodule(owner) and not hasattr(owner, parts[-1]):
                missing()
            return owner, parts[-1], getattr(owner, parts[-1], None)
        return missing()

    path = os.path.abspath("case.py")  # CPython also makes __file__ absolute
    tree = ast.parse(open(path, "rb").read(), path)

    class RemoveStatements(ast.NodeTransformer):
        def __init__(self, wanted):
            self.wanted = wanted

        def visit(self, node):
            if isinstance(node, ast.stmt):
                stack, own = [node], []
                while stack:  # nodes of this statement that are not part of a nested statement
                    item = stack.pop()
                    own.append(item)
                    stack += [child for child in ast.iter_child_nodes(item) if not isinstance(child, ast.stmt)]
                if any(self.wanted(item) for item in own):
                    record["used"] += 1
                    if mode == "break":
                        return ast.copy_location(ast.Pass(), node)
            return self.generic_visit(node)

    names = {}
    area, _, last = symbol.partition(".")
    if area == "syntax":
        record["kind"] = "statement"
        node_type = getattr(ast, last, None)
        if node_type is None:
            missing()
        tree = RemoveStatements(lambda node: isinstance(node, node_type)).visit(tree)
    elif area == "__future__":
        record["kind"] = "statement"
        tree = RemoveStatements(lambda node: isinstance(node, ast.ImportFrom) and node.module == "__future__" and any(alias.name == last for alias in node.names)).visit(tree)
    else:
        owner, name, target = resolve()
        record["kind"] = "symbol"
        explicit = any(isinstance(node, ast.Attribute) and node.attr == name for node in ast.walk(tree))
        if name.startswith("__") and name.endswith("__") and not explicit:
            # Operators never mention the method, so break the class instead, or the operator for a built-in type.
            if getattr(owner, "__module__", "") == "builtins" or symbol.rpartition(".")[0] in RETURNED:
                record["kind"] = "operator"
                operators = (ast.BinOp, ast.UnaryOp, ast.Compare, ast.Subscript, ast.AugAssign, ast.Call, ast.For, ast.With, ast.FormattedValue)
                tree = RemoveStatements(lambda node: isinstance(node, operators)).visit(tree)
            else:
                record["kind"] = "class"
                target, name = owner, owner.__name__
                owner = sys.modules[owner.__module__]
        if record["kind"] != "operator":
            _attach(tree, name, owner, target, mode, record, caller_sensitive, names, inspect, needs_the_object, config.get("keyword"))

    atexit.register(finish)
    code = compile(ast.fix_missing_locations(tree), path, "exec")
    main = types.ModuleType("__main__")
    main.__file__ = path
    main.__dict__.update({name: value for name, value in names.items() if name != "watch"})
    sys.modules["__main__"] = main
    save()
    if mode == "record":
        sys.addaudithook(audit)
        if "watch" in names:
            sys.setprofile(names.pop("watch"))
    exec(code, main.__dict__)


def _attach(tree, name, owner, target, mode, record, caller_sensitive, names, inspect, needs_the_object, keyword):
    module_owner = inspect.ismodule(owner)
    try:
        record["all_parameters"] = sorted(inspect.signature(target).parameters)
    except (TypeError, ValueError):
        pass

    def is_target(value, found):
        if module_owner:
            return value is owner or (callable(target) and found is target)
        if isinstance(owner, type):
            subject = value.__thisclass__ if type(value) is super else value if isinstance(value, type) else type(value)
            return issubclass(subject, owner)
        return value is owner

    class Broken:
        def __repr__(self):
            return "<broken by the conformance harness>"

    def broken(value):
        if isinstance(value, type):
            base = Exception if issubclass(value, BaseException) else object
            return type(value.__name__, (base,), {})
        if callable(value) and mode == "imitate":
            return lambda *args, **keywords: Broken()
        if callable(value):
            return lambda *args, **keywords: None
        return Broken()

    def recorder(value, unbound):
        if not callable(value) or not watchable(value):
            return value

        @functools.wraps(value)
        def call(*args, **keywords):
            keywords.pop(keyword, None)
            try:
                result = value(*args, **keywords)
            except TypeError:
                raise  # the call may not have fitted
            except BaseException:
                note(len(args) - unbound, keywords)
                raise
            else:
                note(len(args) - unbound, keywords)
                return result
            finally:
                note_parameters(args, keywords)

        def note_parameters(args, keywords):
            passed = set(keywords)
            try:
                bound = inspect.signature(value).bind(*args, **keywords)
                kinds = inspect.signature(value).parameters
                passed |= {key for key in bound.arguments if kinds[key].kind not in (kinds[key].VAR_KEYWORD,)}
            except (TypeError, ValueError):
                pass
            record["parameters"] = sorted(set(record["parameters"]) | passed)

        return call

    def note(count, keywords):
        """Remember the form of a call: the number of arguments, or the names of the keywords. See forms.py."""
        record["forms"] = sorted({*record["forms"], *([f"{name}=" for name in keywords] or [str(count)])})

    def watchable(value):
        module = getattr(value, "__module__", None) or getattr(owner, "__module__", None) or ""
        return getattr(value, "__name__", "") not in caller_sensitive and module.partition(".")[0] not in ("warnings", "_warnings", "logging", "inspect", "traceback")

    def answer(value, called, form, unbound=0):
        record["used"] += 1
        if mode in ("break", "imitate"):
            return broken(value)
        if form and not watchable(value):  # only the text of the call can tell
            note(form[0] - unbound, form[1:])
        return recorder(value, unbound) if called is True or called is False and inspect.isroutine(value) else value

    dropped = []

    def will_drop(value, form, hit):
        """The keyword that the case has to do without: `recorder` takes it away. Where that is impossible, the call itself leaves it out."""
        if form and keyword in form[1:]:
            dropped.append(hit and not watchable(value))

    def keep(value):
        return {} if dropped.pop() else {keyword: value}

    folder = os.getcwd() + os.sep
    code = getattr(getattr(target, "__func__", target), "__code__", None)

    def watch(frame, event, value):
        """Count the calls of the symbol by the case itself that did not go through `answer`."""
        if event == "call" and frame.f_code is code:
            caller = frame.f_back
        elif event == "c_call" and value.__name__ == name and (value is target or isinstance(owner, type) and isinstance(getattr(value, "__self__", None), owner)):
            caller = frame
        else:
            return
        if caller is not None and caller.f_code.co_filename.startswith(folder):
            record["unwatched"] += 1

    # A closure shares its code with others, and a generator is entered again for every value.
    if inspect.isroutine(target) and watchable(target) and not (code and (code.co_freevars or code.co_flags & inspect.CO_GENERATOR)):
        names["watch"] = watch

    def get(value, called, form):
        found = getattr(value, name)
        # `str.upper('a')` passes the object as an argument, and `'a'.upper()` does not.
        unbound = isinstance(value, type) and inspect.isroutine(found) and getattr(found, "__self__", None) is None and not isinstance(inspect.getattr_static(value, name), staticmethod)
        hit = is_target(value, found)
        will_drop(found, form, hit)
        return answer(found, called, form, int(unbound)) if hit else found

    def by_name(value, called, form):
        will_drop(value, form, value is target)
        return answer(value, called, form) if value is target else value

    aliases = {name} if owner.__class__ is type(inspect) and owner.__name__ == "builtins" else set()
    for node in ast.walk(tree):
        if isinstance(node, ast.ImportFrom):
            aliases |= {alias.asname or alias.name for alias in node.names if alias.name == name}

    untouched = set()

    class Attach(ast.NodeTransformer):
        def lookup(self, node, called, form=None):
            called = "identity" if id(node) in untouched else called
            if isinstance(node, ast.Attribute) and node.attr == name and isinstance(node.ctx, ast.Load):
                arguments = [self.visit(node.value), ast.Constant(called), ast.Constant(form)]
                return ast.copy_location(ast.Call(ast.Name("__kf_get__", ast.Load()), arguments, []), node)
            if isinstance(node, ast.Name) and node.id in aliases and isinstance(node.ctx, ast.Load):
                return ast.copy_location(ast.Call(ast.Name("__kf_name__", ast.Load()), [node, ast.Constant(called), ast.Constant(form)], []), node)
            return None

        def visit(self, node):
            for item in needs_the_object(node):
                untouched.add(id(item))
            return super().visit(node)

        def visit_Attribute(self, node):
            return self.lookup(node, False) or self.generic_visit(node)

        def visit_Name(self, node):
            return self.lookup(node, False) or node

        def visit_Call(self, node):
            unknown = any(isinstance(item, ast.Starred) for item in node.args) or any(item.arg is None for item in node.keywords)
            function = self.lookup(node.func, True, None if unknown else (len(node.args), *(item.arg for item in node.keywords)))
            if function is None:
                return self.generic_visit(node)
            node.func = function
            node.args = [self.visit(item) for item in node.args]
            node.keywords = [self.visit(item) for item in node.keywords]
            for item in node.keywords:
                if not unknown and keyword and item.arg == keyword:
                    item.arg, item.value = None, ast.copy_location(ast.Call(ast.Name("__kf_keep__", ast.Load()), [item.value], []), node)
            return node

        def visit_MatchClass(self, node):  # a pattern must keep a plain name
            node.patterns = [self.visit(item) for item in node.patterns]
            node.kwd_patterns = [self.visit(item) for item in node.kwd_patterns]
            return node

        def visit_MatchValue(self, node):
            return node

    Attach().visit(tree)
    names.update(__kf_get__=get, __kf_name__=by_name, __kf_keep__=keep)


_start()
