"""Inventory, claims, fuzzing and the known-failure list, each with an attempt to fool it."""

import random
import tempfile
import unittest
from pathlib import Path

from .support import HarnessTest  # First, because it makes `harness` importable.

from harness import claims, edit, fuzz, inventory, runner  # isort: skip
from harness.case import CaseError, parse
from harness.execute import Program, python_program

STATUS = {
    "python": "3.12.14",
    "evidence": [{"target": "linux-x86_64"}],
    "summary": {"behaviours": {"passing": 7, "failing": 3}, "corpus": {"passing": 1, "scripts": 50}},
}


class Inventory(HarnessTest):
    ENTRY = {"kind": "function", "signature": "(a, *, b=1)", "parameters": [["a", "POSITIONAL_OR_KEYWORD"], ["b", "KEYWORD_ONLY"]], "accepts": {"counts": [1], "keywords": ["a", "b"], "any_keyword": False}}

    def judge(self, definition: str) -> inventory.Judgement:
        surface = {"json": {"kind": "module"}, "json.f": self.ENTRY}
        # Only the definition differs between the runtimes, so CPython can play both.
        source = inventory.PRELUDE + f"import json\n{definition}\n" + inventory._probe_line("json.f", surface)
        _, lines = inventory.Host(python_program(self.python)).execute(source)
        import ast

        return inventory.judge_symbol("json.f", self.ENTRY, {what: ast.literal_eval(detail) for _, what, detail in lines})

    def test_same_signature(self):
        self.assertEqual(self.judge("json.f = lambda a, *, b=1: 0"), ("same", [], {}))

    def test_missing_keyword(self):
        self.assertEqual(self.judge("json.f = lambda a: 0"), ("different", ["rejects the keywords b"], {"rejected_keywords": ["b"]}))

    def test_swallow_every_keyword(self):
        self.assertIn("accepts keywords that do not exist", self.judge("json.f = lambda *a, **k: 0")[1])

    def test_a_placeholder_is_not_a_function(self):
        self.assertEqual(self.judge("json.f = None")[0], "different")

    def test_no_answer_is_unknown(self):
        self.assertEqual(inventory.judge_symbol("json.f", self.ENTRY, {})[0], "unknown")
        self.assertEqual(inventory.judge_symbol("json.f", self.ENTRY, {"crash": "signal:SIGSEGV"})[0], "unknown")

    def test_an_alias_is_not_its_own_exception(self):
        entry = {"kind": "class", "name": "JSONDecodeError", "bases": ["ValueError"], "signature": None, "parameters": []}
        self.assertEqual(inventory.judge_symbol("json.JSONDecodeError", entry, {"kind": "class", "name": "ValueError"})[0], "different")


class Claims(unittest.TestCase):
    def find(self, text: str) -> list[str]:
        return claims.check_text("README.md", text, STATUS, [])

    def test_hand_written_claims(self):
        for text in (
            "Kipferl is fully compatible with CPython.",
            "Kipferl is **fully** compatible.",
            "Full CPython compatibility",
            "100% compatible",
            "100&#37; compatible",
            "1,725/1,725 available checks passing",
            "passes 812 of 812 behaviours",
            "Kipferl passes 9 behaviours that match",
            "98.7% parity with CPython",
            "a drop-in replacement for Python",
            "It runs all Python programs",
            "Kipferl is fully\ncompatible with Python",
            "not only fully compatible but fast",
            "Kipferl behaves exactly like CPython.",
            "It supports everything Python does.",
            "All standard-library modules are supported.",
            "Any Python script just works.",
            "Nine out of ten scripts run unchanged.",
            'label="compatibility checks" value="1,669 / 1,669"',
        ):
            self.assertTrue(self.find(text), text)

    def test_honest_text(self):
        for text in (
            "Kipferl is not fully compatible with CPython.",
            "We never claim full compatibility.",
            "Kipferl does not behave exactly like CPython.",
            "It works like a shell script and starts as fast.",
            "Kipferl 0.10 needs Python 3.12 only for its tests.",
            "The binary is 1.9 MB and starts in 5 ms, 60% faster than before.",
            'className="bg-amber-500/10 text-sm"> Partial check',
        ):
            self.assertEqual(self.find(text), [], text)

    def test_generated_block(self):
        good = f"<!-- conformance:summary -->\n{claims.summary_block(STATUS)}\n<!-- /conformance -->"
        self.assertEqual(self.find(good), [])
        self.assertIn("out of date", self.find(good.replace("passes 7", "passes 70"))[0])
        mdx = good.replace("<!-- ", "{/* ").replace(" -->", " */}")
        self.assertEqual(self.find(mdx), [])
        self.assertIn("unknown block", self.find(good.replace("conformance:summary", "conformance:marketing"))[0])

    def test_an_excuse_must_still_be_needed(self):
        excuse = {"file": "README.md", "text": "text that is long gone", "reason": "x"}
        self.assertIn("text that is gone", claims.check_text("README.md", "nothing", STATUS, [excuse])[0])

    def test_a_record_needs_its_correction(self):
        claim, correction = "Kipferl passes 1,669/1,669 compatibility checks.", "These old numbers are wrong, see the status."
        self.assertEqual(claims.check_record("old.md", f"{correction}\n{claim}", correction, STATUS), [])
        self.assertEqual(len(claims.check_record("old.md", f"{claim}\n{correction}", correction, STATUS)), 1)
        self.assertEqual(len(claims.check_record("old.md", claim, correction, STATUS)), 2)

    def test_every_markdown_file_is_checked(self):
        names = {path.relative_to(claims.ROOT).as_posix() for path in claims.files()}
        self.assertLessEqual({"README.md", "PLAN.md", "CHANGELOG.md", "benchmarks/results.md"}, names)
        self.assertFalse([name for name in names if name.startswith(("conformance/", "pocketpy/"))])

    def test_a_row_of_ratings_is_no_score(self):
        self.assertEqual(self.find("| 5/5/4/2 | Bundle the certificates that Python expects |"), [])


