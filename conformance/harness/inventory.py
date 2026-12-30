"""List what CPython offers and find out what Kipferl has of it.

Kipferl has no `inspect`, so a signature is compared by calling: how many positional arguments does each runtime take, and
which keywords? Both runtimes run the same probe program. Anything the probe cannot decide is `unknown`, never equal.
"""

import ast
import concurrent.futures
import json
import re
import subprocess
from pathlib import Path
from typing import NamedTuple

from .case import ROOT, Case
from .execute import Program, python_program, run
from .lint import RUNTIME_FACTS
from .returned import RETURNED
from .surface_config import ALSO_PUBLIC, COUNTS, DETAILED, FORWARDS, IGNORED, INSTANCES, KEYWORDS, NEVER_CALL, NOT_COMPARED, PROTOCOLS, SAMPLES, SYNTAX

SURFACE = ROOT / "conformance" / "surface"
UNLISTED = "it exists, but its names are not listed, so nobody compared them"
CALLABLE = ("function", "method", "class-method", "class")

NO_INSTANCE = "the class does not show it, and there is no instance to look at"
PRELUDE = f"NO_INSTANCE = {NO_INSTANCE!r}\n" + '''
class Zq:
    pass

z = Zq()

def out(name, what, detail):
    print("\\x1eK|" + name + "|" + what + "|" + repr(detail))

def attempt(call):
    try:
        call()
    except BaseException as error:
        return type(error).__name__ + ": " + str(error)
    return ""

def look(make, member, fallback):
    global not_made
    not_made = ""
    try:
        value = make()
    except BaseException as error:
        value = z
        not_made = type(error).__name__ + ": " + str(error)
    if value is not z:
        try:
            return member(value)
        except AttributeError as error:
            missing = error
        try:
            return fallback()
        except AttributeError:
            raise missing
    try:
        return fallback()
    except BaseException as error:
        raise LookupError(NO_INSTANCE)

not_made = ""

def probe(name, get, counts, keywords, bases):
    global not_made
    not_made = ""
    out(name, "begin", "")
    try:
        value = get()
    except BaseException as error:
        out(name, "absent", type(error).__name__ + ": " + str(error))
        return
    if isinstance(value, type):
        out(name, "kind", "class")
        out(name, "name", value.__name__)
        for text, base in bases:
            out(name, "base " + text, attempt(lambda: 1 // int(issubclass(value, base()))))
    elif callable(value):
        out(name, "kind", "function")
    else:
        out(name, "kind", "constant")
        out(name, "type", type(value).__name__)
        try:
            out(name, "value", value)
        except BaseException as error:
            pass
    if not_made and counts:  # the class has the method, but without an object the numbers of arguments mean something else
        out(name, "not made", not_made)
        return
    for count in counts:
        out(name, "count " + str(count), attempt(lambda: get()(*([z] * count))))
    for keyword, before in keywords:
        for count in before:
            out(name, "keyword " + keyword + " " + str(count), attempt(lambda: get()(*([z] * count), **{keyword: z})))
'''
# The first two texts come from a type that nobody can make by calling it, the first in Kipferl and the second in CPython. So it refuses every
# number of arguments. types.ModuleType("name") did that, and for a long time it counted as accepted, because the text speaks of no arguments.
WRONG_COUNT = re.compile(r"^TypeError: (?:object\.__new__\([\w.]+\) is not safe, use |cannot create '[\w.]+' instances|(?!.*Zq)(?!.* requires an? (?!single )\w+ argument)(?=.*argument).*(takes|expected|missing|require|too few|too many|at least|at most|given|no arguments|not found))", re.S)
WRONG_KEYWORD = re.compile(r"^TypeError: .*((invalid|unexpected) keyword argument|(no|not accept|not support) keyword arguments?|positional-only arguments? passed|unexpected keyword)", re.S)
NAMED_TWICE = re.compile(r"^TypeError: .*(given by name|multiple values for)", re.S)  # so the callable knows the name
BOGUS = "kf_no_such_parameter"


