"""Lose something between two commits of a small repository, and expect the ratchet to notice."""

import json
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from .support import HarnessTest

SOURCE = Path(__file__).resolve().parents[2]
JOIN = """# behaviour: pathlib.Path.joinpath.joins-parts
from pathlib import Path

print(str(Path("a").joinpath("b")), str(Path("a").joinpath("/b")))
"""
STDOUT = """# behaviour: subprocess.CompletedProcess.stdout.holds-bytes
import subprocess

print(subprocess.run(["printf", "x"], capture_output=True).stdout)
"""


class Ratchet(HarnessTest):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name) / "repo"
        conformance = self.root / "conformance"
        shutil.copytree(SOURCE / "conformance/harness", conformance / "harness", ignore=shutil.ignore_patterns("__pycache__"))
        shutil.copy(SOURCE / "conformance/run.py", conformance)
        shutil.copy(SOURCE / "mise.toml", self.root)
        (self.root / "crates").mkdir()
        (self.root / "crates/lib.rs").write_text("// one\n")
        script = conformance / "corpus/hello"
        script.mkdir(parents=True)
        (script / "script.py").write_text('print("hello")\n')
        (script / "case.toml").write_text('[[run]]\nname = "plain"\nargv = []\n')
        shutil.copy(SOURCE / "conformance/corpus/validate.py", conformance / "corpus")
        self.git("init", "-q", "-b", "main")
        self.write_case("area/join", JOIN)
        self.status = {
            "behaviours": {"pathlib.Path.joinpath.joins-parts": {"case": "area/join", "results": {"full": "pass"}}},
            "symbols": {"pathlib.Path.joinpath": {"status": "verified"}, "os.sep": {"status": "untested"}},
            "cases": {"area/join": {"sha256": self.fingerprint("area/join"), "behaviours": ["pathlib.Path.joinpath.joins-parts"]}},
            "corpus": {"hello": {"passes": True, "sha256": "x"}},
            "fuzz": {"builtins.str.upper": {"tried": 10, "different": 1, "example": {"source": "x"}}},
        }
        self.run_tool("ratchet", "--lock-corpus")
        self.commit("base")

    def git(self, *arguments):
        subprocess.run(["git", "-C", str(self.root), "-c", "user.name=T", "-c", "user.email=t@example.com", *arguments], check=True, capture_output=True)

    def commit(self, message):
        (self.root / "conformance/status.json").write_text(json.dumps(self.status))
        self.git("add", ".")
        self.git("commit", "-q", "--allow-empty", "-m", message)

    def write_case(self, name, text):
        path = self.root / f"conformance/cases/{name}.py"
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)

    def fingerprint(self, name):
        from harness.case import parse

        path = self.root / f"conformance/cases/{name}.py"
        return parse(path.read_bytes(), path, name).fingerprint()

    def run_tool(self, *arguments):
        return subprocess.run([self.python, "-B", str(self.root / "conformance/run.py"), *arguments], capture_output=True, text=True, check=False)

    def ratchet(self):
        done = self.run_tool("ratchet", "--base", "main~1", "--no-cache", "--runtime", self.runtime.source)
        self.assertNotIn("Traceback", done.stderr, done.stderr)
        return done.stdout

    def test_nothing_changed(self):
        self.commit("same")
        self.assertIn("nothing was lost", self.ratchet())

    def test_delete_a_case(self):
        (self.root / "conformance/cases/area/join.py").unlink()
        self.status["behaviours"], self.status["cases"] = {}, {}
        self.status["symbols"]["pathlib.Path.joinpath"] = {"status": "untested"}
        self.commit("remove")
        output = self.ratchet()
        self.assertIn("joins-parts was removed", output)
        self.assertIn("was verified at main~1 and is now untested", output)

    def test_delete_a_case_with_a_public_reason(self):
        (self.root / "conformance/cases/area/join.py").unlink()
        self.status["behaviours"], self.status["cases"] = {}, {}
        (self.root / "conformance/retired.toml").write_text(
            "".join(f'[[retired]]\nname = "{name}"\nsince = "1"\nreason = "we agreed to drop this"\n' for name in ("pathlib.Path.joinpath.joins-parts", "pathlib.Path.joinpath"))
        )
        self.commit("retire")
        self.assertIn("nothing was lost", self.ratchet())

    def test_list_a_regression_as_a_known_failure(self):
        self.status["behaviours"]["pathlib.Path.joinpath.joins-parts"]["results"]["full"] = "fail"
        self.commit("known")
        self.assertIn("passed at main~1 and is now fail", self.ratchet())

    def test_edit_a_case_until_it_passes(self):
        # The old text needs CompletedProcess, which the test runtime does not have. The new text avoids it.
        self.write_case("area/out", STDOUT)
        behaviour = "subprocess.CompletedProcess.stdout.holds-bytes"
        self.status["behaviours"][behaviour] = {"case": "area/out", "results": {"full": "pass"}}
        self.status["cases"]["area/out"] = {"sha256": self.fingerprint("area/out"), "behaviours": [behaviour]}
        self.commit("strong")
        self.write_case("area/out", STDOUT.replace(".stdout)", ' and b"x")'))
        self.status["cases"]["area/out"]["sha256"] = self.fingerprint("area/out")
        self.commit("weak")
        self.assertIn("so the edit weakened it", self.ratchet())

    def test_fix_a_known_failure_by_weakening_its_case(self):
        behaviour = "subprocess.CompletedProcess.stdout.holds-bytes"
        known = "# known-failure: run() returns a dict\n# known-signature: AttributeError: x\n"
        self.write_case("area/out", STDOUT.replace("\nimport", f"\n{known}import", 1))
        self.status["behaviours"][behaviour] = {"case": "area/out", "results": {"full": "fail"}}
        self.status["cases"]["area/out"] = {"sha256": self.fingerprint("area/out"), "behaviours": [behaviour], "known_failures": {"all": {"reason": "r", "fails_as": "f"}}}
        self.commit("known")
        for name in ("area/out", "area/renamed"):
            with self.subTest(name):
                (self.root / "conformance/cases/area/out.py").unlink(missing_ok=True)
                self.write_case(name, STDOUT.replace(".stdout)", ' and b"x")'))
                self.status["behaviours"][behaviour] = {"case": name, "results": {"full": "pass"}}
                self.status["cases"].pop("area/out", None)
                self.status["cases"][name] = {"sha256": self.fingerprint(name), "behaviours": [behaviour]}
                self.git("reset", "-q", "--soft", "main" if name == "area/out" else "main~1")
                self.commit("weak")
                self.assertIn("so the edit weakened it", self.ratchet())

    def test_change_the_harness_together_with_the_runtime(self):
        with (self.root / "conformance/harness/lint.py").open("a") as file:
            file.write("\n\ndef check(case):\n    return []\n")
        (self.root / "crates/lib.rs").write_text("// two\n")
        self.commit("both")
        output = self.ratchet()
        self.assertIn("changes the conformance harness together with the runtime", output)
        self.assertIn("Send the harness change on its own", output)

    def test_lose_a_script_or_fuzz_worse(self):
        self.status["corpus"]["hello"]["passes"] = False
        self.status["fuzz"]["builtins.str.upper"]["different"] = 2
        del self.status["symbols"]["os.sep"]
        self.commit("worse")
        output = self.ratchet()
        self.assertIn("corpus script hello passed", output)
        self.assertIn("random expressions differ more often", output)
        self.assertIn("the inventory lost 1 names", output)

    def test_change_the_corpus(self):
        (self.root / "conformance/corpus/hello/script.py").write_text('print("easier")\n')
        self.commit("silent")
        self.assertIn("differs from corpus.lock.json: hello", self.ratchet())

    def test_change_the_corpus_together_with_the_runtime(self):
        (self.root / "conformance/corpus/hello/script.py").write_text('print("easier")\n')
        (self.root / "crates/lib.rs").write_text("// two\n")
        (self.root / "conformance/retired.toml").write_text('[[retired]]\nname = "corpus/hello"\nsince = "1"\nreason = "the script used a removed module"\n')
        self.run_tool("ratchet", "--lock-corpus")
        self.commit("both")
        output = self.ratchet()
        self.assertIn("together with the runtime", output)
        self.assertNotIn("without a reason", output)

    def test_the_failure_changed_but_the_reason_did_not(self):
        entry = self.status["cases"]["area/join"]
        entry["known_failures"] = {"all": {"reason": "no joinpath", "fails_as": "AttributeError: a"}}
        self.commit("one")
        entry["known_failures"]["all"]["fails_as"] = "TypeError: b"
        self.commit("two")
        self.assertIn("fails in a new way", self.ratchet())


if __name__ == "__main__":
    sys.exit(unittest.main())
