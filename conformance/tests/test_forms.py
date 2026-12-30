"""Every form of a call has to be checked, or to stand in a list. Each test tries to hide one."""

import ast
import json
import re
import subprocess
import unittest

from .support import HarnessTest  # First, because it makes `harness` importable.

from harness import forms, inventory, matrix, matrix_values  # isort: skip
from harness.execute import python_program
from harness.surface_config import KEYWORDS, REFUSED

SURFACE = json.loads(inventory.surface_path("linux").read_text())
WORDS = r"""
import importlib, json, re, sys
found = {}
for name in json.load(sys.stdin):
    parts = name.split(".")
    for end in range(len(parts) - 1, 0, -1):
        try:
            value = importlib.import_module(".".join(parts[:end]))
        except ImportError:
            continue
        for part in parts[end:]:
            value = getattr(value, part, None)
        found[name] = sorted(set(re.findall(r"\b[a-z_]\w*\b", getattr(value, "__doc__", None) or "")))
        break
json.dump(found, sys.stdout)
"""


def entry(counts=(), keywords=(), signature=None, extra=False, parameters=(), **more) -> dict:
    return {"kind": "function", "signature": signature, "parameters": list(parameters), "accepts": {"counts": list(counts), "keywords": list(keywords), "any_keyword": extra}, **more}


class Accepted(unittest.TestCase):
    def test_what_calling_showed(self):
        self.assertEqual(forms.accepted(entry([0, 1], ["key"], extra=True)), ["0", "1", "key=", "**"])

    def test_any_number_of_arguments(self):
        self.assertEqual(forms.accepted(entry(range(6))), ["0", "1", "2", "3"])
        self.assertEqual(forms.accepted(entry([5])), ["5"])
        self.assertEqual(forms.accepted(entry([1, 2, 3, 4], signature="(a, b=1, c=2, d=3)")), ["1", "2", "3", "4"])

    def test_only_a_signature(self):
        parameters = [("self", "POSITIONAL_OR_KEYWORD"), ("a", "POSITIONAL_ONLY"), ("b", "POSITIONAL_OR_KEYWORD"), ("c", "KEYWORD_ONLY")]
        described = {"kind": "method", "signature": "(self, a, /, b=1, *, c=2)", "parameters": parameters, "required": ["a"]}
        self.assertEqual(forms.accepted(described), ["1", "2", "b=", "c="])
        self.assertEqual(forms.accepted(described | {"required": ["a", "c"]}), ["b=", "c="])

    def test_nobody_knows(self):
        self.assertEqual(forms.accepted({"kind": "function", "signature": None, "parameters": []}), [])
        self.assertEqual(forms.accepted({"kind": "constant"}), [])

    def test_words(self):
        self.assertEqual(forms.said(["0", "1", "key=", "**"]), "0 or 1 arguments, `key=`, keywords of any name")
        self.assertEqual(forms.said(["1"]), "1 argument")


class Core(HarnessTest):
    """The matrix has a call for every form of a built-in name."""

    def gaps(self, surface: dict, *calls: str) -> list[str]:
        tables = [matrix.Table("CALL", (calls,), "functions")]
        return forms.gaps(surface, tables, matrix.answers(python_program(self.python), tables, 1))

    def test_nothing_is_missing(self):
        tables = [table for table in matrix.tables(SURFACE) if table.group != "syntax" and "(" in table.template or table.template == "CALL"]
        self.assertEqual(forms.gaps(SURFACE, tables, matrix.answers(python_program(self.python), tables, 4)), [])

    def test_the_hole_that_hid_dir(self):
        surface = {"builtins.dir": entry([0, 1])}
        self.assertEqual(self.gaps(surface, "dir(5)"), ["dir: no call with 0"])
        self.assertEqual(self.gaps(surface, "dir(5)", "a = 1\ndir()"), [])

    def test_a_call_that_fails_or_never_runs_does_not_count(self):
        self.assertEqual(self.gaps({"builtins.int": entry([1], ["base"])}, "int(5)", "int('z', base=2)"), ["int: no call with base="])
        self.assertEqual(self.gaps({"builtins.len": entry([1])}, "len = "), ["len: no call with 1"])

    def test_methods(self):
        surface = {"builtins.str": entry([1]), "builtins.str.split": entry([0, 1], ["sep"]) | {"kind": "method"}}
        for call in ("'a b'.split()", "str.split('a b')", "text = 'a b'\ntext.split()"):
            self.assertEqual(self.gaps(surface, "str(1)", call), ["str.split: no call with 1, sep="], call)

    def test_nobody_may_forget_a_name_without_a_signature(self):
        self.assertIn("nobody knows its forms", self.gaps({"builtins.odd": {"kind": "function", "signature": None, "parameters": []}}, "1")[0])

    def test_an_exemption_is_still_needed(self):
        for name in matrix_values.NOT_CALLED:
            self.assertIn(f"builtins.{name}", SURFACE)


