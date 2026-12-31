#!/usr/bin/env python3
"""Compare Kipferl with CPython. See README.md in this directory."""

import argparse
import json
import os
import platform
import re
import subprocess
import sys
import time
import warnings
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.dont_write_bytecode = True

if sys.version_info < (3, 12):
    sys.exit("conformance needs Python 3.12 or newer to start. Run: mise exec -- python conformance/run.py")

from harness import calls, claims, corpus, differences, edit, effects, examples, forms, fuzz, hooks, identity, inventory, matrix, matrix_causes, matrix_compare, matrix_status, ratchet, runner, status, undefined  # noqa: E402
from harness.execute import Program, find_python, pinned_version, prepare_process, python_program  # noqa: E402
from harness.surface_config import EXCEPTIONS  # noqa: E402

# A case may hold a mistake on purpose, such as a wrong escape. The harness parses it several times, and Python would warn here each time.
warnings.simplefilter("ignore", SyntaxWarning)
SLOW_TESTS = ("test_cheats", "test_ratchet", "test_forms", "test_matrix")
SYMBOLS = {"pass": "ok", "known": "known", "fail": "FAIL", "changed": "CHANGED", "unexpected-pass": "PROMOTE", "invalid": "INVALID"}


def add_runtime_options(parser: argparse.ArgumentParser) -> None:
    parser.add_argument("--runtime", default=None, help="pocketpy-kipferl to test (default: the newest build in target/)")
    parser.add_argument("--kipferl", default=None, help="kipferl CLI for the modes run and built (default: the newest build in target/)")
    parser.add_argument("--profile", choices=("core", "full"), help="runtime profile (default: detected)")
    parser.add_argument("--jobs", "-j", type=int, default=4, help="parallel cases (default: 4)")
    parser.add_argument("--no-cache", action="store_true", help="run CPython again instead of using cached results")


def make_runtime(options, mode: str) -> runner.Runtime:
    raw = options.runtime or runner.default_binary("pocketpy-kipferl")
    cli = options.kipferl or runner.default_binary("kipferl")
    return runner.Runtime(raw, cli, mode, options.profile)


def core_runtime(path: str) -> runner.Runtime:
    core = runner.Runtime(path, None, "raw")
    if core.profile != "core":
        raise SystemExit(f"{path} is not a core build")
    return core


def command_run(arguments: list[str]) -> int:
    parser = argparse.ArgumentParser(prog="run.py", description="Run each case under CPython and Kipferl and compare everything they do.")
    parser.add_argument("filters", nargs="*", help="part of an area, case name or behaviour")
    parser.add_argument("--mode", default="raw", help="raw, run, built, all, or a comma-separated list")
    parser.add_argument("--verbose", "-v", action="store_true", help="also show passing cases and the diff of known failures")
    parser.add_argument("--record-known", metavar="REASON", help="list the selected failing cases as known failures")
    parser.add_argument("--about", default="", help="with --record-known: the names that the reason is about, if they are not what the case claims")
    parser.add_argument("--tags", default="", help="limit --record-known or --promote to tags such as core or built")
    parser.add_argument("--promote", action="store_true", help="remove the known-failure lines of cases that pass now")
    add_runtime_options(parser)
    options = parser.parse_args(arguments)
    started = time.monotonic()
    modes = ("raw", "run", "built") if options.mode == "all" else tuple(options.mode.split(","))
    cases, broken = runner.select(options.filters)
    if not cases and not broken:
        print("no case matches", *options.filters)
        return 2
    baseline = runner.make_baseline(not options.no_cache)
    results = list(broken)
    for mode in modes:
        runtime = make_runtime(options, mode)
        print(f"{mode}: Kipferl {runtime.version} {runtime.profile} {runtime.digest[:12]} {runtime.source}")
        found = runner.run_all(cases, runtime, baseline, options.jobs)
        for result in found:
            if options.promote and result.outcome == "unexpected-pass":
                if edit.promote(result.case, options.tags):
                    result.outcome, result.detail = "pass", ""
                else:
                    result.detail = "  the known failure has another tag, so nothing changed. Pass it with --tags."
            elif options.record_known and result.outcome in ("fail", "changed"):
                edit.record_known(result.case, options.record_known, result.signature, options.tags, options.about)
                result.outcome = "known"
        results += found
    for result in results:
        if options.verbose or not result.good:
            suffix = f" [{result.mode}]" if len(modes) > 1 else ""
            print(f"{SYMBOLS[result.outcome]:8} {result.name}{suffix}")
            if result.outcome == "known":
                print(f"  reason: {result.reason or options.record_known}\n  fails as: {result.signature}")
            if result.detail:
                print(result.detail)
    counts = {name: sum(result.outcome == name for result in results) for name in SYMBOLS}
    summary = ", ".join(f"{count} {name}" for name, count in counts.items() if count)
    print(f"{summary} in {time.monotonic() - started:.1f}s")
    return 0 if all(result.good for result in results) else 1


