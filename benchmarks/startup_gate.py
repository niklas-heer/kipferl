#!/usr/bin/env python3
"""Compare the startup time of built programs with Kipferl 0.9.7.

Runs on Linux and macOS CI runners. It builds three programs with both versions
and runs them in turn, in random order, on the same host:

- hi: hello world, on the core runtime
- cli: argparse, json, subprocess and pathlib, on the core runtime
- full: sqlite3, which needs the full runtime

Each program has two limits for candidate_median / baseline_median:

- The goal (`--max-ratio`, default 1/3): at least three times as fast as 0.9.7.
- The recorded speed: `startup_speed.json` holds the ratio that this target
  reached, and how much slower a run may be. So a version that is much slower
  than the last one fails, even if it still beats 0.9.7 three times.

macOS needs several milliseconds to start any program, and Kipferl cannot change
that. So `startup_speed.json` can say two things about a target:

- `without_system_start`: an empty C program runs in turn with the other two, and
  its median is taken off both medians before they are compared.
- `goal`: the programs that the goal applies to. The others only have to keep
  their recorded speed.

Shared runners are noisy, so one ratio is not enough. The gate computes an
interval for the ratio and doubles the rounds, up to `--max-rounds`, while a
limit lies inside. Looking several times gives chance several tries. Each look
therefore uses a wider interval, so that all looks together keep 95%. For each
limit a program ends as

- met: the whole interval is at or below the limit
- failed: the whole interval is above the limit. For the goal also if the ratio
  itself is above `--fail-ratio` (default 0.36) after the last look
- unclear: neither. The gate prints a warning and does not claim the target.

Exit codes: 0 for met or unclear, 1 for failed, 2 when nothing was measured.
"""

from __future__ import annotations

import argparse
import contextlib
import hashlib
import http.client
import json
import os
import platform
import random
import shutil
import signal
import statistics
import subprocess
import sys
import tempfile
import time
import urllib.request
from collections.abc import Callable, Iterator
from pathlib import Path
from typing import Any

BENCH_DIR = Path(__file__).resolve().parent
RECORDED = BENCH_DIR / "startup_speed.json"
# Each workload is the script startup_<name>.py.
EXPECTED_OUTPUT = {
    "hi": b"hi\n",
    "cli": b'{"n": "x"}\n',
    "full": b"2\n",
}
BOOTSTRAP_RESAMPLES = 4000
DOWNLOAD_TRIES = 4


class SetupError(Exception):
    """The gate could not measure anything, which is no statement about speed."""


def target_triple() -> tuple[str, str]:
    system = {"Darwin": "macos", "Linux": "linux"}.get(platform.system())
    arch = {
        "arm64": "aarch64",
        "aarch64": "aarch64",
        "x86_64": "x86_64",
        "AMD64": "x86_64",
    }.get(platform.machine())
    if not system or not arch:
        raise SetupError(
            f"Unsupported host platform: {platform.system()} {platform.machine()}"
        )
    return system, arch


def fetch(url: str, timeout: int) -> bytes:
    """Download, and try again after a network error. A missing file stays missing."""
    for attempt in range(1, DOWNLOAD_TRIES + 1):
        try:
            with urllib.request.urlopen(url, timeout=timeout) as response:
                return response.read()
        except (OSError, http.client.HTTPException) as error:
            status = getattr(error, "code", 500)
            if attempt == DOWNLOAD_TRIES or 400 <= status < 500 and status != 429:
                raise SetupError(f"Cannot download {url}: {error}") from error
            print(f"Download failed, trying again: {error}", file=sys.stderr)
            time.sleep(2**attempt)
    raise AssertionError("unreachable")


