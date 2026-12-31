"""The matrix has to find a broken operator, survive a crash and a hang, and give no false alarm."""

import ast
import itertools
import json
import random
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from .support import HarnessTest  # First, because it makes `harness` importable.

from harness import matrix, matrix_causes, matrix_compare, matrix_status, matrix_values, syntax, syntax_values  # isort: skip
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


    def test_a_program_that_breaks_is_isolated_too(self):
        table = matrix.Table("place: if", (("module", "function"), ("Name", "Set")), "syntax")
        self.assertEqual(self.compare([table]), [])
        self.assertEqual(sum(len(row) for row in matrix.answers(python_program(self.python), [table], 1).values()), 4)


class Syntax(unittest.TestCase):
    def test_the_programs_cover_the_grammar(self):
        self.assertEqual(syntax.gaps(), [])

    def test_a_missing_program_is_named(self):
        for collection, name, expected in [
            ("SNIPPETS", "raise from", "Raise.cause present"), ("POSITIONS", "assert message", "Assert.msg"), ("BLOCKS", "try star finally", "TryStar.finalbody"),
            ("PATTERN_POSITIONS", "in mapping", "MatchMapping.patterns"), ("EXPRESSIONS", "Lambda", "Lambda"), ("STATEMENTS", "Global", "Global"), ("PATTERNS", "MatchSingleton", "MatchSingleton"),
        ]:  # fmt: skip
            values = {key: value for key, value in getattr(syntax_values, collection).items() if key != name}
            with mock.patch.object(syntax_values, collection, values):
                self.assertIn(expected, "\n".join(syntax.gaps()), name)

    def test_a_node_of_a_later_python_is_named(self):
        class TemplateStr(ast.expr):
            """TemplateStr(expr* values, int kind)"""

        with mock.patch.object(ast, "TemplateStr", TemplateStr, create=True):
            found = "\n".join(syntax.gaps())
        for part in ("uses TemplateStr\n", "TemplateStr.values many", "TemplateStr.kind of a new kind", "something at TemplateStr.values"):
            self.assertIn(part, found + "\n")


