"""Write status.json and STATUS.md from evidence. README.md documents the format."""

import json
import sys
import time
from pathlib import Path

from . import corpus as corpus_module
from . import compare, differences, effects, forms, fuzz, hooks, identity, inventory, matrix_status, runner
from .case import MODES, ROOT, symbol_of
from .execute import Program, pinned_version, python_program

STATUS = ROOT / "conformance" / "status.json"
PAGE = ROOT / "conformance" / "STATUS.md"
SCHEMA = 1
FUZZ_SEED, FUZZ_COUNT = 0, 500
OUTCOMES = {"passing": "pass", "failing": "fail", "not_run": "not-applicable"}
STATES = ("verified", "untested", "different", "unknown", "missing")
UNMEASURED = "not measured"  # the effect of a failure that only the published files have, in a run with other files. Never written


def load() -> dict:
    return json.loads(STATUS.read_text())


def surface_digest(surface: dict) -> str:
    import hashlib

    return hashlib.sha256(inventory.dump_lines(surface).encode()).hexdigest()


def places(behaviour: dict) -> dict[tuple[str, str], str]:
    """The result for each (mode, profile). `results` holds the raw mode, and `modes` the full profile through the CLI."""
    return {("raw", profile): result for profile, result in behaviour["results"].items()} | {(mode, "full"): result for mode, result in behaviour.get("modes", {}).items()}


def label(tags: tuple[str, ...]) -> str:
    return "+".join(tags) or "all"


def _entry_of(entries: dict, case, known) -> dict:
    return entries[next(label(key) for key, item in case.known.items() if item is known)]


def _add_effect(entries: dict, case, tags: set[str], result) -> None:
    """The worst effect in any mode. A person cannot write it down, so nobody can hide a wrong result behind the exception that follows it."""
    entry = _entry_of(entries, case, case.known_for(tags))
    before = entry.get("effect", UNMEASURED)
    entry["effect"] = result.effect if before == UNMEASURED else compare.worst([before, result.effect])
    if result.wrong_before:
        entry.setdefault("wrong_before", result.wrong_before)


def _note_effect(entries: dict, case, runtime, result) -> None:
    """Add what this run shows about the failure that the published file has here, or note that it cannot show it."""
    published = case.known_for(runtime.release_tags)
    if published is None:
        return
    if published is case.known_for(runtime.tags):
        if result.outcome == "known":
            _add_effect(entries, case, runtime.tags, result)
    else:
        _entry_of(entries, case, published).setdefault("effect", UNMEASURED)


def keep_measured(entries: dict, committed: dict) -> None:
    """Take the effect of a failure that this run cannot show from the committed status. A run with the static files measured it there.

    It has to be about the same program and the same failure. Without such an effect there is no status, because nobody has measured it.
    """
    problems = []
    for name, entry in entries.items():
        for tags, known in entry.get("known_failures", {}).items():
            if known.get("effect") != UNMEASURED:
                continue
            before = committed.get(name, {})
            old = before.get("known_failures", {}).get(tags, {})
            if before.get("sha256") == entry["sha256"] and old.get("fails_as") == known["fails_as"] and old.get("effect") in (compare.RESULT, compare.ERROR, compare.MESSAGE):
                known.update({key: old[key] for key in ("effect", "wrong_before") if key in old})
            else:
                problems.append(f"{name}: known-failure[{tags}] happens only in the static Linux files, and the committed status has no effect that they measured for it")
    if problems:
        raise SystemExit("\n".join([*problems, "Write the status with the static files, see conformance/README.md."]))


