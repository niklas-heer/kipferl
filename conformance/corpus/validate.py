#!/usr/bin/env python3
"""Run every corpus case and check that its result is repeatable.

By default each case runs twice under the pinned CPython, each time in a fresh
temporary directory, and the script fails if the two results differ.

    python3 conformance/corpus/validate.py
    python3 conformance/corpus/validate.py log_summary tree_view

With --against, CPython runs once as the oracle and the given command runs the
same cases. The comparison is written as JSON:

    python3 conformance/corpus/validate.py \
        --against "/usr/bin/kipferl run" --output report.json

See README.md for the case.toml format.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import shlex
import shutil
import signal
import sqlite3
import subprocess
import sys
import tarfile
import tempfile
import tomllib
import zipfile
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass, field
from functools import lru_cache
from pathlib import Path

CORPUS = Path(__file__).resolve().parent
REPO = CORPUS.parent.parent
FIXED_MTIME = 1_704_067_200  # 2024-01-01T00:00:00Z
RUN_KEYS = {"name", "argv", "stdin", "stdin_file", "env", "files", "setup", "compare", "outputs", "sqlite", "archives"}
# A run compares stdout, stderr and the exit code, unless case.toml names less. `stderr_last_line` is for a script that ends with an uncaught
# exception: the lines above it name paths and frames that differ on every machine. Without stderr is for a script whose warnings name its
# path. The conformance cases for runtime.traceback and runtime.stderr compare both.
STREAMS = {"stdout", "stderr", "stderr_last_line", "exit_code"}
CONTENT = ("files", "sqlite", "archives")


@dataclass
class Run:
    script: str
    name: str
    argv: list[str]
    stdin: bytes = b""
    env: dict[str, str] = field(default_factory=dict)
    files: dict[str, str] = field(default_factory=dict)
    setup: list[list[str]] = field(default_factory=list)
    compare: list[str] = field(default_factory=lambda: ["stdout", "stderr", "exit_code"])
    outputs: list[str] = field(default_factory=list)
    sqlite: list[str] = field(default_factory=list)
    archives: list[str] = field(default_factory=list)


def pinned_version() -> str:
    with (REPO / "mise.toml").open("rb") as f:
        return tomllib.load(f)["tools"]["python"]


@lru_cache(maxsize=None)
def find_python(version: str) -> Path:
    candidates = [Path(sys.executable)]
    data = os.environ.get("MISE_DATA_DIR") or Path.home() / ".local/share/mise"
    candidates.append(Path(data) / "installs/python" / version / "bin/python3")
    for candidate in candidates:
        if not candidate.exists():
            continue
        probe = subprocess.run(
            [candidate, "-c", "import platform; print(platform.python_version())"],
            capture_output=True, text=True,
        )
        if probe.stdout.strip() == version:
            return candidate
    raise SystemExit(f"CPython {version} not found. Run: mise install python")


def load_runs(script_dir: Path) -> list[Run]:
    with (script_dir / "case.toml").open("rb") as f:
        data = tomllib.load(f)
    runs = []
    for raw in data["run"]:
        if unknown := set(raw) - RUN_KEYS:
            raise SystemExit(f"{script_dir.name}: unknown keys {sorted(unknown)}")
        if unknown := set(raw.get("compare", [])) - STREAMS:
            raise SystemExit(f"{script_dir.name}: unknown streams {sorted(unknown)}")
        raw = dict(raw)
        stdin = raw.pop("stdin", "").encode()
        if name := raw.pop("stdin_file", None):
            stdin = (script_dir / "fixtures" / name).read_bytes()
        runs.append(Run(script=script_dir.name, stdin=stdin, **raw))
    names = [run.name for run in runs]
    if len(set(names)) != len(names):
        raise SystemExit(f"{script_dir.name}: run names must be unique")
    return runs


def dump_sqlite(path: Path) -> object:
    """Compare database content, because the file bytes depend on the SQLite version."""
    if not path.is_file():
        return None
    try:
        with sqlite3.connect(path) as con:
            return list(con.iterdump())
    except sqlite3.Error as err:
        return f"unreadable: {err}"
    finally:
        con.close()


def list_archive(path: Path) -> object:
    """Compare member names and content, because compressed bytes and times may differ.

    Sorted, because a script that walks a directory adds the files in the order of the file system. The mode of a member does not count.
    """
    if not path.is_file():
        return None
    try:
        if zipfile.is_zipfile(path):
            with zipfile.ZipFile(path) as archive:
                return [[name, archive.read(name).hex()] for name in sorted(archive.namelist())]
        with tarfile.open(path) as archive:
            members = sorted(archive.getmembers(), key=lambda member: member.name)
            return [[m.name, archive.extractfile(m).read().hex() if m.isfile() else m.type.decode()] for m in members]
    except (OSError, tarfile.TarError, zipfile.BadZipFile) as err:
        return f"unreadable: {err}"


def snapshot(workdir: Path, patterns: list[str]) -> dict[str, object]:
    found: dict[str, object] = {}
    for pattern in patterns:
        for path in sorted(workdir.glob(pattern)):
            name = path.relative_to(workdir).as_posix()
            if path.is_symlink():
                found[name] = f"link to {os.readlink(path)}"
            elif path.is_file():
                data = path.read_bytes()
                found[name] = {"sha256": hashlib.sha256(data).hexdigest(), "text": data[:2000].decode("utf-8", "replace")}
    return found


def execute(command: list[str], run: Run, label: str, hash_seed: str, timeout: float) -> dict[str, object]:
    source = CORPUS / run.script
    with tempfile.TemporaryDirectory(prefix=f"corpus-{label}-") as tmp:
        base = Path(tmp)
        work, home = base / "work", base / "home"
        home.mkdir()
        if (source / "fixtures").is_dir():
            shutil.copytree(source / "fixtures", work, symlinks=True)
        else:
            work.mkdir()
        shutil.copyfile(source / "script.py", work / "script.py")
        for name, text in run.files.items():
            target = work / name
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_text(text, encoding="utf-8", newline="")
        env = {
            "PATH": "/usr/local/bin:/usr/bin:/bin",
            "HOME": str(home),
            "TMPDIR": str(base),
            "LANG": "C.UTF-8",
            "LC_ALL": "C.UTF-8",
            "TZ": "UTC",
            "COLUMNS": "80",
            "PYTHONHASHSEED": hash_seed,
            "PYTHONDONTWRITEBYTECODE": "1",
            "GIT_CONFIG_GLOBAL": "/dev/null",
            "GIT_CONFIG_NOSYSTEM": "1",
            "GIT_AUTHOR_NAME": "Ada Example",
            "GIT_AUTHOR_EMAIL": "ada@example.com",
            "GIT_COMMITTER_NAME": "Ada Example",
            "GIT_COMMITTER_EMAIL": "ada@example.com",
            **run.env,
        }
        for step in run.setup:
            if step[0] == "python":
                step = [str(find_python(pinned_version())), *step[1:]]
            done = subprocess.run(step, cwd=work, env=env, capture_output=True, text=True, timeout=timeout)
            if done.returncode:
                raise SystemExit(f"{run.script}/{run.name}: setup failed: {shlex.join(step)}\n{done.stderr}")
        for path in work.rglob("*"):
            if ".git" not in path.parts and not path.is_symlink():
                os.utime(path, (FIXED_MTIME, FIXED_MTIME))
        process = subprocess.Popen(
            [*command, "script.py", *run.argv], cwd=work, env=env, start_new_session=True,
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
        )
        try:
            stdout, stderr = process.communicate(run.stdin, timeout=timeout)
            code: object = process.returncode
        except subprocess.TimeoutExpired:
            os.killpg(process.pid, signal.SIGKILL)
            stdout, stderr = process.communicate()
            code = "timeout"
        result: dict[str, object] = {
            "exit_code": code,
            "stdout": stdout.decode("utf-8", "backslashreplace"),
            "stderr": stderr.decode("utf-8", "backslashreplace"),
            "stderr_last_line": (stderr.decode("utf-8", "backslashreplace").rstrip().splitlines() or [""])[-1],
            "files": snapshot(work, run.outputs),
            "sqlite": {name: dump_sqlite(work / name) for name in run.sqlite},
            "archives": {name: list_archive(work / name) for name in run.archives},
        }
        # Absolute paths would make the result depend on the machine.
        compared = json.dumps([result[key] for key in (*run.compare, *CONTENT)])
        result["leaks_path"] = any(text in compared for text in (tmp, str(Path.home()), os.uname().nodename))
        return result


def differences(run: Run, left: dict, right: dict) -> list[str]:
    return [key for key in (*run.compare, *CONTENT) if left[key] != right[key]]


def first_error(run: Run, expected: dict, actual: dict) -> str:
    """One line that says why this run failed."""
    if actual["exit_code"] == "timeout":
        return "timeout"
    if actual["exit_code"] != expected["exit_code"] or {"stderr", "stderr_last_line"} & set(differences(run, expected, actual)):
        expected_lines = set(str(expected["stderr"]).splitlines())
        lines = [line.strip() for line in str(actual["stderr"]).splitlines() if line.strip() and line not in expected_lines]
        named = [line for line in lines if re.match(r"[\w.]*(Error|Exception|Interrupt|Warning)\b", line)]
        if named or lines:
            return (named or lines)[-1][:300]
    for key in differences(run, expected, actual):
        if key == "exit_code":
            return f"exit code {actual[key]} instead of {expected[key]}"
        if key in CONTENT:
            names = [name for name in {**expected[key], **actual[key]} if expected[key].get(name) != actual[key].get(name)]
            return f"output differs in {key}: {', '.join(names)}"[:300]
        old, new = str(expected[key]).splitlines(), str(actual[key]).splitlines()
        for number, line in enumerate(old, 1):
            other = new[number - 1] if number <= len(new) else "<end of output>"
            if line != other:
                return f"{key} line {number}: expected {line!r}, got {other!r}"[:300]
        return f"{key} has extra output or different line ends"
    return ""


def validate(python: Path, runs: list[Run], jobs: int, timeout: float) -> int:
    def check(run: Run) -> list[str]:
        one = execute([str(python)], run, "a", "1", timeout)
        two = execute([str(python)], run, "second", "2", timeout)
        problems = [f"{key} differs between the two runs" for key in differences(run, one, two)]
        if "timeout" in (one["exit_code"], two["exit_code"]):
            problems.append("timeout")
        if one["leaks_path"] or two["leaks_path"]:
            problems.append("output contains an absolute path or the host name")
        return problems

    failed = 0
    with ThreadPoolExecutor(jobs) as pool:
        for run, problems in zip(runs, pool.map(check, runs)):
            for problem in problems:
                print(f"FAIL {run.script}/{run.name}: {problem}")
            failed += bool(problems)
    print(f"{len(runs) - failed} of {len(runs)} runs repeatable, {len({r.script for r in runs})} scripts")
    return 1 if failed else 0


def compare(python: Path, command: list[str], runs: list[Run], jobs: int, timeout: float, output: Path | None) -> int:
    def check(run: Run) -> dict[str, object]:
        expected = execute([str(python)], run, "a", "1", timeout)
        actual = execute(command, run, "second", "1", timeout)
        different = differences(run, expected, actual)
        entry: dict[str, object] = {"name": run.name, "pass": not different}
        if different:
            entry |= {"differs": different, "error": first_error(run, expected, actual)}
        return entry

    scripts: dict[str, dict] = {}
    with ThreadPoolExecutor(jobs) as pool:
        for run, entry in zip(runs, pool.map(check, runs)):
            scripts.setdefault(run.script, {"pass": True, "first_error": None, "runs": []})["runs"].append(entry)
    for name, script in scripts.items():
        failures = [entry for entry in script["runs"] if not entry["pass"]]
        if failures:
            script.update({"pass": False, "first_error": failures[0]["error"]})
        print(f"{'pass' if not failures else 'FAIL'} {name}{': ' + script['first_error'] if failures else ''}")
    all_runs = [entry for script in scripts.values() for entry in script["runs"]]
    report = {
        "command": shlex.join(command),
        "oracle": f"CPython {pinned_version()}",
        "scripts_passed": sum(script["pass"] for script in scripts.values()),
        "scripts_total": len(scripts),
        "runs_passed": sum(entry["pass"] for entry in all_runs),
        "runs_total": len(all_runs),
        "scripts": scripts,
    }
    print(f"{report['scripts_passed']} of {report['scripts_total']} scripts, {report['runs_passed']} of {report['runs_total']} runs")
    if output:
        output.write_text(json.dumps(report, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("scripts", nargs="*", help="only these corpus scripts")
    parser.add_argument("--against", metavar="COMMAND", help="compare this command with CPython")
    parser.add_argument("--output", type=Path, help="write the --against report as JSON")
    parser.add_argument("--jobs", type=int, default=4)
    parser.add_argument("--timeout", type=float, default=20)
    parser.add_argument("--show", action="store_true", help="print CPython's result for each run and stop")
    args = parser.parse_args()

    names = args.scripts or sorted(path.parent.name for path in CORPUS.glob("*/case.toml"))
    runs = [run for name in names for run in load_runs(CORPUS / name)]
    python = find_python(pinned_version())
    if args.show:
        for run in runs:
            result = execute([str(python)], run, "a", "1", args.timeout)
            print(f"===== {run.script}/{run.name} exit={result['exit_code']}")
            print(result["stdout"], end="")
            if result["stderr"]:
                print("----- stderr\n" + str(result["stderr"]), end="")
            for name, content in {**result["files"], **result["sqlite"], **result["archives"]}.items():
                print(f"----- {name}\n{content['text'] if isinstance(content, dict) else content}")
        return 0
    if args.against:
        return compare(python, shlex.split(args.against), runs, args.jobs, args.timeout, args.output)
    return validate(python, runs, args.jobs, args.timeout)


if __name__ == "__main__":
    sys.exit(main())
