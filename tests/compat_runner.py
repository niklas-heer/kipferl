#!/usr/bin/env python3
"""
Regression check for the older module tests in tests/cpython.

It runs each file under CPython and under Kipferl and fails when a test fails,
a process crashes, or Kipferl runs fewer tests than CPython.

A pass here says nothing about compatibility. Most of these tests were adapted
to Kipferl: they accept several results, skip what is missing, and never show
which behaviour of CPython they cover. So this script prints counts of failures
and no share of passing tests. What Kipferl supports is measured by the
conformance suite: see conformance/README.md and conformance/STATUS.md.

Usage:
    python tests/compat_runner.py [--module MODULE] [--verbose] [--report]
"""

import os
import platform
import re
import shutil
import subprocess
import sys
import time
from dataclasses import dataclass, field
from pathlib import Path
from typing import Optional

# ANSI colors
RESET = "\033[0m"
BOLD = "\033[1m"
DIM = "\033[2m"
RED = "\033[31m"
GREEN = "\033[32m"
YELLOW = "\033[33m"
CYAN = "\033[36m"

@dataclass
class ModuleResult:
    """Result of testing a module."""

    name: str
    category: str  # 'stdlib' or 'kipferl'
    cpython_passed: int = 0
    cpython_failed: int = 0
    cpython_skipped: int = 0
    kipferl_passed: int = 0
    kipferl_failed: int = 0
    kipferl_skipped: int = 0
    failures: list = field(default_factory=list)
    error: Optional[str] = None

    @property
    def cpython_total(self) -> int:
        return self.cpython_passed + self.cpython_failed

    @property
    def kipferl_total(self) -> int:
        return self.kipferl_passed + self.kipferl_failed

    @property
    def not_run(self) -> int:
        """Tests that CPython ran and Kipferl neither ran nor reported as skipped."""
        ran = self.kipferl_total + self.kipferl_skipped
        return max(0, self.cpython_total + self.cpython_skipped - ran)

    @property
    def problems(self) -> int:
        return (
            self.kipferl_failed + self.cpython_failed + self.not_run + bool(self.error)
        )


# Modules that have a file in tests/cpython. A name in this list says only that
# such a file exists, not that the module is complete.
STDLIB_MODULES = [
    # CPython stdlib modules (core coverage)
    "argparse",
    "array",
    "binascii",
    "bisect",
    "collections",
    "configparser",
    "contextlib",
    "dataclasses",
    "enum",
    "errno",
    "hashlib",
    "heapq",
    "io",
    "json",
    "math",
    "operator",
    "os",
    "random",
    "re",
    "struct",
    "sys",
    "time",
    "urllib_parse",
    "uuid",
    # Modules with native Kipferl Rust implementations
    "base64",
    "copy",
    "csv",
    "datetime",
    "fnmatch",
    "functools",
    "glob",
    "gzip",
    "hmac",
    "http.client",
    "itertools",
    "logging",
    "pathlib",
    "secrets",
    "shutil",
    "signal",
    "sqlite3",
    "statistics",
    "subprocess",
    "tarfile",
    "tempfile",
    "textwrap",
    "tomllib",
    "toml",
    "typing",
    "unittest",
    "xml.etree.ElementTree",
    "zipfile",
]

# kipferl-specific runtime modules - these are OUR libraries, not CPython stdlib
# No compatibility comparison needed - they're accepted as-is
KIPFERL_MODULES = [
    "ansi",  # ANSI color codes
    "args",  # CLI argument parsing
    "tui",  # TUI components (box, rule, progress, etc.)
    "input",  # Interactive input (select, confirm, prompt)
    "path",  # Path manipulation utilities
    "term",  # Terminal control
]

# Modules we explicitly skip from testing:
# - Network modules: select, socket, ssl (platform-specific)
# - Asyncio: asyncio (complex, separate testing)
# - GC: gc (not available in PocketPy)
SKIP_MODULES = [
    "gc",
    "select",
    "socket",
    "ssl",
    "asyncio",
]