def command_lint(arguments: list[str]) -> int:
    parser = argparse.ArgumentParser(prog="run.py lint", description="Check the cases themselves. This needs CPython only.")
    parser.add_argument("filters", nargs="*")
    parser.add_argument("--jobs", "-j", type=int, default=4)
    parser.add_argument("--no-cache", action="store_true")
    options = parser.parse_args(arguments)
    cases, broken = runner.select(options.filters)
    baseline = runner.make_baseline(not options.no_cache)
    problems = runner.lint_all(cases, baseline, options.jobs)
    problems.update({result.name: [result.detail] for result in broken})
    for name, found in sorted(problems.items()):
        print(f"INVALID  {name}", *(f"  {line}" for line in found), sep="\n")
    if options.filters:  # no problem, but the author wants to know it
        for case in cases:
            for name, entry in baseline.examine(case)["evidence"].items():
                if entry["unchecked"]:
                    print(f"NOTE     {case.name}: the output is the same without {forms.said(entry['unchecked'])} of {name}, so the case does not test that")
    print(f"{len(cases) + len(broken)} cases, {len(problems)} with problems")
    return 1 if problems else 0


def command_corpus(arguments: list[str]) -> int:
    parser = argparse.ArgumentParser(prog="run.py corpus", description="Run the script corpus and count the scripts that behave exactly as under CPython.")
    parser.add_argument("scripts", nargs="*", help="only these scripts")
    parser.add_argument("--mode", choices=("raw", "run"), default="raw", help="start the runtime directly or through kipferl run")
    parser.add_argument("--output", type=Path, help="also write the result as JSON")
    parser.add_argument("--timeout", type=float, default=20)
    add_runtime_options(parser)
    options = parser.parse_args(arguments)
    unknown = sorted(set(options.scripts) - set(corpus.names()))
    if unknown:
        parser.error(f"no such script: {', '.join(unknown)}")
    started = time.monotonic()
    runtime = make_runtime(options, options.mode)
    print(f"{options.mode}: Kipferl {runtime.version} {runtime.profile} {runtime.digest[:12]} {runtime.source}")
    command = [runtime.binary] if options.mode == "raw" else [runtime.binary, "run"]
    scripts = corpus.score(command, options.scripts, options.jobs, options.timeout, not options.no_cache)
    for name, entry in scripts.items():
        print(f"{'ok' if corpus.passes(entry) else 'FAIL':5}{entry['passed']:>2}/{entry['total']:<2} {name}{'  ' + entry['first_error'][:150] if entry['first_error'] else ''}")
    if not options.scripts:
        print("\nFirst errors that stop the most scripts:")
        for error, count in corpus.blockers(scripts):
            print(f"{count:4}  {error[:150]}")
        print()
    print(f"{corpus.summary(scripts)} in {time.monotonic() - started:.1f}s")
    if options.output:
        report = {"mode": options.mode, "runtime": runtime.version, "profile": runtime.profile, "sha256": runtime.digest, "scripts": scripts}
        options.output.write_text(json.dumps(report, indent=2, ensure_ascii=False) + "\n")
    return 0


def command_status(arguments: list[str]) -> int:
    parser = argparse.ArgumentParser(prog="run.py status", description="Write status.json and STATUS.md from a fresh run of every case and probe.")
    parser.add_argument("--core-runtime", required=True, help="pocketpy-kipferl of the core profile")
    parser.add_argument("--check", action="store_true", help="write nothing; fail if the committed files differ from this run")
    parser.add_argument("--output", type=Path, help="write status.json here instead")
    add_runtime_options(parser)
    options = parser.parse_args(arguments)
    started = time.monotonic()
    baseline = runner.make_baseline(not options.no_cache)
    committed = inventory.surface_path(runner.target_os())
    surface, same = status.check_surface(baseline.python, committed, options.jobs)
    if not same:
        if options.check:
            print(f"{committed.relative_to(runner.ROOT)} does not match CPython. Run: python3 conformance/run.py status")
            return 1
        committed.parent.mkdir(exist_ok=True)
        committed.write_text(inventory.dump_lines(surface))
    runtimes = [make_runtime(options, "raw"), core_runtime(options.core_runtime), make_runtime(options, "run"), make_runtime(options, "built")]
    if runtimes[0].profile != "full":
        parser.error(f"{runtimes[0].source} is not a full build")
    built = status.build(surface, runtimes, baseline, options.jobs)
    if options.check:
        problems = status.drift(built, surface)
        print(*problems, sep="\n")
        print(f"{'The status files are out of date' if problems else 'The status files match this run'} ({time.monotonic() - started:.1f}s)")
        return 1 if problems else 0
    if options.output:
        options.output.write_text(status.dump(built))
    else:
        status.write(built, surface)
    print(json.dumps(built["summary"], indent=2))
    print(f"written in {time.monotonic() - started:.1f}s")
    return 0


