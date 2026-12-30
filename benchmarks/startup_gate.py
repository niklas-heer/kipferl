#!/usr/bin/env python3
"""Interleaved startup regression gate against the Kipferl 0.9.7 baseline.

Runs on Linux and macOS CI runners. Compares built `hi` (hello-world) and
`cli` (argparse + json + subprocess + pathlib) executables against the 0.9.7
baseline in randomized interleaved rounds on the same host.

Shared runners are noisy, so one ratio is not enough. The gate computes a 95%
interval for candidate_median / baseline_median and doubles the rounds while
the interval contains `--max-ratio`, up to `--max-rounds`. Each workload ends as

- met: the whole interval is at or below `--max-ratio` (default: 1/3)
- failed: the whole interval is above `--max-ratio`, or the ratio itself is
  above `--fail-ratio` (default: 0.36) after the last round
- unclear: neither. The gate prints a warning and does not claim the target.

Exit codes: 0 for met or unclear, 1 for failed, 2 when nothing was measured.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import platform
import random
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
import urllib.request
from collections.abc import Callable
from pathlib import Path
from typing import Any

BENCH_DIR = Path(__file__).resolve().parent
HI_SCRIPT = BENCH_DIR / "startup_hi.py"
CLI_SCRIPT = BENCH_DIR / "startup_cli.py"
EXPECTED_OUTPUT = {
    "hi": b"hi\n",
    "cli": b'{"n": "x"}\n',
}
BOOTSTRAP_RESAMPLES = 2000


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


def download_release_kipferl(tag: str, dest_dir: Path) -> Path:
    system, arch = target_triple()
    name = f"kipferl-{system}-{arch}"
    url = f"https://github.com/niklas-heer/kipferl/releases/download/{tag}/{name}"

    try:
        with urllib.request.urlopen(f"{url}.sha256", timeout=30) as response:
            expected_hex = response.read().decode("utf-8").split()[0]
        with urllib.request.urlopen(url, timeout=120) as response:
            binary = response.read()
    except (OSError, IndexError) as error:
        raise SetupError(f"Cannot download {url}: {error}") from error
    actual_hex = hashlib.sha256(binary).hexdigest()
    if actual_hex != expected_hex:
        raise SetupError(
            f"Checksum mismatch for {name}: expected {expected_hex}, got {actual_hex}"
        )
    path = dest_dir / f"kipferl-{tag}"
    path.write_bytes(binary)
    path.chmod(0o755)
    return path


def build_pair(
    kipferl_bin: Path,
    out_dir: Path,
    prefix: str,
    runtime_dir: Path | None = None,
) -> tuple[Path, Path]:
    env = os.environ.copy()
    # Otherwise the baseline could be built from the candidate's runtime.
    env.pop("KIPFERL_RUNTIME_DIR", None)
    if runtime_dir is not None:
        env["KIPFERL_RUNTIME_DIR"] = str(runtime_dir)
    hi_out = out_dir / f"{prefix}-hi"
    cli_out = out_dir / f"{prefix}-cli"
    for script, output in ((HI_SCRIPT, hi_out), (CLI_SCRIPT, cli_out)):
        subprocess.run(
            [str(kipferl_bin), "build", str(script), "-o", str(output)],
            check=True,
            env=env,
            stdout=subprocess.DEVNULL,
        )
    return hi_out, cli_out


def verify_output(binary: Path, expected: bytes, label: str) -> None:
    completed = subprocess.run(
        [str(binary)],
        check=True,
        capture_output=True,
        timeout=15,
    )
    if completed.stdout != expected:
        raise SetupError(
            f"{label} ({binary}) stdout mismatch: expected {expected!r}, got {completed.stdout!r}"
        )


def measure(
    baseline: Path, candidate: Path, rounds: int, rng: random.Random
) -> list[tuple[float, float]]:
    """Run both programs once per round, in random order; return ms pairs."""
    pairs = []
    for _ in range(rounds):
        elapsed = {}
        for binary in rng.sample([baseline, candidate], 2):
            start = time.perf_counter_ns()
            subprocess.run([str(binary)], stdout=subprocess.DEVNULL, check=True)
            elapsed[binary] = (time.perf_counter_ns() - start) / 1_000_000.0
        pairs.append((elapsed[baseline], elapsed[candidate]))
    return pairs


def median_ratio(pairs: list[tuple[float, float]]) -> float:
    return statistics.median(p[1] for p in pairs) / statistics.median(
        p[0] for p in pairs
    )


def ratio_interval(
    pairs: list[tuple[float, float]], rng: random.Random
) -> tuple[float, float]:
    """95% bootstrap interval; resamples whole rounds, which share their noise."""
    ratios = sorted(
        median_ratio(rng.choices(pairs, k=len(pairs)))
        for _ in range(BOOTSTRAP_RESAMPLES)
    )
    return (
        ratios[int(0.025 * BOOTSTRAP_RESAMPLES)],
        ratios[int(0.975 * BOOTSTRAP_RESAMPLES) - 1],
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
    run_rounds: Callable[[int], list[tuple[float, float]]],
    rounds: int,
    max_rounds: int,
    max_ratio: float,
    fail_ratio: float,
    rng: random.Random,
) -> dict[str, Any]:
    """Measure, and double the rounds while the interval contains the limit."""
    pairs = run_rounds(rounds)
    while True:
        ratio = median_ratio(pairs)
        interval = ratio_interval(pairs, rng)
        contains_limit = interval[0] <= max_ratio < interval[1]
        if not contains_limit or len(pairs) >= max_rounds:
            break
        pairs += run_rounds(min(len(pairs), max_rounds - len(pairs)))
    return {
        "status": judge(ratio, interval, max_ratio, fail_ratio),
        "ratio": ratio,
        "ratio_interval_95": list(interval),
        "rounds": len(pairs),
        "samples_ms": [[round(value, 4) for value in pair] for pair in pairs],
    }


def describe(name: str, result: dict[str, Any], max_ratio: float) -> str:
    low, high = result["ratio_interval_95"]
    numbers = (
        f"{name}: ratio {result['ratio']:.3f}, 95% interval {low:.3f} to {high:.3f}, "
        f"{result['rounds']} rounds, limit {max_ratio:.3f}"
    )
    verdict = {
        "met": "target met",
        "failed": "TOO SLOW",
        "unclear": "UNCLEAR, the target is not shown to be met",
    }[result["status"]]
    return f"{numbers}: {verdict}"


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
    parser.add_argument("--baseline-hi", type=Path)
    parser.add_argument("--baseline-cli", type=Path)
    parser.add_argument("--baseline-kipferl", type=Path)
    parser.add_argument(
        "--baseline-release",
        default=None,
        help="Download baseline kipferl release tag from GitHub (e.g. v0.9.7)",
    )
    parser.add_argument("--candidate-hi", type=Path)
    parser.add_argument("--candidate-cli", type=Path)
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
    args = parser.parse_args()

    if args.rounds < 1:
        parser.error("--rounds must be positive")
    if args.max_rounds < args.rounds:
        parser.error("--max-rounds must not be below --rounds")
    if not 0 < args.max_ratio <= args.fail_ratio:
        parser.error("--fail-ratio must not be below --max-ratio")

    with tempfile.TemporaryDirectory(prefix="kipferl-startup-gate-") as tmp:
        tmp_path = Path(tmp)

        if args.baseline_hi and args.baseline_cli:
            base_hi, base_cli = args.baseline_hi, args.baseline_cli
        elif args.baseline_kipferl:
            base_hi, base_cli = build_pair(args.baseline_kipferl, tmp_path, "base")
        elif args.baseline_release:
            base_cli_bin = download_release_kipferl(args.baseline_release, tmp_path)
            base_hi, base_cli = build_pair(base_cli_bin, tmp_path, "base")
        else:
            parser.error(
                "Specify --baseline-hi/--baseline-cli, --baseline-kipferl, or --baseline-release"
            )

        if args.candidate_hi and args.candidate_cli:
            cand_hi, cand_cli = args.candidate_hi, args.candidate_cli
        elif args.candidate_kipferl:
            cand_hi, cand_cli = build_pair(
                args.candidate_kipferl,
                tmp_path,
                "cand",
                args.candidate_runtime_dir,
            )
        elif args.candidate_release:
            cand_cli_bin = download_release_kipferl(args.candidate_release, tmp_path)
            cand_hi, cand_cli = build_pair(cand_cli_bin, tmp_path, "cand")
        else:
            parser.error(
                "Specify --candidate-hi/--candidate-cli, --candidate-kipferl, or --candidate-release"
            )

        workloads = [
            ("hi", base_hi, cand_hi),
            ("cli", base_cli, cand_cli),
        ]
        for name, base_bin, cand_bin in workloads:
            verify_output(base_bin, EXPECTED_OUTPUT[name], f"baseline {name}")
            verify_output(cand_bin, EXPECTED_OUTPUT[name], f"candidate {name}")

        load_avg = os.getloadavg()[0]
        print(f"Host: {platform.platform()}  load={load_avg:.2f}")
        print(
            f"Rounds: {args.rounds} to {args.max_rounds} (+{args.warmups} warmups, interleaved)"
        )
        print()
        print(
            f"{'Workload':<8} {'Role':<10} {'Median':>10} {'p10':>10} {'Min':>10} {'Size':>10}"
        )

        workload_results: dict[str, dict[str, Any]] = {}
        for name, base_bin, cand_bin in workloads:
            rng = random.Random(args.seed)
            measure(base_bin, cand_bin, args.warmups, rng)
            result = compare(
                lambda rounds: measure(base_bin, cand_bin, rounds, rng),
                args.rounds,
                args.max_rounds,
                args.max_ratio,
                args.fail_ratio,
                rng,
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
            "load_1m": load_avg,
            "warmups": args.warmups,
            "max_ratio": args.max_ratio,
            "fail_ratio": args.fail_ratio,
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
        if os.environ.get("GITHUB_ACTIONS") and result["status"] != "met":
            level = "error" if result["status"] == "failed" else "warning"
            print(f"::{level} title=Startup gate::{lines[name]}")
        else:
            print(lines[name])
    failed = any(result["status"] == "failed" for result in workload_results.values())
    return 1 if failed else 0


def main() -> int:
    try:
        return run()
    except (SetupError, OSError, subprocess.SubprocessError) as error:
        print(f"startup gate did not measure: {error}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