class Host:
    """One runtime that can run probe programs."""

    def __init__(self, program: Program):
        self.program = program

    def execute(self, source: str) -> tuple[str, list[list[str]]]:
        case = Case(Path("probe"), "probe", source.encode(), timeout=4, files={"probe-dir/a.txt": b"a\n"})
        observed, _ = run(case, self.program, prefix="kfc-probe-")
        lines = [line.partition("\x1eK|")[2].split("|", 2) for line in observed.stdout.split("\n") if "\x1eK|" in line]
        return observed.status, [line for line in lines if len(line) == 3]


def _owner(name: str, surface: dict) -> tuple[str, str]:
    """Split a name into its class or returned type and its last part. Modules have no owner."""
    prefix, _, last = name.rpartition(".")
    if surface.get(prefix, {}).get("kind") in ("class", "returned-type"):
        return prefix, last
    return "", last


def _module(name: str) -> str:
    return max((module for module in DETAILED if name == module or name.startswith(module + ".")), key=len, default=name)


def _counts(name: str, entry: dict) -> list[int]:
    kinds = [kind for _, kind in entry.get("parameters", [])]
    if entry.get("signature") is None:
        return list(range(max([5, *COUNTS.get(name, [])]) + 1))
    if "VAR_POSITIONAL" in kinds:
        return [0, 1, 2]
    return list(range(min(sum(kind.startswith("POSITIONAL") for kind in kinds) + 2, 10)))


def _probe_line(name: str, surface: dict) -> str:
    entry = surface[name]
    owner, last = _owner(name, surface)
    get = f"lambda: {name}"
    if owner:
        on_class = f"type({RETURNED[owner]}).{last}" if owner in RETURNED else name
        get = f"lambda: {on_class}"
        if entry["kind"] in ("method", "attribute", "protocol"):
            # An instance may have what its class does not show. Without an instance, nobody can call it missing.
            receiver = SAMPLES.get(owner) or surface[owner].get("instance")
            make = f"lambda: {receiver}" if receiver else "lambda: z"
            get = f"lambda: look({make}, lambda it: it.{last}, lambda: {on_class})"
    counts, keywords = [], []
    bound = not owner or entry["kind"] in ("class", "class-method") or owner in SAMPLES or "instance" in surface[owner]
    if entry["kind"] in CALLABLE and name not in NEVER_CALL and bound:
        counts = _counts(name, entry)
        parameters = entry["parameters"] + surface.get(FORWARDS.get(name, ""), {}).get("parameters", [])
        named = {parameter: kind for parameter, kind in parameters if kind in ("POSITIONAL_OR_KEYWORD", "KEYWORD_ONLY") and parameter != "self"}
        named |= dict.fromkeys(KEYWORDS.get(name, ()), "KEYWORD_ONLY")
        # A runtime may ask for a missing argument before it looks at the keyword, so the arguments in front of it are passed too.
        places = [parameter for parameter, kind in entry["parameters"] if kind.startswith("POSITIONAL") and parameter != "self"]
        keywords = [(name, [places.index(name)] if name in places else counts) for name in sorted(named)] + [(BOGUS, counts)]
    bases = "".join(f'("{base}", lambda: {base}), ' for base in entry.get("bases", []))
    return f"probe({name!r}, {get}, {counts}, {keywords}, [{bases}])"


def _imports(names: list[str], surface: dict) -> str:
    """Import what the probes mention. A missing module only fails its own probes."""
    wanted = {_module(name) for name in names}
    for name in names:
        owner = name.rpartition(".")[0]
        for text in (SAMPLES.get(owner, ""), RETURNED.get(owner, ""), surface.get(owner, {}).get("instance", ""), *(f"{base}." for base in surface[name].get("bases", []))):
            wanted |= {module for module in DETAILED if re.search(rf"(?<![\w.]){re.escape(module)}\.", text)}
    return "".join(f"try:\n    import {module}\nexcept BaseException as error:\n    pass\n" for module in sorted(wanted))