def download_release_kipferl(tag: str, dest_dir: Path) -> Path:
    """Return the release in `dest_dir`, and download it only if it is not there."""
    system, arch = target_triple()
    name = f"kipferl-{system}-{arch}"
    url = f"https://github.com/niklas-heer/kipferl/releases/download/{tag}/{name}"
    dest_dir.mkdir(parents=True, exist_ok=True)
    path, checksum = dest_dir / f"kipferl-{tag}", dest_dir / f"kipferl-{tag}.sha256"

    if path.exists() and checksum.exists():
        expected_hex, binary = checksum.read_text(), path.read_bytes()
    else:
        found = fetch(f"{url}.sha256", 30).decode("utf-8", "replace").split()
        expected_hex, binary = found[0] if found else "", fetch(url, 120)
    actual_hex = hashlib.sha256(binary).hexdigest()
    if actual_hex != expected_hex:
        raise SetupError(
            f"Checksum mismatch for {name}: expected {expected_hex}, got {actual_hex}"
        )
    path.write_bytes(binary)
    path.chmod(0o755)
    checksum.write_text(expected_hex)
    return path


def build_programs(
    kipferl_bin: Path,
    out_dir: Path,
    prefix: str,
    runtime_dir: Path | None = None,
) -> dict[str, Path]:
    env = os.environ.copy()
    # Build as a user gets the CLI: empty HOME and no pre-populated runtime or
    # cache directories, so embedded-runtime precompilation is exercised too.
    empty_home = out_dir / f"{prefix}-home"
    empty_home.mkdir(parents=True, exist_ok=True)
    env["HOME"] = str(empty_home)
    for var in (
        "KIPFERL_RUNTIME_DIR",
        "KIPFERL_RUNTIME_CACHE_DIR",
        "KIPFERL_CACHE_DIR",
        "XDG_CACHE_HOME",
    ):
        env.pop(var, None)
    if runtime_dir is not None:
        env["KIPFERL_RUNTIME_DIR"] = str(runtime_dir)
    programs = {name: out_dir / f"{prefix}-{name}" for name in EXPECTED_OUTPUT}
    for name, output in programs.items():
        script = BENCH_DIR / f"startup_{name}.py"
        subprocess.run(
            [str(kipferl_bin), "build", str(script), "-o", str(output)],
            check=True,
            env=env,
            stdout=subprocess.DEVNULL,
            timeout=120,
        )
    return programs


def verify_output(binary: Path, expected: bytes, label: str, timeout: float) -> None:
    completed = subprocess.run(
        [str(binary)],
        check=True,
        capture_output=True,
        timeout=timeout,
    )
    if completed.stdout != expected:
        raise SetupError(
            f"{label} ({binary}) stdout mismatch: expected {expected!r}, got {completed.stdout!r}"
        )


@contextlib.contextmanager
def time_limit(program: Path, seconds: float) -> Iterator[None]:
    """Stop waiting after `seconds`.

    `subprocess.run(timeout=...)` would spoil the numbers: it polls in growing
    steps, so a program that ends after 20 ms seems to take 31 ms.
    """

    def stop(*_: object) -> None:
        raise subprocess.TimeoutExpired(str(program), seconds)

    before = signal.signal(signal.SIGALRM, stop)
    signal.setitimer(signal.ITIMER_REAL, seconds)
    try:
        yield
    finally:
        signal.setitimer(signal.ITIMER_REAL, 0)
        signal.signal(signal.SIGALRM, before)


def measure(
    programs: list[Path], rounds: int, rng: random.Random, timeout: float
) -> list[tuple[float, ...]]:
    """Run each program once per round, in random order; return ms per round.

    The programs are the baseline, the candidate and optionally an empty one.
    """
    pairs = []
    for _ in range(rounds):
        elapsed = {}
        for binary in rng.sample(programs, len(programs)):
            with time_limit(binary, timeout):
                start = time.perf_counter_ns()
                subprocess.run([str(binary)], stdout=subprocess.DEVNULL, check=True)
                elapsed[binary] = (time.perf_counter_ns() - start) / 1_000_000.0
        pairs.append(tuple(elapsed[binary] for binary in programs))
    return pairs


