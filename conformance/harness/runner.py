"""Run cases under CPython and Kipferl and judge the result."""

import concurrent.futures
import os
import platform
import re
import shutil
import struct
import subprocess
import tempfile
from dataclasses import dataclass, field, replace
from pathlib import Path

from . import lint, trace
from .case import CASES, ROOT, Case, CaseError, Known, discover, load
from .compare import ERROR, RESULT, Difference, compare, effect, normalise, render, signature
from .execute import Cache, Observation, Program, digest, environment, find_python, python_program, run, to_json
from .prove import prove, walk

BUILD_FAILED = "kipferl build failed: "
REPEATS = {"raw": 4, "run": 1, "built": 1}
MARKED_TIME = 3  # the copy with marks prints much more than the case
UNSTABLE = "gives another result from run to run"
GOOD = {"pass", "known", "skipped"}


@dataclass
class Result:
    name: str
    mode: str
    outcome: str  # pass, known, fail, changed, unexpected-pass, invalid
    detail: str = ""
    signature: str = ""
    effect: str = RESULT  # of a failure, see compare.py
    wrong_before: str = ""  # what was wrong already before an error ended the program
    reason: str = ""
    differences: list[Difference] = field(default_factory=list)
    case: Case | None = None
    evidence: dict = field(default_factory=dict)

    @property
    def good(self) -> bool:
        return self.outcome in GOOD


MUSL = "musl"  # the C library of the Linux release files


def is_static(path: str) -> bool:
    """Whether a Linux program brings its own C library. The release files do, and theirs is musl. Such a file names no dynamic loader."""
    with open(path, "rb") as file:
        head = file.read(64)
        if head[:5] != b"\x7fELF\x02":
            return False
        order = "<" if head[5] == 1 else ">"
        start, size, count = *struct.unpack_from(f"{order}Q", head, 32), *struct.unpack_from(f"{order}HH", head, 54)
        file.seek(start)
        table = file.read(size * count)
    return all(struct.unpack_from(f"{order}I", table, index * size)[0] != 3 for index in range(count))  # 3 is PT_INTERP


class Runtime:
    """The program under test. Any engine works that runs `PROGRAM script.py arguments` like CPython does.

    It runs from a private copy, so that a rebuild cannot change it during a run. A program that needs the files next to it stays in place.
    """

    def __init__(self, runtime: str | None, kipferl: str | None, mode: str, profile: str | None = None):
        self.mode = mode
        self.directory = tempfile.TemporaryDirectory(prefix="kfc-bin-")
        source = runtime if mode == "raw" else kipferl
        if not source or not os.access(source, os.X_OK):
            raise SystemExit(f"no executable for mode {mode}: {source}. Build it, or pass {'--runtime' if mode == 'raw' else '--kipferl'}.")
        self.source = source
        self.binary = shutil.copy2(source, os.path.join(self.directory.name, "pocketpy-kipferl" if mode == "raw" else "kipferl"))
        if mode == "raw" and not self._starts(self.binary) and self._starts(source):
            self.binary = os.path.abspath(source)
        self.digest = digest(self.binary)
        self.profile = profile or self._detect_profile()
        self.version = self._version()
        self.static = is_static(self.binary)

    def _starts(self, binary: str) -> bool:
        script = Path(self.directory.name) / "starts.py"
        script.write_text("import json\nprint(json.dumps([1]))\n")
        return subprocess.run([binary, script], capture_output=True, check=False).stdout == b"[1]\n"

    def _detect_profile(self) -> str:
        script = "import sqlite3"
        if self.mode == "raw":
            probe = subprocess.run([self.binary, "-c", script], capture_output=True, check=False)
            return "full" if probe.returncode == 0 else "core"
        return "full"

    def _version(self) -> str:
        found = subprocess.run([self.binary, "--version"], capture_output=True, text=True, check=False)
        match = re.search(r"\d+\.\d+\.\d+\S*", found.stdout)
        return match.group() if match else "unknown"

    @property
    def tags(self) -> set[str]:
        return {self.mode, self.profile, target_os(), *([MUSL] if self.static else [])}

    @property
    def release_tags(self) -> set[str]:
        """The tags of the published file with this mode and profile. The Linux files are static."""
        return self.tags | ({MUSL} if target_os() == "linux" else set())

    def program(self, case: Case) -> Program:
        if self.mode == "raw":
            return Program([self.binary, "case.py"])
        if self.mode == "run":
            return Program([self.binary, "run", "case.py"])
        return Program([self._build(case)], argv0="case.py")

    def _build(self, case: Case) -> str:
        directory = Path(tempfile.mkdtemp(prefix="build-", dir=self.directory.name))
        for name in ("home", "tmp"):
            (directory / name).mkdir()
        for relative, content in case.files.items():
            (directory / relative).parent.mkdir(parents=True, exist_ok=True)
            (directory / relative).write_bytes(content)
        (directory / "case.py").write_bytes(case.program)
        output = directory / "built-app"
        environ = {**environment(case, directory), "PATH": os.environ.get("PATH", "")}
        built = subprocess.run([self.binary, "build", "case.py", "-o", str(output), "--mode", "universal"], cwd=directory, env=environ, capture_output=True, text=True, check=False, timeout=60)
        if built.returncode or not output.exists():
            raise BuildError(_build_message((built.stderr or built.stdout).replace(str(directory), "<build>")))
        return str(output)


