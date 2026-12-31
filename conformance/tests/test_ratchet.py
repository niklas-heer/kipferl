"""Lose something between two commits of a small repository, and expect the ratchet to notice."""

import json
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest import mock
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
        done = self.run_tool("ratchet", "--base", "main~1", "--no-cache", "--runtime", self.runtime.source, "--kipferl", self.cli, "--core-runtime", self.runtime.source)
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

    def test_lose_a_mode(self):
        """Each edit leaves the raw mode green. The status is measured here, so the edit itself must lead to the message."""
        name = "pathlib.Path.joinpath.joins-parts"
        self.measure("area/join", JOIN)
        self.assertEqual(self.status["behaviours"][name]["modes"], {"run": "pass", "built": "pass"})
        self.commit("every mode")
        known = "# known-failure[{}]: this mode does not do it yet\n# known-signature[{}]: {}\nfrom"
        edits = {
            "modes: raw": ("# modes: raw\nfrom", {("run", "not tested"), ("built", "not tested")}),
            "known-failure[built]": (known.format("built", "built", "stdout: x"), {("built", "fail")}),
            "known-failure[run]": (known.format("run", "run", "stdout: x"), {("run", "fail")}),
        }
        for title, (header, lost) in edits.items():
            with self.subTest(title):
                broken = title.partition("[")[2].strip("]")
                self.measure("area/join", JOIN.replace("from", header, 1), broken)
                self.commit(title)
                output = self.ratchet()
                for mode, word in lost:
                    self.assertIn(f"{name} passed at main~1 and is now {word} [{mode}, full]", output)
                self.assertEqual(output.count(f"{name} passed at"), len(lost), output)
                self.git("reset", "-q", "--soft", "main~1")

    def measure(self, name: str, text: str, broken: str = "") -> None:
        """Write the case and put what it proves into the status. `broken` names a mode whose program prints something else."""
        from harness import runner, status
        from harness.case import parse

        self.write_case(name, text)
        case = parse(text.encode(), self.root / f"conformance/cases/{name}.py", name)
        cli = Path(self.cli)
        wrong = cli.with_name("wrong-cli")
        wrong.write_text(cli.read_text().replace("run) shift; exec", "run) shift; echo x; exec").replace("nexec", "necho x; exec"))
        wrong.chmod(0o755)
        runtimes = [self.runtime, *(runner.Runtime(None, str(wrong if mode == broken else cli), mode) for mode in ("run", "built"))]
        if case.known:
            for tags, known in case.known.items():
                results = runner.run_all([case], next(runtime for runtime in runtimes if runtime.mode in tags), self.baseline, 1)
                known.signature = results[0].signature
        behaviours, cases, _ = status.run_cases([case], runtimes, self.baseline, 1)
        self.status["behaviours"].update(behaviours)
        self.status["cases"].update(cases)

    def test_edit_the_body_of_a_known_failure(self):
        """The case fails in one mode and proves something in another. An edit may not take that away unseen."""
        behaviour = "subprocess.CompletedProcess.stdout.holds-bytes"
        known = "# known-failure[raw]: run() returns a dict here\n# known-signature[raw]: AttributeError: x\n"
        listed = {"raw": {"reason": "run() returns a dict here", "fails_as": "AttributeError: x"}}
        self.write_case("area/out", STDOUT.replace("\nimport", f"\n{known}import", 1))
        self.status["behaviours"][behaviour] = {"case": "area/out", "results": {"full": "fail"}, "modes": {"run": "fail", "built": "pass"}}
        self.status["cases"]["area/out"] = {"sha256": self.fingerprint("area/out"), "behaviours": [behaviour], "known_failures": listed}
        self.commit("known")
        self.write_case("area/out", STDOUT.replace("\nimport", f"\n{known}import", 1).replace(".stdout)", ' and b"x")'))
        self.status["cases"]["area/out"] = {"sha256": self.fingerprint("area/out"), "behaviours": [behaviour], "known_failures": listed}
        self.commit("weak")
        output = self.ratchet()
        self.assertRegex(output, r"area/out was edited, and its text from main~1 fails now, so the edit weakened it.*\[built, full\]")
        self.assertRegex(output, r"area/out was edited, and its text from main~1 fails in a new way, but the reason is the old one.*\[raw, full\]")

    def test_the_old_text_must_take_the_same_path(self):
        behaviour = "subprocess.run.returns-an-object"
        old = f'''# behaviour: {behaviour}
import subprocess

done = subprocess.run(["printf", "x"], capture_output=True)
print(done.stdout if hasattr(done, "stdout") else done["stdout"])
'''
        self.write_case("area/path", old)
        self.status["behaviours"][behaviour] = {"case": "area/path", "results": {"full": "pass"}}
        self.status["cases"]["area/path"] = {"sha256": self.fingerprint("area/path"), "behaviours": [behaviour]}
        self.commit("old")
        self.write_case("area/path", old.replace("print(", "print(0, "))
        self.status["cases"]["area/path"]["sha256"] = self.fingerprint("area/path")
        self.commit("new")
        self.assertIn("so the edit weakened it: the output matches, but Kipferl takes another path", self.ratchet())

    def test_a_release_is_compared_with_the_one_before(self):
        self.git("tag", "v0.1.0")
        self.status["behaviours"]["pathlib.Path.joinpath.joins-parts"]["results"]["full"] = "fail"
        self.commit("worse")
        self.git("tag", "v0.2.0")
        done = self.run_tool("ratchet", "--runtime", self.runtime.source)
        self.assertIn("compared with v0.1.0", done.stdout)
        self.assertIn("passed at v0.1.0 and is now fail", done.stdout)

    def test_change_the_harness_together_with_the_runtime(self):
        with (self.root / "conformance/harness/lint.py").open("a") as file:
            file.write("\n\ndef check(case):\n    return []\n")
        (self.root / "crates/lib.rs").write_text("// two\n")
        self.commit("both")
        output = self.ratchet()
        self.assertIn("changes the conformance harness, or the condition of a known failure, together with the runtime", output)
        self.assertIn("Send that change on its own", output)

    def test_weaken_a_warning_together_with_the_runtime(self):
        """#88 gave 49 old differences a condition together with the runtime, and `kipferl check` stopped to name them."""
        from harness.ratchet import weaker_warnings

        known = "# behaviour: json.loads.reads-numbers\n# known-failure: the numbers of this module are too small\n# known-signature: {}\n{}import json\n"
        plain, when, words = known.format("E: a", ""), "# known-when: the text has a really large number\n", "# known-words: big\n"
        with_when, with_both = known.format("E: a", when), known.format("E: a", when + words)
        full = "# profiles: full\n" + with_when
        tagged = lambda source, tag: re.sub(r"# (known-\w+):", rf"# \1[{tag}]:", source)
        built = "# known-failure[built]: a built app has no such numbers\n# known-signature[built]: E: {}\n# known-when[built]: the text has a really large number\nimport"
        weaker = ["json.loads.reads-numbers"]
        for name, before, after, expected in (
            ("a condition comes", plain, with_when, weaker),
            ("another condition", with_when, with_when.replace("large", "small"), weaker),
            ("a word comes", with_when, with_both, weaker),
            ("nothing", with_both, with_both, []),
            ("the condition goes", with_both, plain, []),
            ("it fails in another way", plain, known.format("E: b", when), []),
            ("other runtimes fail in another way", plain, plain.replace("import", built.format("c")), []),
            ("a tag that says the same", full, tagged(full, "full"), []),
            ("a word behind a tag that says the same", full, tagged(full, "full").replace("import", "# known-words[full]: big\nimport"), weaker),
            ("a condition for some runtimes", plain, plain.replace("import", built.format("a")), weaker),
            ("a condition with a new profile", "# profiles: full\n" + plain, "# profiles: core\n" + with_when, weaker),
            ("a condition in a tag that never applies", full, full.replace("import", "# known-failure[core]: the numbers of this module are too small\n# known-signature[core]: E: a\n# known-when[core]: something else has to happen first\nimport"), []),
        ):
            with self.subTest(name):
                self.assertEqual(weaker_warnings([before.encode()], [after.encode()]), expected)
        self.assertEqual((weaker_warnings([None], [with_when.encode()]), weaker_warnings([plain.encode()], [None])), ([], []))
        self.assertEqual(weaker_warnings([plain.encode(), None], [None, with_when.encode()]), weaker, "the case moved")

        self.write_case("area/json", plain)
        self.commit("a known failure")
        self.write_case("area/json", with_when)
        self.commit("the condition alone")
        self.assertNotIn("condition of a known failure", self.ratchet())
        self.write_case("area/json", with_both)
        (self.root / "crates/lib.rs").write_text("// two\n")
        self.commit("both")
        self.assertIn("this branch changes the conformance harness, or the condition of a known failure, and the runtime", self.ratchet())
        self.git("reset", "-q", "--hard", "HEAD~1")
        (self.root / "conformance/cases/area/json.py").unlink()
        self.write_case("area/moved", with_both)
        (self.root / "crates/lib.rs").write_text("// two\n")
        self.commit("both, and the case moves")
        self.assertIn("this branch changes the conformance harness, or the condition of a known failure, and the runtime", self.ratchet())

    def test_lose_a_script_or_fuzz_worse(self):
        self.status["corpus"]["hello"]["passes"] = False
        self.status["fuzz"]["builtins.str.upper"]["different"] = 2
        del self.status["symbols"]["os.sep"]
        self.commit("worse")
        output = self.ratchet()
        self.assertIn("corpus script hello passed", output)
        self.assertIn("random expressions differ more often", output)
        self.assertIn("the inventory lost 1 names", output)

    def matrix(self, values: tuple[str, ...], program: str, name: str = "matrix.json") -> dict:
        """Give the repository a small generator, and measure a program with it."""
        generator = self.root / "conformance/harness/matrix.py"
        generator.write_text((SOURCE / "conformance/harness/matrix.py").read_text() + f"\n\ndef tables(surface):\n    return [Table('x + y', ({values}, {values}), 'operators'), Table('bool(x)', ({values},), 'uses')]\n")
        (self.root / "conformance/surface").mkdir(exist_ok=True)
        (self.root / "conformance/surface/cpython-3.12-linux.json").write_text("{}\n")
        result = Path(self.folder.name) / name
        done = self.run_tool("matrix", "--runtime", program, "--json", str(result))
        self.assertEqual(done.returncode, 0, done.stderr)
        return json.loads(result.read_text())

    def broken_tuples(self) -> str:
        """CPython with a + that refuses tuples."""
        script = Path(self.folder.name) / "broken.py"
        script.write_text("import sys\ndef add(x, y):\n    if type(x) is type(y) is tuple: raise KeyError\n    return x + y\nsource = open(sys.argv[1]).read().replace('return (x + y)', 'return (add(x, y))')\nexec(source, {'__name__': '__main__', 'add': add})\n")
        program = Path(self.folder.name) / "broken"
        program.write_text(f'#!/bin/sh\nif [ "$1" = --version ]; then echo Kipferl runtime 0.0.1; exit; fi\nexec {self.python} {script} "$@"\n')
        program.chmod(0o755)
        return str(program)

    def test_the_matrix_loses_a_combination(self):
        both = ("(1,)", "2")
        self.status["matrix"] = self.matrix(both, self.python)
        self.commit("with a matrix")
        self.status["matrix"] = self.matrix(both, self.broken_tuples())
        self.commit("tuples cannot be joined")
        output = self.ratchet()
        self.assertIn("matrix/x + y: 1 combinations matched", output)
        self.assertIn("(1,) + (1,) differs now", output)

    def test_hide_a_lost_combination_by_changing_the_generator(self):
        self.status["matrix"] = self.matrix(("(1,)", "2"), self.python)
        self.commit("with a matrix")
        broken = self.broken_tuples()
        self.status["matrix"] = self.matrix(("2",), broken)
        self.commit("nobody tries tuples any more")
        with mock.patch.object(self.runtime, "source", broken):
            output = self.ratchet()
        self.assertIn("matrix/x + y tries fewer combinations", output)
        self.assertIn("(1,) + (1,) differs now", output)

    def test_change_the_generator_and_lose_nothing(self):
        self.status["matrix"] = self.matrix(("(1,)", "2"), self.python)
        self.commit("with a matrix")
        self.status["matrix"] = self.matrix(("(1,)", "2", "None"), self.python)
        self.commit("try more")
        self.assertIn("nothing was lost", self.ratchet())

    def test_change_the_corpus(self):
        (self.root / "conformance/corpus/hello/script.py").write_text('print("easier")\n')
        self.commit("silent")
        self.assertIn("differs from corpus.lock.json: hello", self.ratchet())

    def test_accept_one_version_of_a_corpus_script(self):
        script = self.root / "conformance/corpus/hello/script.py"
        script.write_text('print("newer")\n')
        self.run_tool("ratchet", "--lock-corpus")
        digest = json.loads((self.root / "conformance/corpus.lock.json").read_text())["scripts"]["hello"]
        (self.root / "conformance/retired.toml").write_text(f'[[retired]]\nname = "corpus/hello"\nsince = "1"\nsha256 = "{digest}"\nreason = "the script names a newer version"\n')
        self.commit("newer")
        self.assertIn("nothing was lost", self.ratchet())
        with self.subTest("the script must still pass"):
            self.status["corpus"]["hello"]["passes"] = False
            self.git("reset", "-q", "--soft", "main~1")
            self.commit("broken")
            self.assertIn("corpus script hello passed", self.ratchet())
        with self.subTest("another version needs its own reason"):
            self.status["corpus"]["hello"]["passes"] = True
            script.write_text('print("easier")\n')
            self.run_tool("ratchet", "--lock-corpus")
            self.git("reset", "-q", "--soft", "main~1")
            self.commit("easier")
            self.assertIn("corpus/hello changed since main~1 without a reason", self.ratchet())

    def test_only_a_corpus_script_has_accepted_versions(self):
        (self.root / "conformance/retired.toml").write_text('[[retired]]\nname = "pathlib.Path.joinpath"\nsince = "1"\nsha256 = "x"\nreason = "we agreed to drop this"\n')
        self.commit("retire")
        done = self.run_tool("ratchet", "--base", "main~1", "--no-cache", "--runtime", self.runtime.source, "--kipferl", self.cli)
        self.assertIn("only a corpus script can have a sha256", done.stderr)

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
