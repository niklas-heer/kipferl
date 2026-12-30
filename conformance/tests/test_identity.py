"""Give an exception class another identity or another base, and expect the check to say so."""

import json
import unittest

from .support import HarnessTest  # First, because it makes `harness` importable.

from harness import identity, inventory  # isort: skip
from harness.execute import python_program
from harness.identity import Difference
from harness.surface_config import EXCEPTIONS

SURFACE = json.loads(inventory.surface_path("linux").read_text())


class Identity(HarnessTest):
    @classmethod
    def setUpClass(cls):
        super().setUpClass()
        cls.right = identity.ask(python_program(cls.python), SURFACE)

    def with_(self, change: str) -> list[Difference]:
        """What the check says about a Python that does this first."""
        path = self.folder.name + "/changed.py"
        with open(path, "w") as file:
            file.write(f"import sys\n{change}\nsys.argv = sys.argv[1:]\nexec(compile(open(sys.argv[0]).read(), sys.argv[0], 'exec'))\n")
        program = python_program(self.python)
        program.command = [self.python, "-W", "ignore", "-B", path, "case.py"]
        return identity.compare(self.right, identity.ask(program, SURFACE))

    def grave(self, change: str) -> list[tuple[str, str, str]]:
        return [item[:3] for item in self.with_(change) if item.grave]

    def test_cpython_is_like_itself(self):
        self.assertEqual(self.with_(""), [])
        self.assertEqual(set(self.right), set(identity.names(SURFACE)))

    def test_one_class_for_two_exceptions(self):
        found = self.grave("import binascii\nbinascii.Error = ValueError")
        self.assertIn(("binascii.Error", "object", "is builtins.ValueError"), found)
        self.assertEqual({name for name, *_ in found}, {"binascii.Error"})

    def test_two_classes_for_one_exception(self):
        self.assertIn(("os.error", "object", "is not builtins.OSError"), self.grave("import os\nos.error = type('OSError', (Exception,), {})"))

    def test_a_missing_and_an_additional_base(self):
        self.assertEqual(self.grave("import io\nclass UnsupportedOperation(OSError): pass\nio.UnsupportedOperation = UnsupportedOperation")[0][:2], ("io.UnsupportedOperation", "bases"))
        self.assertEqual(self.grave("import copy\nclass Error(ValueError): pass\ncopy.Error = copy.error = Error")[0][:2], ("copy.Error", "bases"))

    def test_an_exception_that_is_no_class(self):
        self.assertIn(("copy.Error", "object", "is no class"), self.grave("import copy\ncopy.Error = lambda *args: Exception(*args)"))

    def test_names_and_other_classes_do_not_fail(self):
        found = self.with_("import copy, json, shlex\ncopy.Error.__module__ = 'other'\njson.dumps.__name__ = 'other'\nclass JSONDecoder: pass\njson.JSONDecoder = JSONDecoder\nshlex.quote = shlex.split")
        self.assertFalse([item for item in found if item.grave])
        self.assertLessEqual({("copy.Error", "__module__"), ("json.dumps", "__name__"), ("json.JSONDecoder", "__module__"), ("shlex.split", "object")}, {item[:2] for item in found})

    def test_a_missing_name_is_not_compared(self):
        self.assertEqual(self.with_("import copy\ndel copy.Error"), [])


class Reasons(unittest.TestCase):
    WRONG = [Difference("m.Error", "object", "is builtins.ValueError", True), Difference("m.f", "__name__", "g instead of f", False)]

    def test_an_exception_needs_a_reason(self):
        self.assertEqual(identity.unexplained(self.WRONG, {}), ["m.Error: is builtins.ValueError"])
        self.assertEqual(identity.unexplained(self.WRONG, {"m.Error": "why"}), [])
        self.assertEqual(identity.unexplained(self.WRONG, {}, lambda name: name == "m.f"), [])

    def test_a_reason_goes_with_its_difference(self):
        self.assertIn("is right now", identity.unexplained(self.WRONG[1:], {"m.Error": "why"})[0])

    def test_the_reasons_are_about_exceptions(self):
        for name, reason in EXCEPTIONS.items():
            self.assertIn("BaseException", SURFACE[name]["bases"], name)
            self.assertGreater(len(reason.split()), 4, name)

    def test_the_page(self):
        entries = identity.section(self.WRONG)
        self.assertEqual(identity.total(entries), {"exceptions": 1, "others": 1})
        page = "\n".join(identity.render(entries))
        for line in ("treats differently (1)", "- `m.Error`: is builtins.ValueError. Reason: none yet", "- Another `__name__` (1): `m.f`."):
            self.assertIn(line, page)


if __name__ == "__main__":
    unittest.main()