def get_runtime_path() -> str:
    """Find pocketpy-kipferl binary."""
    script_dir = Path(__file__).resolve().parent.parent

    # Canonical optimized Rust build
    release_path = script_dir / "target" / "release" / "pocketpy-kipferl"
    if release_path.exists():
        return str(release_path.resolve())

    # Development Rust build
    debug_path = script_dir / "target" / "debug" / "pocketpy-kipferl"
    if debug_path.exists():
        return str(debug_path.resolve())

    # Fallback to PATH
    return "pocketpy-kipferl"


def print_header():
    """Print the test runner header."""
    print()
    print(f"{CYAN}{BOLD}╭{'─' * 58}╮{RESET}")
    print(
        f"{CYAN}{BOLD}│{RESET}  {BOLD}Kipferl module regression check{RESET}                         {CYAN}{BOLD}│{RESET}"
    )
    print(
        f"{CYAN}{BOLD}│{RESET}  {DIM}Compatibility is measured in conformance/STATUS.md{RESET}      {CYAN}{BOLD}│{RESET}"
    )
    print(f"{CYAN}{BOLD}╰{'─' * 58}╯{RESET}")
    print()


DISCLAIMER = (
    "These tests catch regressions. They do not measure compatibility with CPython: "
    "see conformance/STATUS.md for that."
)


def run_test_file(
    interpreter: str, test_file: str, timeout: int = 60
) -> tuple[str, str, int, float]:
    """Run a test file and capture output."""
    start = time.time()
    env = os.environ.copy()

    try:
        test_path = Path(test_file)
        result = subprocess.run(
            [interpreter, test_path.name],
            capture_output=True,
            text=True,
            timeout=timeout,
            cwd=test_path.parent,
            env=env,
        )
        duration = (time.time() - start) * 1000
        return result.stdout, result.stderr, result.returncode, duration
    except subprocess.TimeoutExpired:
        duration = (time.time() - start) * 1000
        return "", "TIMEOUT", -1, duration
    except Exception as e:
        duration = (time.time() - start) * 1000
        return "", str(e), -1, duration


def parse_test_output(
    stdout: str, stderr: str, returncode: int
) -> tuple[int, int, int, list]:
    """Parse test output to extract pass/fail/skip counts."""
    passed = 0
    failed = 0
    skipped = 0
    failures = []

    def finish():
        # A summary printed before a crash must never hide process failure.
        nonlocal failed
        if returncode != 0 and failed == 0:
            failed = 1
            detail = stderr.strip()[-200:]
            failures.append(
                f"Process exited with status {returncode}"
                + (f": {detail}" if detail else "")
            )
        return passed, failed, skipped, failures

    # Try to find our custom format first: "Results: X passed, Y failed, Z skipped"
    results_match = re.search(
        r"Results:\s*(\d+)\s*passed,\s*(\d+)\s*failed(?:,\s*(\d+)\s*skipped)?", stdout
    )
    if results_match:
        passed = int(results_match.group(1))
        failed = int(results_match.group(2))
        skipped = int(results_match.group(3) or 0)

        # Extract failure details
        for line in stdout.split("\n"):
            if "FAIL:" in line:
                failures.append(line.strip())

        return finish()

    # Try unittest format: "Ran X tests" ... "OK" or "FAILED (failures=Y)"
    ran_match = re.search(r"Ran\s+(\d+)\s+test", stdout + stderr)
    if ran_match:
        total = int(ran_match.group(1))

        if re.search(r"^OK(?: \(.*\))?\s*$", stdout + "\n" + stderr, re.MULTILINE):
            # Check for skips
            skip_match = re.search(r"skipped=(\d+)", stdout + stderr)
            skipped = int(skip_match.group(1)) if skip_match else 0
            passed = total - skipped
        else:
            fail_match = re.search(r"failures?=(\d+)", stdout + stderr)
            error_match = re.search(r"errors?=(\d+)", stdout + stderr)
            skip_match = re.search(r"skipped=(\d+)", stdout + stderr)

            failed = int(fail_match.group(1)) if fail_match else 0
            failed += int(error_match.group(1)) if error_match else 0
            skipped = int(skip_match.group(1)) if skip_match else 0
            passed = total - failed - skipped

            # Extract failure info
            for match in re.finditer(r"(FAIL|ERROR):\s*(\S+)", stdout + stderr):
                failures.append(f"{match.group(1)}: {match.group(2)}")

        return finish()

    # Fallback: count PASS/FAIL lines
    for line in stdout.split("\n"):
        stripped = line.strip()
        if stripped.startswith("PASS:"):
            passed += 1
        elif stripped.startswith("FAIL:"):
            failed += 1
            failures.append(line.strip())
        elif stripped.startswith("SKIP:"):
            skipped += 1

    # If still nothing, use return code
    if passed == 0 and failed == 0 and skipped == 0:
        if returncode == 0:
            passed = 1
        else:
            failed = 1
            if stderr:
                failures.append(stderr[:200])

    return finish()