def _run_probes(host: Host, names: list[str], surface: dict) -> dict[str, dict]:
    """Run the probes in as few processes as possible. A crash costs one name, not the module."""
    results: dict[str, dict] = {}
    remaining = sorted(names, key=lambda name: surface[name]["kind"] != "constant")  # a call may change a constant such as tempfile.tempdir
    while remaining:
        source = PRELUDE + _imports(remaining, surface) + "\n".join(_probe_line(name, surface) for name in remaining) + '\nout("end", "end", "")\n'
        status, lines = host.execute(source)
        for name, what, detail in lines:
            if what == "value":  # stays text, because an enum member is no literal
                results.setdefault(name, {})[what] = detail
                continue
            try:
                results.setdefault(name, {})[what] = ast.literal_eval(detail)
            except (ValueError, SyntaxError):
                results.setdefault(name, {})[what] = detail
        if results.pop("end", None):
            break
        started = [name for name in remaining if name in results]
        if not started:  # the program itself did not start, so no name can be blamed
            results.update({name: {"crash": f"{status} before the first probe"} for name in remaining})
            break
        guilty = started[-1]
        results.setdefault(guilty, {})["crash"] = status
        remaining = remaining[remaining.index(guilty) + 1 :]
    return results


def probe(host: Host, surface: dict, jobs: int = 4) -> dict[str, dict]:
    groups: dict[str, list[str]] = {}
    for name, entry in surface.items():
        if entry["kind"] not in ("module", "syntax", "returned-type"):
            groups.setdefault(_module(name), []).append(name)
    with concurrent.futures.ThreadPoolExecutor(jobs) as pool:
        found = pool.map(lambda names: _run_probes(host, names, surface), groups.values())
    return {name: value for group in found for name, value in group.items()}


def probe_modules(host: Host, names: list[str]) -> tuple[dict[str, str], dict[str, list[str]]]:
    """Which modules import, and which public names each one has."""
    source = PRELUDE + "".join(
        f"try:\n    import {name} as m\n    out({name!r}, 'present', [k for k in dir(m) if k[0] != '_'])\nexcept BaseException as error:\n    out({name!r}, 'absent', type(error).__name__ + ': ' + str(error))\n" for name in names
    )
    _, lines = host.execute(source + 'out("end", "end", "")\n')
    if not lines or lines[-1][0] != "end":
        raise SystemExit("the module probe did not finish; the inventory cannot be trusted")
    status = {name: what for name, what, _ in lines[:-1]}
    return status, {name: ast.literal_eval(detail) for name, what, detail in lines[:-1] if what == "present"}


def probe_syntax(host: Host) -> dict[str, str]:
    """Compile one small program per syntax node. Nothing is executed."""
    source = PRELUDE + "".join(f"out({name!r}, 'compile', attempt(lambda: compile({code!r}, 'x', 'exec')))\n" for name, code in SYNTAX.items())
    _, lines = host.execute(source)
    return {name: ast.literal_eval(detail) for name, _, detail in lines}


def _keyword(answers: list[str], bogus: list[str]) -> bool | None:
    """Does the callable take this keyword? `bogus` has the answers of the same calls with an invented one. None if every answer is about something else."""
    if any(NAMED_TWICE.match(answer) or WRONG_KEYWORD.match(other) and not WRONG_KEYWORD.match(answer) and not WRONG_COUNT.match(answer) for answer, other in zip(answers, bogus)):
        return True
    if any(WRONG_KEYWORD.match(answer) for answer in answers):
        return False
    return True if any(not WRONG_COUNT.match(answer) for answer in answers) else None


def calls(entry: dict, result: dict) -> dict:
    """Turn raw probe answers into what the callable accepts."""
    counts = [int(what.split()[1]) for what, message in result.items() if what.startswith("count ") and not WRONG_COUNT.match(message)]
    answers: dict[str, dict[str, str]] = {}
    for what, message in result.items():
        if what.startswith("keyword "):
            answers.setdefault(what.split()[1], {})[what.split()[2]] = message
    if not answers:
        return {}
    limit = lambda count, texts: bool(OWN_LIMIT.search(texts.get(str(count), "")))
    plain = {what.split()[1]: message for what, message in result.items() if what.startswith("count ")}
    asked = [count for count in counts if count in entry.get("accepts", {}).get("counts", counts)]
    limited = bool(asked) and all(limit(count, plain) for count in asked)
    if not limited:
        counts = [count for count in counts if not limit(count, plain)]
    invented = answers.pop(BOGUS)
    bogus = list(invented.values())
    # Only a call that works proves that an invented keyword is accepted. An error about a value may come before the look at the keywords.
    any_keyword = False if any(WRONG_KEYWORD.match(answer) for answer in bogus) else True if "" in bogus else None
    taken = {name: _keyword(list(found.values()), [invented.get(count, "") for count in found]) for name, found in answers.items()}
    taken |= {name: False for name, found in answers.items() if not limited and any(limit(count, found) and not limit(count, plain) for count in found)}
    return {
        "limited": limited,
        "counts": sorted(counts),
        "keywords": sorted(name for name, accepted in taken.items() if accepted is not False),
        "undecided": sorted(name for name, accepted in taken.items() if accepted is None),
        "any_keyword": any_keyword,
    }