class Keywords(HarnessTest):
    def test_the_documentation_names_no_other_keyword(self):
        """CPython has no signature for these, so a forgotten keyword such as itertools.product(repeat=2) would stay unknown."""
        names = [name for name, item in SURFACE.items() if item["kind"] in forms.CALLABLE and item["signature"] is None and "accepts" in item]
        words = json.loads(subprocess.run([self.python, "-W", "ignore", "-c", WORDS], input=json.dumps(names), capture_output=True, text=True, check=True).stdout)
        surface = {name: dict(item) for name, item in SURFACE.items()}
        for name in words:
            surface[name]["parameters"] = [(word, "KEYWORD_ONLY") for word in words[name] if not re.fullmatch("None|True|False", word) and word.isidentifier() and not _reserved(word)]
        forgotten = {}
        for name, result in inventory.probe(inventory.Host(python_program(self.python)), surface).items():
            if name in words and "crash" not in result:
                extra = _proven(result) - set(KEYWORDS.get(name, ()))
                if extra and surface[name]["accepts"]["any_keyword"] is not True:
                    forgotten[name] = sorted(extra)
        self.assertEqual(forgotten, {})


def _reserved(word: str) -> bool:
    try:
        ast.parse(f"f({word}=1)")
    except SyntaxError:
        return True
    return False


def _proven(result: dict) -> set[str]:
    """Keywords that a call takes, where the same call refuses an invented one."""
    invented = {what.split()[2]: answer for what, answer in result.items() if what.startswith(f"keyword {inventory.BOGUS} ")}
    found = set()
    for what, answer in result.items():
        if what.startswith("keyword ") and (inventory.NAMED_TWICE.match(answer) or inventory.WRONG_KEYWORD.match(invented[what.split()[2]]) and inventory._keyword([answer], [""])):
            found.add(what.split()[1])
    return found


class Recorded(HarnessTest):
    """The forms in which a case calls the name it is written for."""

    def forms(self, source: str) -> list[str]:
        result = self.judge(source)
        self.assertEqual(result.outcome, "pass", result.detail)
        return next(iter(result.evidence.values()))["forms"]

    def test_numbers_and_keywords(self):
        self.assertEqual(self.forms("# behaviour: json.dumps.indents-text\nimport json\nprint(json.dumps([1]), json.dumps([1], indent=1))\n"), ["1", "indent="])

    def test_a_method_through_its_class(self):
        case = "# behaviour: pathlib.Path.joinpath.joins-parts\nfrom pathlib import Path\nprint(%s)\n"
        self.assertEqual(self.forms(case % "Path('a').joinpath('b', 'c')"), ["2"])
        self.assertEqual(self.forms(case % "Path.joinpath(Path('a'), 'b')"), ["1"])

    def test_a_refused_call_is_no_test(self):
        self.assertEqual(self.forms("# behaviour: math.sqrt.refuses-more\nimport math\nprint(math.sqrt(4))\ntry:\n    math.sqrt(1, 2)\nexcept TypeError as error:\n    print(type(error).__name__, error.args)\n"), ["1"])

    def test_a_function_that_looks_at_its_caller(self):
        source = "# behaviour: warnings.warn.warns-once\nimport warnings\nwith warnings.catch_warnings(record=True) as seen:\n    warnings.simplefilter('always')\n    warnings.warn('a')\n    warnings.warn('b', category=UserWarning)\nprint([str(item.message) for item in seen])\n"
        self.assertEqual(self.forms(source), ["1", "category="])

    def test_a_keyword_of_any_name(self):
        self.assertEqual(forms.known(entry([0], ["a"], extra=True), ["a=", "b=", "4"]), ["a=", "**"])
        self.assertEqual(forms.known(entry([0], ["a"]), ["b="]), [])