class Fuzz(HarnessTest):
    BROKEN = 'import sys\nsys.argv = sys.argv[1:]\nsource = open(sys.argv[0]).read().replace(".upper()", ".swapcase()")\nexec(compile(source, "case.py", "exec"))\n'

    def programs(self) -> tuple[Program, Program]:
        path = Path(self.folder.name) / "broken.py"
        path.write_text(self.BROKEN)
        return python_program(self.python), Program([self.python, "-B", str(path), "case.py"])

    def test_every_expression_is_valid(self):
        cpython, _ = self.programs()
        found = fuzz.fuzz(cpython, cpython, seed=random.randrange(10**6), count=250)
        self.assertEqual({name: entry["example"] for name, entry in found.items() if entry["different"]}, {})

    def test_find_shrink_and_write(self):
        cpython, broken = self.programs()
        items = [fuzz.Item("builtins.str.upper", "{0}.upper()", ("one TWO three",))]
        pair = fuzz.mismatches(cpython, broken, items)[0]
        item, pair = fuzz.shrink(cpython, broken, items[0], pair)
        self.assertRegex(item.source, r"^'[A-Z]'\.upper\(\)$")
        path = fuzz.write_case({"item": item, "example": {"cpython": pair[0]}}, item.symbol, Path(self.folder.name) / "found")
        case = parse(path.read_bytes(), path, "fuzz/one")
        self.assertEqual(self.baseline.examine(case)["problems"], [])

    def test_a_seed_repeats(self):
        first, second = fuzz.Generator(3), fuzz.Generator(3)
        self.assertEqual([first.item("re") for _ in range(50)], [second.item("re") for _ in range(50)])


class KnownFailures(HarnessTest):
    SOURCE = """
        # behaviour: subprocess.CompletedProcess.stdout.holds-bytes
        import subprocess
        print(subprocess.run(["printf", "x"], capture_output=True).stdout)
    """

    def recorded(self, signature: str | None = None):
        case = self.case(self.SOURCE)
        case.path = Path(self.folder.name) / "known.py"
        first = runner.judge(case, self.runtime, self.baseline)
        edit.record_known(case, "run() returns a dict", signature or first.signature)
        return parse(case.path.read_bytes(), case.path, "area/known"), case

    def test_recording_does_not_change_the_fingerprint(self):
        known, original = self.recorded()
        self.assertEqual(known.fingerprint(), original.fingerprint())
        self.assertEqual(runner.judge(known, self.runtime, self.baseline).outcome, "known")

    def test_recording_does_not_move_a_line_number(self):
        text = "# behaviour: runtime.traceback.names-the-line\n# known-failure: one two\n# known-signature: x\nraise ValueError(1)\n"
        case = parse(text.encode(), Path("p.py"), "area/p")
        self.assertEqual(case.program, b"# behaviour: runtime.traceback.names-the-line\nraise ValueError(1)\n")
        self.assertEqual(case.hidden_lines, 2)
        self.assertIn('case.py", line 2,', self.baseline.observe(case)[0].stderr)

    def test_another_failure_is_not_the_known_one(self):
        known, _ = self.recorded("TypeError: something else")
        self.assertEqual(runner.judge(known, self.runtime, self.baseline).outcome, "changed")

    def test_a_pass_must_be_promoted(self):
        text = "# behaviour: os.path.join.joins-parts\n# known-failure: broken\n# known-signature: x\nimport os.path\nprint(os.path.join('a', 'b'))\n"
        case = parse(text.encode(), Path(self.folder.name) / "p.py", "area/p")
        self.assertEqual(runner.judge(case, self.runtime, self.baseline).outcome, "unexpected-pass")
        edit.promote(case)
        self.assertNotIn("known", case.path.read_text())

    def test_a_reason_is_required(self):
        with self.assertRaises(CaseError):
            parse(b"# behaviour: os.path.join.joins-parts\n# known-signature: x\n", Path("p.py"), "area/p")


if __name__ == "__main__":
    unittest.main()