def run_cases(cases: list, runtimes: list[runner.Runtime], baseline: runner.Baseline, jobs: int) -> tuple[dict, dict, dict]:
    """Run every case in every given mode. Return the sections `behaviours` and `cases`, and what CPython showed about each symbol."""
    behaviours: dict[str, dict] = {}
    case_entries: dict[str, dict] = {}
    evidence: dict[str, dict] = {}
    for case in cases:
        entry = {"sha256": case.fingerprint(), "behaviours": sorted(case.behaviours)}
        if case.known:
            entry["known_failures"] = {label(tags): {"reason": known.reason, "fails_as": known.signature, "about": case.blamed(known)} | ({"when": known.when} if known.when else {}) | ({"words": known.words} if known.words else {}) for tags, known in sorted(case.known.items())}
        case_entries[case.name] = entry
        for behaviour in case.behaviours:
            if behaviour in behaviours:
                raise SystemExit(f"{case.name}: {behaviour} already belongs to {behaviours[behaviour]['case']}")
            behaviours[behaviour] = {"case": case.name, "results": {}, "modes": {}}
    problems = []
    for runtime in runtimes:
        started = time.monotonic()
        results = {result.name: result for result in runner.run_all(cases, runtime, baseline, jobs)}
        print(f"{runtime.mode} {runtime.profile}: {len(results)} cases in {time.monotonic() - started:.0f}s", file=sys.stderr, flush=True)
        for case in cases:
            result = results.get(case.name)
            if result is None:
                outcome = "not-applicable"
            elif not result.good:
                problems.append(f"{case.name} [{runtime.mode}, {runtime.profile}]: {result.outcome}\n{result.detail}")
                continue
            else:
                # The status is about the published files. A failure that only they have counts, also when this run used another build.
                outcome = "pass" if result.outcome == "pass" and not case.known_for(runtime.release_tags) else "fail"
                _note_effect(case_entries[case.name].get("known_failures", {}), case, runtime, result)
                for symbol, proof in result.evidence.items():
                    evidence.setdefault(symbol, {"parameters": set(), "forms": set(), "unchecked": set(), "proof": proof["proof"]})
                    if outcome == "pass":
                        evidence[symbol]["parameters"] |= set(proof["parameters"])
                        evidence[symbol]["forms"] |= set(proof["forms"])
                        evidence[symbol]["unchecked"] |= set(proof["unchecked"])
            for behaviour in case.behaviours:
                if runtime.mode == "raw":
                    behaviours[behaviour]["results"][runtime.profile] = outcome
                else:
                    behaviours[behaviour]["modes"][runtime.mode] = outcome
                if result is not None:
                    behaviours[behaviour]["proof"] = result.evidence.get(symbol_of(behaviour), {}).get("proof", "")
    if problems:
        raise SystemExit("The status needs a green run. Fix these first, or list them with --record-known:\n" + "\n".join(problems))
    return behaviours, case_entries, evidence


def build(surface: dict, runtimes: list[runner.Runtime], baseline: runner.Baseline, jobs: int) -> dict:
    """Run every case in every given mode, and every probe on the raw runtime with the most modules."""
    if problems := inventory.module_problems(inventory.shipped()):
        raise SystemExit("\n".join(problems))
    cases, broken = runner.select([])
    if broken:
        raise SystemExit("\n".join(result.detail for result in broken))
    behaviours, case_entries, evidence = run_cases(cases, runtimes, baseline, jobs)
    keep_measured(case_entries, load()["cases"] if STATUS.exists() else {})

    raw = {runtime.profile: runtime for runtime in runtimes if runtime.mode == "raw"}
    main = (raw.get("full") or raw["core"]).binary
    judged, extra = inventory.judge_surface(surface, inventory.Host(Program([main, "case.py"])), jobs)
    inventory.require_listed(judged)
    by_symbol: dict[str, list[str]] = {}
    for behaviour in behaviours:
        by_symbol.setdefault(symbol_of(behaviour), []).append(behaviour)
    # A fixed seed, so that the same source always gives the same answer. The nightly job tries other seeds.
    fuzzed = fuzz.fuzz(python_program(baseline.python), Program([main, "case.py"]), FUZZ_SEED, FUZZ_COUNT, jobs=jobs)
    tried = {name: {key: entry[key] for key in ("tried", "different", "example") if key in entry} for name, entry in fuzzed.items()}
    for name, entry in tried.items():
        before = judged.get(name, inventory.Judgement(""))
        if entry["different"] and before.state in ("same", "different"):
            judged[name] = before._replace(state="different", reasons=[*before.reasons, f"fuzzing: {entry['example']['source'][:80]} {fuzz.what(entry['example'])}"])
    symbols = {name: _symbol(name, judged.get(name), surface.get(name, {}), sorted(by_symbol.get(name, [])), behaviours, case_entries, evidence) for name in judged.keys() | by_symbol.keys()}

    # Through the CLI if there is one, because people type `kipferl run`.
    cli = next((runtime.binary for runtime in runtimes if runtime.mode == "run"), None)
    scripts = corpus_module.score([cli, "run"] if cli else [main], jobs=jobs)
    identities = identity.section(identity.measure(python_program(baseline.python), Program([main, "case.py"]), surface))
    hooked = hooks.section(hooks.measure(python_program(baseline.python), Program([main, "case.py"])))
    built = {
        "schema": SCHEMA,
        "python": pinned_version(),
        "evidence": [
            {"target": runner.target_name(), "profile": runtime.profile, "mode": runtime.mode, "kipferl": runtime.version, "sha256": runtime.digest}
            for runtime in sorted(runtimes, key=lambda runtime: (MODES.index(runtime.mode), runtime.profile))
        ],
        "surface_sha256": surface_digest(surface),
        "summary": {
            "behaviours": {"passing": sum(_passes(entry) for entry in behaviours.values()), "failing": sum(not _passes(entry) for entry in behaviours.values())},
            "modes": {
                " ".join(place): {word: sum(places(entry).get(place) == result for entry in behaviours.values()) for word, result in OUTCOMES.items()}
                for place in ((runtime.mode, runtime.profile) for runtime in runtimes)
            },
            "symbols": {state: sum(entry["status"] == state for entry in symbols.values()) for state in STATES},
            "forms": forms.total(symbols, surface),
            "identity": identity.total(identities),
            "hooks": hooks.total(hooked),
            "corpus": {"passing": sum(map(corpus_module.passes, scripts.values())), "scripts": len(scripts)},
        },
        "cases": case_entries,
        "behaviours": behaviours,
        "symbols": symbols,
        "fuzz": tried,
        "corpus": {name: {"passes": corpus_module.passes(entry), "sha256": entry["sha256"]} for name, entry in scripts.items()},
        "only_in_kipferl": extra,
        "identity": identities,
        "hooks": hooked,
        "matrix": matrix_status.measure(baseline.python, main, raw["core"].binary if "core" in raw and "full" in raw else None, jobs),
    }
    for name, entry in built["matrix"]["names"].items():
        if name in symbols:
            symbols[name]["compared"] = entry
    del built["matrix"]["names"]
    built["causes"] = differences.section(built, differences.load())
    built["summary"]["differences"] = effects.total(effects.rows(built, differences.load()))
    return built


