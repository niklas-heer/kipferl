"""Everything that the comparison leaves out, and proof of what it still sees.

Each normalisation hides something. These tests change the text next to the hidden part, and the change must count.
"""

import os
import sys
import tarfile
import tempfile
import unittest
import zipfile
from pathlib import Path
from unittest import mock

from .support import HarnessTest  # First, because it makes `harness` importable.

from harness import case, compare, corpus, fuzz, inventory, matrix, matrix_compare, matrix_status, runner, trace  # isort: skip
from harness.compare import Observation, normalise, signature
from harness.execute import Program, python_program, run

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


class Files(HarnessTest):
    def files(self, source: str) -> dict[str, str]:
        item = case.Case(Path("a.py"), "a", f"import os\n{source}\n".encode(), files={"a.txt": b"one"})
        return run(item, python_program(self.python))[0].files

    def test_the_time_and_a_write_of_the_same_content_do_not_count(self):
        self.assertEqual(self.files("os.utime('a.txt', (1, 1))"), {})
        self.assertEqual(self.files("open('a.txt', 'w').write('one')"), {})
        self.assertEqual(self.files("open('b', 'w').close(); os.utime('b', (1, 1))"), self.files("open('b', 'w').close()"))

    def test_a_locked_folder_does_not_stop_the_run(self):
        source = "import os\nos.makedirs('b/c/d'); open('b/c/d/e', 'w').close(); os.symlink('/', 'b/f'); os.chmod('b/c/d', 0); os.chmod('b/c', 0)\n"
        run(case.Case(Path("a.py"), "a", source.encode()), python_program(self.python), prefix=f"kfc-locked-{os.getpid()}-")
        self.assertEqual(list(Path(tempfile.gettempdir()).glob(f"kfc-locked-{os.getpid()}-*")), [])

    def test_everything_else_counts(self):
        seen = [self.files(source) for source in ("open('a.txt', 'w').write('two')", "os.chmod('a.txt', 0o600)", "os.remove('a.txt')", "os.rename('a.txt', 'b.txt')", "os.mkdir('b')", "os.symlink('a.txt', 'b')")]
        for index, files in enumerate(seen):
            self.assertTrue(files)
            self.assertNotIn(files, seen[:index])


class Threads(HarnessTest):
    POINTS = [(1, "one"), (2, "two"), (3, "three")]

    def test_only_the_order_is_free(self):
        self.assertEqual(trace.divergence(self.POINTS, [0, 1, 2], [2, 0, 1], True), "")
        for other in ([0, 1], [0, 1, 1], [0, 1, 2, 2]):
            self.assertIn("another path", trace.divergence(self.POINTS, [0, 1, 2], other, True))
        self.assertEqual(trace.other_kind("\x1e=int\x1f\x1e=str\x1f", "\x1e=str\x1f\x1e=int\x1f", True), "")
        self.assertIn("gives", trace.other_kind("\x1e=int\x1f\x1e=str\x1f", "\x1e=int\x1f\x1e=int\x1f", True))

    def test_without_threads_the_order_counts(self):
        self.assertIn("another path", trace.divergence(self.POINTS, [0, 1, 2], [0, 2, 1], False))
        for start, free in (("", False), ("import threading\n", True)):
            source = f"# behaviour: os.path.join.joins-parts\nimport os.path\n{start}print(os.path.join('a', 'b'))\n"
            with mock.patch.object(trace, "divergence", return_value="") as divergence:
                runner.judge(self.case(source), self.runtime, self.baseline, lint_case=False)
            self.assertEqual({call.args[3] for call in divergence.call_args_list}, {free})

    def test_the_output_of_threads_counts(self):
        self.assertTrue(compare.compare(Observation("exit:0", "a\nb\n", ""), Observation("exit:0", "b\na\n", "")))


class ClassOrFunction(HarnessTest):
    PARAMETERS = [["a", "POSITIONAL_OR_KEYWORD"], ["b", "KEYWORD_ONLY"]]
    ACCEPTS = {"counts": [1], "keywords": ["a", "b"], "any_keyword": False}

    def judge_name(self, kind: str, definition: str) -> inventory.Judgement:
        entry = {"kind": kind, "signature": "(a, *, b=1)", "parameters": self.PARAMETERS, "accepts": self.ACCEPTS}
        source = f"{inventory.PRELUDE}import json\n{definition}\n" + inventory._probe_line("json.f", {"json": {"kind": "module"}, "json.f": entry})
        _, lines = inventory.Host(python_program(self.python)).execute(source)
        return inventory.judge_symbol("json.f", entry, {what: inventory.ast.literal_eval(detail) for _, what, detail in lines})

    def test_a_class_may_stand_in_for_a_function(self):
        made = "class F:\n    def __init__(self, a{}): pass\njson.f = F"
        self.assertEqual(self.judge_name("function", made.format(", *, b=1")).state, "same")
        self.assertEqual(self.judge_name("function", made.format("")).reasons, ["rejects the keywords b"])

    def test_nothing_else_may(self):
        self.assertEqual(self.judge_name("class", "json.f = lambda a, *, b=1: 0").reasons, ["is a function, not a class"])
        # One reason may not switch off the other checks.
        self.assertEqual(self.judge_name("class", "json.f = lambda a: 0").reasons, ["is a function, not a class", "rejects the keywords b"])
        self.assertEqual(self.judge_name("function", "json.f = 5").reasons, ["is a constant, not a function"])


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
        self.assertEqual(self.signature("", '  File "case.py", line 1\n    x = = 1\nSyntaxError: no\n'), "SyntaxError: no")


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


class Archives(unittest.TestCase):
    MEMBERS = (("a", b"1"), ("b", b"2"))

    def listed(self, members: tuple = MEMBERS, year: int = 2024, mode: int = 0o644, packed: bool = False) -> tuple:
        """The same members as a zip file and as a tar file, as the corpus compares them."""
        with tempfile.TemporaryDirectory() as folder:
            one, two, content = (os.path.join(folder, name) for name in ("a.zip", "a.tar", "content"))
            with zipfile.ZipFile(one, "w", zipfile.ZIP_DEFLATED if packed else zipfile.ZIP_STORED) as archive:
                for name, data in members:
                    archive.writestr(zipfile.ZipInfo(name, (year, 1, 1, 0, 0, 0)), data)
            with tarfile.open(two, "w:gz" if packed else "w") as archive:
                for name, data in members:
                    Path(content).write_bytes(data)
                    os.chmod(content, mode)
                    os.utime(content, (year, year))
                    archive.add(content, name)
            return tuple(corpus._validator().list_archive(Path(path)) for path in (one, two))

    def test_order_time_mode_and_compression_do_not_count(self):
        same = self.listed()
        for other in (self.listed(self.MEMBERS[::-1]), self.listed(year=1999), self.listed(mode=0o600), self.listed(packed=True)):
            self.assertEqual(other, same)

    def test_names_and_content_count(self):
        for members in ((("a", b"1"),), (("a", b"1"), ("c", b"2")), (("a", b"1"), ("b", b"3"))):
            for other, same in zip(self.listed(members), self.listed()):
                self.assertNotEqual(other, same)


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
        page = "\n".join(matrix_status.render(matrix_status.section([table], python, kipferl)))
        self.assertIn("differs in 1 of the 2 combinations", page)
        self.assertIn("`` int('a') `` gives `` ValueError: invalid literal for int() with base 10: 'a' `` in CPython and `` ValueError: wrong `` in Kipferl.", page)
        self.assertIn("the same in all 2 combinations", "\n".join(matrix_status.render(matrix_status.section([table], python, python))))


if __name__ == "__main__":
    unittest.main()
