"""Inventory, claims, fuzzing and the known-failure list, each with an attempt to fool it."""

import ast
import json
import random
import shutil
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from .support import HarnessTest  # First, because it makes `harness` importable.

from harness import claims, compare, edit, fuzz, inventory, lint, runner, status  # isort: skip
from harness.case import CaseError, parse
from harness.execute import Program, python_program

STATUS = {
    "python": "3.12.14",
    "evidence": [{"target": "linux-x86_64"}],
    "summary": {"behaviours": {"passing": 7, "failing": 3}, "corpus": {"passing": 1, "scripts": 50}},
}


class ReleaseFiles(HarnessTest):
    """The status is about the static release files, also when a glibc build ran."""

    CASE = b"# behaviour: math.sin.last-digit\n# known-failure[musl]: the last digits can differ in release builds\n# known-signature[musl]: %s\nprint(1)\n"

    def elf(self, *segments: int) -> str:
        path = Path(self.folder.name) / "program"
        head = b"\x7fELF\x02\x01".ljust(32, b"\0") + (64).to_bytes(8, "little") + bytes(14) + (56).to_bytes(2, "little") + len(segments).to_bytes(2, "little")
        path.write_bytes(head.ljust(64, b"\0") + b"".join(kind.to_bytes(4, "little").ljust(56, b"\0") for kind in segments))
        return str(path)

    def test_static(self):
        self.assertTrue(runner.is_static(self.elf(1, 1, 2)))
        self.assertFalse(runner.is_static(self.elf(6, 3, 1)))
        self.assertFalse(runner.is_static(__file__))

    @unittest.skipUnless(runner.target_os() == "linux", "only the Linux files are static")
    def test_both_builds_give_the_same_status(self):
        passes, signature = parse(self.CASE % b"x", Path("a.py"), "math/a"), "stdout line 1: expected '1', got '2'"
        fails = parse(self.CASE % signature.encode(), Path("a.py"), "math/a")
        found = []
        for static, case, outcome in ((False, passes, "pass"), (True, fails, "known")):
            result = runner.Result(case.name, "raw", outcome, case=case)
            with mock.patch.object(self.runtime, "static", static), mock.patch.object(runner, "run_all", return_value=[result]):
                self.assertEqual("musl" in self.runtime.tags, static)
                found.append(status.run_cases([case], [self.runtime], self.baseline, 1)[0]["math.sin.last-digit"]["results"])
        self.assertEqual(found, [{"full": "fail"}] * 2)

    SIGNATURE = "stdout line 1: expected '1', got '2'"

    def entry(self, static: bool, committed: dict | None = None, header: str = "", effect: str = compare.ERROR, wrong: str = "", tags: str = "musl") -> dict:
        """What a run puts into the status for the case. Only the static file fails. With `committed` it is the finished entry."""
        source = (self.CASE % self.SIGNATURE.encode()).replace(b"[musl]", f"[{tags}]".encode())
        case = parse(header.encode() + source, Path("a.py"), "math/a")
        with mock.patch.object(self.runtime, "static", static):
            known = case.known_for(self.runtime.tags)
            result = runner.Result(case.name, "raw", "known" if known else "pass", case=case, effect=effect if known else compare.RESULT, wrong_before=wrong if known else "")
            with mock.patch.object(runner, "run_all", return_value=[result]):
                entries = status.run_cases([case], [self.runtime], self.baseline, 1)[1]
        if committed is not None:
            status.keep_measured(entries, {"math/a": committed})
        return entries["math/a"]

    @staticmethod
    def changed(entry: dict, tags: str = "musl", **changes) -> dict:
        """The entry with other values for its failure. None removes one."""
        copy = json.loads(json.dumps(entry))
        copy["known_failures"][tags] = {key: value for key, value in (copy["known_failures"][tags] | changes).items() if value is not None}
        return copy

    @unittest.skipUnless(runner.target_os() == "linux", "only the Linux files are static")
    def test_a_glibc_run_keeps_the_effect_that_the_static_files_showed(self):
        for effect, wrong in ((compare.RESULT, ""), (compare.ERROR, ""), (compare.MESSAGE, ""), (compare.RESULT, "stdout line 1: a")):
            with self.subTest(effect=effect, wrong=wrong):
                committed = self.entry(True, effect=effect, wrong=wrong)
                self.assertEqual(committed["known_failures"]["musl"]["effect"], effect)
                self.assertEqual(self.entry(False, committed), committed)

    @unittest.skipUnless(runner.target_os() == "linux", "only the Linux files are static")
    def test_the_static_files_measure_the_effect_again(self):
        measured = self.entry(True)
        for changes in ({"effect": compare.MESSAGE}, {"effect": None}, {"wrong_before": "stdout line 1: a"}):
            with self.subTest(changes):
                committed = self.changed(measured, **changes)
                self.assertEqual(self.entry(True, committed), measured)
                self.assertNotEqual(measured, committed)  # which is what the check reports

    @unittest.skipUnless(runner.target_os() == "linux", "only the Linux files are static")
    def test_a_glibc_run_takes_no_effect_that_nobody_measured_for_this_failure(self):
        measured = self.entry(True)
        for committed in (
            {},
            {**measured, "sha256": "0" * 64},
            self.changed(measured, effect=None),
            self.changed(measured, effect="harmless"),
            self.changed(measured, effect=compare.ACCEPTS),
            self.changed(measured, effect=compare.UNKNOWN),
            self.changed(measured, effect=status.UNMEASURED),
            self.changed(measured, fails_as="stdout line 1: expected '1', got '3'"),
        ):
            with self.subTest(committed), self.assertRaisesRegex(SystemExit, "math/a: known-failure.musl. happens only in the static Linux files"):
                self.entry(False, committed)

    @unittest.skipUnless(runner.target_os() == "linux", "only the Linux files are static")
    def test_a_failure_that_no_published_file_has_gets_no_effect(self):
        # The runtime under test is the full one in the raw mode on Linux, so neither of these can happen in any build of it.
        for tags in ("macos,musl", "core,musl"):
            label = "+".join(tags.split(","))
            measured = self.entry(True, tags=tags)
            committed = self.changed(measured, label, effect=compare.RESULT)
            for static in (False, True):
                with self.subTest(tags, static=static):
                    found = self.entry(static, committed, tags=tags)
                    self.assertNotIn("effect", found["known_failures"][label])
                    self.assertEqual(found, measured)
                    self.assertNotEqual(found, committed)

    @unittest.skipUnless(runner.target_os() == "linux", "only the Linux files are static")
    def test_both_builds_agree_when_the_static_file_fails_in_another_way(self):
        """glibc has a failure of its own there. The status is about the other one."""
        header = "# known-failure: it gives another result in every build\n# known-signature: y\n"
        committed = self.entry(True, header=header)
        self.assertNotIn("effect", committed["known_failures"]["all"])
        self.assertEqual(self.entry(False, committed, header, effect=compare.MESSAGE), committed)