def command_ratchet(arguments: list[str]) -> int:
    parser = argparse.ArgumentParser(prog="run.py ratchet", description="Refuse to lose anything that an earlier commit had.")
    parser.add_argument("--base", action="append", default=[], help="commit to compare with, may repeat (default: the last release with a status file)")
    parser.add_argument("--status", type=Path, default=status.STATUS, help="the status of the current tree")
    parser.add_argument("--lock-corpus", action="store_true", help="write corpus.lock.json for the corpus as it is now")
    parser.add_argument("--core-runtime", help="pocketpy-kipferl of the core profile, for the old text of edited cases")
    add_runtime_options(parser)
    options = parser.parse_args(arguments)
    if options.lock_corpus:
        ratchet.LOCK.write_text(json.dumps(ratchet.fresh_lock(), indent=2, sort_keys=True) + "\n")
        print(f"wrote {ratchet.LOCK.relative_to(runner.ROOT)}")
        return 0
    release = ratchet.last_release()
    bases = list(dict.fromkeys([*options.base, *([release] if release else [])])) or [""]
    current = json.loads(options.status.read_text())
    baseline = runner.make_baseline(not options.no_cache)
    make = {
        ("raw", "full"): lambda: make_runtime(options, "raw"),
        ("raw", "core"): lambda: core_runtime(options.core_runtime) if options.core_runtime else None,
        ("run", "full"): lambda: make_runtime(options, "run"),
        ("built", "full"): lambda: make_runtime(options, "built"),
    }
    runtimes = ratchet.Runtimes(make)
    problems = []
    for base in bases:
        found = ratchet.check(base, current, runtimes, baseline, options.jobs)
        problems += [problem for problem in found if problem not in problems]
        has_status = base and ratchet.show(base, "conformance/status.json") is not None
        print(f"compared with {base or 'nothing, because no release has a status file yet'}{'' if has_status or not base else ' (it has no status file yet)'}")
    print(*(f"LOST  {problem}" for problem in problems), sep="\n")
    print(f"{len(problems)} problems" if problems else "nothing was lost")
    return 1 if problems else 0


def command_claims(arguments: list[str]) -> int:
    parser = argparse.ArgumentParser(prog="run.py claims", description="Reject hand-written compatibility claims and generated blocks that are out of date.")
    parser.add_argument("--write", action="store_true", help="update the generated blocks first")
    parser.add_argument("--file", type=Path, action="append", default=[], help="check only this file, such as generated release notes; may repeat")
    options = parser.parse_args(arguments)
    current = status.load()
    if options.file:
        # A generated text may repeat a sentence that somebody has checked for another file.
        known = {text: reason for sentences in claims.reviewed().values() for text, reason in sentences.items()}
        problems = []
        for path in options.file:
            name, text = path.as_posix(), path.read_text()
            problems += claims.check_text(name, text, current, [entry for entry in claims.allowed() if entry["file"] == name]) + claims.check_sentences(name, text, current, known, whole=False)
        print(*problems, sep="\n")
        print(f"{len(problems)} claims to fix" if problems else f"no hand-written claim in {', '.join(map(str, options.file))}")
        return 1 if problems else 0
    if options.write:
        print(*(f"updated {name}" for name in claims.write(current)), sep="\n")
    problems = claims.check(current)
    print(*problems, sep="\n")
    print(f"{len(problems)} claims to fix" if problems else "every claim comes from the generated data")
    return 1 if problems else 0