class Listed(unittest.TestCase):
    """What the page shows, and what the ratchet refuses."""

    OLD_SURFACE = {"json": {"kind": "module"}, "json.f": entry([0, 1], ["key", "other"])}

    def status(self, **changes) -> dict:
        return {"python": "3.12.1", "symbols": {"json.f": {"status": "verified", "forms": ["1", "key="], **changes}}}

    def lost(self, new: dict, surface: dict | None = None) -> list[tuple[str, str]]:
        return forms.lost(self.status(), self.OLD_SURFACE, new, surface or self.OLD_SURFACE)

    def test_the_page(self):
        symbols = self.status(rejected_counts=[0])["symbols"]
        self.assertEqual(forms.total(symbols, self.OLD_SURFACE), {"tested": 2, "refused": 1, "untested": 1})
        page = "\n".join(forms.render(symbols | {"builtins.dir": {"status": "different", "rejected_counts": [0]}}, self.OLD_SURFACE | {"builtins.dir": entry([0, 1])}))
        for line in ("### Forms that Kipferl refuses (2)", "- `dir`: 0 arguments", "- `json.f`: 0 arguments", "| `json` | 2 | 1 |"):
            self.assertIn(line, page)

    def test_a_refused_form_needs_a_reason(self):
        self.assertEqual(forms.unexplained({"os.mkfifo": ["dir_fd="], "json.f": []}), [])
        self.assertEqual(forms.unexplained({"builtins.dir": ["0"], "os.mkfifo": ["1", "dir_fd="]}), ["dir refuses 0 arguments", "os.mkfifo refuses 1 argument"])

    def test_a_reason_goes_with_its_form(self):
        self.assertEqual(len(forms.unexplained({"os.mkfifo": []})), 1)
        self.assertIn("os.mkfifo accepts `dir_fd=` now", forms.unexplained({"os.mkfifo": []})[0])

    def test_every_reason_is_about_a_form_of_cpython(self):
        for name, (refused, reason) in REFUSED.items():
            with self.subTest(name=name):
                self.assertLessEqual(set(refused.split()), set(forms.accepted(SURFACE[name])))
                self.assertGreater(len(reason.split()), 4)

    def test_the_page_shows_reasons_and_counts_the_loose_names(self):
        symbols = {"os.mkfifo": {"status": "different", "rejected_keywords": ["dir_fd"]}, "json.f": {"status": "different", "reasons": ["also accepts calls with 3 positional arguments"]}, "json.g": {"status": "different", "reasons": ["accepts keywords that do not exist"]}}
        page = "\n".join(forms.render(symbols, SURFACE))
        self.assertIn(f"- `os.mkfifo`: `dir_fd=`. Reason: {REFUSED['os.mkfifo'][1]}", page)
        self.assertIn("2 names also accept a call that CPython refuses", page)

    def test_nothing_lost(self):
        self.assertEqual(self.lost(self.status()), [])
        self.assertEqual(self.lost(self.status(forms=["0", "1", "key="])), [])

    def test_a_case_does_less(self):
        self.assertEqual(self.lost(self.status(forms=["1"])), [("json.f", "a case called it with `key=`, and none does now")])

    def test_the_inventory_forgets_a_form(self):
        self.assertEqual(self.lost(self.status(), {"json": {"kind": "module"}, "json.f": entry([0, 1], ["key"])}), [("json.f", "the inventory forgot `other=`")])

    def test_kipferl_refuses_more(self):
        self.assertEqual(self.lost(self.status(rejected_keywords=["other"])), [("json.f", "it refuses `other=` now")])

    def test_a_new_name_may_be_untested(self):
        new = self.status()
        new["symbols"]["json.g"] = {"status": "untested"}
        self.assertEqual(self.lost(new, self.OLD_SURFACE | {"json.g": entry([1])}), [])
