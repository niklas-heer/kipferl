"""Holes that reviewers found in the harness: a wrong result under a harmless heading, a sentence that is no longer true, a claim that no
pattern knows. Each test tries it again, and it must be caught."""

import json
import re
import tempfile
import unittest
from pathlib import Path

from .support import HarnessTest  # First, because it makes `harness` importable.

from harness import claims, compare, differences, effects, examples, fuzz, inventory, lint, matrix, matrix_causes, matrix_status, matrix_values, public_text, ratchet, runner, status  # isort: skip
from harness.case import parse  # isort: skip
from harness.compare import ACCEPTS, ERROR, MESSAGE, RESULT, UNKNOWN, Observation  # isort: skip
from harness.differences import Cause  # isort: skip
from harness.execute import Program, python_program  # isort: skip

WORK = "/tmp/work"


class WrongBeforeTheError(HarnessTest):
    """A program printed a wrong name, then stopped, and the page said "a program stops here, so nobody gets a wrong result"."""

    def effect(self, left: Observation, right: Observation) -> tuple[str, str]:
        return compare.effect(left, right, compare.compare(left, right), WORK)

    def test_what_a_failure_does(self):
        failed = 'Traceback (most recent call last):\n  File "case.py", line 2, in <module>\nTypeError: no\n'
        good = Observation("exit:0", "1\n2\n", "")
        for right, expected in (
            (Observation("exit:1", "1\n", failed), ERROR),
            (Observation("exit:1", "", failed), ERROR),
            (Observation("exit:1", "0\n", failed), RESULT),
            (Observation("exit:1", "1\n2\n3\n", failed), RESULT),
            (Observation("exit:1", "1\n", "a warning\n" + failed), RESULT),
            (Observation("exit:0", "1\n3\n", ""), RESULT),
            (Observation("exit:0", "1\n2\n", "a warning\n"), MESSAGE),
        ):
            with self.subTest(right):
                self.assertEqual(self.effect(good, right)[0], expected)
        self.assertEqual(self.effect(good, Observation("exit:1", "0\n", failed))[1], "stdout line 1: expected '1', got '0'")

    def test_a_wrong_file_counts_like_a_wrong_line(self):
        failed = "Traceback (most recent call last):\nTypeError: no\n"
        good = Observation("exit:0", "", "", {"a": "file 644 base64 YWI="})
        for content, expected in (("YQ==", ERROR), ("Yg==", RESULT)):
            self.assertEqual(self.effect(good, Observation("exit:1", "", failed, {"a": f"file 644 base64 {content}"}))[0], expected)
        self.assertEqual(self.effect(good, Observation("exit:1", "", failed, {"a": "file 644 sha256 0123"}))[0], RESULT)

    def test_a_case_that_prints_something_wrong_and_then_fails(self):
        for first, expected in (("print(type(subprocess.run(['true'])).__name__)", RESULT), ("print('a')", ERROR)):
            result = self.judge(f"""
                # behaviour: pathlib.Path.read_text.returns-text
                import subprocess
                from pathlib import Path
                Path("a").write_text("b")
                {first}
                print(Path("a").read_text())
            """)
            with self.subTest(first):
                self.assertIn("AttributeError", result.signature)  # the same signature, so the signature cannot tell
                self.assertEqual(result.effect, expected)
                self.assertEqual(bool(result.wrong_before), expected == RESULT)

    def test_the_status_keeps_the_worst_effect_of_all_modes(self):
        case = self.case("# behaviour: os.path.join.joins-parts\n# known-failure: join puts no slash between\n# known-signature: x\nprint(1)\n")
        entries = {"all": {}}
        for effect, wrong in ((ERROR, ""), (RESULT, "stdout line 1: a"), (ERROR, "")):
            status._add_effect(entries, case, {"raw"}, runner.Result("a/b", "raw", "known", effect=effect, wrong_before=wrong))
        self.assertEqual(entries["all"], {"effect": RESULT, "wrong_before": "stdout line 1: a"})

    def test_a_random_expression_says_what_happens(self):
        for python, kipferl, text in (("int 1", "int 2", fuzz.GIVES_ANOTHER), ("int 1", "!TypeError: a", fuzz.RAISES), ("!TypeError: a", "!TypeError: b", fuzz.RAISES_ANOTHER), ("!TypeError: a", "int 2", fuzz.GIVES_ANOTHER)):
            self.assertEqual(fuzz.what({"cpython": python, "kipferl": kipferl}), text)