def command_fuzz(arguments: list[str]) -> int:
    parser = argparse.ArgumentParser(prog="run.py fuzz", description="Compare random small expressions and shrink the ones that differ.")
    parser.add_argument("domains", nargs="*", help=f"any of {', '.join(fuzz.DOMAINS)}")
    parser.add_argument("--seed", type=int, default=0, help="the same seed gives the same expressions (default: 0)")
    parser.add_argument("--count", type=int, default=500, help="expressions per domain (default: 500)")
    parser.add_argument("--write-cases", type=Path, metavar="DIRECTORY", help="write the smallest example of each symbol as a case")
    parser.add_argument("--new", action="store_true", help="fail only for symbols without a known difference in status.json")
    add_runtime_options(parser)
    options = parser.parse_args(arguments)
    unknown = set(options.domains) - set(fuzz.DOMAINS)
    if unknown:
        parser.error(f"unknown domain: {', '.join(sorted(unknown))}")
    started = time.monotonic()
    runtime = make_runtime(options, "raw")
    results = fuzz.fuzz(python_program(find_python()), Program([runtime.binary, "case.py"]), options.seed, options.count, tuple(options.domains) or fuzz.DOMAINS, options.jobs)
    known = {name for name, entry in status.load()["symbols"].items() if entry["status"] in ("different", "missing")} if options.new else set()
    failing = {symbol: entry for symbol, entry in results.items() if entry["different"] and symbol not in known}
    for symbol, entry in failing.items():
        example = entry["example"]
        print(f"{symbol}: {entry['different']} of {entry['tried']} differ\n  {example['source'][:200]}\n    -{example['cpython']}\n    +{example['kipferl']}")
        if options.write_cases:
            print(f"  wrote {fuzz.write_case(entry, symbol, options.write_cases)}")
    print(f"seed {options.seed}: {sum(entry['tried'] for entry in results.values())} expressions, {len(failing)} symbols differ, {time.monotonic() - started:.1f}s")
    return 1 if failing else 0


def command_matrix(arguments: list[str]) -> int:
    parser = argparse.ArgumentParser(prog="run.py matrix", description="Compare operators, built-in functions, methods and special methods for every combination of values.")
    parser.add_argument("forms", nargs="*", help="part of a construct, such as 'x + y', 'enumerate(' or '.split('")
    parser.add_argument("--value", help="only combinations with a value that contains this text, such as 'range' or '.keys()'")
    parser.add_argument("--cause", choices=[matrix_causes.NEW, *(cause.key for cause in matrix_causes.CAUSES)], metavar="NAME", help="only differences with this cause, as named in the output")
    parser.add_argument("--texts", action="store_true", help="show the errors that have the right type and another text, the most frequent wordings first")
    parser.add_argument("--show", type=int, metavar="N", help="examples per cause (default: 1, with a filter 8), or wordings for --texts (default: 40)")
    parser.add_argument("--runtime", help="pocketpy-kipferl to test (default: the newest build in target/)")
    parser.add_argument("--jobs", "-j", type=int, default=4)
    parser.add_argument("--json", type=Path, metavar="FILE", help="write everything in the format of status.json instead. The ratchet uses it")
    options = parser.parse_args(arguments)
    if options.json:
        measured = matrix_status.measure(find_python(), options.runtime or runner.default_binary("pocketpy-kipferl"), None, options.jobs)
        options.json.write_text(json.dumps(measured))
        return 0
    tables = matrix_compare.select(matrix.tables(json.loads((inventory.SURFACE / "cpython-3.12-linux.json").read_text())), options.forms, options.value)
    if not tables:
        print("no construct matches", *options.forms, options.value or "")
        return 2
    started = time.monotonic()
    binary = options.runtime or runner.default_binary("pocketpy-kipferl")
    answers = [matrix.answers(host, tables, options.jobs) for host in (python_program(find_python()), Program([str(Path(binary).resolve()), "case.py"]))]
    if options.texts:
        count, groups = matrix_compare.other_texts(tables, *answers)
        print("\n".join(matrix_compare.report_texts(count, groups, options.show if options.show is not None else 40)))
        return 1 if groups else 0
    found = matrix_compare.compare(tables, *answers)
    filtered = bool(options.forms or options.value or options.cause)
    print("\n".join(matrix_compare.report(found, options.show if options.show is not None else 8 if filtered else 1, options.cause)))
    shown = [item for item in found if options.cause in (None, item.cause)]
    print(f"\n{sum(len(row) for row in answers[0].values())} combinations, {len(shown)} differ. {time.monotonic() - started:.1f} s with {binary}")
    return 1 if shown else 0


def command_examples(arguments: list[str]) -> int:
    parser = argparse.ArgumentParser(prog="run.py examples", description="Run the example of every cause in differences.toml and of every cause of the matrix in both programs. Fail if one no longer differs, or shows something else than the file says.")
    add_runtime_options(parser)
    options = parser.parse_args(arguments)
    runtime = make_runtime(options, "raw")
    print(f"Kipferl {runtime.version} {runtime.profile} {runtime.digest[:12]} {runtime.source}")
    problems = examples.problems(python_program(find_python()), Program([runtime.binary, "case.py"]), differences.load())
    print(*problems, f"{len(problems)} examples to correct" if problems else "every example still differs as the files say", sep="\n")
    return 1 if problems else 0