def cpython_surface(python: str, jobs: int = 4) -> dict[str, dict]:
    config = {
        "detailed": DETAILED,
        "ignored": sorted(IGNORED),
        "protocols": PROTOCOLS,
        "samples": SAMPLES,
        "instances": INSTANCES,
        "also_public": ALSO_PUBLIC,
        "returned": sorted(RETURNED),
        "host_facts": sorted(f"{module}.{name}" for module, names in RUNTIME_FACTS.items() for name in names),
    }
    script = Path(__file__).with_name("describe_cpython.py")
    described = subprocess.run([python, "-I", "-B", str(script)], input=json.dumps(config), capture_output=True, text=True, check=False, env={"LC_ALL": "C.UTF-8", "TZ": "UTC", "PATH": "/usr/bin:/bin", "HOME": "/"})
    if described.returncode:
        raise SystemExit(described.stderr.strip()[-2000:])
    surface = json.loads(described.stdout)
    host = Host(python_program(python))
    results = probe(host, surface, jobs)
    for name, entry in surface.items():
        if entry["kind"] in ("module", "returned-type"):
            continue
        result = results.get(name, {})
        if "crash" in result or "absent" in result:
            raise SystemExit(f"{name}: the probe fails in CPython itself ({result}). Add it to NEVER_CALL or fix its sample.")
        accepted = calls(entry, result)
        if accepted:
            del accepted["undecided"]  # inspect knows these parameters
            if entry["signature"] is not None and not any(kind == "VAR_KEYWORD" for _, kind in entry["parameters"]):
                accepted["any_keyword"] = False
            if name in COUNTS:  # `unclear` has the numbers where the answer says nothing
                accepted.update(counts=COUNTS[name], unclear=sorted(set(accepted["counts"]) - set(COUNTS[name])))
            accepted.pop("limited", None)  # only an error of Kipferl names a limit of Kipferl
            entry["accepts"] = accepted
        if entry.get("signature") is None or accepted:
            entry.pop("required", None)  # calling showed more
    for name, code in SYNTAX.items():
        if not any(type(node).__name__ == name for node in ast.walk(ast.parse(code))):
            raise SystemExit(f"the example for syntax.{name} does not contain that node")
        surface[f"syntax.{name}"] = {"kind": "syntax"}
    return surface


def surface_path(system: str) -> Path:
    return SURFACE / f"cpython-3.12-{system}.json"


def dump_lines(entries: dict[str, dict]) -> str:
    """JSON with one entry per line, so that a diff shows the names that changed."""
    lines = [f"{json.dumps(name)}: {json.dumps(entry, sort_keys=True, ensure_ascii=False)}" for name, entry in sorted(entries.items())]
    return "{\n" + ",\n".join(lines) + "\n}\n"


TOO_FEW, A_VALUE = "takes too few arguments: ", "gives a value"  # never harmless: the function reads something that nobody passed
LACKS = "says itself that something is missing: "
# Kipferl raises such an error on purpose. If only some forms of a call end with it, Kipferl refuses these forms. If every form does, the object
# that the probe passes is at fault: random.shuffle() takes a list. Then the name keeps its state, and `limits` needs a cause in differences.toml.
OWN_LIMIT = re.compile(r"\bKipferl\b|unavailable on this platform")
ALSO_ACCEPTS, ANY_KEYWORD = "also accepts calls with ", "accepts keywords that do not exist"


