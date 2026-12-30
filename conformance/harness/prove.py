"""Show that a case really tests what it claims. Everything here runs under CPython."""

import hashlib
import json
import tempfile
from pathlib import Path

from . import trace
from .case import RUNTIME_TOPICS, Case, symbol_of
from .compare import compare, normalise
from .execute import Cache, Observation, Program, python_program, run

DRIVER = Path(__file__).with_name("sabotage_driver.py")


def _comparable(case: Case, observation: Observation, work: str) -> Observation:
    # The driver adds its own stack frames, so frames never count here.
    volatile = [*case.volatile, "traceback"] if "traceback" not in case.volatile else case.volatile
    return normalise(observation, volatile, work)


def _drive(case: Case, python: str, symbol: str, mode: str, keyword: str | None = None) -> tuple[Observation, dict]:
    with tempfile.NamedTemporaryFile(prefix="kfc-record-", suffix=".json") as handle:
        config = json.dumps({"symbol": symbol, "mode": mode, "keyword": keyword, "record": handle.name, "harness": str(DRIVER.parent), "files": {name: hashlib.sha256(content).hexdigest() for name, content in case.files.items()}})
        observation, work = run(case, Program([python, "-B", str(DRIVER), config]))
        try:
            record = json.loads(Path(handle.name).read_text())
        except ValueError:
            record = {}
    return _comparable(case, observation, work), record


def _changed_input(case: Case, topic: str) -> Case | None:
    """The same case without the input that a runtime.* behaviour is about."""
    replaced = {"argv": {"argv": []}, "stdin": {"stdin": b""}, "imports": {"files": {}}}.get(topic)
    if replaced is None:
        return None
    return Case(**{**case.__dict__, **replaced})


def _prove_topic(case: Case, python: str, topic: str, plain: Observation, traceback: bool) -> tuple[str, str]:
    """Return the kind of proof and a problem."""
    if topic not in RUNTIME_TOPICS:
        return "", f"runtime.{topic} is not a topic; choose from {', '.join(sorted(RUNTIME_TOPICS))}"
    changed = _changed_input(case, topic)
    if changed is not None:
        observation, work = run(changed, python_program(python))
        if not compare(plain, _comparable(case, observation, work)):
            return "", f"runtime.{topic}: the output is the same without that input"
        return "input", ""
    if topic == "traceback" and ("traceback" in case.volatile or not traceback):
        return "", "runtime.traceback: the case must end with an uncaught exception and must not declare volatile traceback"
    if topic == "exit-status" and plain.status == "exit:0":
        return "", "runtime.exit-status: the case must end with another status than 0"
    if topic in ("stdout", "stderr") and not getattr(plain, topic):
        return "", f"runtime.{topic}: the case writes nothing there"
    return "reviewed", ""


def _undeclared(record: dict) -> list[str]:
    return [f"{name} is code that is not part of the case. Declare it with '# file:', so that it is checked and hashed" for name in record.get("foreign", [])]


def walk(case: Case, python: str) -> tuple[dict, list[str]]:
    """Run the copy with marks under CPython. Return its path and output, and what is wrong with the case."""
    marked, points = trace.instrument(case.program, case.symbols)
    observation, work = run(case, python_program(python), source=marked, hash_seed="0")
    taken = trace.path(observation.stdout)
    found = {"path": taken, "marked": _comparable(case, observation, work).stdout, "slow": observation.status == "timeout"}
    if found["slow"]:
        return found, [f"the copy with marks did not finish within {case.timeout:g} seconds under CPython. Let the case do less, or give it more time with '# timeout:'"]
    return found, trace.unreached(points, taken, case.hidden_lines)


def prove(case: Case, python: str, cache: Cache) -> dict:
    """Return {"problems": [...], "path": [...], "marked": stdout, "evidence": {symbol: {...}}}."""
    stored = cache.get(case, "proof")
    if stored is not None:
        return stored
    problems, evidence = [], {}
    walked, found = walk(case, python)
    slow = walked["slow"]
    problems += found

    observed, work = run(case, python_program(python))
    plain = _comparable(case, observed, work)
    for symbol in case.symbols:
        if symbol.startswith("runtime."):
            kind, problem = _prove_topic(case, python, symbol.removeprefix("runtime."), plain, "Traceback (most recent call last)" in observed.stderr)
            evidence[symbol] = {"proof": kind, "parameters": [], "forms": [], "unchecked": []}
            if problem:
                problems.append(problem)
            _, record = _drive(case, python, "syntax.Module", "record")
            problems += _undeclared(record)
            continue
        control, record = _drive(case, python, symbol, "record")
        slow |= control.status == "timeout"
        if not record:
            problems.append(f"{symbol}: the harness could not watch this case: {control.stderr.strip().splitlines()[-1:]}")
            continue
        problems += _undeclared(record)
        if record["kind"] == "missing":
            problems.append(f"{symbol} does not exist in CPython")
            continue
        evidence[symbol] = {"proof": record["kind"], "parameters": record["parameters"], "forms": record["forms"], "unchecked": []}
        if not record["used"]:
            problems.append(f"the case never uses {symbol}. Name the symbol the way the case reaches it, for example the class of the object")
            continue
        if record["unwatched"]:
            problems.append(f"{symbol}: the case calls it {record['unwatched']} times where the harness cannot watch it. Write the name in the case itself, not as text, and not in a helper module")
            continue
        difference = compare(plain, control)
        if difference:
            problems.append(f"{symbol}: the case behaves differently when it is watched ({difference[0].field}), so its claim cannot be proven. Avoid looking at the stack or at the source file")
            continue
        broken, _ = _drive(case, python, symbol, "break")
        if not compare(plain, broken):
            problems.append(f"{symbol}: the output stays the same when {symbol} does nothing, so the case does not test it. Print what it returns or changes")
        elif record["kind"] == "symbol":
            imitation, _ = _drive(case, python, symbol, "imitate")
            if not compare(plain, imitation):
                problems.append(f"{symbol}: the output stays the same when {symbol} returns some meaningless object. Print the value, not only whether there is one")
        for form in [form for form in record["forms"] if form.endswith("=")]:
            without, _ = _drive(case, python, symbol, "without", form[:-1])
            slow |= without.status == "timeout"
            if not compare(plain, without):  # a runtime that ignores the argument would pass too
                evidence[symbol]["unchecked"].append(form)
        evidence[symbol]["forms"] = [form for form in record["forms"] if form not in evidence[symbol]["unchecked"]]
        for behaviour in case.behaviours:
            slug = behaviour.rpartition(".")[2]
            first = slug.partition("-")[0]
            if "default" in slug or "omitted" in slug:  # about leaving the parameter out
                continue
            if symbol_of(behaviour) == symbol and first in record.get("all_parameters", []) and first not in record["parameters"]:
                problems.append(f"{behaviour} names the parameter {first}, but the case never passes it")
    problems = list(dict.fromkeys(problems))
    result = {"problems": problems, "path": walked["path"], "marked": walked["marked"], "evidence": evidence}
    if not slow:
        cache.put(case, "proof", result)
    return result