class Inventory(HarnessTest):
    ENTRY = {"kind": "function", "signature": "(a, *, b=1)", "parameters": [["a", "POSITIONAL_OR_KEYWORD"], ["b", "KEYWORD_ONLY"]], "accepts": {"counts": [1], "keywords": ["a", "b"], "any_keyword": False}}

    def judge(self, definition: str) -> inventory.Judgement:
        surface = {"json": {"kind": "module"}, "json.f": self.ENTRY}
        # Only the definition differs between the runtimes, so CPython can play both.
        source = inventory.PRELUDE + f"import json\n{definition}\n" + inventory._probe_line("json.f", surface)
        _, lines = inventory.Host(python_program(self.python)).execute(source)
        return inventory.judge_symbol("json.f", self.ENTRY, {what: ast.literal_eval(detail) for _, what, detail in lines})

    def test_same_signature(self):
        self.assertEqual(self.judge("json.f = lambda a, *, b=1: 0"), ("same", [], {}))

    def test_missing_keyword(self):
        self.assertEqual(self.judge("json.f = lambda a: 0"), ("different", ["rejects the keywords b"], {"rejected_keywords": ["b"]}))

    def test_swallow_every_keyword(self):
        self.assertIn("accepts keywords that do not exist", self.judge("json.f = lambda *a, **k: 0")[1])

    def test_a_missing_argument_hides_no_keyword(self):
        """Asking for a missing argument first says nothing about the keyword."""
        rude = """
def f(*a, **k):
    if not a:
        raise TypeError("f() missing 1 required positional argument: 'a'")
    if len(a) > 1:
        raise TypeError("f() takes 1 positional argument but 2 were given")
    if "b" in k or "kf_no_such_parameter" in k:
        raise TypeError("f() got an unexpected keyword argument")
json.f = f
"""
        self.assertEqual(self.judge(rude), ("different", ["rejects the keywords b"], {"rejected_keywords": ["b"], "not_compared": ["a"]}))

    def test_a_number_that_the_type_check_hides(self):
        """date(value) complains about the type of the year and not about the missing month. So a runtime may do both."""
        entry = {"kind": "function", "signature": None, "parameters": [], "accepts": {"counts": [3], "keywords": [], "any_keyword": False, "unclear": [1, 2]}}
        answers = {"kind": "function", f"keyword {inventory.BOGUS} 3": "TypeError: f() got an unexpected keyword argument"}
        for taken, reasons in ([1, 2, 3], []), ([3], []), ([2], ["rejects calls with 3 arguments"]), ([0, 3], ["takes too few arguments: a call with 0 arguments gives a value"]):
            counts = {f"count {count}": "" if count in taken else "TypeError: f() takes exactly 3 arguments" for count in range(5)}
            self.assertEqual(inventory.judge_symbol("json.f", entry, answers | counts).reasons, reasons, taken)

    def test_cpython_itself_takes_no_invented_keyword(self):
        surface = json.loads(inventory.surface_path("linux").read_text())
        wrong = [
            name
            for name, entry in surface.items()
            if entry.get("accepts", {}).get("any_keyword") and entry["signature"] is not None and not any(kind == "VAR_KEYWORD" for _, kind in entry["parameters"])
        ]
        self.assertEqual(wrong, [])

    def member(self, definition: str, instance: str | None) -> inventory.Judgement:
        """Judge json.C.x, an attribute, on a class from `definition`."""
        surface = {"json.C": {"kind": "class", **({"instance": instance} if instance else {})}, "json.C.x": {"kind": "attribute"}}
        source = inventory.PRELUDE + f"import json\n{definition}\n" + inventory._probe_line("json.C.x", surface)
        _, lines = inventory.Host(python_program(self.python)).execute(source)
        return inventory.judge_symbol("json.C.x", surface["json.C.x"], {what: ast.literal_eval(detail) for _, what, detail in lines})

    def test_an_attribute_may_live_on_the_instance(self):
        on_instance = "class C:\n    def __init__(self): self.x = 1\njson.C = C"
        nothing = "class C: pass\njson.C = C"
        on_class = "class C:\n    x = 1\njson.C = C"
        needs_more = "class C:\n    def __init__(self, a): self.x = 1\njson.C = C"
        self.assertEqual(self.member(on_instance, "json.C()")[0], "same")
        self.assertEqual(self.member(nothing, "json.C()")[0], "missing")
        self.assertEqual(self.member(on_class, None)[0], "same")
        # Without an instance, or when it cannot be made, the answer is open. A wrong "missing" is as bad as a wrong "works".
        for source, instance in ((on_instance, None), (nothing, None), (needs_more, "json.C()")):
            self.assertEqual(self.member(source, instance), ("unknown", [inventory.NO_INSTANCE], {}))

    def test_a_shipped_module_must_be_listed(self):
        judged = {"json": inventory.Judgement("same"), "shelve": inventory.Judgement("unknown", [inventory.UNLISTED])}
        with self.assertRaisesRegex(SystemExit, "shelve"):
            inventory.require_listed(judged)
        inventory.require_listed({"json": judged["json"]})

    def test_every_module_of_kipferl_is_known(self):
        self.assertEqual(inventory.module_problems(inventory.shipped()), [])

    def test_a_new_module_and_a_needless_reason(self):
        modules = {"json", "copyreg", "tui", "xml"}
        self.assertEqual(inventory.module_problems(modules, {"tui": "a reason"}), [])
        self.assertIn("ships shelve", *inventory.module_problems(modules | {"shelve"}, {"tui": "a reason"}))
        self.assertIn("ships json.tool", *inventory.module_problems(modules | {"json.tool"}, {"tui": "a reason"}))
        self.assertIn("ships tui", *inventory.module_problems(modules, {}))
        self.assertIn("does not ship pkpy", *inventory.module_problems(modules, {"tui": "a reason", "pkpy": "a reason"}))
        self.assertIn("json stands in DETAILED", *inventory.module_problems(modules, {"tui": "a reason", "json": "a reason"}))

    def test_a_list_of_modules_that_nobody_can_read(self):
        path = Path(self.folder.name) / "modules.rs"
        path.write_text("pub const MODULES: &[Module] = &[];\n")
        with self.assertRaisesRegex(SystemExit, "cannot read"):
            inventory.shipped(path)

    def test_documented_names_outside_all_and_bases_of_a_module(self):
        surface = json.loads(inventory.surface_path("linux").read_text())
        self.assertIn("os.PathLike", surface)
        self.assertEqual(surface["subprocess.CalledProcessError"]["bases"], ["subprocess.SubprocessError", "Exception", "BaseException"])
        self.assertEqual(surface["os.stat_result"]["instance"], "os.stat('.')")

    def test_a_placeholder_is_not_a_function(self):
        self.assertEqual(self.judge("json.f = None")[0], "different")

    def test_no_answer_is_unknown(self):
        self.assertEqual(inventory.judge_symbol("json.f", self.ENTRY, {})[0], "unknown")
        self.assertEqual(inventory.judge_symbol("json.f", self.ENTRY, {"crash": "signal:SIGSEGV"})[0], "unknown")

    def test_an_alias_is_not_its_own_exception(self):
        entry = {"kind": "class", "name": "JSONDecodeError", "bases": ["ValueError"], "signature": None, "parameters": []}
        self.assertEqual(inventory.judge_symbol("json.JSONDecodeError", entry, {"kind": "class", "name": "ValueError"})[0], "different")