def command_forms(arguments: list[str]) -> int:
    parser = argparse.ArgumentParser(prog="run.py forms", description="List the forms of a call that no case checks, from the committed status.")
    parser.add_argument("names", nargs="*", help="modules, classes or functions, such as json or pathlib.Path (default: the number for each module)")
    parser.add_argument("--status", type=Path, default=status.STATUS, help="another status.json")
    parser.add_argument("--refused", action="store_true", help="ask a build instead, and list the forms that it refuses. Fail if one has no reason")
    add_runtime_options(parser)
    options = parser.parse_args(arguments)
    if options.refused:
        return _refused_forms(options)
    symbols, surface = json.loads(options.status.read_text())["symbols"], json.loads(inventory.surface_path(runner.target_os()).read_text())
    if not options.names:
        for module, found in sorted(forms.by_module(symbols, surface).items()):
            counts = {word: sum(len(getattr(row, word)) for row in found) for word in forms.WORDS}
            if any(counts.values()):
                print(f"{module:26}" + "".join(f"{count:6} {word}" for word, count in counts.items()))
        print(", ".join(f"{count} {word}" for word, count in forms.total(symbols, surface).items()))
        return 0
    chosen = [row for row in forms.rows(symbols, surface) if any(row.name == name or row.name.startswith(name + ".") for name in options.names)]
    for row in chosen:
        parts = [f"{word}: {forms.said(found)}" for word, found in (("no case", row.untested), ("the same without", row.unchecked), ("refused", row.refused), ("tested", row.tested)) if found]
        if parts:
            print(f"{row.name}  " + ". ".join(parts))
    if not chosen:
        print("Kipferl has no such name outside the built-in ones, which the matrix calls in every form")
    return 0 if chosen else 2


def _refused_forms(options) -> int:
    runtime = make_runtime(options, "raw")
    print(f"Kipferl {runtime.version} {runtime.profile} {runtime.digest[:12]} {runtime.source}")
    surface = json.loads(inventory.surface_path(runner.target_os()).read_text())
    judged, _ = inventory.judge_surface(surface, inventory.Host(Program([runtime.binary, "case.py"])), options.jobs)
    asked = [name.removeprefix("builtins.") for name in options.names]
    chosen = lambda name: not asked or any(name.removeprefix("builtins.") == item or name.removeprefix("builtins.").startswith(item + ".") for item in asked)
    found = {name: forms.refused(entry.rejected) for name, entry in judged.items() if entry.state in ("same", "different") and chosen(name)}
    if not found:
        print(f"This build has nothing named {', '.join(asked)}")
        return 2
    problems = forms.unexplained(found)
    print(*problems, f"{len(found)} names compared, {sum(map(len, found.values()))} forms refused, {len(problems)} names without a full reason", sep="\n")
    if problems:
        print("Fix them, or give a reason in REFUSED in conformance/harness/surface_config.py")
    return 1 if problems else 0


def command_identity(arguments: list[str]) -> int:
    parser = argparse.ArgumentParser(prog="run.py identity", description="Compare the names, the bases and the identity of public classes and functions. Fail for an exception class without a reason.")
    parser.add_argument("names", nargs="*", help="modules, classes or functions, such as binascii or io.UnsupportedOperation, with all details (default: only exceptions)")
    add_runtime_options(parser)
    options = parser.parse_args(arguments)
    runtime = make_runtime(options, "raw")
    print(f"Kipferl {runtime.version} {runtime.profile} {runtime.digest[:12]} {runtime.source}")
    surface = json.loads(inventory.surface_path(runner.target_os()).read_text())
    chosen = lambda name: not options.names or any(name.removeprefix("builtins.") == item or name.startswith(item + ".") for item in options.names)
    if not any(map(chosen, identity.names(surface))):
        parser.error(f"CPython has no public class or function named {' or '.join(options.names)}")
    found = [item for item in identity.measure(python_program(find_python()), Program([runtime.binary, "case.py"]), surface) if chosen(item.name)]
    for item in found if options.names else []:
        print(f"{item.name}: {identity.said(item)}")
    problems = identity.unexplained(found, EXCEPTIONS, chosen)
    print(f"{len({item.name for item in found})} names differ. {len(problems)} problems with exception classes{':' if problems else ''}", *problems, sep="\n")
    if problems:
        print("Fix them, or give a reason in EXCEPTIONS in conformance/harness/surface_config.py")
    return 1 if problems else 0