def _passes(entry: dict) -> bool:
    results = [value for value in places(entry).values() if value != "not-applicable"]
    return bool(results) and all(value == "pass" for value in results)


def _symbol(name: str, judgement, surface: dict, claimed: list[str], behaviours: dict, cases: dict, evidence: dict) -> dict:
    state, reasons, rejected = judgement or inventory.Judgement("unlisted", ["no inventory entry; the behaviours are the only evidence"])
    failures = lambda item: cases[behaviours[item]["case"]].get("known_failures", {}).values()
    failing = [item for item in claimed if not _passes(behaviours[item]) or failures(item)]
    passing = [item for item in claimed if item not in failing]
    # A case may stop at something else that is missing. That is no difference of the name it was written for.
    blamed = [item for item in failing if any(name in known["about"] for known in failures(item))]
    elsewhere = sorted({known["reason"] for case, entry in cases.items() for known in entry.get("known_failures", {}).values() if name in known["about"] and not any(symbol_of(item) == name for item in entry["behaviours"])})
    reasons = [*reasons, *elsewhere]
    if name.startswith("runtime."):
        state, reasons = "same", elsewhere
    if state == "missing":
        status = "missing"
    elif blamed or elsewhere or state == "different":
        status = "different"
    elif state in ("unknown", "unlisted"):
        status = "unknown"
    else:
        status = "verified" if passing else "untested"
    entry: dict = {"status": status, "kind": surface.get("kind", name.partition(".")[0]), **rejected}
    if reasons:
        entry["reasons"] = reasons
    if passing:
        entry["passing"] = passing
        named = {parameter for parameter, kind in surface.get("parameters", []) if parameter != "self" and not kind.startswith("VAR_")}
        untested = sorted(named - evidence.get(name, {"parameters": set()})["parameters"])
        if untested:
            entry["parameters_untested"] = untested
        # The matrix calls the built-in names in every form.
        if surface and not forms.in_core(name) and (tested := forms.known(surface, evidence.get(name, {"forms": set()})["forms"])):
            entry["forms"] = tested
        ignored = forms.known(surface, evidence.get(name, {}).get("unchecked", ())) if surface and not forms.in_core(name) else []
        if ignored := [form for form in ignored if form not in entry.get("forms", [])]:
            entry["forms_unchecked"] = ignored
    if failing:
        entry["failing"] = failing
    return entry


