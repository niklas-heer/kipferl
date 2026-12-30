#!/usr/bin/env python3
"""Interleaved startup regression gate against the Kipferl 0.9.7 baseline.

Runs on Linux and macOS CI runners. Compares built `hi` (hello-world) and
`cli` (argparse + json + subprocess + pathlib) executables against the 0.9.7
baseline in randomized interleaved rounds on the same host, and fails if
candidate_median / baseline_median exceeds `--max-ratio` (default: 1/3).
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
import tarfile
import tempfile
import time
import urllib.request
from pathlib import Path

BENCH_DIR = Path(__file__).resolve().parent
HI_SCRIPT = BENCH_DIR / "startup_hi.py"
CLI_SCRIPT = BENCH_DIR / "startup_cli.py"
EXPECTED_OUTPUT = {
    "hi": b"hi\n",
    "cli": b'{"n": "x"}\n',
}


def target_triple() -> tuple[str, str]:
    system = {"Darwin": "macos", "Linux": "linux"}.get(platform.system())
    arch = {
        "arm64": "aarch64",
        "aarch64": "aarch64",
        "x86_64": "x86_64",
        "AMD64": "x86_64",
    }.get(platform.machine())
    if not system or not arch:
        raise SystemExit(
            f"Unsupported host platform: {platform.system()} {platform.machine()}"
        )
    return system, arch


def download_release_kipferl(tag: str, dest_dir: Path) -> Path:
    system, arch = target_triple()
    archive_name = f"kipferl-{system}-{arch}.tar.gz"
    base_url = f"https://github.com/niklas-heer/kipferl/releases/download/{tag}"
    checksum_url = f"{base_url}/{archive_name}.sha256"
    archive_url = f"{base_url}/{archive_name}"

    with urllib.request.urlopen(checksum_url, timeout=30) as response:
        expected_hex = response.read().decode("utf-8").strip().split()[0]
    archive_path = dest_dir / archive_name
    with urllib.request.urlopen(archive_url, timeout=120) as response:
        archive_bytes = response.read()
    actual_hex = hashlib.sha256(archive_bytes).hexdigest()
    if actual_hex != expected_hex:
        raise SystemExit(
            f"Checksum mismatch for {archive_name}: expected {expected_hex}, got {actual_hex}"
        )
    archive_path.write_bytes(archive_bytes)
    with tarfile.open(archive_path, "r:gz") as archive:
        for member in archive.getmembers():
            if Path(member.name).name == "kipferl" and member.isfile():
                extracted = dest_dir / f"kipferl-{tag}"
                source = archive.extractfile(member)
                if source is None:
                    raise SystemExit("Failed to extract kipferl binary from release archive")
                extracted.write_bytes(source.read())
                extracted.chmod(0o755)
                return extracted
    raise SystemExit(f"Release archive {archive_name} did not contain a kipferl binary")


def build_pair(
    kipferl_bin: Path,
    out_dir: Path,
    prefix: str,
    runtime_dir: Path | None = None,
) -> tuple[Path, Path]:
    env = os.environ.copy()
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
        raise SystemExit(
            f"{label} ({binary}) stdout mismatch: expected {expected!r}, got {completed.stdout!r}"
        )


def benchmark_pair(
    baseline: Path,
    candidate: Path,
    rounds: int,
    warmups: int,
    seed: int,
) -> dict[str, dict[str, float | int]]:
    rng = random.Random(seed)
    items = [("baseline", baseline), ("candidate", candidate)]
    samples: dict[str, list[float]] = {"baseline": [], "candidate": []}

    for step in range(rounds + warmups):
        order = items[:]
        rng.shuffle(order)
        for label, binary in order:
            start = time.perf_counter_ns()
            subprocess.run([str(binary)], stdout=subprocess.DEVNULL, check=True)
            elapsed_ms = (time.perf_counter_ns() - start) / 1_000_000.0
            if step >= warmups:
                samples[label].append(elapsed_ms)

    summary: dict[str, dict[str, float | int]] = {}
    for label, binary in items:
        values = sorted(samples[label])
        p10_index = max(0, min(len(values) - 1, len(values) // 10))
        summary[label] = {
            "median_ms": statistics.median(values),
            "p10_ms": values[p10_index],
            "min_ms": values[0],
            "size_bytes": binary.stat().st_size,
        }
    return summary


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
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
    parser.add_argument("--rounds", type=int, default=40)
    parser.add_argument("--warmups", type=int, default=5)
    parser.add_argument("--seed", type=int, default=42)
    parser.add_argument(
        "--max-ratio",
        type=float,
        default=1.0 / 3.0,
        help="Maximum allowed candidate_median / baseline_median ratio (default: 1/3)",
    )
    parser.add_argument("--json", type=Path, help="Optional path to write JSON report")
    args = parser.parse_args()

    if args.rounds < 1:
        parser.error("--rounds must be positive")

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
        else:
            parser.error("Specify --candidate-hi/--candidate-cli or --candidate-kipferl")

        workloads = [
            ("hi", base_hi, cand_hi),
            ("cli", base_cli, cand_cli),
        ]
        for name, base_bin, cand_bin in workloads:
            verify_output(base_bin, EXPECTED_OUTPUT[name], f"baseline {name}")
            verify_output(cand_bin, EXPECTED_OUTPUT[name], f"candidate {name}")

        load_avg = os.getloadavg()[0] if hasattr(os, "getloadavg") else None
        report: dict[str, object] = {
            "host": platform.platform(),
            "load_1m": load_avg,
            "rounds": args.rounds,
            "warmups": args.warmups,
            "max_ratio": args.max_ratio,
            "workloads": {},
        }

        print(
            f"Host: {platform.platform()}  load={load_avg:.2f}"
            if load_avg is not None
            else f"Host: {platform.platform()}"
        )
        print(
            f"Rounds: {args.rounds} (+{args.warmups} warmups, interleaved)  "
            f"Gate: candidate/baseline <= {args.max_ratio:.4f} (>= {1.0 / args.max_ratio:.2f}x)"
        )
        print()
        print(
            f"{'Workload':<8} {'Role':<10} {'Median':>8} {'p10':>8} {'Min':>8} {'Size':>10} {'Ratio':>8} {'Speedup':>8}"
        )

        failed = False
        for name, base_bin, cand_bin in workloads:
            result = benchmark_pair(
                base_bin, cand_bin, args.rounds, args.warmups, args.seed
            )
            base_m = float(result["baseline"]["median_ms"])
            cand_m = float(result["candidate"]["median_ms"])
            ratio = cand_m / base_m
            speedup = base_m / cand_m
            passed = ratio <= args.max_ratio
            if not passed:
                failed = True

            result["ratio"] = ratio
            result["speedup"] = speedup
            result["passed"] = passed
            report["workloads"][name] = result  # type: ignore[index]

            for role in ("baseline", "candidate"):
                entry = result[role]
                r_str = f"{ratio:7.3f}" if role == "candidate" else "  1.000"
                s_str = f"{speedup:7.2f}x" if role == "candidate" else "  1.00x"
                print(
                    f"{name:<8} {role:<10} "
                    f"{float(entry['median_ms']):7.2f}ms "
                    f"{float(entry['p10_ms']):7.2f}ms "
                    f"{float(entry['min_ms']):7.2f}ms "
                    f"{int(entry['size_bytes']) // 1024:>7} KB "
                    f"{r_str} {s_str}"
                )

        if args.json:
            args.json.parent.mkdir(parents=True, exist_ok=True)
            args.json.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")

        print()
        if failed:
            print(
                f"FAIL: startup ratio exceeded {args.max_ratio:.4f} on one or more workloads",
                file=sys.stderr,
            )
            return 1
        print("PASS: all workloads meet the <= 1/3 startup ratio gate")
        return 0


if __name__ == "__main__":
    raise SystemExit(main())