def command_hooks(arguments: list[str]) -> int:
    parser = argparse.ArgumentParser(prog="run.py hooks", description="Does a build call every special method that a class can define? Fail for one that differs without a reason, and for one that no program tries.")
    parser.add_argument("names", nargs="*", help="show every way to reach these hooks, such as __setattr__")
    add_runtime_options(parser)
    options = parser.parse_args(arguments)
    runtime = make_runtime(options, "raw")
    print(f"Kipferl {runtime.version} {runtime.profile} {runtime.digest[:12]} {runtime.source}")
    python = find_python()
    found = hooks.measure(python_program(python), Program([runtime.binary, "case.py"]))
    if unknown := set(options.names) - {item.check.hook for item in found}:
        parser.error(f"no program tries {', '.join(sorted(unknown))}")
    for item in found:
        if item.check.hook in options.names:
            print(f"{item.check.hook}: {item.check.way}: {item.state}. CPython: {item.python}" + (f". Kipferl: {item.kipferl}" if item.state != hooks.CALLED else ""))
    entries = hooks.section(found)
    problems = hooks.problems(entries, hooks.documented(python))
    print(*problems, ", ".join(f"{count} {state}" for state, count in hooks.total(entries).items()) + f", {len(problems)} problems", sep="\n")
    if problems:
        print("Fix them, or change KNOWN in conformance/harness/hook_checks.py")
    return 1 if problems else 0


def command_undefined(arguments: list[str]) -> int:
    parser = argparse.ArgumentParser(prog="run.py undefined", description="Does the Python source inside Kipferl use a name that exists nowhere? Fail for a global name, an import or an attribute of a module that the build does not know. The build has to come from this source.")
    add_runtime_options(parser)
    options = parser.parse_args(arguments)
    runtime = make_runtime(options, "raw")
    print(f"Kipferl {runtime.version} {runtime.profile} {runtime.digest[:12]} {runtime.source}")
    if runtime.profile != "full":
        parser.error("this needs the full profile, because the other one lacks many modules")
    found = undefined.sources()
    problems = undefined.problems(Program([runtime.binary, "case.py"]), found)
    print(*problems, f"{len(found)} sources, {len(problems)} problems", sep="\n")
    return 1 if problems else 0


def command_calls(arguments: list[str]) -> int:
    parser = argparse.ArgumentParser(prog="run.py calls", description="Call library functions with random small values. Fail for a crash, for an answer that changes, and for another result without a reason.")
    parser.add_argument("names", nargs="*", help="modules, classes or functions, such as cmath or builtins.str (default: all that are safe)")
    parser.add_argument("--seed", type=int, default=0, help="the same seed makes the same calls")
    parser.add_argument("--count", type=int, default=20000)
    parser.add_argument("--verbose", "-v", action="store_true", help="also list the calls that only Kipferl refuses")
    add_runtime_options(parser)
    options = parser.parse_args(arguments)
    runtime = make_runtime(options, "raw")
    print(f"Kipferl {runtime.version} {runtime.profile} {runtime.digest[:12]} {runtime.source}")
    surface = json.loads(inventory.surface_path(runner.target_os()).read_text())
    chosen = {name: entry for name, entry in surface.items() if not options.names or any(name.removeprefix("builtins.") == item or name == item or name.startswith(item + ".") for item in options.names)}
    owners = {name: surface[name] for name in surface if any(item.startswith(name + ".") for item in chosen)} if options.names else {}
    wanted = [item for item in calls.generate({**owners, **chosen}, options.seed, options.count) if item.name in chosen]
    if not wanted:
        parser.error("nothing there is safe to call with random values")
    found, counts, refused = calls.compare(python_program(find_python()), Program([runtime.binary, "case.py"]), surface, wanted, options.jobs)
    shown: dict[tuple[str, str], int] = {}
    for item in sorted(found, key=lambda item: (("crash", "unstable", "result").index(item.kind), item.call.name, len(item.call.source))):
        shown[item.kind, item.call.name] = shown.get((item.kind, item.call.name), 0) + 1
        if shown[item.kind, item.call.name] == 1:
            print(f"{item.kind}: {item.call.source}" + (f" with it = {item.call.make}" if item.call.make != "None" else "") + f". CPython: {item.python[:120]}. Kipferl: {item.kipferl[:120]}")
    for (name, answer), count in refused.most_common() if options.verbose else []:
        print(f"error only in Kipferl, {count} times: {name}: {answer[1:150]}")
    print(f"{len(wanted)} calls with seed {options.seed}: " + ", ".join(f"{count} {what}" for what, count in counts.most_common()) + f". {len(found)} problems in {len(shown)} names")
    return 1 if found else 0