class BuildError(RuntimeError):
    pass


def _build_message(text: str) -> str:
    """The exception that the syntax check found, or the CLI's own first error."""
    lines = [line.strip() for line in text.splitlines() if line.strip()]
    errors = [line for line in lines if re.match(r"[A-Za-z]+(Error|Exception)\b", line)]
    return (errors or [line for line in lines if line.startswith("Error:")] or lines or ["no message"])[-1 if errors else 0]


def target_os() -> str:
    return {"Linux": "linux", "Darwin": "macos"}[platform.system()]


def target_name() -> str:
    machine = {"arm64": "aarch64", "amd64": "x86_64"}.get(platform.machine().lower(), platform.machine().lower())
    return f"{target_os()}-{machine}"


def default_binary(name: str) -> str | None:
    """The newest local build. Release and debug builds must behave the same."""
    found = [path for path in (ROOT / "target/debug" / name, ROOT / "target/release" / name) if path.exists()]
    return str(max(found, key=lambda path: path.stat().st_mtime)) if found else None


class Baseline:
    """What CPython does. Two runs with different hash seeds must agree."""

    def __init__(self, python: str, cache: Cache):
        self.python = python
        self.cache = cache

    def observe(self, case: Case) -> tuple[Observation, str]:
        """Return the normalised observation, or a problem that makes the baseline unusable."""
        stored = self.cache.get(case, "baseline")
        if stored is None:
            first, first_work = run(case, python_program(self.python))
            second, second_work = run(case, python_program(self.python), hash_seed="7", prefix="kfc-second-run-")
            raw = [first, second]
            left = normalise(first, case.volatile, first_work)
            right = normalise(second, case.volatile, second_work)
            unused = [name for name in case.volatile if normalise(first, [name], first_work) == first]
            stored = {"observation": to_json(left), "problem": self._problem(case, left, right, unused), "raw": to_json(raw[0])}
            if left.status != "timeout":  # a slow machine is no evidence
                self.cache.put(case, "baseline", stored)
        return Observation(**stored["observation"]), stored["problem"]

    def examine(self, case: Case) -> dict:
        """Lint the case, run it under CPython and prove its claims."""
        problems = lint.check(case)
        observation, problem = self.observe(case)
        if problem:
            problems.append(problem)
        result = {"problems": problems, "observation": observation, "path": [], "marked": "", "evidence": {}}
        if not problem:
            proof = prove(case, self.python, self.cache)
            result.update(problems=problems + proof["problems"], path=proof["path"], marked=proof["marked"], evidence=proof["evidence"])
        return result

    def plain(self, case: Case) -> dict:
        """What the case does under CPython, without a verdict on the case itself."""
        observation, problem = self.observe(case)
        result = {"problems": [problem] if problem else [], "observation": observation, "path": [], "marked": "", "evidence": {}}
        if not problem:
            walked, found = walk(case, self.python)
            result.update(path=walked["path"], marked=walked["marked"], problems=found if walked["slow"] else [])
        return result

    @staticmethod
    def _problem(case: Case, left: Observation, right: Observation, unused: list[str]) -> str:
        if left.status == "timeout" or right.status == "timeout":
            return f"CPython did not finish within {case.timeout:g} seconds"
        if left.status in ("signal:SIGSEGV", "signal:SIGABRT", "signal:SIGBUS", "signal:SIGXFSZ"):
            return f"CPython crashed: {left.status}"
        if left.empty:
            return "CPython printed nothing and changed nothing, so there is nothing to compare"
        different = compare(left, right)
        if different:
            return "two CPython runs differ, so the case is not repeatable. Print sorted or fixed values, or declare a volatile field.\n" + render(different)
        if unused:
            return f"volatile {', '.join(unused)} is declared but changes nothing; remove it"
        return ""


