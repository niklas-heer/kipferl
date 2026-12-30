"""The matrix has to find a broken operator, survive a crash and a hang, and give no false alarm."""

import json
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from .support import HarnessTest  # First, because it makes `harness` importable.

from harness import matrix, matrix_causes, matrix_compare  # isort: skip
from harness.execute import Program, python_program

# CPython with an operator + that refuses tuples, dies for two floats and hangs for two strings.
BROKEN = """
import os, sys, time
def wrong_add(x, y):
    if type(x) is tuple and type(y) is tuple: raise TypeError("no")
    if type(x) is float and type(y) is float: os._exit(3)
    if type(x) is str and type(y) is str: time.sleep(60)
    return x + y
source = open(sys.argv[1]).read().replace("return (x + y)", "return (wrong_add(x, y))")
exec(compile(source, "case.py", "exec"), {"__name__": "__main__", "wrong_add": wrong_add})
"""
SURFACE = Path(__file__).resolve().parents[1] / "surface/cpython-3.12-linux.json"


class Matrix(HarnessTest):
    @classmethod
    def setUpClass(cls):
        super().setUpClass()
        cls.tables = matrix.tables(json.loads(SURFACE.read_text()))

    def compare(self, tables: list[matrix.Table], host: Program | None = None) -> list[matrix_compare.Found]:
        python = python_program(self.python)
        return matrix_compare.compare(tables, matrix.answers(python, tables, 4), matrix.answers(host or python, tables, 4))

    def broken(self, tables: list[matrix.Table]) -> list[matrix_compare.Found]:
        with tempfile.NamedTemporaryFile("w", suffix=".py") as script:
            script.write(BROKEN)
            script.flush()
            with mock.patch.multiple(matrix, TIMEOUT=3, HANG_AFTER=1):
                return self.compare(tables, Program([sys.executable, script.name, "case.py"]))

    def test_finds_what_is_broken_and_nothing_else(self):
        values = ("(1,)", "'a'", "1.5", "2")
        found = self.broken([matrix.Table("x + y", (values, values), "operators"), matrix.Table("x - y", (values, values), "operators")])
        self.assertEqual({(item.difference.labels, item.difference.kind) for item in found}, {(("(1,)", "(1,)"), "raises"), (("'a'", "'a'"), "dies"), (("1.5", "1.5"), "dies")})
        self.assertEqual({item.difference.template for item in found}, {"x + y"})

    def test_a_program_that_does_not_start_is_no_result(self):
        with self.assertRaises(SystemExit):
            self.compare(self.tables[:1], Program(["/bin/false"]))

    def test_cpython_agrees_with_itself(self):
        self.assertEqual(self.compare(self.tables), [])

    def test_every_pair_of_values_is_there(self):
        table = next(table for table in self.tables if table.template == "x + y")
        for pair in (["(1,)", "('a', 1)"], ["()", "3"], ["True", "1.5"]):
            for label in pair:
                self.assertIn(label, table.axes[0])
        self.assertEqual(table.axes[0], table.axes[1])

    def test_select(self):
        self.assertEqual({table.template for table in matrix_compare.select(self.tables, ["x + y"], None)}, {"x + y"})
        chosen = matrix_compare.select(self.tables, ["x + y"], "range(0)")
        self.assertTrue(all("range(0)" in table.axes[0] or "range(0)" in table.axes[1] for table in chosen))
        self.assertTrue(all(("range(0)",) in table.axes for table in chosen))

    def test_kinds(self):
        for python, kipferl, kind in [
            ("Rint\x1d1", "Rint\x1d1", None), ("Rint\x1d1", "Rbool\x1d1", "type"), ("Rint\x1d1", "Rint\x1d2", "value"), ("Rint\x1d1", "EKeyError\x1d1", "raises"),
            ("EKeyError\x1d1", "EKeyError\x1dother text", None), ("EKeyError\x1d1", "ETypeError\x1d1", "other error"), ("ETypeError\x1d", "STypeError\x1d", "later"),
            ("EKeyError\x1d1", "Rint\x1d1", "accepts"), ("Rint\x1d1", "VNameError\x1d", "novalue"), ("Rint\x1d1", "CSyntaxError\x1d", "compile"), ("Rint\x1d1", "Kit hangs\x1d", "dies"),
            ("Rstr\x1d'<A object at 0x7fbe43fea830>'", "Rstr\x1d'<A object at 0x5601239e1680>'", None),
        ]:  # fmt: skip
            self.assertEqual(matrix_compare.kind_of(python, kipferl), kind, (python, kipferl))


class Causes(unittest.TestCase):
    def test_every_recorded_case_exists(self):
        cases = Path(__file__).resolve().parents[1] / "cases"
        for cause in matrix_causes.CAUSES:
            for name in cause.cases:
                self.assertIn("# known-failure", (cases / f"{name}.py").read_text(), f"{cause.key} names {name}, which is no known failure")

    def test_keys_are_unique_and_ranked(self):
        keys = [cause.key for cause in matrix_causes.CAUSES]
        self.assertEqual(len(keys), len(set(keys)))
        self.assertLessEqual({cause.likely for cause in matrix_causes.CAUSES}, set(matrix_causes.LIKELY))

    def test_an_unknown_difference_stays_visible(self):
        found = matrix_causes.Difference("x + y", ("(1,)", "(1,)"), "raises", "Rtuple tuple[1, 1]", "ETypeError unsupported operand type(s) for +: 'tuple' and 'tuple'")
        self.assertEqual(matrix_causes.cause_of(found), matrix_causes.NEW)
