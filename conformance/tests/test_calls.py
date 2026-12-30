"""Break a function of the library, and expect the random calls to say how."""

import json
import unittest

from .support import HarnessTest  # First, because it makes `harness` importable.

from harness import calls, inventory  # isort: skip
from harness.execute import python_program
from harness.surface_config import NOT_RANDOM, SAFE_CALLS

SURFACE = json.loads(inventory.surface_path("linux").read_text())


class Calls(HarnessTest):
    def found(self, name: str, change: str, count: int = 12) -> list[tuple[str, str]]:
        """What the comparison says about a Python that does this first."""
        path = self.folder.name + "/changed.py"
        with open(path, "w") as file:
            file.write(f"import sys\n{change}\nsys.argv = sys.argv[1:]\nexec(compile(open(sys.argv[0]).read(), sys.argv[0], 'exec'))\n")
        right, changed = python_program(self.python), python_program(self.python)
        changed.command = [self.python, "-W", "ignore", "-B", path, "case.py"]
        found, counts, _ = calls.compare(right, changed, SURFACE, calls.generate({name: SURFACE[name]}, 0, count))
        self.assertTrue(found or counts)
        return sorted({(item.kind, item.call.name) for item in found})

    def test_cpython_is_like_itself(self):
        self.assertEqual(self.found("math.fabs", ""), [])

    def test_another_result(self):
        self.assertEqual(self.found("math.fabs", "import math\nreal = math.fabs\nmath.fabs = lambda value: -real(value)"), [("result", "math.fabs")])

    def test_an_error_is_no_other_result(self):
        self.assertEqual(self.found("math.fabs", "import math\ndef fail(*values): raise ValueError\nmath.fabs = fail"), [])

    def test_a_crash(self):
        self.assertEqual(self.found("math.fabs", "import math, os\nmath.fabs = lambda *values: os.kill(os.getpid(), 11)"), [("crash", "math.fabs")])
        self.assertEqual(self.found("math.fabs", "import math, os\nmath.fabs = lambda *values: os._exit(0)"), [("crash", "math.fabs")])

    def test_an_answer_that_changes(self):
        self.assertEqual(self.found("math.fabs", "import math, time\nmath.fabs = lambda *values: time.perf_counter_ns()"), [("unstable", "math.fabs")])

    def test_the_seed_decides(self):
        some = {name: SURFACE[name] for name in ("math.fabs", "builtins.len", "textwrap.dedent")}
        self.assertEqual(calls.generate(some, 3, 50), calls.generate(some, 3, 50))
        self.assertNotEqual(calls.generate(some, 3, 50), calls.generate(some, 4, 50))

    def test_nothing_dangerous_is_called(self):
        names = set(calls.callables(SURFACE))
        self.assertGreater(len(names), 2000)
        self.assertEqual({name for name in names if name.startswith(("os.", "subprocess.", "shutil.", "signal.")) and name not in SAFE_CALLS and not name.startswith("os.path.")}, set())
        self.assertEqual(SAFE_CALLS - names, set())  # a wrong name would never run
        self.assertEqual(NOT_RANDOM - {name for name, entry in SURFACE.items() if entry["kind"] == "module"}, set())


if __name__ == "__main__":
    unittest.main()
