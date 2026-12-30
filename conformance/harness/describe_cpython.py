"""List CPython's public surface. Runs as a script under the pinned CPython and prints JSON."""

import abc
import enum
import importlib
import inspect
import json
import keyword
import re
import sys
import types
import warnings

SIMPLE = (int, float, str, bytes, bool, type(None))


def signature(value):
    try:
        found = inspect.signature(value)
    except (TypeError, ValueError):
        return None, [], []
    required = [p.name for p in found.parameters.values() if p.default is p.empty and p.name != "self" and not p.kind.name.startswith("VAR_")]
    named = [(p.name, p.kind.name) for p in found.parameters.values()]
    text = re.sub(r" at 0x[0-9a-f]+", "", str(found))
    return text.replace(repr(sys.executable), "sys.executable"), named, required  # a default that depends on this machine


def kind_of(value):
    if isinstance(value, type):
        return "class"
    if inspect.ismodule(value):
        return "module"
    return "function" if callable(value) else "constant"


def public_names(module, also):
    names = getattr(module, "__all__", None)
    if names is None:
        names = [name for name in dir(module) if not name.startswith("_") and not inspect.ismodule(getattr(module, name))]
    names = [*names, *also]
    return sorted(name for name in set(names) if not keyword.iskeyword(name) and name.isidentifier())


def member_kind(owner, name):
    static = inspect.getattr_static(owner, name)
    if isinstance(static, (staticmethod, classmethod, types.ClassMethodDescriptorType)):
        return "class-method"
    if isinstance(static, type):
        return "class"
    return "method" if callable(static) else "attribute"


def simple(value):
    if isinstance(value, SIMPLE):
        return True
    return type(value) is tuple and all(isinstance(item, SIMPLE) for item in value)


def works(expression, scope):
    try:
        return eval(expression, scope) is not None
    except BaseException:
        return False


def instance_of(path, value, config, scope):
    """An expression that makes an instance, or None. The generated ones only build an exception or an enum member."""
    if path in config["instances"]:
        return config["instances"][path]
    name = path.removeprefix("builtins.")
    tries = [f"{name}('m')", f"{name}()"] if issubclass(value, BaseException) else [f"next(iter({name}))"] if isinstance(value, enum.EnumMeta) else []
    return next((text for text in tries if works(text, scope)), None)


def main():
    config = json.load(sys.stdin)
    warnings.simplefilter("ignore")
    entries = {}
    owners = {}

    def add(name, kind, value=None, /, **extra):
        entry = {"kind": kind, **extra}
        if kind in ("function", "method", "class-method", "class"):
            entry["signature"], entry["parameters"], entry["required"] = signature(value)
        entries[name] = entry

    def members(prefix, cls):
        for name in dir(cls):
            if name.startswith("_") and not (name in config["protocols"] and getattr(cls, name, None) is not getattr(object, name, None) and getattr(cls, name) is not None):
                continue
            if issubclass(cls, BaseException) and cls is not BaseException and getattr(cls, name, None) is getattr(BaseException, name, None):
                continue  # every exception has these; they are listed once, for BaseException
            kind = "protocol" if name.startswith("__") else member_kind(cls, name)
            add(f"{prefix}.{name}", kind, getattr(cls, name, None) if kind != "protocol" else None)

    for name in sorted(sys.stdlib_module_names):
        if name.startswith("_") and name != "__future__" or name in config["ignored"]:
            continue
        try:
            importlib.import_module(name)
        except ImportError:
            continue
        entries[name] = {"kind": "module"}

    for module_name in config["detailed"]:
        module = importlib.import_module(module_name)
        listed = public_names(module, config["also_public"].get(module_name, []))
        # Names that CPython has and does not call public. A runtime that has them too has nothing of its own there.
        entries[module_name] = {"kind": "module", "undocumented": sorted(name for name in dir(module) if not name.startswith("_") and name not in listed)}
        for name in listed:
            if not hasattr(module, name):  # xml.__all__ names packages that are not imported
                continue
            value = getattr(module, name)
            path = f"{module_name}.{name}"
            kind = kind_of(value)
            if kind == "module":
                continue
            if kind == "class":
                add(path, "class", value, name=value.__name__)
                owner = owners.setdefault(value, path)
                if owner == path:
                    members(path, value)
                else:
                    entries[path]["same_as"] = owner
            elif kind == "constant":
                extra = {"type": type(value).__name__}
                if simple(value) and path not in config["host_facts"] and "version" not in path.lower() and sys.prefix not in repr(value):
                    extra["value"] = repr(value)
                add(path, "constant", **extra)
            else:
                add(path, "function", value)
    scope = {}
    for module_name in config["detailed"]:
        if module_name != "builtins":
            scope[module_name.partition(".")[0]] = importlib.import_module(module_name.partition(".")[0])
    unused = set(config["instances"]) - set(owners.values())
    if unused:
        sys.exit(f"INSTANCES names no class or only another name of one: {', '.join(sorted(unused))}")
    for value, path in owners.items():
        # Every public base counts, also one of the same module, such as subprocess.SubprocessError.
        entries[path]["bases"] = [owners[base].removeprefix("builtins.") for base in value.__mro__[1:] if base in owners and base not in (object, abc.ABC)]
        if path not in config["samples"]:
            expression = instance_of(path, value, config, scope)
            if expression:
                entries[path]["instance"] = expression
    for path, entry in entries.items():
        if "same_as" in entry:
            entry["bases"] = entries[entry["same_as"]]["bases"]
    for name, expression in config["samples"].items():
        try:
            sample = eval(expression, scope)
        except Exception as error:
            sys.exit(f"the sample for {name} fails: {error!r}")
        if name in config["returned"]:
            entries[name] = {"kind": "returned-type", "expression": expression}
            members(name, type(sample))
        for attribute in getattr(sample, "__dict__", {}):
            if not attribute.startswith("_"):
                entries.setdefault(f"{name}.{attribute}", {"kind": "attribute"})
    json.dump(entries, sys.stdout)


main()
