"""Write status.json and STATUS.md from evidence. README.md documents the format."""

import json
from pathlib import Path

from . import corpus as corpus_module
from . import fuzz, inventory, runner
from .case import ROOT, symbol_of
from .execute import Program, pinned_version, python_program

STATUS = ROOT / "conformance" / "status.json"
PAGE = ROOT / "conformance" / "STATUS.md"
SCHEMA = 1
FUZZ_SEED, FUZZ_COUNT = 0, 500
STATES = ("verified", "untested", "different", "unknown", "missing")


def load() -> dict:
    return json.loads(STATUS.read_text())


def surface_digest(surface: dict) -> str:
    import hashlib

    return hashlib.sha256(inventory.dump_lines(surface).encode()).hexdigest()


def build(surface: dict, runtimes: dict[str, runner.Runtime], baseline: runner.Baseline, jobs: int) -> dict:
    """Run every case and every probe. `runtimes` maps a profile to its raw runtime."""
    cases, broken = runner.select([])
    if broken:
        raise SystemExit("\n".join(result.detail for result in broken))
    behaviours: dict[str, dict] = {}
    case_entries: dict[str, dict] = {}
    evidence: dict[str, dict] = {}
    for case in cases:
        entry = {"sha256": case.fingerprint(), "behaviours": sorted(case.behaviours)}
        if case.known:
            entry["known_failures"] = {"+".join(tags) or "all": {"reason": known.reason, "fails_as": known.signature} for tags, known in sorted(case.known.items())}
        case_entries[case.name] = entry
        for behaviour in case.behaviours:
            if behaviour in behaviours:
                raise SystemExit(f"{case.name}: {behaviour} already belongs to {behaviours[behaviour]['case']}")
            behaviours[behaviour] = {"case": case.name, "results": {}}
    problems = []
    for profile, runtime in runtimes.items():
        results = {result.name: result for result in runner.run_all(cases, runtime, baseline, jobs)}
        for case in cases:
            result = results.get(case.name)
            if result is None:
                outcome = "not-applicable"
            elif not result.good:
                problems.append(f"{case.name} [{profile}]: {result.outcome}\n{result.detail}")
                continue
            else:
                outcome = "pass" if result.outcome == "pass" else "fail"
                for symbol, proof in result.evidence.items():
                    evidence.setdefault(symbol, {"parameters": set(), "proof": proof["proof"]})
                    if outcome == "pass":
                        evidence[symbol]["parameters"] |= set(proof["parameters"])
            for behaviour in case.behaviours:
                behaviours[behaviour]["results"][profile] = outcome
                if result is not None:
                    behaviours[behaviour]["proof"] = result.evidence.get(symbol_of(behaviour), {}).get("proof", "")
    if problems:
        raise SystemExit("The status needs a green run. Fix these first, or list them with --record-known:\n" + "\n".join(problems))

    main = "full" if "full" in runtimes else next(iter(runtimes))
    judged, extra = inventory.judge_surface(surface, inventory.Host(Program([runtimes[main].binary, "case.py"])), jobs)
    by_symbol: dict[str, list[str]] = {}
    for behaviour in behaviours:
        by_symbol.setdefault(symbol_of(behaviour), []).append(behaviour)
    # A fixed seed, so that the same source always gives the same answer. The nightly job tries other seeds.
    fuzzed = fuzz.fuzz(python_program(baseline.python), Program([runtimes[main].binary, "case.py"]), FUZZ_SEED, FUZZ_COUNT, jobs=jobs)
    tried = {name: {key: entry[key] for key in ("tried", "different", "example") if key in entry} for name, entry in fuzzed.items()}
    for name, entry in tried.items():
        before = judged.get(name, inventory.Judgement(""))
        if entry["different"] and before.state in ("same", "different"):
            judged[name] = before._replace(state="different", reasons=[*before.reasons, f"fuzzing: {entry['example']['source'][:80]} gives another result"])
    symbols = {name: _symbol(name, judged.get(name), surface.get(name, {}), sorted(by_symbol.get(name, [])), behaviours, case_entries, evidence) for name in judged.keys() | by_symbol.keys()}

    scripts = corpus_module.score([runtimes[main].binary], jobs=jobs)
    return {
        "schema": SCHEMA,
        "python": pinned_version(),
        "evidence": [
            {"target": runner.target_name(), "profile": profile, "mode": "raw", "kipferl": runtime.version, "sha256": runtime.digest} for profile, runtime in sorted(runtimes.items())
        ],
        "surface_sha256": surface_digest(surface),
        "summary": {
            "behaviours": {"passing": sum(_passes(entry) for entry in behaviours.values()), "failing": sum(not _passes(entry) for entry in behaviours.values())},
            "symbols": {state: sum(entry["status"] == state for entry in symbols.values()) for state in STATES},
            "corpus": {"passing": sum(map(corpus_module.passes, scripts.values())), "scripts": len(scripts)},
        },
        "cases": case_entries,
        "behaviours": behaviours,
        "symbols": symbols,
        "fuzz": tried,
        "corpus": {name: {"passes": corpus_module.passes(entry), "sha256": entry["sha256"]} for name, entry in scripts.items()},
        "only_in_kipferl": extra,
    }