class Matrix(HarnessTest):
    def test_one_silent_difference_makes_the_whole_cause_silent(self):
        tables = [matrix.Table("x + y", (("1", "2", "3"), ("1", "2", "3")), "operators")]
        python = matrix.answers(python_program(self.python), tables, 1)
        kipferl = {row: list(answers) for row, answers in python.items()}
        row = matrix.Row(0, 0)
        kipferl[row][0] = "EOverflowError\x1dbeyond 64 bits"
        cause = lambda: matrix_status.section(tables, python, kipferl)["causes"]["big-int"]["example"]
        self.assertEqual(cause()["effect"], ERROR)
        kipferl[row][2] = "Rstr\x1d'beyond 64 bits'"
        self.assertEqual((cause()["effect"], cause()["code"]), (RESULT, "1 + 3"))

    def test_a_wrong_value_before_an_exception_is_a_wrong_result(self):
        for python, kipferl, effect in (("program: 2, 3", "program: 2, then NameError", ERROR), ("program: 2, 3", "program: 1, then NameError", RESULT), ("program: 2, then TypeError", "program: 2, 3", ACCEPTS)):
            self.assertEqual(matrix_causes.effect_of(matrix_causes.Difference("program", ("a",), "value", python, kipferl)), effect)

    def test_the_result_and_the_changed_value_stand_apart(self):
        """STATUS.md said that {}.pop([], 0) gives [0, dict{}]."""
        code = matrix_status._source("result = x.pop(y, 0); [result, x]", ("{}", "[]"))
        self.assertEqual(code.split("\n"), ["x = {}", "y = []", "result = x.pop(y, 0)", "[result, x]"])

    def test_every_cause_has_an_example_that_a_reader_understands(self):
        without = {"crash", "format-index-error"}  # nothing crashes today, and the other one is gone with the next runtime
        self.assertEqual(set(matrix_values.EXAMPLES) | without, {cause.key for cause in matrix_causes.CAUSES})
        for key, codes in matrix_values.EXAMPLES.items():
            for code in codes:
                self.assertIsNone(re.search(r"\b(?:Full|Plain|log|gen|func)\(", code), f"{key}: {code}")  # names that only the harness has


class Examples(HarnessTest):
    """`type(1j) is complex` stood in the list as wrong long after somebody had fixed it, because nothing ran the sentence."""

    def programs(self) -> tuple[Program, Program]:
        path = Path(self.folder.name) / "other.py"
        path.write_text("import sys, math\nmath.floor = lambda x: 1\nmath.ceil = None\nsys.argv = sys.argv[1:]\nexec(compile(open(sys.argv[0]).read(), 'case.py', 'exec'))\n")
        return python_program(self.python), Program([self.python, "-W", "ignore", "-B", str(path), "case.py"])

    def problems(self, effect: str, *example: str, matrix_examples: dict | None = None) -> list[str]:
        return examples.problems(*self.programs(), {"key": Cause("a sentence about it", effect, {}, example)} if example else {}, matrix_examples or {})

    def test_the_file_must_say_what_happens(self):
        code = "import math\nmath.floor(2.5)"
        self.assertEqual(self.problems(RESULT, code, "2", "1"), [])
        for effect, example, words in (
            (RESULT, ("1 + 1", "2", "3"), "no longer differs, both give 2"),
            (ACCEPTS, (code, "2", "1"), "`effect` is accepts-more, but the example shows result"),
            (ERROR, (code, "2", "1"), "`effect` is error, but the example shows result"),
            (RESULT, (code, "2", "0"), "the results are others now"),
        ):
            with self.subTest(words):
                self.assertIn(words, " ".join(self.problems(effect, *example)))

    def test_an_example_of_the_matrix(self):
        found = self.problems(RESULT, matrix_examples={"one": ("1 + 1",), "two": ("__import__('math').ceil(1)",)})
        self.assertEqual(len(found), 1)
        self.assertIn("one: this example no longer differs", found[0])

    def test_every_cause_in_the_file_has_an_example(self):
        for key, cause in differences.load().items():
            self.assertEqual(len(cause.example), 0 if cause.effect == UNKNOWN else 3, key)