class Section(HarnessTest):
    """The section `matrix` of status.json, and what counts as worse."""

    AXIS = ("(1,)", "('a', 1)", "2", "None")

    def section(self, tables: list[matrix.Table], change: dict | None = None) -> dict:
        python = matrix.answers(python_program(self.python), tables, 1)
        kipferl = {row: list(answers) for row, answers in python.items()}
        for (table, index, column), answer in (change or {}).items():
            kipferl[matrix.Row(table, index)][column] = answer
        return matrix_status.section(tables, python, kipferl)

    def test_cover_keeps_every_combination(self):
        axes = tuple(tuple(f"{letter}{number}" for number in range(4)) for letter in "abc")
        for seed in range(20):
            chosen = {item for item in itertools.product(range(4), repeat=3) if random.Random(f"{seed}{item}").random() < 0.4}
            products = matrix_status.cover(chosen, axes)
            found = [labels for product in products for labels in itertools.product(*(axis if part == "*" else part for part, axis in zip(product, axes)))]
            self.assertEqual(sorted(found), sorted(tuple(axis[index] for axis, index in zip(axes, item)) for item in chosen))
        self.assertEqual(matrix_status.cover(set(itertools.product(range(4), repeat=3)), axes), [["*", "*", "*"]])

    def test_names_count_results_and_no_errors(self):
        """`x + y` calls nothing, and an error that both raise says nothing about abs()."""
        tables = [matrix.Table("abs(x)", (("-1", "'a'"),), "numbers"), matrix.Table("x + y", (("1",), ("2",)), "numbers")]
        python = {matrix.Row(0, 0): ["R int: 1", "E TypeError"], matrix.Row(1, 0): ["R int: 3"]}
        found = matrix_status.names({"builtins.abs": {}}, tables, python, [])
        self.assertEqual(found, {"builtins.abs": {"same": 1, "differ": 0}})
        wrong = matrix_compare.Found(matrix.Row(0, 0), 0, "new", None)
        self.assertEqual(matrix_status.names({"builtins.abs": {}}, tables, python, [wrong]), {"builtins.abs": {"same": 0, "differ": 1}})

    def test_names_count_attributes_that_nobody_calls(self):
        receivers = tuple(matrix_values.RECEIVERS["int"])
        tables = [matrix.Table("x.numerator", (receivers,), "methods")]
        python = {matrix.Row(0, 0): ["R int: 1"] * len(receivers)}
        found = matrix_status.names({"builtins.int.numerator": {}}, tables, python, [matrix_compare.Found(matrix.Row(0, 0), 0, "new", None)])
        self.assertEqual(found, {"builtins.int.numerator": {"same": len(receivers) - 1, "differ": 1}})

    def test_worse(self):
        tables = [matrix.Table("x + y", (self.AXIS, self.AXIS), "operators"), matrix.Table("bool(x)", (self.AXIS,), "uses")]
        good = self.section(tables)
        self.assertEqual((good["tried"], good["differ"], good["causes"]), (20, 0, {}))
        refused, crashed = "ETypeError\x1dno", "Kit hangs\x1d"
        one, two = self.section(tables, {(0, 0, 1): refused}), self.section(tables, {(0, 0, 1): refused, (0, 1, 0): refused})
        self.assertEqual(matrix_status.worse(good, good), {})
        self.assertEqual(matrix_status.worse(two, one), {})
        self.assertEqual(matrix_status.worse(one, two), {"x + y": ["('a', 1) + (1,) differs now (new)"]})
        self.assertEqual(matrix_status.worse(one, self.section(tables, {(0, 0, 1): crashed})), {"x + y": ["(1,) + ('a', 1) crashes or hangs now"]})

    def test_a_value_that_cannot_be_made(self):
        tables = [matrix.Table("x + y", (self.AXIS, self.AXIS), "operators"), matrix.Table("bool(x)", (self.AXIS,), "uses")]
        absent = "VNameError\x1dnone"
        without = self.section(tables, {(1, 0, 0): absent} | {(0, 0, column): absent for column in range(4)} | {(0, row, 0): absent for row in range(4)})
        self.assertEqual(set(without["cannot_make"]), {"(1,)"})
        self.assertEqual(without["constructs"]["x + y"]["differ"], 7)
        # Now the value exists, and one of its combinations is wrong. Nothing was lost.
        self.assertEqual(matrix_status.worse(without, self.section(tables, {(0, 0, 0): "ETypeError\x1d"})), {})
        self.assertIn("value (1,)", matrix_status.worse(self.section(tables), without))

    def test_fewer_combinations(self):
        large, small = (self.section([matrix.Table("x + y", (axis, self.AXIS), "operators")]) for axis in (self.AXIS, self.AXIS[1:]))
        self.assertEqual(matrix_status.smaller(large, small), ["x + y"])
        self.assertEqual(matrix_status.smaller(small, large), [])

    def test_written(self):
        for form, labels, text in [
            ("x + y", ("()", "-3"), "() + (-3)"), ("result = x.count(y); [result, x]", ("'a'", "None"), "'a'.count(None)"), ("old = x; x += y; [x, old]", ("[]", "()"), "[] += ()"),
            ("max(x, key=y)", ("5", "len"), "max(5, key=len)"), ("CALL", ("sum([])",), "sum([])"), ("f'{x:>8}'", ("None",), "f'{None:>8}'"),
        ]:  # fmt: skip
            self.assertEqual(matrix_status.written(form, labels), text)

    def test_the_page_shows_causes_and_not_only_numbers(self):
        page = "\n".join(matrix_status.render(self.section([matrix.Table("CALL", (("repr(...)",),), "functions")], {(0, 0, 0): "Rstr\x1d'...'"})))
        self.assertIn("| not explained yet | `` repr(...) `` | `` 'Ellipsis' `` | `` '...' `` |", page)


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

    def test_every_example_belongs_to_a_cause(self):
        self.assertLessEqual(set(matrix_values.EXAMPLES), {cause.key for cause in matrix_causes.CAUSES})

    def test_an_unknown_difference_stays_visible(self):
        found = matrix_causes.Difference("x + y", ("(1,)", "(1,)"), "raises", "Rtuple tuple[1, 1]", "ETypeError unsupported operand type(s) for +: 'tuple' and 'tuple'")
        self.assertEqual(matrix_causes.cause_of(found), matrix_causes.NEW)
