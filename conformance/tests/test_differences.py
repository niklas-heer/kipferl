"""Give a name a new difference, and expect the check to ask for a cause."""

import copy
import tempfile
import unittest
from pathlib import Path

from .support import HarnessTest  # First, because it makes `harness` importable.

from harness import differences, inventory  # isort: skip
from harness.differences import Cause

KNOWN = {"a/case": {"known_failures": {"all": {"reason": "a person wrote this", "fails_as": "x", "about": ["m.b"]}}}}
STATUS = {
    "cases": KNOWN,
    "symbols": {
        "builtins.f": {"status": "different", "reasons": ["rejects key"]},
        "m.a": {"status": "different", "reasons": ["rejects key", "has another type"]},
        "m.b": {"status": "different", "reasons": ["a person wrote this"]},
        "m.c": {"status": "different", "reasons": [differences.NO_CAUSE], "failing": ["m.c.x"]},
        "m.d": {"status": "verified"},
        "m.e": {"status": "unknown", "reasons": ["nobody could decide"], "passing": ["m.e.x"]},
    },
}
CAUSES = {
    "keys": Cause("some functions refuse their keywords", "error", {"builtins.f": ["rejects key"], "m.a": ["rejects key"]}, ("f(key=1)", "1", "TypeError: no")),
    "types": Cause("some values have another type", "result", {"m.a": ["has another type"]}, ("type(a) is | None", "True", "False")),
}