class Files(unittest.TestCase):
    """Somebody moves a wrong result to "accepts more", and the website no longer shows it."""

    def test_no_harmless_heading_for_a_wrong_result(self):
        for reason, effect in {
            "has the value re.A, not re.ASCII": RESULT, "is an alias of str": RESULT, "does not derive from tuple": RESULT, "is a function, not a class": RESULT,
            "rejects the keywords b": ERROR, f"{inventory.ALSO_ACCEPTS}1 argument": ACCEPTS, "fuzzing: a gives another result": RESULT, "fuzzing: a raises an error": ERROR,
        }.items():
            for heading in compare.EFFECTS:
                found = differences.problems({"m.a": [reason]}, {"key": Cause("a sentence about it", heading, {"m.a": [reason]})})
                with self.subTest(reason=reason, heading=heading):
                    self.assertEqual(bool(found), compare.EFFECTS.index(heading) > compare.EFFECTS.index(effect), found)

    def test_the_flags_of_re(self):
        causes = differences.load()
        key = next(key for key, cause in causes.items() if "re.ASCII" in cause.names or "re.A" in cause.names)
        found = {name: reasons for cause in causes.values() for name, reasons in cause.names.items()}
        self.assertTrue(any("Put it under another cause" in line for line in differences.problems(found, causes | {key: causes[key]._replace(effect=ACCEPTS)})))

    def test_a_reason_has_to_say_something(self):
        lines = "# behaviour: json.loads.rejects-bad\n# known-failure: {}\n# known-signature: ValueError: bad\nimport json\nprint(json.loads('1'))\n"
        for reason, good in {"x": False, "x x x x x": False, "bad bad bad bad": False, "1 2 3 4": False, "loads() reads bad numbers": True}.items():
            with self.subTest(reason):
                case = parse(lines.format(reason).encode(), Path("case.py"), "json/bad")
                self.assertEqual(not any("known-failure" in problem for problem in lint.check(case)), good)

    def test_the_judge_covers_what_decides(self):
        for path in ("conformance/differences.toml", "conformance/reviewed-claims.toml", "conformance/build.sh", ".github/workflows/conformance.yml", ".github/workflows/release.yml", "conformance/harness/compare.py"):
            self.assertTrue(path.startswith(ratchet.JUDGE_PATHS), path)

    def test_reviewed_sentences_may_only_leave_with_the_runtime(self):
        entry = '[[reviewed]]\nfile = "a.md"\n{}reason = "{}"\nsentences = ["{}"]\n'
        both = (entry.format('until = "1.2.0"\n', "a reason", "One.") + entry.format("", "a reason", "Two.")).encode()
        for name, after, good in (
            ("nothing", both, True),
            ("a sentence leaves", entry.format("", "a reason", "Two.").encode(), True),
            ("`until` leaves", both.replace(b'until = "1.2.0"\n', b""), True),
            ("everything leaves", None, True),
            ("a new sentence", both + entry.format("", "a reason", "Three.").encode(), False),
            ("another file", both.replace(b"a.md", b"b.md"), False),
            ("another reason", both.replace(b"a reason", b"no reason"), False),
            ("a later version", both.replace(b"1.2.0", b"1.3.0"), False),
            ("a broken file", b"[[reviewed]", False),
            ("a new `until`", both.replace(b'reason = "a reason"\nsentences = ["Two."]', b'until = "1.2.0"\nreason = "a reason"\nsentences = ["Two."]'), False),
        ):
            with self.subTest(name):
                self.assertEqual(ratchet.only_removes(both, after), good)

    def test_every_way_to_run_the_gate_runs_these_tests(self):
        root = claims.ROOT
        self.assertIn('["tests", ', (root / "conformance/run.py").read_text())
        for name in (".github/workflows/conformance.yml", ".github/workflows/release.yml", "mise.toml"):
            self.assertRegex((root / name).read_text(), r"conformance/run\.py gate", name)