class Judgement(NamedTuple):
    state: str  # missing, different, unknown or same
    reasons: list[str] = []
    rejected: dict[str, list] = {}  # what CPython accepts and the runtime does not: keywords, counts. Also what could not be compared


def judge_symbol(name: str, entry: dict, result: dict) -> Judgement:
    if not result:
        return Judgement("unknown", ["the probe gave no answer"])
    if "crash" in result:
        return Judgement("unknown", [f"the probe ended with {result['crash']}"])
    if "absent" in result:
        message = str(result["absent"])
        last = name.rpartition(".")[2]
        if message.startswith(("AttributeError", "NameError")) and re.search(rf"'{re.escape(last)}'", message):
            return Judgement("missing")
        if NO_INSTANCE in message:
            return Judgement("unknown", [NO_INSTANCE])
        return Judgement("unknown", [f"the probe failed: {' '.join(message.split())[:120]}"])
    reasons: list[str] = []
    refused: dict[str, list] = {}
    expected_kind = {"class": "class", "constant": "constant"}.get(entry["kind"], "function")
    # A class may stand in for a function, such as csv.reader, because a script calls both the same way. The reverse is a difference.
    if entry["kind"] in ("class", "function", "constant", "method", "class-method") and result.get("kind") != expected_kind and not (expected_kind == "function" and result.get("kind") == "class"):
        reasons.append(f"is a {result.get('kind')}, not a {expected_kind}")
    if entry["kind"] == "class" and result.get("kind") == "class":
        if "name" in entry and result.get("name") != entry["name"]:
            reasons.append(f"is an alias of {result.get('name')}")
        reasons += [f"does not derive from {what.split()[1]}" for what, message in result.items() if what.startswith("base ") and message]
    if entry["kind"] == "constant":
        if result.get("type") != entry["type"]:
            reasons.append(f"has type {result.get('type')}, not {entry['type']}")
        elif "value" in entry and result.get("value") != entry["value"]:
            reasons.append(f"has the value {str(result.get('value'))[:60]}, not {entry['value'][:60]}")
    expected, actual = entry.get("accepts"), calls(entry, result)
    # Also after another reason: a class with another base can refuse a form too. A number in place of a function refuses every call, and says so above.
    if expected and actual and not all("object is not callable" in message for what, message in result.items() if what.startswith("count ")):
        rejected = sorted(set(expected["keywords"]) - set(actual["keywords"]))
        if rejected:
            reasons.append("rejects the keywords " + ", ".join(rejected))
            refused["rejected_keywords"] = rejected
        lost, gained = sorted(set(expected["counts"]) - set(actual["counts"])), sorted(set(actual["counts"]) - set(expected["counts"]) - set(expected.get("unclear", [])))
        if lost:
            reasons.append("rejects calls with " + _numbers(lost))
            refused["rejected_counts"] = lost
        few = [count for count in gained if expected["counts"] and count < min(expected["counts"])]
        answers = {count: " ".join(result[f"count {count}"].split()) for count in few}
        for answer in dict.fromkeys(answers.values()):
            reasons.append(f"{TOO_FEW}a call with {_numbers([count for count in few if answers[count] == answer])} {f'raises {answer[:100]}' if answer else A_VALUE}")
        if more := [count for count in gained if count not in few]:
            reasons.append(ALSO_ACCEPTS + _numbers(more))
        if actual["any_keyword"] and expected["any_keyword"] is False:
            reasons.append(ANY_KEYWORD)
        if actual["limited"]:
            limits = [message for what, message in result.items() if what.startswith("count ") and OWN_LIMIT.search(message)]
            refused["limits"] = [LACKS + text for text in dict.fromkeys(" ".join(re.sub(r",? not over 'Zq'", "", text).split())[:150] for text in limits)]
        undecided = [name for name in actual["undecided"] if name in expected["keywords"]]
        if actual["any_keyword"] is None and expected["any_keyword"] is False:
            undecided.append("keywords that do not exist")
        if undecided:
            refused["not_compared"] = undecided
    if reasons:
        return Judgement("different", reasons, refused)
    if "not made" in result:
        return Judgement("unknown", [f"no object to call it on: {' '.join(str(result['not made']).split())[:120]}"])
    if entry["kind"] in CALLABLE and not (expected and actual):
        return Judgement("unknown", ["its parameters could not be compared"])
    return Judgement("same", [], refused)


