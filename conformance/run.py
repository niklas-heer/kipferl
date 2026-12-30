#!/usr/bin/env python3
"""Compare Kipferl with CPython. See README.md in this directory."""

import argparse
import json
import os
import platform
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.dont_write_bytecode = True

if sys.version_info < (3, 12):
    sys.exit("conformance needs Python 3.12 or newer to start. Run: mise exec -- python conformance/run.py")

from harness import corpus, edit, runner  # noqa: E402
from harness.execute import find_python, pinned_version, prepare_process  # noqa: E402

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


def command_run(arguments: list[str]) -> int:
    parser = argparse.ArgumentParser(prog="run.py", description="Run each case under CPython and Kipferl and compare everything they do.")
    parser.add_argument("filters", nargs="*", help="part of an area, case name or behaviour")
    parser.add_argument("--mode", default="raw", help="raw, run, built, all, or a comma-separated list")
    parser.add_argument("--verbose", "-v", action="store_true", help="also show passing cases and the diff of known failures")
    parser.add_argument("--record-known", metavar="REASON", help="list the selected failing cases as known failures")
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
                edit.promote(result.case, options.tags)
                result.outcome, result.detail = "pass", ""
            elif options.record_known and result.outcome in ("fail", "changed"):
                edit.record_known(result.case, options.record_known, result.signature, options.tags)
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
    problems = runner.lint_all(cases, runner.make_baseline(not options.no_cache), options.jobs)
    problems.update({result.name: [result.detail] for result in broken})
    for name, found in sorted(problems.items()):
        print(f"INVALID  {name}", *(f"  {line}" for line in found), sep="\n")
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


COMMANDS = {"lint": command_lint, "corpus": command_corpus}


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