class Signatures(HarnessTest):
    """A name with one reason was never asked for another: abc.abstractproperty refused doc= and nobody said so."""

    def judge_name(self, name: str, definition: str) -> list[str]:
        return self.judge(name, definition).reasons

    def judge(self, name: str, definition: str) -> inventory.Judgement:
        surface = json.loads(inventory.surface_path("linux").read_text())
        module = name.rpartition(".")[0]
        source = f"{inventory.PRELUDE}import {module}\n{definition}\n" + inventory._probe_line(name, {module: surface[module], name: surface[name]})
        _, lines = inventory.Host(python_program(self.python)).execute(source)
        return inventory.judge_symbol(name, surface[name], {what: inventory.ast.literal_eval(detail) for _, what, detail in lines})

    def test_all_reasons_add_up(self):
        for name, definition, first in (
            ("abc.abstractproperty", "class abstractproperty:\n    def __init__(self, fget=None, fset=None): pass\nabc.abstractproperty = abstractproperty", "does not derive from"),
            ("contextlib.nullcontext", "class nullcontext:\n    def __init__(self, a, b, c, d): pass\ncontextlib.nullcontext = nullcontext", "does not derive from"),
            ("builtins.zip", "def f(a): return 1\nbuiltins.zip = f", "is a function, not a class"),
        ):
            with self.subTest(name):
                reasons = self.judge_name(name, definition)
                self.assertTrue(reasons[0].startswith(first), reasons)
                self.assertTrue(any(reason.startswith("rejects ") for reason in reasons), reasons)

    def test_a_type_that_nobody_can_make_accepts_no_call(self):
        """types.ModuleType("name") raised this TypeError, and it counted as accepted, because the text speaks of no arguments."""
        reasons = self.judge_name("types.ModuleType", "class ModuleType:\n    def __init__(self, *a, **b): raise TypeError('object.__new__(module) is not safe, use module.__new__() instead')\ntypes.ModuleType = ModuleType")
        self.assertTrue(any(reason == "rejects calls with 1 or 2 arguments" for reason in reasons), reasons)

    def test_an_error_that_names_a_limit_of_kipferl_needs_a_cause(self):
        """io.BufferedReader worked only over real files, said so, and no page did."""
        found = self.judge("random.shuffle", "def f(x): raise TypeError('Kipferl can shuffle only a list')\nrandom.shuffle = f")
        self.assertEqual((found.state, found.rejected["limits"]), ("same", [f"{inventory.LACKS}TypeError: Kipferl can shuffle only a list"]))
        self.assertEqual(differences.from_status({"cases": {}, "symbols": {"random.shuffle": {"status": "verified", **found.rejected}}}), {"random.shuffle": found.rejected["limits"]})
        self.assertEqual(differences.least(found.rejected["limits"][0]), ERROR)

    def test_a_single_argument_that_kipferl_refuses_is_a_refused_form(self):
        definition = "def f(a=None, version=2):\n    if version != 2: raise ValueError('Kipferl supports only version 2')\nrandom.seed = f"
        found = self.judge("random.seed", definition)
        self.assertEqual((found.reasons, found.rejected.get("limits")), (["rejects the keywords version", "rejects calls with 2 arguments"], None))


