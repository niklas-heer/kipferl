"""Everything that the comparison leaves out, and proof of what it still sees.

Each normalisation hides something. These tests change the text next to the hidden part, and the change must count.
"""

import sys
import unittest
from pathlib import Path
from unittest import mock

from .support import HarnessTest  # First, because it makes `harness` importable.

from harness import case, compare, corpus, fuzz, matrix, matrix_compare, runner  # isort: skip
from harness.compare import Observation, normalise, signature
from harness.execute import Program, python_program

WORK = "/tmp/kfc-1/work"
ERROR = f"""before
Traceback (most recent call last):
  File "{WORK}/case.py", line 3, in read
    return data["a"]
           ~~~~^^^^^
KeyError: 'a'

The above exception was the direct cause of the following exception:

Traceback (most recent call last):
  File "{WORK}/case.py", line 9, in <module>
    read()
ValueError: no a
  in the file
after
"""


class Case(unittest.TestCase):
    def equal(self, volatile: list[str], one: str, two: str) -> bool:
        return not compare.compare(*(normalise(Observation("exit:1", "", text), volatile, WORK) for text in (one, two)))

    def test_nothing_is_replaced_without_a_declaration(self):
        for text in (ERROR, "<A object at 0x7f0000000001>", f"{WORK}/a", "error: Python execution failed\n"):
            self.assertEqual(normalise(Observation("exit:0", text, text), [], WORK), Observation("exit:0", text, text))

    def test_the_list_is_closed(self):
        """A new name needs a test here."""
        self.assertEqual(set(case.VOLATILE), {"traceback", "cwd", "address"})

    def test_traceback(self):
        same = lambda *change: self.equal(["traceback"], ERROR, ERROR.replace(*change))
        self.assertTrue(same("line 9, in <module>", "line 8"))
        self.assertTrue(same("           ~~~~^^^^^\n", ""))
        for change in [
            ("KeyError: 'a'", "KeyError: 'b'"), ("ValueError", "TypeError"), ("  in the file\n", ""), ("before\n", ""), ("after\n", "after\nmore\n"), ("direct cause", "cause"),
            (ERROR[ERROR.index("Traceback") : ERROR.rindex("Traceback")], ""), ("after\n", "after\nerror: Python execution failed\n"), ("Traceback (most recent call last)", "Traceback"),
            (f'  File "{WORK}/case.py", line 9, in <module>\n    read()\n', ""),
        ]:  # fmt: skip
            with self.subTest(change[0]):
                self.assertIn(change[0], ERROR)
                self.assertFalse(same(*change))

    def test_traceback_only_on_stderr(self):
        one, two = (normalise(Observation("exit:0", text, ""), ["traceback"], WORK) for text in (ERROR, ERROR.replace("line 9", "line 8")))
        self.assertTrue(compare.compare(one, two))

    def test_cwd(self):
        self.assertTrue(self.equal(["cwd"], f"{WORK}/a", "<cwd>/a"))
        for text in (f"{WORK}/b", "a", "./a", "/tmp/kfc-2/work/a", f"{WORK}//a"):
            self.assertFalse(self.equal(["cwd"], f"{WORK}/a", text), text)

    def test_address(self):
        self.assertTrue(self.equal(["address"], "<A object at 0x7f0000000001>", "<A object at 0x55d0c1>"))
        for one, two in [("0x7f0000000001", "0x7f0000000002"), ("<A at 0x7f0000000001>", "<B at 0x7f0000000001>"), ("<A at 0x7f0000000001>", "<A at 0x7F0000000001>"), ("<A at 0x7f0000000001>", "<A>"), ("at 0x1", "at 0x2")]:
            self.assertFalse(self.equal(["address"], one, two), one)


class Signature(unittest.TestCase):
    def signature(self, expected: str, actual: str, status: str = "exit:1") -> str:
        left, right = Observation("exit:1", "", expected), Observation(status, "", actual)
        return signature(compare.compare(left, right), right, WORK)

    def test_an_exception_that_both_raise_does_not_name_the_failure(self):
        other = self.signature(ERROR, ERROR.replace("line 9, in <module>", "line 9"))
        self.assertEqual(other, "stderr line 11: expected '  File \"<cwd>/case.py\", line 9, in <module>', got '  File \"<cwd>/case.py\", line 9'")
        self.assertNotEqual(other, self.signature(ERROR, ERROR.replace("           ~~~~^^^^^\n", "")))

    def test_another_exception_names_it(self):
        self.assertEqual(self.signature(ERROR, ERROR.replace("ValueError: no a", "TypeError: 1")), "TypeError: 1")
        self.assertEqual(self.signature("", ERROR), "ValueError: no a")


class KnownFailure(HarnessTest):
    KNOWN = "stdout line 1: expected '1', got 'case.py'"

    def same(self, mode: str, found: str, tags: tuple = ()) -> bool:
        known = case.Known("reason", self.KNOWN)
        item = case.Case(Path("a.py"), "a", b"", known={tags: known})
        return runner._same_gap(item, known, runner.Result("a", mode, "invalid", signature=found))

    def test_what_the_cli_may_change(self):
        self.assertTrue(self.same("run", self.KNOWN.replace("got 'case.py'", "got '<cwd>/case.py'")))
        self.assertTrue(self.same("built", "kipferl build failed: Error: unsupported import 'asyncio'"))

    def test_another_failure_is_another_failure(self):
        for mode in ("run", "built"):
            for found in ("stdout line 1: expected '1', got '2'", "TypeError: no", "exit:0 became timeout", "exit:0 became signal:SIGSEGV"):
                self.assertFalse(self.same(mode, found), found)
        self.assertFalse(self.same("raw", "kipferl build failed: x"))
        self.assertFalse(self.same("built", "kipferl build failed: x", ("built",)))