def judge(case: Case, runtime: Runtime, baseline: Baseline, lint_case: bool = True) -> Result:
    known = case.known_for(runtime.tags)
    result = Result(case.name, runtime.mode, "invalid", case=case, reason=known.reason if known else "")
    proof = baseline.examine(case) if lint_case else baseline.plain(case)
    if proof["problems"]:
        result.detail = "\n".join(f"  {line}" for line in proof["problems"])
        return result
    expected = proof["observation"]
    try:
        program = runtime.program(case)
    except (BuildError, subprocess.TimeoutExpired) as error:
        text = " ".join(str(error).split())
        result.signature, result.effect = f"{BUILD_FAILED}{text}"[:200].rstrip(), ERROR  # an editor removes a space at the end of a line
        result.detail = f"  {result.signature}"
    else:
        times = 20 if known and known.signature == UNSTABLE else REPEATS[runtime.mode]
        _observe(case, program, expected, times, result)
        if not result.signature and runtime.mode == "raw":
            _follow(case, program, proof["path"], proof["marked"], result)
        if runtime.mode == "built":
            shutil.rmtree(Path(program.command[0]).parent, ignore_errors=True)  # an app contains a whole runtime
    result.evidence = proof["evidence"]
    if not result.signature and known and runtime.mode != "raw" and known.signature.startswith(trace.SAME_OUTPUT):
        result.outcome = "known"  # only the raw mode looks behind the output
    elif not result.signature:
        result.outcome = "unexpected-pass" if known else "pass"
        if known:
            result.detail = "  listed as a known failure but it passes now. Run again with --promote."
    elif not known:
        result.outcome = "fail"
    elif known.signature == result.signature or _same_gap(case, known, result):
        result.outcome = "known"
    else:
        result.outcome = "changed"
        result.detail = f"  the known failure changed.\n    -{known.signature}\n    +{result.signature}\n{result.detail}"
    return result


def _same_gap(case: Case, known: Known, result: Result) -> bool:
    """Whether a failure of the CLI is the one that is recorded for the raw runtime.

    Two things may differ. `kipferl run` passes the full path of the script, so a traceback shows it. And `kipferl build` may refuse a script
    that uses what Kipferl does not have. It stops at the first such thing with its own words, and a refusal is no wrong result.
    """
    if result.mode == "raw" or known is not case.known.get(()):
        return False
    short = lambda text: text.replace("<cwd>/case.py", "case.py")
    return result.signature.startswith(BUILD_FAILED) or short(result.signature) == short(known.signature)