class Differences(HarnessTest):
    def problems(self, change=lambda symbols: None, causes=CAUSES) -> list[str]:
        status = copy.deepcopy(STATUS)
        change(status["symbols"])
        return differences.problems(differences.from_status(status), causes)

    def test_every_name_has_a_cause(self):
        self.assertEqual(self.problems(), [])
        self.assertEqual(differences.by_case(STATUS), ["m.b", "m.c"])

    def test_a_new_name_needs_a_cause(self):
        self.assertEqual(self.problems(lambda symbols: symbols["m.d"].update(status="different", reasons=["rejects key"])), ["m.d: rejects key. No cause"])

    def test_a_changed_text_needs_a_cause_and_the_old_line_must_go(self):
        self.assertEqual(
            self.problems(lambda symbols: symbols["builtins.f"].update(reasons=["rejects key, other"])),
            ["builtins.f: rejects key, other. No cause", "builtins.f: 'rejects key' is no longer true. Remove it from keys"],
        )

    def test_a_second_reason_needs_a_cause_too(self):
        self.assertEqual(self.problems(lambda symbols: symbols["m.b"]["reasons"].append("rejects key")), ["m.b: rejects key. No cause"])

    def test_the_section_for_check_has_only_what_a_program_can_meet(self):
        causes = {
            "keys": CAUSES["keys"]._replace(when="a call passes the key", words=("key",)),
            "types": CAUSES["types"]._replace(names={"m.a": ["has another type", "gone"], "m.d": ["gone"]}),
            "more": CAUSES["keys"]._replace(effect="accepts-more"),
            "fixed": CAUSES["types"]._replace(names={"m.d": ["gone"]}),
        }
        self.assertEqual(
            differences.section(STATUS, causes),
            {
                "keys": {"about": "some functions refuse their keywords", "effect": "error", "names": CAUSES["keys"].names, "when": "a call passes the key", "words": ["key"]},
                "types": {"about": "some values have another type", "effect": "result", "names": {"m.a": ["has another type"]}},
            },
        )

    def test_a_condition_ends_the_sentence_of_check(self):
        self.assertEqual(differences.condition_problem("a call passes the option", ["option"]), "")
        for when, words in (("often", []), ("A call passes it", []), ("a call passes it.", []), ("", ["option"]), ("a call passes the option", ["the option"])):
            with self.subTest(when=when, words=words):
                self.assertNotEqual(differences.condition_problem(when, words), "")

    def test_a_name_without_any_reason_is_a_problem(self):
        self.assertEqual(self.problems(lambda symbols: symbols["m.d"].update(status="different")), ["m.d: gives no reason. No cause"])

    def test_a_fixed_name_leaves_no_line(self):
        self.assertEqual(self.problems(lambda symbols: symbols["builtins.f"].update(status="untested", reasons=[])), ["builtins.f: 'rejects key' is no longer true. Remove it from keys"])

    def test_one_reason_has_one_cause(self):
        twice = CAUSES | {"types": CAUSES["types"]._replace(names={"m.a": ["has another type", "rejects key"]})}
        self.assertEqual(self.problems(causes=twice), ["m.a: 'rejects key' stands in keys and in types"])

    def test_no_cause_excuses_a_value_for_too_few_arguments(self):
        entry = {"kind": "function", "accepts": {"counts": [1, 2], "keywords": [], "any_keyword": False}, "parameters": []}
        answers = {"kind": "function", "count 0": "", "count 1": "", "count 2": "", "count 3": "TypeError: f() takes 2 arguments", "keyword kf_no_such_parameter 1": "TypeError: f() got an unexpected keyword argument"}
        value = inventory.judge_symbol("m.d", entry, answers).reasons
        self.assertEqual(value, ["takes too few arguments: a call with 0 arguments gives a value"])
        causes = CAUSES | {"few": Cause("it needs no arguments at all here", "message", {"m.d": value})}
        self.assertEqual(self.problems(lambda symbols: symbols["m.d"].update(status="different", reasons=value), causes), [f"m.d: {value[0]}. Fix it, no cause can excuse that"])
        error = inventory.judge_symbol("m.d", entry, answers | {"count 0": "UnsupportedOperation: write"}).reasons
        self.assertEqual(error, ["takes too few arguments: a call with 0 arguments raises UnsupportedOperation: write"])
        causes["few"] = causes["few"]._replace(names={"m.d": error})
        self.assertEqual(self.problems(lambda symbols: symbols["m.d"].update(status="different", reasons=error), causes), [])

    def test_assign_and_prune(self):
        found = differences.from_status(STATUS)
        empty = {key: cause._replace(names={}) for key, cause in CAUSES.items()}
        one = differences.assign(found, empty, "keys", ["f"])
        self.assertEqual(one["keys"].names, {"builtins.f": ["rejects key"]})
        rest = differences.assign(found, one, "types", [])
        self.assertEqual(differences.problems(found, rest), [])
        del found["m.a"]
        self.assertEqual(differences.prune(found, CAUSES), {"keys": CAUSES["keys"]._replace(names={"builtins.f": ["rejects key"]})})
        with self.assertRaises(SystemExit):
            differences.assign(found, CAUSES, "no-such-cause", [])

    def test_the_file(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "differences.toml"
            path.write_text(differences.dump(CAUSES))
            self.assertEqual(differences.load(path), CAUSES)
            good, example = 'about = "some functions refuse their keywords"\n', '\nexample = ["f()", "1", "2"]'
            for wrong in ('about = "todo"\neffect = "error"' + example, good + example, good + 'effect = "bad"' + example, good + 'effect = "result"', good + 'effect = "unknown"' + example, good + 'effect = "error"\nexample = ["f()", "1"]', good + f'effect = "error"{example}\nwrong_result = "x"', good + f'effect = "error"{example}\nwhen = "a call passes the key"\nwords = "key"', good + f'effect = "error"{example}\nwhen = "a call passes the key"\nwords = [1]'):
                path.write_text(f"[keys]\n{wrong}\n")
                with self.subTest(wrong), self.assertRaises(SystemExit):
                    differences.load(path)
        self.assertEqual(differences.dump(differences.load()), differences.FILE.read_text())

    def test_an_unknown_name_needs_a_cause_unless_a_case_passes(self):
        self.assertEqual(self.problems(lambda symbols: symbols["m.e"].pop("passing")), ["m.e: nobody could decide. No cause"])

    def test_the_reason_of_a_failing_case_is_enough(self):
        self.assertEqual(self.problems(lambda symbols: symbols["m.c"].update(status="unknown")), [])
        self.assertEqual(self.problems(lambda symbols: (symbols["m.c"].update(status="unknown"), symbols["m.c"].pop("failing"))), [f"m.c: {differences.NO_CAUSE}. No cause"])


if __name__ == "__main__":
    unittest.main()