def dump(status: dict) -> str:
    """Stable JSON with one line per entry."""
    parts = []
    for key, value in status.items():
        if key in ("cases", "behaviours", "symbols", "fuzz", "corpus", "only_in_kipferl", "identity", "hooks", "causes"):
            lines = [f"    {json.dumps(name)}: {json.dumps(entry, sort_keys=True, ensure_ascii=False)}" for name, entry in sorted(value.items())]
            text = "{\n" + ",\n".join(lines) + "\n  }" if lines else "{}"
        elif key == "matrix":
            text = "{\n" + ",\n".join(f"    {json.dumps(name)}: {_lines(entry) if isinstance(entry, dict) else json.dumps(entry)}" for name, entry in value.items()) + "\n  }"
        elif key == "evidence":
            text = "[\n" + ",\n".join(f"    {json.dumps(entry, sort_keys=True)}" for entry in value) + "\n  ]"
        else:
            text = json.dumps(value, sort_keys=True)
        parts.append(f"  {json.dumps(key)}: {text}")
    return "{\n" + ",\n".join(parts) + "\n}\n"


def _lines(entries: dict) -> str:
    lines = [f"      {json.dumps(name)}: {json.dumps(entry, sort_keys=True, ensure_ascii=False)}" for name, entry in sorted(entries.items())]
    return "{\n" + ",\n".join(lines) + "\n    }" if lines else "{}"


def tested(status: dict) -> list[dict]:
    """What was tested, without the digest. A rebuild changes the digest of a program and nothing else."""
    return [{key: value for key, value in entry.items() if key != "sha256"} for entry in status["evidence"]]


def _module_of(name: str, modules: list[str]) -> str:
    return max((module for module in modules if name == module or name.startswith(module + ".")), key=len, default="")


def render(status: dict, surface: dict) -> str:
    status = json.loads(dump(status))  # A fresh run has another order than the file, and the page may not depend on that.
    summary, behaviours, symbols, cases = status["summary"], status["behaviours"], status["symbols"], status["cases"]
    modules = sorted(name for name, entry in surface.items() if entry["kind"] == "module")
    lines = [
        "# What Kipferl can prove",
        "",
        "Generated by `python3 conformance/run.py status`. Do not edit. [README.md](README.md) explains the terms.",
        "",
        f"The reference is CPython {status['python']}. Tested on:",
        "",
        "| Target | Mode | Profile | Kipferl | Program SHA-256 | Match | Differ | Not run |",
        "| --- | --- | --- | --- | --- | --- | --- | --- |",
        *(
            f"| {item['target']} | {item['mode']} | {item['profile']} | {item['kipferl']} | `{item['sha256'][:16]}` | "
            + " | ".join(str(summary["modes"][f"{item['mode']} {item['profile']}"][word]) for word in OUTCOMES)
            + " |"
            for item in status["evidence"]
        ),
        "",
        "`raw` starts the runtime itself. There the harness also checks the way through the program and the kind of value that a function",
        "returns. `run` is `kipferl run` and `built` is an app from `kipferl build`. Both check the output, the exit status and the files.",
        "",
        "The results are those of the published files. On Linux these are static and bring the C library musl. Every change is tested with glibc",
        "builds, and every release with the files that it publishes. Both have to give this page, so a difference that only the published files",
        "have counts as a difference here.",
        "",
        "## Summary",
        "",
        f"- Behaviours that match CPython: {summary['behaviours']['passing']}. Known to differ: {summary['behaviours']['failing']}.",
        *([f"- Differences: {summary['differences']['result']} [give another result](#gives-another-result) without an error, {summary['differences']['error']} [raise an error](#not-supported-raises-an-error)."] if "differences" in summary else []),
        f"- Whole scripts that run unchanged with `kipferl run`: {summary['corpus']['passing']} of {summary['corpus']['scripts']}.",
        "- Public names of the listed modules and syntax nodes: " + ", ".join(f"{summary['symbols'][state]:,} {state}" for state in STATES) + ".",
        f"- Random expressions with the same result: {sum(entry['tried'] - entry['different'] for entry in status['fuzz'].values()):,} of {sum(entry['tried'] for entry in status['fuzz'].values()):,}.",
        "",
        "A name is `verified` if it exists, takes the same arguments, passes at least one behaviour and has no known difference. That proves",
        "the listed behaviours only. `untested` means that it exists and that no case checks what it does. "
        f"The [matrix](#the-core-of-the-language) compares {sum(entry['status'] == 'untested' and 'compared' in entry for entry in symbols.values()):,} of these names with CPython.",
        "",
        *effects.render(status, differences.load()),
    ]
    if "matrix" in status:
        lines += ["", *matrix_status.render(status["matrix"])[:-1]]
    lines += ["", *forms.render(symbols, surface)]
    if "identity" in status:
        lines += ["", *identity.render(status["identity"])]
    skipped = {name: [" ".join(place) for place, result in sorted(places(entry).items()) if result == "not-applicable"] for name, entry in sorted(behaviours.items())}
    if any(skipped.values()):
        lines += ["", "## Behaviours that some modes do not test", ""]
        lines += [f"- [`{name}`](cases/{behaviours[name]['case']}.py): not in {', '.join(found)}" for name, found in skipped.items() if found]
    lines += ["", "## Behaviours that match CPython", ""]
    groups: dict[str, list[str]] = {}
    for name, entry in sorted(behaviours.items()):
        if _passes(entry) and not cases[entry["case"]].get("known_failures"):
            groups.setdefault(symbol_of(name), []).append(name)
    for symbol, names in groups.items():
        untested = symbols[symbol].get("parameters_untested", [])
        note = f" Parameters without a test: {', '.join(untested)}." if untested else ""
        lines.append(f"- `{symbol}` ({symbols[symbol]['status']}): " + ", ".join(f"[{name.rpartition('.')[2]}](cases/{behaviours[name]['case']}.py)" for name in names) + "." + note)
    lines += ["", "## Modules", "", "| Module | Verified | Untested | Different | Unknown | Missing |", "| --- | --- | --- | --- | --- | --- |"]
    absent, unlisted, counted = [], [], {}
    for name, entry in symbols.items():
        area = "syntax" if name.startswith("syntax.") else _module_of(name, modules)
        if name != area and area:
            counted.setdefault(area, dict.fromkeys(STATES, 0))[entry["status"]] += 1
    for module in ["syntax", *modules]:
        if module != "syntax" and symbols[module]["status"] == "missing":
            absent.append(module)
        elif module != "syntax" and inventory.UNLISTED in symbols[module].get("reasons", []):
            unlisted.append(module)
        elif module in counted:
            lines.append(f"| `{module}` | " + " | ".join(str(counted[module][state]) for state in STATES) + " |")
    lines += ["", f"Standard modules that Kipferl does not have ({len(absent)}): " + ", ".join(f"`{name}`" for name in absent) + ".", ""]
    if unlisted:
        lines += [f"Modules that exist, but whose names nobody compared yet ({len(unlisted)}): " + ", ".join(f"`{name}`" for name in unlisted) + ". Add them to `DETAILED` in harness/surface_config.py.", ""]
    lines += ["Every name with its status and reasons is in [status.json](status.json).", ""]
    return "\n".join(lines)