def command_differences(arguments: list[str]) -> int:
    parser = argparse.ArgumentParser(prog="run.py differences", description="Check that every name that is different or unknown in status.json has a cause in differences.toml. Needs no build.")
    parser.add_argument("names", nargs="*", help="with --cause: only these names (default: every name without a cause)")
    parser.add_argument("--cause", help="write the names without a cause under this one. Add its [name] and `about` to differences.toml first")
    parser.add_argument("--prune", action="store_true", help="remove the lines that are no longer true")
    parser.add_argument("--status", type=Path, default=status.STATUS, help="another status.json, such as one from status --output")
    options = parser.parse_args(arguments)
    if options.names and not options.cause:
        parser.error("names need --cause")
    measured = json.loads(options.status.read_text())
    found, causes = differences.from_status(measured), differences.load()
    if unknown := [name for name in options.names if name not in found and f"builtins.{name}" not in found]:
        parser.error(f"neither different nor unknown: {', '.join(unknown)}")
    if options.prune:
        causes = differences.prune(found, causes)
    if options.cause:
        causes = differences.assign(found, causes, options.cause, options.names)
    if options.prune or options.cause:
        differences.FILE.write_text(differences.dump(causes))
        if options.status == status.STATUS:
            measured["causes"] = differences.section(measured, causes)
            measured["summary"]["differences"] = effects.total(effects.rows(measured, causes))
            status.STATUS.write_text(status.dump(measured))
            status.PAGE.write_text(status.render(measured, json.loads(inventory.surface_path(runner.target_os()).read_text())))
    problems = differences.problems(found, causes)
    print(*problems, f"{len(found)} names are different or unknown, {len(causes)} causes, {len(problems)} problems", sep="\n")
    if problems:
        print("Fix them, or write down the cause: python3 conformance/run.py differences --cause NAME-OF-THE-CAUSE [name ...]. Remove old lines with --prune")
    return 1 if problems else 0


def command_tests(arguments: list[str]) -> int:
    parser = argparse.ArgumentParser(prog="run.py tests", description="Test the harness itself, each file of tests/ in its own process. Needs no build.")
    parser.add_argument("--jobs", "-j", type=int, default=4)
    options = parser.parse_args(arguments)
    here = Path(__file__).resolve().parent
    names = sorted((path.stem for path in (here / "tests").glob("test_*.py")), key=lambda name: name not in SLOW_TESTS)  # the slow ones first

    def run(name: str) -> tuple[str, int, str]:
        done = subprocess.run([sys.executable, "-W", "ignore", "-m", "unittest", f"tests.{name}"], cwd=here, capture_output=True, text=True, check=False)
        return name, done.returncode, done.stderr

    failed, count = [], 0
    with ThreadPoolExecutor(options.jobs) as pool:
        for name, code, output in pool.map(run, names):
            ran = re.search(r"^Ran (\d+) tests?", output, re.M)
            count += int(ran[1]) if ran else 0
            if code or not ran or ran[1] == "0":
                failed.append(name)
                print(f"== {name}\n{output}")
    print(f"{count} tests in {len(names)} files, {len(failed)} files failed{': ' + ', '.join(failed) if failed else ''}")
    return int(bool(failed) or not names)


