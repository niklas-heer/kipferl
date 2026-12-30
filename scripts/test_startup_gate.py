from __future__ import annotations

import hashlib
import io
import json
import os
import random
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "benchmarks"))

import startup_gate as gate  # noqa: E402

LIMIT = 1 / 3


def noisy_rounds(ratio: float, noise: float, seed: int = 1):
    """Stand in for measuring: rounds of a program with a known true ratio."""
    rng = random.Random(seed)

    def run(rounds: int) -> list[tuple[float, float]]:
        return [
            (30 * rng.lognormvariate(0, noise), 30 * ratio * rng.lognormvariate(0, noise))
            for _ in range(rounds)
        ]

    return run


def compare(ratio: float, noise: float, seed: int = 1) -> dict:
    return gate.compare(
        noisy_rounds(ratio, noise, seed), 40, 320, LIMIT, 0.36, random.Random(seed)
    )


class Verdict(unittest.TestCase):
    def test_a_clear_result_needs_only_the_first_rounds(self) -> None:
        for ratio, status in ((0.2, "met"), (0.5, "failed"), (1.0, "failed")):
            with self.subTest(ratio=ratio):
                result = compare(ratio, 0.1)
                self.assertEqual((result["status"], result["rounds"]), (status, 40))

    def test_an_unclear_result_takes_all_rounds_and_is_not_met(self) -> None:
        result = compare(LIMIT, 0.3)
        self.assertEqual((result["status"], result["rounds"]), ("unclear", 320))
        text = gate.describe("cli", result, LIMIT)
        self.assertIn("95% interval", text)
        self.assertIn("not shown to be met", text)
        self.assertNotIn("target met", text)

    def test_the_verdict_follows_the_interval_and_the_ratio(self) -> None:
        for ratio, interval, status in (
            (0.30, (0.28, 0.33), "met"),
            (0.30, (0.28, 0.35), "unclear"),
            (0.35, (0.32, 0.38), "unclear"),
            (0.35, (0.34, 0.36), "failed"),
            (0.361, (0.10, 0.90), "failed"),
        ):
            with self.subTest(ratio=ratio, interval=interval):
                self.assertEqual(gate.judge(ratio, interval, LIMIT, 0.36), status)


class Download(unittest.TestCase):
    def download(self, checksum: str) -> bytes:
        def urlopen(url: str, timeout: int) -> io.BytesIO:
            self.assertNotIn(".tar.gz", url)
            return io.BytesIO(checksum.encode() if url.endswith(".sha256") else b"binary")

        with (
            tempfile.TemporaryDirectory() as directory,
            mock.patch.object(gate.urllib.request, "urlopen", urlopen),
        ):
            return gate.download_release_kipferl("v0.9.7", Path(directory)).read_bytes()

    def test_the_plain_binary_is_checked_against_its_checksum(self) -> None:
        digest = hashlib.sha256(b"binary").hexdigest()
        self.assertEqual(self.download(f"{digest}  kipferl"), b"binary")
        for wrong in ("0" * 64, ""):
            with self.assertRaises(gate.SetupError):
                self.download(wrong)


class WholeProgram(unittest.TestCase):
    """Run the script on small shell programs with a known difference."""

    def run_gate(self, candidate_delay: str, output: str | None = None):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            arguments = []
            for role, delay in (("baseline", "0.06"), ("candidate", candidate_delay)):
                for name, expected in gate.EXPECTED_OUTPUT.items():
                    text = expected.decode().strip()
                    if role == "candidate" and output is not None:
                        text = output
                    program = root / f"{role}-{name}"
                    program.write_text(f"#!/bin/sh\nsleep {delay}\necho '{text}'\n")
                    program.chmod(0o755)
                    arguments += [f"--{role}-{name}", str(program)]
            report, summary = root / "report.json", root / "summary.md"
            completed = subprocess.run(
                [sys.executable, str(ROOT / "benchmarks/startup_gate.py"), *arguments,
                 "--rounds", "8", "--max-rounds", "8", "--warmups", "1", "--json", str(report)],
                capture_output=True,
                text=True,
                env={**os.environ, "GITHUB_ACTIONS": "true", "GITHUB_STEP_SUMMARY": str(summary)},
            )
            statuses = {}
            if report.exists():
                workloads = json.loads(report.read_text())["workloads"]
                statuses = {name: item["status"] for name, item in workloads.items()}
            return completed, statuses, summary.read_text() if summary.exists() else ""

    def test_a_slow_candidate_fails(self) -> None:
        completed, statuses, summary = self.run_gate("0.06")
        self.assertEqual(completed.returncode, 1, completed.stderr)
        self.assertEqual(statuses, {"hi": "failed", "cli": "failed"})
        self.assertIn("::error title=Startup gate::hi", completed.stdout)
        self.assertIn("TOO SLOW", summary)

    def test_a_program_with_wrong_output_is_not_measured(self) -> None:
        completed, statuses, _ = self.run_gate("0", output="wrong")
        self.assertEqual((completed.returncode, statuses), (2, {}))
        self.assertIn("did not measure", completed.stderr)


if __name__ == "__main__":
    unittest.main()