SYMBOLS = {"json": {"kind": "module", "status": "verified"}, "asyncio": {"kind": "module", "status": "missing"}, "threading": {"kind": "module", "status": "missing"}, "urllib.request": {"kind": "module", "status": "missing"}}


class Sentences(unittest.TestCase):
    """No list of patterns knows every way to boast. So a sentence about compatibility fails until a person has checked it."""

    def find(self, text: str, name: str = "README.md", known: dict[str, str] | None = None, whole: bool = True) -> list[str]:
        return claims.check_sentences(name, text, {"symbols": SYMBOLS}, known or {}, whole)

    def test_claims_that_no_pattern_knew(self):
        for text in (
            "Kipferl passes 9,999 named behaviours.",
            "Kipferl has zero differences from CPython 3.12.",
            "Do not install CPython to get full CPython compatibility.",
            "You cannot beat full CPython compatibility.",
            '<a href="/docs">full</a> CPython compatibility',
            '<Stat\n  value="100%"\n  className="hero"\n  label="CPython compatibility"\n/>',
            "Kipferl supports asyncio, threading, and urllib.request out of the box.",
            "99% of Python scripts work out of the box.",
            "Kipferl achieves Python 3.12 parity across CLI scripts.",
            "Your existing scripts run\nunchanged.",
            "| JSON | `json` | same as Python |",
            "It has no known incompatibilities.",
            "Every script works.",
            "It behaves just like Python.",
            "Kipferl supports `json`.",
        ):
            for name in ("README.md", "website/content/docs/new.mdx"):
                with self.subTest(text, name=name):
                    self.assertTrue(self.find(text, name))

    def test_every_kind_of_file(self):
        for name, text in {
            "website/src/app/page.tsx": "export default function Page() {\n  return <p>Runs every script, <b>full</b> CPython compatibility</p>;\n}",
            "website/src/components/a.tsx": 'const items = [{ title: "Full", text: "CPython compatibility of " + "100%" }];',
            "crates/kipferl-cli/Cargo.toml": '[package]\ndescription = "Drop-in replacement for Python"\n',
            "crates/kipferl-cli/src/lib.rs": 'const HELP: &str = "Kipferl runs all Python programs";\n',
            ".github/scripts/generate_release_notes.py": 'PROMPT = """Say this:\\n- Kipferl passes 1,669 tests of CPython\\n"""\n',
            "CHANGELOG.md": "# Changelog\n\n## Unreleased\n\n- Full CPython compatibility\n",
            ".github/release-notes/v9.9.9.md": "Kipferl is a drop-in replacement.",
        }.items():
            with self.subTest(name):
                self.assertTrue(self.find(text, name))

    def test_what_a_person_checked(self):
        text = "Kipferl does not run every Python program."
        self.assertEqual(self.find(text, known={text: "it is true"}), [])
        self.assertIn("nobody has checked", self.find(text.replace("not ", ""), known={text: "it is true"})[0])
        self.assertIn("no longer says this", self.find("Nothing here.", known={text: "it is true"})[0])
        self.assertEqual(self.find("Nothing here.", known={text: "it is true"}, whole=False), [])
        self.assertIn(f"    {json.dumps(text)},", self.find(text)[0])  # the line to add

    def test_a_review_cannot_offer_a_module_that_is_missing(self):
        text = "Kipferl supports asyncio and json."
        self.assertIn("has no module asyncio", self.find(text, known={text: "somebody said so"})[0])
        self.assertEqual(self.find("Kipferl does not support asyncio.", known={"Kipferl does not support asyncio.": "it is true"}), [])

    def test_text_about_other_things(self):
        for text in ("The binary is 1.9 MB and starts in 5 ms.", "Install it with one command.", "It reads your file and prints a table."):
            self.assertEqual(self.find(text), [], text)

    def test_a_new_version_changes_no_sentence(self):
        one, two = ("".join(public_text.sentences("README.md", f"Kipferl {version} has checked packages.")) for version in ("0.9.7", "0.10.0-rc.1"))
        self.assertEqual(one, two)

    def test_the_list(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "reviewed.toml"
            entry = '[[reviewed]]\nfile = "README.md"\nreason = {}\nsentences = {}\n'
            path.write_text(entry.format('"the cases show each of these"', '["a b"]'))
            self.assertEqual(claims.reviewed(path), {"README.md": {"a b": "the cases show each of these"}})
            for reason, sentences in (('"x"', '["a b"]'), ('"the cases show each of these"', "[]"), ('"the cases show each of these"', '["a b", "a b"]')):
                path.write_text(entry.format(reason, sentences))
                with self.assertRaises(SystemExit):
                    claims.reviewed(path)

    def test_the_files_that_people_read(self):
        names = {path.relative_to(claims.ROOT).as_posix() for path in public_text.paths()}
        self.assertLessEqual({"README.md", "CHANGELOG.md", "website/content/docs/guides/differences.mdx", "website/src/app/(home)/page.tsx", "crates/kipferl-cli/Cargo.toml", "crates/kipferl-cli/src/lib.rs", ".github/scripts/generate_release_notes.py"}, names)
        moving = claims.moving(claims.this_version())  # a new file may come later, together with its text
        self.assertLessEqual({file for file, lines in claims.reviewed().items() if any((file, line) not in moving for line in lines)}, names)


class Page(unittest.TestCase):
    """Two sources can know the same difference. The page has it once, and first what many scripts meet."""

    def test_what_an_ordinary_script_can_meet_stands_first(self):
        reason = "rejects the keywords b"
        causes = {key: Cause(about, ERROR, {name: [reason]}, ("a", "1", "TypeError: no"), common=common) for key, about, name, common in (("a", "a rare thing", "m.a", False), ("z", "a thing for everybody", "m.z", True))}
        text = effects.block({"cases": {}, "symbols": {name: {"status": "different", "reasons": [reason]} for name in ("m.a", "m.z")}}, causes)
        self.assertLess(text.index("What an ordinary script can meet"), text.index("a thing for everybody"))
        self.assertLess(text.index("a thing for everybody"), text.index("a rare thing"))

    def test_once(self):
        case = lambda effect: {"known_failures": {"all": {"reason": "hash(-1) is -2", "fails_as": "x", "about": ["m.b"], "effect": effect}}}
        hook = {"state": "different", "ways": 1, "differs": {"a set": {"state": "different", "python": "a", "kipferl": "b"}}}
        cause = lambda effect: {"about": "from the matrix", "likely": "rare", "cases": [], "hook": "__hash__", "example": {"code": "hash(-1)", "effect": effect}}
        names = {"key": Cause("from the names", RESULT, {"m.a": ["is a function, not a class"]}, ("a", "1", "2"), ("a/one",))}
        about = lambda **parts: [row.about for row in effects.rows({"cases": {}, "symbols": {"m.a": {"status": "different", "reasons": ["is a function, not a class"]}}} | parts, names)]
        self.assertEqual(about(cases={"a/one": case(RESULT)}), ["from the names"])
        self.assertIn("hash(-1) is -2", about(cases={"a/one": case(ERROR)}))  # another effect, so it is not the same difference
        self.assertNotIn("from the matrix", about(hooks={"__hash__": hook}, matrix={"causes": {"one": cause(RESULT)}}))
        self.assertIn("from the matrix", about(hooks={"__hash__": hook}, matrix={"causes": {"one": cause(ERROR)}}))


if __name__ == "__main__":
    unittest.main()