def test_module(
    module: str, category: str, test_dir: Path, mpy_path: str, verbose: bool = False
) -> ModuleResult:
    """Test a single module against both CPython and pocketpy-kipferl."""
    result = ModuleResult(name=module, category=category)

    # Find test file
    test_stem = module.replace(".", "_").lower()
    test_file = test_dir / f"test_{test_stem}.py"
    if not test_file.exists():
        result.error = "Test file not found"
        return result

    print(f"  {module:24} ", end="", flush=True)

    # Run with CPython
    stdout, stderr, code, duration = run_test_file(sys.executable, str(test_file))
    passed, failed, skipped, failures = parse_test_output(stdout, stderr, code)
    result.cpython_passed = passed
    result.cpython_failed = failed
    result.cpython_skipped = skipped

    # Run with pocketpy-kipferl
    stdout, stderr, code, duration = run_test_file(mpy_path, str(test_file))
    passed, failed, skipped, failures = parse_test_output(stdout, stderr, code)
    result.kipferl_passed = passed
    result.kipferl_failed = failed
    result.kipferl_skipped = skipped
    result.failures = failures

    notes = describe_problems(result)
    skipped = f", {result.kipferl_skipped} skipped" if result.kipferl_skipped else ""
    if notes:
        print(f"{RED}✗ {notes}{RESET}{skipped}")
    else:
        print(f"{GREEN}✓{RESET} {DIM}{result.kipferl_passed} tests ran{skipped}{RESET}")

    if verbose and result.failures:
        for f in result.failures[:3]:
            print(f"           {DIM}└─ {f[:60]}{RESET}")

    return result


def describe_problems(result: ModuleResult) -> str:
    """Say what went wrong, or return an empty string."""
    parts = []
    if result.error:
        parts.append(result.error)
    if result.kipferl_failed:
        parts.append(f"{result.kipferl_failed} failing")
    if result.cpython_failed:
        parts.append(f"{result.cpython_failed} failing under CPython itself")
    if result.not_run:
        parts.append(f"{result.not_run} not run")
    return ", ".join(parts)


def run_all_tests(
    test_dir: Path, runtime_path: str, verbose: bool = False
) -> list[ModuleResult]:
    """Run every module file."""
    return [
        test_module(module, "stdlib", test_dir, runtime_path, verbose)
        for module in STDLIB_MODULES
    ]


def print_summary(results: list[ModuleResult]):
    """Print how many files have a problem. Never a share of passing tests."""
    broken = [r for r in results if r.problems]
    skipped = sum(r.kipferl_skipped for r in results)
    print()
    if broken:
        print(f"  {RED}✗ {len(broken)} of {len(results)} test files have a regression{RESET}")
    else:
        print(f"  {GREEN}✓ No regression in {len(results)} test files{RESET}")
    if skipped:
        print(f"  {DIM}{skipped} tests were skipped under Kipferl{RESET}")
    print(f"  {DIM}{DISCLAIMER}{RESET}")
    print()


