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


def compare(ratio: float, noise: float, seed: int = 1, recorded: float | None = None) -> dict:
    return gate.compare(
        noisy_rounds(ratio, noise, seed), 40, 320, LIMIT, 0.36, random.Random(seed), recorded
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


    def test_three_times_slower_than_recorded_fails_although_the_goal_is_met(self) -> None:
        result = compare(0.24, 0.1, recorded=0.08 * 1.4)
        self.assertEqual((result["status"], result["recorded_status"]), ("met", "failed"))
        self.assertEqual(gate.worst(result), "failed")
        self.assertIn("SLOWER THAN RECORDED", gate.describe("cli", result, LIMIT))
        kept = compare(0.08, 0.1, recorded=0.08 * 1.4)
        self.assertEqual((gate.worst(kept), kept["rounds"]), ("met", 40))

    def test_a_target_without_a_recorded_speed_is_never_reported_as_met(self) -> None:
        result = compare(0.08, 0.1)
        self.assertEqual((result["status"], gate.worst(result)), ("met", "unclear"))
        self.assertIn("no speed is recorded", gate.describe("cli", result, LIMIT))

    def test_several_looks_do_not_raise_the_error(self) -> None:
        """A program exactly at the limit is called too slow by chance in at most 2.5% of all gates."""
        self.assertEqual([gate.looks(*pair) for pair in ((40, 320), (40, 40), (40, 100))], [4, 1, 3])
        gates, wrong = 200, 0
        with mock.patch.object(gate, "BOOTSTRAP_RESAMPLES", 400):
            for seed in range(gates):
                rng = random.Random(seed)
                found = gate.compare(
                    noisy_rounds(LIMIT, 0.15, seed), 10, 80, LIMIT, 9, rng
                )
                wrong += found["status"] == "failed"
        # 2.5% are 5 of 200. With 95% at each look it would be about 14.
        self.assertLessEqual(wrong, 9)

    def test_no_more_rounds_than_time_allows(self) -> None:
        def slow(rounds: int) -> list[tuple[float, float]]:
            clock[0] += rounds
            return noisy_rounds(LIMIT, 0.3)(rounds)

        clock = [0.0]
        with mock.patch.object(gate.time, "monotonic", lambda: clock[0]):
            result = gate.compare(
                slow, 40, 320, LIMIT, 9, random.Random(1), None, max_seconds=90
            )
        self.assertEqual((result["rounds"], result["status"]), (80, "unclear"))


class SystemStart(unittest.TestCase):
    """macOS takes a large part of each start for itself."""

    def test_the_time_of_an_empty_program_is_taken_off_both_medians(self) -> None:
        self.assertAlmostEqual(gate.median_ratio([(10, 5)] * 3), 0.5)
        self.assertAlmostEqual(gate.median_ratio([(10, 5, 4)] * 3), 1 / 6)
        self.assertEqual(gate.median_ratio([(10, 3, 4)] * 3), 0)

    def test_an_empty_program_as_slow_as_the_baseline_is_no_measurement(self) -> None:
        with self.assertRaises(gate.SetupError):
            gate.compare(lambda rounds: [(4, 3, 4)] * rounds, 8, 8, LIMIT, 0.36, random.Random(1))

    def test_a_program_without_the_goal_must_still_keep_its_recorded_speed(self) -> None:
        for ratio, verdict in ((0.5, "met"), (0.9, "failed")):
            with self.subTest(ratio=ratio):
                result = gate.compare(
                    noisy_rounds(ratio, 0.05), 40, 320, None, 0.36, random.Random(1), 0.7
                )
                self.assertEqual((result["status"], gate.worst(result)), ("none", verdict))
                self.assertIn("no goal for this program", gate.describe("cli", result, LIMIT))
        unknown = gate.compare(noisy_rounds(0.5, 0.05), 40, 320, None, 0.36, random.Random(1))
        self.assertEqual(gate.worst(unknown), "unclear")

    def test_only_macos_has_these_rules_and_keeps_the_goal_for_two_programs(self) -> None:
        for arch in ("x86_64", "aarch64"):
            self.assertEqual(gate.target_rules(gate.RECORDED, f"macos-{arch}"), (True, {"hi", "full"}))
            self.assertEqual(
                gate.target_rules(gate.RECORDED, f"linux-{arch}"), (False, set(gate.EXPECTED_OUTPUT))
            )

    def test_a_wrong_name_in_the_goal_is_refused(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "speed.json"
            for goal in (["hallo"], []):
                path.write_text(json.dumps({"targets": {"t": {"goal": goal}}}))
                with self.assertRaises(gate.SetupError):
                    gate.target_rules(path, "t")


class Recorded(unittest.TestCase):
    def test_the_file_names_known_targets_and_workloads(self) -> None:
        stored = json.loads(gate.RECORDED.read_text())
        self.assertLessEqual(set(stored["targets"]), {
            f"{system}-{arch}" for system in ("linux", "macos") for arch in ("x86_64", "aarch64")
        })
        for target, entry in stored["targets"].items():
            limits = gate.recorded_limits(gate.RECORDED, target)
            self.assertEqual(set(limits), set(gate.EXPECTED_OUTPUT))
            for name, limit in limits.items():
                self.assertAlmostEqual(limit, entry["ratios"][name] * stored["allowed_factor"])
        self.assertEqual(gate.recorded_limits(gate.RECORDED, "plan9-mips"), {})


class Download(unittest.TestCase):
    def test_try_again_after_a_network_error_but_not_after_a_missing_file(self) -> None:
        error = gate.urllib.request.HTTPError
        for failures, tries, works in (
            ([OSError("reset")], 2, True),
            ([error("u", 503, "busy", {}, None)] * 3, 4, True),
            ([OSError("reset")] * 9, gate.DOWNLOAD_TRIES, False),
            ([error("u", 404, "gone", {}, None)], 1, False),
        ):
            answers = mock.Mock(side_effect=[*failures, io.BytesIO(b"binary")])
            with (
                self.subTest(failures=failures),
                mock.patch.object(gate.urllib.request, "urlopen", answers),
                mock.patch.object(gate.time, "sleep"),
                mock.patch("sys.stderr"),
            ):
                if works:
                    self.assertEqual(gate.fetch("u", 1), b"binary")
                else:
                    self.assertRaises(gate.SetupError, gate.fetch, "u", 1)
                self.assertEqual(answers.call_count, tries)

    def test_a_kept_download_is_used_again_and_checked(self) -> None:
        digest = hashlib.sha256(b"binary").hexdigest()
        with tempfile.TemporaryDirectory() as directory:
            kept = Path(directory)
            (kept / "kipferl-v0.9.7").write_bytes(b"binary")
            (kept / "kipferl-v0.9.7.sha256").write_text(digest)
            with mock.patch.object(gate.urllib.request, "urlopen", side_effect=AssertionError):
                path = gate.download_release_kipferl("v0.9.7", kept)
                self.assertEqual(path.read_bytes(), b"binary")
                path.write_bytes(b"other")
                with self.assertRaises(gate.SetupError):
                    gate.download_release_kipferl("v0.9.7", kept)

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


class Measure(unittest.TestCase):
    def test_the_time_limit_does_not_change_the_measured_time(self) -> None:
        """Polling for the end of the program would round 20 ms up to 31 ms."""
        with tempfile.TemporaryDirectory() as directory:
            program, other = Path(directory) / "a", Path(directory) / "b"
            for path in (program, other):
                path.write_text("#!/bin/sh\nsleep 0.018\n")
                path.chmod(0o755)
            pairs = gate.measure([program, other], 15, random.Random(1), timeout=5)
        fastest = min(min(pair) for pair in pairs)
        self.assertGreater(fastest, 18)
        self.assertLess(fastest, 28)


class WholeProgram(unittest.TestCase):
    """Run the script on small shell programs with a known difference."""

    def run_gate(self, candidate_delay: str, output: str | None = None, *options: str):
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
                 "--rounds", "8", "--max-rounds", "8", "--warmups", "1", "--json", str(report), *options],
                capture_output=True,
                text=True,
                env={**os.environ, "GITHUB_ACTIONS": "true", "GITHUB_STEP_SUMMARY": str(summary)},
            )
            report_data = {}
            statuses = {}
            if report.exists():
                report_data = json.loads(report.read_text())
                workloads = report_data["workloads"]
                statuses = {name: item["status"] for name, item in workloads.items()}
            return completed, statuses, summary.read_text() if summary.exists() else "", report_data

    def test_a_slow_candidate_fails(self) -> None:
        completed, statuses, summary, report = self.run_gate("0.06")
        self.assertEqual(completed.returncode, 1, completed.stderr)
        self.assertEqual(statuses, dict.fromkeys(gate.EXPECTED_OUTPUT, "failed"))
        self.assertIn("::error title=Startup gate::hi", completed.stdout)
        self.assertIn("TOO SLOW", summary)
        native = report.get("native_baseline", {})
        self.assertIn("true", native)
        self.assertGreater(native["true"]["median_ms"], 0)
        self.assertEqual(native["true"]["rounds"], 8)

    def test_the_rules_of_a_target_reach_the_verdict(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            speed = Path(directory) / "speed.json"
            speed.write_text(json.dumps({"allowed_factor": 1.4, "targets": {
                "-".join(gate.target_triple()): {
                    "without_system_start": True, "goal": ["hi", "full"],
                    "ratios": dict.fromkeys(gate.EXPECTED_OUTPUT, 0.9),
                }
            }}))
            completed, statuses, summary, report = self.run_gate(
                "0.06", None, "--recorded", str(speed)
            )
        self.assertEqual(completed.returncode, 1, completed.stderr)
        self.assertEqual(statuses, {"hi": "failed", "cli": "none", "full": "failed"})
        self.assertIn("of an empty program", summary)
        self.assertTrue(report["without_system_start"])
        self.assertEqual({len(times) for times in report["workloads"]["hi"]["samples_ms"]}, {3})

    def test_a_program_that_hangs_ends_the_gate(self) -> None:
        completed, statuses, _, _ = self.run_gate("2", None, "--timeout", "0.5")
        self.assertEqual((completed.returncode, statuses), (2, {}))
        self.assertIn("timed out after 0.5 seconds", completed.stderr)

    def test_a_program_with_wrong_output_is_not_measured(self) -> None:
        completed, statuses, _, _ = self.run_gate("0", output="wrong")
        self.assertEqual((completed.returncode, statuses), (2, {}))
        self.assertIn("did not measure", completed.stderr)

    def test_build_programs_isolates_home_and_cache_env(self) -> None:
        captured: list[dict[str, str]] = []

        def fake_run(cmd, *, check, env, stdout, timeout):
            captured.append(dict(env))
            return subprocess.CompletedProcess(cmd, 0)

        dirty = {
            **os.environ,
            "KIPFERL_RUNTIME_DIR": "/stale/rt",
            "KIPFERL_RUNTIME_CACHE_DIR": "/stale/rt-cache",
            "KIPFERL_CACHE_DIR": "/stale/cache",
            "XDG_CACHE_HOME": "/stale/xdg",
        }
        with (
            tempfile.TemporaryDirectory() as directory,
            mock.patch.dict(os.environ, dirty, clear=True),
            mock.patch.object(gate.subprocess, "run", side_effect=fake_run),
        ):
            root = Path(directory)
            gate.build_programs(root / "kipferl", root, "candidate")
            expected_home = root / "candidate-home"
            self.assertTrue(expected_home.is_dir())
            self.assertEqual(len(captured), len(gate.EXPECTED_OUTPUT))
            for env in captured:
                self.assertEqual(env["HOME"], str(expected_home))
                for var in (
                    "KIPFERL_RUNTIME_DIR",
                    "KIPFERL_RUNTIME_CACHE_DIR",
                    "KIPFERL_CACHE_DIR",
                    "XDG_CACHE_HOME",
                ):
                    self.assertNotIn(var, env)


if __name__ == "__main__":
    unittest.main()