def measure_single(
    binary: Path, rounds: int, warmups: int, timeout: float
) -> dict[str, Any]:
    """Run one program repeatedly and return its timing summary in ms."""
    for _ in range(warmups):
        with time_limit(binary, timeout):
            subprocess.run([str(binary)], stdout=subprocess.DEVNULL, check=True)
    samples = []
    for _ in range(rounds):
        with time_limit(binary, timeout):
            start = time.perf_counter_ns()
            subprocess.run([str(binary)], stdout=subprocess.DEVNULL, check=True)
            samples.append((time.perf_counter_ns() - start) / 1_000_000.0)
    ordered = sorted(samples)
    return {
        "rounds": rounds,
        "median_ms": statistics.median(ordered),
        "p10_ms": ordered[len(ordered) // 10],
        "min_ms": ordered[0],
        "samples_ms": [round(value, 4) for value in samples],
    }


def build_empty_program(directory: Path) -> Path | None:
    """Compile a C program that does nothing, or return None without a compiler."""
    cc = shutil.which("cc")
    if not cc:
        return None
    source, output = directory / "native_empty.c", directory / "native_empty"
    source.write_text("int main(void) { return 0; }\n", encoding="utf-8")
    try:
        compiled = subprocess.run(
            [cc, "-O2", str(source), "-o", str(output)],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            timeout=30,
            check=False,
        )
    except (OSError, subprocess.SubprocessError):
        return None
    return output if compiled.returncode == 0 and output.is_file() else None


def measure_native_baseline(
    empty: Path | None, rounds: int, warmups: int, timeout: float
) -> dict[str, Any]:
    """Measure empty native processes to separate OS launch cost from Kipferl."""
    baseline: dict[str, Any] = {}
    sample_rounds = min(rounds, 40)
    sample_warmups = min(warmups, 5)

    true_bin = next(
        (Path(path) for path in ("/usr/bin/true", "/bin/true") if Path(path).is_file()),
        None,
    )
    if true_bin is None:
        found = shutil.which("true")
        if found:
            true_bin = Path(found)
    if true_bin is not None:
        try:
            entry = measure_single(true_bin, sample_rounds, sample_warmups, timeout)
        except (OSError, subprocess.SubprocessError):
            pass
        else:
            entry["path"] = str(true_bin)
            baseline["true"] = entry

    if empty is not None:
        try:
            baseline["compiled_empty"] = measure_single(
                empty, sample_rounds, sample_warmups, timeout
            )
        except (OSError, subprocess.SubprocessError):
            pass

    return baseline


def median_ratio(pairs: list[tuple[float, ...]]) -> float:
    """Candidate divided by baseline, without the time of an empty program if there is one."""
    baseline, candidate, *empty = (statistics.median(times) for times in zip(*pairs))
    system = empty[0] if empty else 0.0
    if baseline <= system:
        return float("inf")
    return max(candidate - system, 0.0) / (baseline - system)


def looks(rounds: int, max_rounds: int) -> int:
    """How often `compare` may look at the data."""
    count = 1
    while rounds < max_rounds:
        rounds, count = min(rounds * 2, max_rounds), count + 1
    return count


def ratio_interval(
    pairs: list[tuple[float, ...]], rng: random.Random, looks: int = 1
) -> tuple[float, float]:
    """Bootstrap interval; resamples whole rounds, which share their noise.

    Each of several looks gets an equal share of the 5% error (Bonferroni).
    """
    tail = 0.025 / looks
    ratios = sorted(
        median_ratio(rng.choices(pairs, k=len(pairs)))
        for _ in range(BOOTSTRAP_RESAMPLES)
    )
    return (
        ratios[int(tail * BOOTSTRAP_RESAMPLES)],
        ratios[BOOTSTRAP_RESAMPLES - 1 - int(tail * BOOTSTRAP_RESAMPLES)],
    )


def judge(
    ratio: float, interval: tuple[float, float], max_ratio: float, fail_ratio: float
) -> str:
    low, high = interval
    if low > max_ratio:
        return "failed"
    if high <= max_ratio:
        return "met"
    return "failed" if ratio > fail_ratio else "unclear"


def compare(
    run_rounds: Callable[[int], list[tuple[float, ...]]],
    rounds: int,
    max_rounds: int,
    max_ratio: float | None,
    fail_ratio: float,
    rng: random.Random,
    recorded_limit: float | None = None,
    max_seconds: float = float("inf"),
) -> dict[str, Any]:
    """Measure, and double the rounds while the interval contains a limit.

    The next rounds only start if they fit into `max_seconds`. Without `max_ratio`,
    the goal does not apply to this program.
    """
    limits = [limit for limit in (max_ratio, recorded_limit) if limit is not None]
    planned = looks(rounds, max_rounds)
    started = time.monotonic()
    pairs = run_rounds(rounds)
    while True:
        ratio = median_ratio(pairs)
        interval = ratio_interval(pairs, rng, planned)
        elapsed = time.monotonic() - started
        more = min(len(pairs), max_rounds - len(pairs))
        undecided = any(interval[0] <= limit < interval[1] for limit in limits)
        too_long = elapsed + elapsed * more / len(pairs) > max_seconds
        if not undecided or more == 0 or too_long:
            break
        pairs += run_rounds(more)
    if ratio == float("inf"):
        raise SetupError("the empty program took as long as the baseline")
    goal = "none" if max_ratio is None else judge(ratio, interval, max_ratio, fail_ratio)
    recorded = "none"
    if recorded_limit is not None:
        # The recorded speed varies between machines, so only the interval counts.
        recorded = judge(ratio, interval, recorded_limit, float("inf"))
    return {
        "status": goal,
        "recorded_status": recorded,
        "recorded_limit": recorded_limit,
        "ratio": ratio,
        "ratio_interval_95": list(interval),
        "rounds": len(pairs),
        "samples_ms": [[round(value, 4) for value in pair] for pair in pairs],
    }


def describe(name: str, result: dict[str, Any], max_ratio: float) -> str:
    low, high = result["ratio_interval_95"]
    recorded = {
        "met": "as fast as recorded",
        "failed": "SLOWER THAN RECORDED",
        "unclear": "unclear if as fast as recorded",
        "none": "no speed is recorded for this target",
    }[result["recorded_status"]]
    if result["recorded_limit"] is not None:
        recorded += f" (limit {result['recorded_limit']:.3f})"
    numbers = (
        f"{name}: ratio {result['ratio']:.3f}, 95% interval {low:.3f} to {high:.3f}, "
        f"{result['rounds']} rounds"
    )
    if len(result["samples_ms"][0]) == 3:
        system = statistics.median(times[2] for times in result["samples_ms"])
        numbers += f", without the {system:.1f} ms of an empty program"
    if result["status"] == "none":
        return f"{numbers}: no goal for this program; {recorded}"
    numbers += f", limit {max_ratio:.3f}"
    verdict = {
        "met": "target met",
        "failed": "TOO SLOW",
        "unclear": "UNCLEAR, the target is not shown to be met",
    }[result["status"]]
    return f"{numbers}: {verdict}; {recorded}"


def worst(result: dict[str, Any]) -> str:
    """Both limits in one word. A target without a recorded speed is unclear."""
    statuses = {result["recorded_status"]}
    if result["status"] != "none":
        statuses.add(result["status"])
    if "failed" in statuses:
        return "failed"
    return "met" if statuses == {"met"} else "unclear"


def recorded_limits(path: Path, target: str) -> dict[str, float]:
    """The slowest allowed ratio for each workload of this target."""
    stored = json.loads(path.read_text(encoding="utf-8"))
    ratios = stored["targets"].get(target, {}).get("ratios", {})
    unknown = set(ratios) - set(EXPECTED_OUTPUT)
    if unknown:
        raise SetupError(f"{path}: unknown workload {', '.join(sorted(unknown))}")
    return {name: ratio * stored["allowed_factor"] for name, ratio in ratios.items()}


def target_rules(path: Path, target: str) -> tuple[bool, set[str]]:
    """Whether to take off the time of an empty program, and which programs have the goal."""
    entry = json.loads(path.read_text(encoding="utf-8"))["targets"].get(target, {})
    goal = set(entry.get("goal", EXPECTED_OUTPUT))
    if not goal or goal - set(EXPECTED_OUTPUT):
        raise SetupError(f"{path}: the goal of {target} must name known workloads")
    return entry.get("without_system_start", False), goal


def write_job_summary(lines: list[str]) -> None:
    path = os.environ.get("GITHUB_STEP_SUMMARY")
    if path:
        with open(path, "a", encoding="utf-8") as summary:
            summary.write("### Startup against the baseline\n\n")
            summary.writelines(f"- {line}\n" for line in lines)
            summary.write("\n")


def run() -> int:
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    for name in EXPECTED_OUTPUT:
        parser.add_argument(f"--baseline-{name}", type=Path)
    parser.add_argument("--baseline-kipferl", type=Path)
    parser.add_argument(
        "--baseline-release",
        default=None,
        help="Download baseline kipferl release tag from GitHub (e.g. v0.9.7)",
    )
    for name in EXPECTED_OUTPUT:
        parser.add_argument(f"--candidate-{name}", type=Path)
    parser.add_argument("--candidate-kipferl", type=Path)
    parser.add_argument("--candidate-runtime-dir", type=Path)
    parser.add_argument(
        "--candidate-release",
        help="Use a release as the candidate, to check that the gate rejects it",
    )
    parser.add_argument("--rounds", type=int, default=40, help="Rounds before a first verdict")
    parser.add_argument("--max-rounds", type=int, default=320)
    parser.add_argument("--warmups", type=int, default=5)
    parser.add_argument("--seed", type=int, default=42)
    parser.add_argument(
        "--max-ratio",
        type=float,
        default=1.0 / 3.0,
        help="Target for candidate_median / baseline_median (default: 1/3)",
    )
    parser.add_argument(
        "--fail-ratio",
        type=float,
        default=0.36,
        help="Fail above this ratio even if the interval is wide (default: 0.36)",
    )
    parser.add_argument("--json", type=Path, help="Optional path to write JSON report")
    parser.add_argument(
        "--recorded",
        type=Path,
        default=RECORDED,
        help="Recorded ratios per target (default: startup_speed.json)",
    )
    parser.add_argument(
        "--download-dir", type=Path, help="Keep a downloaded release here and use it again"
    )
    parser.add_argument(
        "--timeout", type=float, default=10, help="Seconds for one run of a program"
    )
    parser.add_argument(
        "--max-seconds",
        type=float,
        default=60,
        help="Start no more rounds for a workload if they would go beyond this",
    )
    args = parser.parse_args()

    if args.rounds < 1:
        parser.error("--rounds must be positive")
    if args.max_rounds < args.rounds:
        parser.error("--max-rounds must not be below --rounds")
    if not 0 < args.max_ratio <= args.fail_ratio:
        parser.error("--fail-ratio must not be below --max-ratio")

    with tempfile.TemporaryDirectory(prefix="kipferl-startup-gate-") as tmp:
        tmp_path = Path(tmp)

        downloads = args.download_dir or tmp_path

        def programs(role: str, runtime_dir: Path | None = None) -> dict[str, Path]:
            given = {name: getattr(args, f"{role}_{name}") for name in EXPECTED_OUTPUT}
            if all(given.values()):
                return given
            kipferl = getattr(args, f"{role}_kipferl")
            release = getattr(args, f"{role}_release")
            if not kipferl and not release:
                names = "/".join(f"--{role}-{name}" for name in EXPECTED_OUTPUT)
                parser.error(f"Specify {names}, --{role}-kipferl, or --{role}-release")
            if not kipferl:
                kipferl = download_release_kipferl(release, downloads)
            return build_programs(kipferl, tmp_path, role, runtime_dir)

        baseline = programs("baseline")
        candidate = programs("candidate", args.candidate_runtime_dir)
        workloads = [(name, baseline[name], candidate[name]) for name in EXPECTED_OUTPUT]
        for name, base_bin, cand_bin in workloads:
            verify_output(base_bin, EXPECTED_OUTPUT[name], f"baseline {name}", args.timeout)
            verify_output(cand_bin, EXPECTED_OUTPUT[name], f"candidate {name}", args.timeout)

        load_avg = os.getloadavg()[0]
        empty = build_empty_program(tmp_path)
        native_baseline = measure_native_baseline(
            empty, args.rounds, args.warmups, args.timeout
        )
        print(f"Host: {platform.platform()}  load={load_avg:.2f}")
        print(
            f"Rounds: {args.rounds} to {args.max_rounds} (+{args.warmups} warmups, interleaved)"
        )
        if native_baseline:
            parts = []
            if "true" in native_baseline:
                entry = native_baseline["true"]
                parts.append(
                    f"{entry['path']} med={entry['median_ms']:.2f}ms "
                    f"(p10={entry['p10_ms']:.2f}ms, min={entry['min_ms']:.2f}ms)"
                )
            if "compiled_empty" in native_baseline:
                entry = native_baseline["compiled_empty"]
                parts.append(
                    f"empty C med={entry['median_ms']:.2f}ms "
                    f"(p10={entry['p10_ms']:.2f}ms, min={entry['min_ms']:.2f}ms)"
                )
            print("Native baseline: " + "; ".join(parts))
        print()
        print(
            f"{'Workload':<8} {'Role':<10} {'Median':>10} {'p10':>10} {'Min':>10} {'Size':>10}"
        )

        target = "-".join(target_triple())
        limits = recorded_limits(args.recorded, target)
        without_system_start, goal = target_rules(args.recorded, target)
        if without_system_start and empty is None:
            raise SetupError("no C compiler for the empty program that this target needs")
        workload_results: dict[str, dict[str, Any]] = {}
        for name, base_bin, cand_bin in workloads:
            rng = random.Random(args.seed)
            programs_in_turn = [base_bin, cand_bin]
            if without_system_start:
                programs_in_turn.append(empty)
            measure(programs_in_turn, args.warmups, rng, args.timeout)
            result = compare(
                lambda rounds: measure(programs_in_turn, rounds, rng, args.timeout),
                args.rounds,
                args.max_rounds,
                args.max_ratio if name in goal else None,
                args.fail_ratio,
                rng,
                limits.get(name),
                args.max_seconds,
            )
            workload_results[name] = result
            for index, (role, binary) in enumerate(
                (("baseline", base_bin), ("candidate", cand_bin))
            ):
                values = sorted(pair[index] for pair in result["samples_ms"])
                entry = {
                    "median_ms": statistics.median(values),
                    "p10_ms": values[len(values) // 10],
                    "min_ms": values[0],
                    "size_bytes": binary.stat().st_size,
                }
                result[role] = entry
                print(
                    f"{name:<8} {role:<10} "
                    f"{entry['median_ms']:8.2f}ms {entry['p10_ms']:8.2f}ms "
                    f"{entry['min_ms']:8.2f}ms {entry['size_bytes'] // 1024:>7} KB"
                )

    if args.json:
        report = {
            "host": platform.platform(),
            "target": target,
            "load_1m": load_avg,
            "warmups": args.warmups,
            "max_ratio": args.max_ratio,
            "fail_ratio": args.fail_ratio,
            "without_system_start": without_system_start,
            "native_baseline": native_baseline,
            "workloads": workload_results,
        }
        args.json.parent.mkdir(parents=True, exist_ok=True)
        args.json.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")

    lines = {
        name: describe(name, result, args.max_ratio)
        for name, result in workload_results.items()
    }
    write_job_summary(list(lines.values()))
    print()
    for name, result in workload_results.items():
        if os.environ.get("GITHUB_ACTIONS") and worst(result) != "met":
            level = "error" if worst(result) == "failed" else "warning"
            print(f"::{level} title=Startup gate::{lines[name]}")
        else:
            print(lines[name])
    failed = any(worst(result) == "failed" for result in workload_results.values())
    return 1 if failed else 0


def main() -> int:
    try:
        return run()
    except (SetupError, OSError, subprocess.SubprocessError) as error:
        print(f"startup gate did not measure: {error}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