def _observe(case: Case, program: Program, expected: Observation, times: int, result: Result) -> None:
    """Run the case and then up to `times` more. An order that depends on addresses matches CPython by luck now and then."""
    first = None
    for _ in range(times + 1):
        observed, work = run(case, program)
        actual = normalise(observed, case.volatile, work)
        differences = compare(expected, actual)
        found = signature(differences, observed, work) if differences else ""
        if differences and not result.differences:
            result.differences, result.detail = differences, render(differences)
            result.effect, result.wrong_before = effect(expected, actual, differences, work)
        if first is None:
            first, status = found, actual.status
        elif found != first:
            result.signature, result.effect, result.wrong_before = UNSTABLE, RESULT, ""
            result.detail = f"  {UNSTABLE}. One of the results:\n{result.detail}"
            return
        if status == "timeout":
            break
    result.signature = first


def _follow(case: Case, program: Program, expected: list[int], expected_stdout: str, result: Result) -> None:
    """The output matches. Check that Kipferl also ran the same branches, and that a slightly different file gives the same."""
    marked, points = trace.instrument(case.program, case.symbols)
    slow = replace(case, timeout=case.timeout * MARKED_TIME)
    observed, work = run(slow, program, source=marked)
    if observed.status == "timeout":  # half a path says nothing about the way that Kipferl takes
        result.signature = f"{trace.SAME_OUTPUT}the copy with marks did not finish within {slow.timeout:g} seconds"
        result.detail = f"  {result.signature}"
        return
    # Threads take turns as the system likes, so the order of their steps is random. Which steps run, and the output, still count.
    unordered = any(name in case.source for name in (b"threading", b"concurrent", b"asyncio"))
    # The signature counts lines without the known-failure lines, or listing the failure would change it.
    problem, shown = (trace.divergence(points, expected, trace.path(observed.stdout), unordered, hidden) for hidden in (0, case.hidden_lines))
    marked_stdout = normalise(observed, case.volatile, work).stdout
    problem = problem or trace.other_kind(expected_stdout, marked_stdout, unordered)
    if not problem and not unordered and trace.without_marks(marked_stdout) != trace.without_marks(expected_stdout):
        problem = f"{trace.SAME_OUTPUT}not when the same code stands in a slightly different file"
    if problem:
        result.signature = problem[:200]
        result.detail = f"  {shown or problem}"


def select(filters: list[str], root: Path = CASES) -> tuple[list[Case], list[Result]]:
    cases, broken = [], []
    for path in discover(root):
        name = path.relative_to(root).with_suffix("").as_posix()
        wanted = [item.removeprefix("conformance/cases/").removesuffix(".py").rstrip("/") for item in filters]
        try:
            case = load(path, root)
        except CaseError as error:
            if not wanted or any(item in name for item in wanted):
                broken.append(Result(name, "raw", "invalid", str(error)))
            continue
        if not wanted or any(item in name or any(item in behaviour for behaviour in case.behaviours) for item in wanted):
            cases.append(case)
    return cases, broken


def run_all(cases: list[Case], runtime: Runtime, baseline: Baseline, jobs: int, lint_cases: bool = True) -> list[Result]:
    applicable = [case for case in cases if target_os() in case.targets and runtime.profile in case.profiles and runtime.mode in case.modes]
    with concurrent.futures.ThreadPoolExecutor(max(1, jobs)) as pool:
        return list(pool.map(lambda case: judge(case, runtime, baseline, lint_cases), applicable))


def lint_all(cases: list[Case], baseline: Baseline, jobs: int) -> dict[str, list[str]]:
    """Problems per case, including behaviours that two cases claim."""
    with concurrent.futures.ThreadPoolExecutor(max(1, jobs)) as pool:
        found = dict(zip((case.name for case in cases), pool.map(lambda case: list(baseline.examine(case)["problems"]), cases)))
    owners: dict[str, str] = {}
    for case in cases:
        for behaviour in case.behaviours:
            owner = owners.setdefault(behaviour, case.name)
            if owner != case.name:
                found[case.name].append(f"{behaviour} already belongs to {owner}")
    return {name: problems for name, problems in found.items() if problems}


def make_baseline(cached: bool = True) -> Baseline:
    python = find_python()
    return Baseline(python, Cache(python, cached))