class Drift(unittest.TestCase):
    """The committed status must be about the program that the check runs."""

    def problems(self, **changes) -> list[str]:
        committed = status.load()
        fresh = json.loads(json.dumps(committed))
        fresh["evidence"][0].update(changes)
        with mock.patch.object(status, "load", lambda: committed), mock.patch.object(status, "render", lambda *_: status.PAGE.read_text()):
            return status.drift(fresh, {})

    def test_the_page_does_not_depend_on_the_order_of_the_run(self):
        def backwards(value):
            return {name: backwards(value[name]) for name in reversed(value)} if isinstance(value, dict) else value

        surface = json.loads(inventory.surface_path("linux").read_text())
        committed = status.load()
        self.assertEqual(status.render(backwards(committed), surface), status.render(committed, surface))

    def test_a_rebuild_is_no_change(self):
        self.assertEqual(self.problems(sha256="0" * 64), [])

    def test_another_version_target_profile_or_mode(self):
        for change in ({"kipferl": "9.9.9"}, {"target": "linux-aarch64"}, {"profile": "small"}, {"mode": "other"}):
            with self.subTest(change):
                found = self.problems(**change)
                self.assertEqual(len(found), 1, found)
                self.assertIn(next(iter(change.values())), found[0])
                self.assertIn("the committed status is about other programs", found[0])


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
            "No dependencies, full CPython compatibility.",
            "No setup and full CPython compatibility.",
            "Without a single dependency: fully compatible with Python.",
            "There are no known gaps in its full CPython compatibility.",
            "It does not need CPython but is fully compatible.",
            "It isn't slow (and it is fully compatible).",
            "You do not need anything else for full CPython compatibility.",
            'description = "No runtime to install - runs all Python programs"',
        ):
            self.assertTrue(self.find(text), text)

    def test_honest_text(self):
        for text in (
            "Kipferl is not fully compatible with CPython.",
            "We never claim full compatibility.",
            "There is no full CPython compatibility.",
            "There is no promise of full compatibility.",
            "Kipferl isn\u2019t a drop-in replacement for Python.",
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

    def test_a_line_may_wait_for_its_text_until_a_version(self):
        path = Path(tempfile.mkdtemp()) / "reviewed.toml"
        self.addCleanup(shutil.rmtree, path.parent)
        path.write_text('[[reviewed]]\nfile = "a.md"\nreason = "a person has checked this"\nsentences = ["Kipferl follows CPython."]\n[[reviewed]]\nfile = "a.md"\nuntil = "0.11.0"\nreason = "a person has checked this"\nsentences = ["Kipferl differs from CPython."]\n')
        self.assertEqual(claims.moving("0.10.9", path), {("a.md", "Kipferl differs from CPython.")})
        self.assertEqual(claims.moving("0.11.0", path), set())
        self.assertEqual(len(claims.reviewed(path)["a.md"]), 2)
        known, needless = claims.reviewed(path)["a.md"], {"Kipferl differs from CPython."}
        check = lambda text, **options: claims.check_sentences("a.md", text, {"symbols": {}}, known, **options)
        self.assertEqual(check("Kipferl follows CPython.", needless=needless), [])
        self.assertEqual(check("Kipferl follows CPython. Kipferl differs from CPython.", needless=needless), [])
        self.assertIn("no longer says this", check("Kipferl follows CPython.")[0])
        self.assertIn("no longer says this", check("Kipferl differs from CPython.", needless=needless)[0])
        path.write_text('[[reviewed]]\nfile = "a.md"\nuntil = "soon"\nreason = "a person has checked this"\nsentences = ["Kipferl follows CPython."]\n')
        with self.assertRaises(SystemExit):
            claims.moving("0.10.0", path)

    def test_a_record_needs_its_correction(self):
        claim, correction = "Kipferl passes 1,669/1,669 compatibility checks.", "These old numbers are wrong, see the status."
        self.assertEqual(claims.check_record("old.md", f"{correction}\n{claim}", correction, STATUS), [])
        self.assertEqual(len(claims.check_record("old.md", f"{claim}\n{correction}", correction, STATUS)), 1)
        self.assertEqual(len(claims.check_record("old.md", claim, correction, STATUS)), 2)

    def test_every_public_file_is_checked(self):
        names = {path.relative_to(claims.ROOT).as_posix() for path in claims.files()}
        self.assertLessEqual({"README.md", "docs/roadmap.md", "CHANGELOG.md", "benchmarks/results.md", "Cargo.toml", "crates/kipferl-cli/Cargo.toml", "crates/kipferl-runtime/src/lib.rs", "mise.toml"}, names)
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
        edit.record_known(case, "run() returns a plain dict here", signature or first.signature, about="subprocess.run")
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
        text = "# behaviour: os.path.join.joins-parts\n# known-failure: join puts no slash between\n# known-signature: x\nimport os.path\nprint(os.path.join('a', 'b'))\n"
        case = parse(text.encode(), Path(self.folder.name) / "p.py", "area/p")
        self.assertEqual(runner.judge(case, self.runtime, self.baseline).outcome, "unexpected-pass")
        edit.promote(case)
        self.assertNotIn("known", case.path.read_text())

    def test_a_reason_must_name_what_it_is_about(self):
        """`kipferl check` shows the reason for these names, so a missing oct() may not count against Path.stat."""
        header = "# behaviour: pathlib.Path.stat.reports-size\n# known-failure: {}\n# known-signature: {}\n"
        one, two = header, "# behaviour: os.stat.reports-size\n" + header
        wrong = "NameError: name 'oct' is not defined"
        for text, words in {
            one.format("there is a gap", wrong): "speaks of oct",
            one.format("there is no oct()", "x"): "speaks of oct",
            two.format("the size is wrong", "x"): "claims 2 names",
            two.format("the size is wrong", "x") + "# known-about: os.stat, os.no_such_name\n": "CPython has no os.no_such_name",
        }.items():
            with self.subTest(text):
                self.assertIn(words, " ".join(lint._about(parse(text.encode() + b"print(1)\n", Path("p.py"), "area/p"))))
        for text in (one.format("the size is wrong", "x"), one.format("stat() gives a wrong size", "x"), one.format("there is no oct()", wrong) + "# known-about: builtins.oct\n"):
            self.assertEqual(lint._about(parse(text.encode() + b"print(1)\n", Path("p.py"), "area/p")), [])

    def test_a_failure_counts_against_the_names_it_is_about(self):
        known = {"reason": "there is no oct()", "fails_as": "x", "about": ["builtins.oct"]}
        cases = {"area/p": {"behaviours": ["pathlib.Path.stat.reports-size"], "known_failures": {"all": known}}}
        behaviours = {"pathlib.Path.stat.reports-size": {"case": "area/p", "results": {"full": "fail"}}}
        symbol = lambda name, claimed: status._symbol(name, inventory.Judgement("same"), {}, claimed, behaviours, cases, {})
        self.assertEqual(symbol("pathlib.Path.stat", list(behaviours)), {"status": "untested", "kind": "pathlib", "failing": list(behaviours)})
        self.assertEqual(symbol("builtins.oct", []), {"status": "different", "kind": "builtins", "reasons": ["there is no oct()"]})
        known["about"] = ["pathlib.Path.stat"]
        self.assertEqual(symbol("pathlib.Path.stat", list(behaviours))["status"], "different")

    def test_recording_again_keeps_what_it_is_about(self):
        known, _ = self.recorded()
        edit.record_known(known, "another reason", "x")
        self.assertIn("# known-about: subprocess.run\n", known.path.read_text())
        edit.promote(parse(known.path.read_bytes(), known.path, "area/known"))
        self.assertNotIn("known-", known.path.read_text())

    def test_recording_again_keeps_when_it_matters_and_promoting_drops_it(self):
        known, _ = self.recorded()
        known.path.write_text(known.path.read_text().replace("# known-about: subprocess.run\n", "# known-about: subprocess.run\n# known-when: the program asks for bytes\n# known-words: text, stdout\n"))
        known = parse(known.path.read_bytes(), known.path, "area/known")
        edit.record_known(known, "another reason", "x")
        again = parse(known.path.read_bytes(), known.path, "area/known")
        self.assertEqual([(entry.when, entry.words) for entry in again.known.values()], [("the program asks for bytes", ["text", "stdout"])])
        self.assertEqual(again.fingerprint(), known.fingerprint())
        edit.promote(again)
        self.assertNotIn("known-", known.path.read_text())

    def test_a_condition_must_end_a_sentence(self):
        start = "# behaviour: os.path.join.joins-parts\n# known-failure: it joins nothing at all\n# known-signature: x\n"
        for lines in ("# known-when: often\n", "# known-when: The program joins two parts.\n", "# known-words: sep\n"):
            with self.subTest(lines), self.assertRaises(CaseError):
                parse((start + lines).encode(), Path("p.py"), "area/p")

    def test_a_reason_is_required(self):
        with self.assertRaises(CaseError):
            parse(b"# behaviour: os.path.join.joins-parts\n# known-signature: x\n", Path("p.py"), "area/p")


if __name__ == "__main__":
    unittest.main()