def judge_surface(surface: dict, host: Host, jobs: int = 4) -> tuple[dict[str, Judgement], dict[str, list[str]]]:
    """Compare every name. Also return the public names that only Kipferl's modules have."""
    modules = [name for name, entry in surface.items() if entry["kind"] == "module"]
    present, names = probe_modules(host, modules)
    wanted = {name: entry for name, entry in surface.items() if entry["kind"] in ("module", "syntax", "returned-type") or present.get(_module(name)) == "present"}
    results = probe(host, wanted, jobs)
    compiled = probe_syntax(host)
    judged: dict[str, Judgement] = {}
    for name in sorted(surface, key=lambda item: (item.count("."), item)):
        entry = surface[name]
        kind = entry["kind"]
        owner, last = _owner(name, surface)
        if kind == "module":
            state = {"present": "same", "absent": "missing"}.get(present.get(name, ""), "unknown")
            listed = state != "same" or name in DETAILED
            judged[name] = Judgement(state) if listed else Judgement("unknown", [UNLISTED])
        elif kind == "syntax":
            message = compiled.get(last)
            judged[name] = Judgement("unknown", ["the probe gave no answer"]) if message is None else Judgement("missing", [message[:120]]) if message else Judgement("same")
        elif kind == "returned-type":
            continue
        elif name not in wanted or judged.get(owner, Judgement("")).state == "missing":
            judged[name] = Judgement("missing")
        else:
            judged[name] = judge_symbol(name, entry, results.get(name, {}))
    extra = {}
    for module, found in names.items():
        known = {name.rpartition(".")[2] for name in surface if name.rpartition(".")[0] == module}
        known |= {name[len(module) + 1 :].partition(".")[0] for name in surface if name.startswith(module + ".")}
        known |= set(surface[module].get("undocumented", []))
        unknown = sorted(name for name in found if name not in known and module != "builtins")
        if unknown:
            extra[module] = unknown
    return judged, extra


def shipped(path: Path = ROOT / "crates" / "kipferl-cli" / "src" / "generated_modules.rs") -> set[str]:
    """Every module that a program can import. A test of the runtime makes this list from the runtime and fails if it is old."""
    modules, _, namespaces = path.read_text().partition("NAMESPACES")
    found = set(re.findall(r'^    \("([\w.]+)", (?:None|Some)', modules, re.M)) | set(re.findall(r'^    "([\w.]+)",$', namespaces, re.M))
    if len(found) < 50:
        raise SystemExit(f"cannot read the list of modules in {path}")
    return found


def module_problems(modules: set[str], known: dict[str, str] = NOT_COMPARED) -> list[str]:
    """A module that the inventory does not know, and a reason that nothing needs."""
    place = "in conformance/harness/surface_config.py"
    return (
        [f"Kipferl ships {name}, and the inventory does not know it. Add it to DETAILED {place}, or to NOT_COMPARED with a reason if CPython has no such module" for name in sorted(modules - set(DETAILED) - set(known))]
        + [f"Kipferl does not ship {name}. Remove it from NOT_COMPARED {place}" for name in sorted(set(known) - modules)]
        + [f"{name} stands in DETAILED and in NOT_COMPARED {place}" for name in sorted(set(known) & set(DETAILED))]
    )


def require_listed(judged: dict[str, Judgement]) -> None:
    """A module that Kipferl ships must be compared name by name. Otherwise a new module would count as unknown for ever."""
    unlisted = sorted(name for name, found in judged.items() if UNLISTED in found.reasons)
    if unlisted:
        raise SystemExit(f"Kipferl ships {', '.join(unlisted)}, but nobody compares the names. Add each module to DETAILED in conformance/harness/surface_config.py and run the status again")


def _numbers(values: list[int]) -> str:
    return " or ".join(map(str, values)) + (" argument" if values == [1] else " arguments")