def _passes(entry: dict) -> bool:
    results = [value for value in entry["results"].values() if value != "not-applicable"]
    return bool(results) and all(value == "pass" for value in results)


def _symbol(name: str, judgement, surface: dict, claimed: list[str], behaviours: dict, cases: dict, evidence: dict) -> dict:
    state, reasons, rejected = judgement or inventory.Judgement("unlisted", ["no inventory entry; the behaviours are the only evidence"])
    failing = [item for item in claimed if not _passes(behaviours[item]) or cases[behaviours[item]["case"]].get("known_failures")]
    passing = [item for item in claimed if item not in failing]
    if name.startswith("runtime."):
        state, reasons = "same", []
    if state == "missing":
        status = "missing"
    elif failing or state == "different":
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
    if failing:
        entry["failing"] = failing
    return entry


def dump(status: dict) -> str:
    """Stable JSON with one line per entry."""
    parts = []
    for key, value in status.items():
        if key in ("cases", "behaviours", "symbols", "fuzz", "corpus", "only_in_kipferl"):
            lines = [f"    {json.dumps(name)}: {json.dumps(entry, sort_keys=True, ensure_ascii=False)}" for name, entry in sorted(value.items())]
            text = "{\n" + ",\n".join(lines) + "\n  }" if lines else "{}"
        elif key == "evidence":
            text = "[\n" + ",\n".join(f"    {json.dumps(entry, sort_keys=True)}" for entry in value) + "\n  ]"
        else:
            text = json.dumps(value, sort_keys=True)
        parts.append(f"  {json.dumps(key)}: {text}")
    return "{\n" + ",\n".join(parts) + "\n}\n"


def comparable(status: dict) -> dict:
    """The part that must not drift. A rebuild changes the artifact's digest without changing behaviour."""
    return {key: value for key, value in status.items() if key != "evidence"}


def _module_of(name: str, modules: list[str]) -> str:
    return max((module for module in modules if name == module or name.startswith(module + ".")), key=len, default="")


def render(status: dict, surface: dict) -> str:
    summary, behaviours, symbols, cases = status["summary"], status["behaviours"], status["symbols"], status["cases"]
    modules = sorted(name for name, entry in surface.items() if entry["kind"] == "module")
    lines = [
        "# What Kipferl can prove",
        "",
        "Generated by `python3 conformance/run.py status`. Do not edit. [README.md](README.md) explains the terms.",
        "",
        f"The reference is CPython {status['python']}. Tested on:",
        "",
        "| Target | Profile | Kipferl | Runtime SHA-256 |",
        "| --- | --- | --- | --- |",
        *(f"| {item['target']} | {item['profile']} | {item['kipferl']} | `{item['sha256'][:16]}` |" for item in status["evidence"]),
        "",
        "## Summary",
        "",
        f"- Behaviours that match CPython: {summary['behaviours']['passing']}. Known to differ: {summary['behaviours']['failing']}.",
        f"- Whole scripts that run unchanged: {summary['corpus']['passing']} of {summary['corpus']['scripts']}.",
        "- Public names of the listed modules and syntax nodes: " + ", ".join(f"{summary['symbols'][state]:,} {state}" for state in STATES) + ".",
        f"- Random expressions with the same result: {sum(entry['tried'] - entry['different'] for entry in status['fuzz'].values()):,} of {sum(entry['tried'] for entry in status['fuzz'].values()):,}.",
        "",
        "A name is `verified` if it exists, takes the same arguments, passes at least one behaviour and has no known difference. That proves",
        "the listed behaviours only. `untested` means that it exists and nobody checked what it does.",
        "",
        "## Known differences",
        "",
        "| Behaviour | Reason | It fails with |",
        "| --- | --- | --- |",
    ]
    cell = lambda text: text.replace("|", "\\|")
    for name, entry in sorted(behaviours.items()):
        for tags, known in cases[entry["case"]].get("known_failures", {}).items():
            where = "" if tags == "all" else f" (only {tags})"
            lines.append(f"| [`{name}`](cases/{entry['case']}.py) | {cell(known['reason'])}{where} | `` {cell(known['fails_as'][:110])} `` |")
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
        if section == "evidence" or committed.get(section) == fresh[section]:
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