def command_gate(arguments: list[str]) -> int:
    parser = argparse.ArgumentParser(prog="run.py gate", description="Run every check that a pull request must pass, and go on after a failure.")
    parser.add_argument("--core-runtime", required=True, help="the core runtime of the same commit")
    parser.add_argument("--base", action="append", default=[], help="commit to compare with, may repeat")
    add_runtime_options(parser)
    options = parser.parse_args(arguments)
    if not options.runtime or not options.kipferl:
        parser.error("name the exact files with --runtime and --kipferl, so that the gate cannot test an old build")
    shared = ["--jobs", str(options.jobs), *(["--no-cache"] if options.no_cache else [])]
    programs = ["--runtime", options.runtime, "--core-runtime", options.core_runtime, "--kipferl", options.kipferl]
    steps = {
        "The harness catches every known way to cheat": ["tests", "--jobs", str(options.jobs)],
        "Every case in every mode, and the committed status says the same": ["status", "--check", *programs, *shared],
        "Nothing was lost": ["ratchet", *(part for base in options.base for part in ("--base", base)), *programs, *shared],
        "Every refused form of a call has a reason": ["forms", "--refused", "--runtime", options.runtime, "--jobs", str(options.jobs)],
        "Every exception class is the right one, or has a reason": ["identity", "--runtime", options.runtime],
        "Every special method is called, or has a reason": ["hooks", "--runtime", options.runtime],
        "The Python source of the modules uses no name that is missing": ["undefined", "--runtime", options.runtime],
        "Every name that is different or unknown has a cause": ["differences"],
        "Every example of a difference still differs": ["examples", "--runtime", options.runtime],
        "Claims come from the data": ["claims"],
    }
    rows = []
    for title, step in steps.items():
        print(f"\n== {title}: run.py {' '.join(step)}", flush=True)
        started = time.monotonic()
        code = subprocess.run([sys.executable, __file__, *step], check=False).returncode
        rows.append((title, "ok" if code == 0 else "FAILED", f"{time.monotonic() - started:.1f}s"))
    lines = ["| Check | Result | Time |", "| --- | --- | --- |", *(f"| {' | '.join(row)} |" for row in rows)]
    print("", *lines, sep="\n")
    summary = os.environ.get("GITHUB_STEP_SUMMARY")
    if summary:
        with open(summary, "a") as file:
            file.write("\n".join(["## Conformance", "", *lines, "", *_score_lines()]) + "\n")
    return int(any(row[1] != "ok" for row in rows))


def _score_lines() -> list[str]:
    """The numbers of the committed status. The corpus is a score of its own and never part of the behaviours."""
    if not status.STATUS.exists():
        return ["There is no committed status."]
    numbers = status.load()["summary"]
    return [
        f"- Behaviours: {numbers['behaviours']['passing']} match CPython, {numbers['behaviours']['failing']} are known to differ",
        f"- Script corpus, a separate score: {numbers['corpus']['passing']} of {numbers['corpus']['scripts']} scripts",
    ]


def command_control(arguments: list[str]) -> int:
    parser = argparse.ArgumentParser(prog="run.py control", description="Test the harness itself: CPython plays the runtime, so any difference is a false alarm.")
    parser.add_argument("--jobs", "-j", type=int, default=4)
    options = parser.parse_args(arguments)
    python = find_python()
    baseline = runner.make_baseline()
    runtime = runner.Runtime(python, None, "raw", "full")
    program = Program([runtime.binary, "case.py"])
    alarms = [f"{result.name}: {result.outcome}\n{result.detail}" for result in runner.run_all(runner.select([])[0], runtime, baseline, options.jobs) if result.outcome not in ("pass", "unexpected-pass", "invalid")]
    scripts = corpus.score([runtime.binary], jobs=options.jobs)
    alarms += [f"corpus/{name}: {entry['first_error']}" for name, entry in scripts.items() if not corpus.passes(entry)]
    judged, _ = inventory.judge_surface(inventory.cpython_surface(python, options.jobs), inventory.Host(program), options.jobs)
    alarms += [f"{name}: {found.state} {'; '.join(found.reasons)}" for name, found in judged.items() if found.state in ("different", "missing")]
    alarms += [f"{name}: {entry['example']}" for name, entry in fuzz.fuzz(python_program(python), program, 0, 500, jobs=options.jobs).items() if entry["different"]]
    alarms += [f"matrix: {cause['example']['code']}: {cause['about']}" for cause in matrix_status.measure(python, runtime.binary, None, options.jobs)["causes"].values()]
    print(*alarms, sep="\n")
    print(f"{len(alarms)} false alarms with CPython as the runtime; the inventory could not decide {sum(found.state == 'unknown' for found in judged.values())} of {len(judged)} names")
    return int(bool(alarms))


COMMANDS = {"control": command_control, "gate": command_gate, "lint": command_lint, "corpus": command_corpus, "status": command_status, "ratchet": command_ratchet, "claims": command_claims, "fuzz": command_fuzz, "matrix": command_matrix, "forms": command_forms, "identity": command_identity, "differences": command_differences, "hooks": command_hooks, "calls": command_calls, "undefined": command_undefined, "examples": command_examples, "tests": command_tests}


def use_pinned_python() -> None:
    """The lint reads Python 3.12 syntax, so the harness itself runs on the pinned version."""
    python = find_python()
    if platform.python_version() != pinned_version():
        os.execv(python, [python, *sys.argv])


def main(arguments: list[str]) -> int:
    use_pinned_python()
    prepare_process()
    if arguments and arguments[0] in COMMANDS:
        return COMMANDS[arguments[0]](arguments[1:])
    return command_run(arguments)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
