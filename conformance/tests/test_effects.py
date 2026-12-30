"""The page has to show what gives another result first, and apart from what raises an error."""

import unittest

from .support import HarnessTest  # First, because it makes `harness` importable.

from harness import claims, effects, hooks  # isort: skip
from harness.effects import ERROR, RESULT
from harness.execute import python_program

from .test_differences import CAUSES, STATUS


def failure(fails_as: str, reason: str = "a person wrote this", tags: str = "all", effect: str = RESULT) -> dict:
    return {"known_failures": {tags: {"reason": reason, "fails_as": fails_as, "about": ["m.b"], "effect": effect}}}


class Effects(HarnessTest):
    def test_a_case_without_a_measured_effect_is_the_worst_kind(self):
        self.assertEqual(effects.of_case({"fails_as": "TypeError: no"}), RESULT)
        self.assertEqual(effects.of_case({"fails_as": "TypeError: no", "effect": ERROR}), ERROR)

    def test_the_example_as_a_sentence(self):
        for example, text in {
            ("import m\nm.f()", "1", "2"): "`m.f()` gives `2` instead of `1`",
            ("f()", "1", "TypeError: no"): "`f()` raises `TypeError: no`",
            ("f()", "TypeError: a", "TypeError: b"): "`f()` raises `TypeError: b` instead of `TypeError: a`",
            (): "",
        }.items():
            with self.subTest(text):
                self.assertEqual(effects.told(example), text)

    def test_code_in_a_sentence_becomes_code(self):
        for text, page in {
            "a __del__ is ignored": "a `__del__` is ignored",
            "{}.get() gives None": "`{}.get()` gives None",
            "type(None)() raises": "`type(None)()` raises",
            "list[int], typing.List[int] and Callable[...]": "`list[int]`, `typing.List[int]` and `Callable[...]`",
            "a folder without __init__.py": "a folder without `__init__.py`",
            "it has `code` and __doc__": "it has `code` and __doc__",
            "the end. The next (only built)": "the end. The next (only built)",
        }.items():
            with self.subTest(text):
                self.assertEqual(effects.prose(text), page)

    def status(self) -> dict:
        entry = {"state": "different", "ways": 1, "differs": {"the last name goes": {"state": "different", "python": "a", "kipferl": "b"}}}
        cases = {"a/one": failure("stdout line 1: expected 'a', got 'b'"), "a/two": failure("stdout line 1: expected 'a', got 'b'"), "a/three": failure("TypeError: no", "it is missing", effect=ERROR), "language/finalizer": failure("stdout line 2: x", "told by the hook")}
        return STATUS | {"cases": cases, "hooks": {"__del__": entry}}

    def test_the_page(self):
        page = effects.render(self.status(), CAUSES)
        titles = [line for line in page if line.startswith("#")]
        self.assertEqual(titles, ["## Gives another result", "### Special methods that a class defines", "### Names of modules and built-in names", "### Behaviours", "## Not supported, raises an error", "### Names of modules and built-in names", "### Behaviours"])
        text = "\n".join(page)
        self.assertIn("| some values have another type | `m.a`. `type(a) is \\| None` gives `False` instead of `True` |  |", text)
        self.assertIn("| a person wrote this | `` stdout line 1: expected 'a', got 'b' `` | [one](cases/a/one.py), [two](cases/a/two.py) |", text)
        self.assertNotIn("told by the hook", text)  # the hook links the case
        self.assertIn("[finalizer](cases/language/finalizer.py)", text)
        self.assertIn("Without a cause (1): `m.a`.", "\n".join(effects.render(self.status(), {"keys": CAUSES["keys"]})))

    def test_text_outside_of_code_is_no_tag_in_mdx(self):
        self.assertEqual(effects.for_mdx("ordered with <. `x < {}` and {a}"), "ordered with \\<. `x < {}` and \\{a}")

    def test_the_short_list_for_the_website(self):
        text = effects.block(self.status(), CAUSES)
        self.assertLess(text.index("`__del__`"), text.index("some values have another type"))
        self.assertLess(text.index("some values have another type"), text.index("Not supported"))
        self.assertLess(text.index("Not supported"), text.index("it is missing"))
        self.assertIn("differences", claims.BLOCKS)


class Hooks(HarnessTest):
    def with_(self, change: str) -> dict[str, dict]:
        """The answer of a Python that does this first."""
        path = self.folder.name + "/changed.py"
        with open(path, "w") as file:
            file.write(f"import sys\nsys.path.insert(0, '')\n{change}\nsys.argv = sys.argv[1:]\nexec(compile(open(sys.argv[0]).read(), sys.argv[0], 'exec'))\n")
        right, program = python_program(self.python), python_program(self.python)
        program.command = [self.python, "-W", "ignore", "-B", path, "case.py"]
        return hooks.section(hooks.measure(right, program))

    def test_cpython_calls_every_hook(self):
        entries = self.with_("")
        self.assertEqual(hooks.differing(entries), [])
        self.assertEqual(hooks.problems(entries, hooks.documented(self.python), []), [])

    def test_a_hook_that_is_not_called(self):
        entries = self.with_("import copy\ndef shallow(item):\n    other = object.__new__(type(item))\n    vars(other).update(vars(item))\n    return other\ncopy.copy = shallow")
        self.assertEqual(entries["__getstate__"]["state"], "different")
        documented = hooks.documented(self.python)
        problems = hooks.problems(entries, documented, [])
        self.assertTrue(any(line.startswith("__getstate__: copy, deepcopy and pickle is different") for line in problems), problems)
        self.assertEqual([line for line in hooks.problems(entries, documented, [("different", "why", ["__getstate__"])]) if line.startswith("__getstate__")], [])

    def test_a_missing_library_function_is_refused_and_not_different(self):
        entries = self.with_("del sys.getsizeof")
        self.assertEqual(entries["__sizeof__"]["state"], "refused")
        self.assertEqual(len(hooks.problems(entries, hooks.documented(self.python), [("different", "why", ["__sizeof__"])])), 2)

    def test_an_entry_that_nothing_needs(self):
        entries = self.with_("")
        self.assertEqual(hooks.problems(entries, hooks.documented(self.python), [("refused", "why", ["__str__"])]), ["__str__ is not refused any more. Remove it from KNOWN"])

    def test_a_documented_hook_without_a_program(self):
        entries = self.with_("")
        self.assertEqual(hooks.problems(entries, hooks.documented(self.python) | {"__new_in_3_13__"}, []), ["__new_in_3_13__: CPython documents it, and no program in hook_checks.py tries it"])
        self.assertIn("__setattr__", hooks.documented(self.python))
        self.assertNotIn("__name__", hooks.documented(self.python))


if __name__ == "__main__":
    unittest.main()