class Corpus(unittest.TestCase):
    def differences(self, streams: list[str], **change) -> list[str]:
        validate = corpus._validator()
        result = {"exit_code": 1, "stdout": "a\n", "stderr": "x\nKeyError: 1\n", "stderr_last_line": "KeyError: 1", "files": {"a": "1"}, "sqlite": {}, "archives": {}}
        return validate.differences(validate.Run("a", "b", [], compare=streams), result, result | change)

    def test_only_what_a_run_names_is_left_out(self):
        short = ["stdout", "stderr_last_line", "exit_code"]
        self.assertEqual(self.differences(short, stderr="y\nKeyError: 1\n"), [])
        self.assertEqual(self.differences(["stdout", "stderr", "exit_code"], stderr="y\nKeyError: 1\n"), ["stderr"])
        for change in ({"stderr_last_line": "KeyError: 2"}, {"stdout": "b\n"}, {"exit_code": 2}, {"files": {"a": "2"}}):
            self.assertEqual(self.differences(short, **change), list(change))

    def test_how_many_runs_leave_something_out(self):
        """A new exception has to appear here and in README.md."""
        validate = corpus._validator()
        runs = [run.compare for path in corpus.CORPUS.glob("*/case.toml") for run in validate.load_runs(path.parent)]
        self.assertEqual((runs.count(["stdout", "stderr_last_line", "exit_code"]), runs.count(["stdout", "exit_code"]), sum("stderr" not in run for run in runs)), (8, 3, 11))


class Fuzzer(HarnessTest):
    def test_a_line_on_stderr_is_no_longer_removed(self):
        noise = Program([sys.executable, "-c", "import sys; sys.exit('SyntaxError: x\\nerror: Python execution failed')", "case.py"])
        self.assertEqual(fuzz.evaluate(noise, [fuzz.Item("builtins.int", "int({0})", ("1",))]), ["?does not start: error: Python execution failed"])

    def test_only_a_slow_cpython_says_nothing(self):
        item = fuzz.Item("builtins.int", "int({0})", ("1",))
        for answers, found in [((["?timeout"], ["1"]), None), ((["1"], ["?timeout"]), ("1", "?timeout")), ((["1"], ["?no answer"]), ("1", "?no answer"))]:
            with mock.patch.object(fuzz, "evaluate", side_effect=answers):
                self.assertEqual(fuzz.mismatches(None, None, [item]), [found])


class Matrix(HarnessTest):
    def show(self, *calls: str) -> list[str]:
        table = matrix.Table("CALL", (calls,), "functions")
        return matrix.answers(python_program(self.python), [table], 1)[matrix.Row(0, 0)]

    def differ(self, one: str, two: str) -> bool:
        return matrix_compare.kind_of(*self.show(one, two)) is not None

    def test_what_still_counts(self):
        for one, two in [
            ("hex(2**62)", "hex(2**62 + 1)"), ("'at 0x' + 'a' * 5", "'at 0x' + 'b' * 5"), ("'a' * 5000", "'a' * 4999 + 'b'"), ("iter(range(40))", "iter(range(41))"),
            ("[1, 2]", "[2, 1]"), ("{1: 2, 3: 4}", "{3: 4, 1: 2}"), ("[[[[1]]]]", "[[[[2]]]]"), ("{1, 2}", "{1, 3}"), ("{1}", "frozenset({1})"), ("len", "None"), ("1", "True"), ("1", "1.0"),
            ("[].x", "[][0]"), ("''", "[][0]"),
        ]:  # fmt: skip
            with self.subTest(one):
                self.assertTrue(self.differ(one, two))

    def test_a_line_break_is_no_space(self):
        space: dict = {"PLAIN": ()}
        exec(matrix.PRELUDE, space)
        self.assertEqual(len({space["one_line"](text) for text in ("a\nb", "a b", "a\\nb", "a\x1fb", "a?b")}), 5)

    def test_what_does_not(self):
        for one, two in [("repr(Plain())", "repr(Plain())"), ("{1, 2}", "{2, 1}"), ("len", "func"), ("iter(range(51))", "iter(range(99))"), ("int('a')", "int('b')")]:
            with self.subTest(one):
                self.assertFalse(self.differ(one, two))

    def test_other_texts_are_counted(self):
        table = matrix.Table("CALL", (("int('a')", "[][0]", "1"),), "functions")
        python = matrix.answers(python_program(self.python), [table], 1)
        row = matrix.Row(0, 0)
        kipferl = {row: ["EValueError\x1dwrong", *python[row][1:]]}
        count, groups = matrix_compare.other_texts([table], python, kipferl)
        self.assertEqual((count, [len(items) for items in groups.values()]), (2, [1]))
        self.assertIn("Kipferl  ValueError wrong", "\n".join(matrix_compare.report_texts(count, groups, 5)))
        self.assertEqual(matrix_compare.compare([table], python, kipferl), [])


if __name__ == "__main__":
    unittest.main()