def write(status: dict, surface: dict) -> None:
    STATUS.write_text(dump(status))
    PAGE.write_text(render(status, surface))


def drift(status: dict, surface: dict) -> list[str]:
    """What the committed files say differently from this run."""
    if not STATUS.exists():
        return ["conformance/status.json does not exist"]
    committed = load()
    problems = []
    fresh = json.loads(dump(status))
    for section in fresh:
        if section == "evidence":
            if tested(committed) != tested(fresh):
                say = lambda status: "; ".join(" ".join(str(entry.get(key)) for key in ("target", "mode", "profile", "kipferl")) for entry in tested(status))
                problems.append(f"the committed status is about other programs.\n  committed: {say(committed)}\n  measured:  {say(fresh)}")
            continue
        if committed.get(section) == fresh[section]:
            continue
        old, new = committed.get(section), fresh[section]
        if isinstance(new, dict) and isinstance(old, dict):
            changed = sorted(name for name in old.keys() | new.keys() if old.get(name) != new.get(name))
            problems += [f"{section}: {name}: committed {json.dumps(old.get(name))[:140]}, measured {json.dumps(new.get(name))[:140]}" for name in changed[:12]]
            problems += [f"{section}: {len(changed) - 12} more"] if len(changed) > 12 else []
        else:
            problems.append(f"{section}: committed {old}, measured {new}")
    if not problems and PAGE.read_text() != render(committed, surface):
        problems.append("conformance/STATUS.md does not match status.json")
    return problems


def check_surface(python: str, surface_file: Path, jobs: int) -> tuple[dict, bool]:
    """Read CPython again and compare with the committed surface."""
    fresh = inventory.cpython_surface(python, jobs)
    same = surface_file.exists() and surface_file.read_text() == inventory.dump_lines(fresh)
    return fresh, same