def generate_report(results: list[ModuleResult], output_path: Path):
    """Write the regressions of one run as Markdown."""
    lines = [
        "# Module regression check",
        "",
        DISCLAIMER,
        "",
        f"Host baseline: CPython {platform.python_version()} ({sys.platform}, {platform.machine()}).",
        "",
        "| Test file | Tests run | Skipped | Problems |",
        "|-----------|-----------|---------|----------|",
    ]
    for r in sorted(results, key=lambda r: r.name):
        lines.append(
            f"| {r.name} | {r.kipferl_total} | {r.kipferl_skipped} | {describe_problems(r) or 'none'} |"
        )
    for r in results:
        if r.failures:
            lines.extend(["", f"## {r.name}", ""])
            lines.extend(f"- `{f}`" for f in r.failures)
    output_path.write_text("\n".join(lines) + "\n")
    print(f"  {DIM}Report saved to: {output_path}{RESET}")


def main():
    import argparse

    parser = argparse.ArgumentParser(
        description="Regression check for the module tests in tests/cpython"
    )
    parser.add_argument("--module", "-m", help="Test only this module")
    parser.add_argument(
        "--verbose", "-v", action="store_true", help="Show failure details"
    )
    parser.add_argument(
        "--report", "-r", action="store_true", help="Generate markdown report"
    )
    parser.add_argument(
        "--output",
        "-o",
        default="tests/compat_report_pocketpy.md",
        help="Report output path",
    )
    parser.add_argument(
        "--runtime",
        help="Path to runtime binary (defaults to pocketpy-kipferl)",
    )
    parser.add_argument(
        "--ci",
        action="store_true",
        help="Report only: exit 0 even when a test fails",
    )
    args = parser.parse_args()

    script_dir = Path(__file__).parent
    test_dir = script_dir / "cpython"

    print_header()

    # Check pocketpy-kipferl exists
    mpy_path = args.runtime or get_runtime_path()
    mpy_path = str(Path(shutil.which(mpy_path) or mpy_path).expanduser().resolve())
    try:
        # Validate runtime with a tiny temp script (works across all builds).
        import tempfile

        with tempfile.TemporaryDirectory() as tmpdir:
            smoke = Path(tmpdir) / "smoke.py"
            smoke.write_text("print('ok')\n")
            validation = subprocess.run(
                [mpy_path, str(smoke)], capture_output=True, timeout=5, check=True
            )
            if validation.stdout.strip() != b"ok":
                raise ValueError("runtime did not execute the smoke script")
    except Exception as e:
        print(f"{RED}Error: runtime validation failed at {mpy_path}: {e}{RESET}")
        print(f"{DIM}Build it with: cargo build --release -p kipferl-runtime{RESET}")
        sys.exit(1)

    # Run tests
    if args.module:
        # Determine category for single module
        if args.module in STDLIB_MODULES:
            category = "stdlib"
        elif args.module in KIPFERL_MODULES:
            category = "kipferl"
        elif args.module in SKIP_MODULES:
            print(f"{YELLOW}Module '{args.module}' is in skip list (not tested){RESET}")
            sys.exit(0)
        else:
            category = "stdlib"  # Default to stdlib for unknown modules
        results = [test_module(args.module, category, test_dir, mpy_path, args.verbose)]
    else:
        results = run_all_tests(test_dir, mpy_path, args.verbose)

    # Print summary
    print_summary(results)

    # Generate report
    if args.report:
        output_path = Path(args.output)
        generate_report(results, output_path)

    if args.ci:
        sys.exit(0)
    sys.exit(1 if any(r.problems for r in results) else 0)


if __name__ == "__main__":
    main()
