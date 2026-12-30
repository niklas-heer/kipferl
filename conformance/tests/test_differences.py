"""Give a name a new difference, and expect the check to ask for a cause."""

import copy
import tempfile
import unittest
from pathlib import Path

from .support import HarnessTest  # First, because it makes `harness` importable.

from harness import differences  # isort: skip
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
        "m.e": {"status": "unknown", "reasons": ["nobody could decide"]},
    },
}
CAUSES = {
    "keys": Cause("some functions refuse their keywords", "", {"builtins.f": ["rejects key"], "m.a": ["rejects key"]}),
    "types": Cause("some values have another type", "type(a) is | False", {"m.a": ["has another type"]}),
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

    def test_a_name_without_any_reason_is_a_problem(self):
        self.assertEqual(self.problems(lambda symbols: symbols["m.d"].update(status="different")), ["m.d: gives no reason. No cause"])

    def test_a_fixed_name_leaves_no_line(self):
        self.assertEqual(self.problems(lambda symbols: symbols["builtins.f"].update(status="untested", reasons=[])), ["builtins.f: 'rejects key' is no longer true. Remove it from keys"])

    def test_one_reason_has_one_cause(self):
        twice = CAUSES | {"types": CAUSES["types"]._replace(names={"m.a": ["has another type", "rejects key"]})}
        self.assertEqual(self.problems(causes=twice), ["m.a: 'rejects key' stands in keys and in types"])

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
            path.write_text('[keys]\nabout = "todo"\n')
            with self.assertRaises(SystemExit):
                differences.load(path)
        self.assertEqual(differences.dump(differences.load()), differences.FILE.read_text())

    def test_the_page_shows_dangerous_causes_first(self):
        page = differences.render(STATUS, CAUSES)
        self.assertEqual(page[0], "## Why 4 names are different")
        self.assertEqual(
            page[6:9],
            [
                "| some values have another type | 1 | type(a) is \\| False | `m.a` |",
                "| some functions refuse their keywords | 2 | no | `f`, `m.a` |",
                "| A case shows the difference, see [Known differences](#known-differences) | 2 | see there | `m.b`, `m.c` |",
            ],
        )
        self.assertIn("Without a cause (1): `m.a`.", differences.render(STATUS, {"keys": CAUSES["keys"]}))


if __name__ == "__main__":
    unittest.main()
