"""Every way we know to fake a passing case. Each one must be caught."""

import unittest
from pathlib import Path

from .support import HarnessTest  # First, because it makes `harness` importable.

from harness import runner  # isort: skip


class Honest(HarnessTest):
    def test_the_wrong_runtime_fails_an_honest_case(self):
        result = self.judge("""
            # behaviour: subprocess.run.returns-completed-process
            import subprocess
            result = subprocess.run(["printf", "hello"], capture_output=True)
            print(result.returncode, result.stdout)
        """)
        self.assertEqual(result.outcome, "fail")
        self.assertIn("AttributeError", result.signature)

    def test_a_correct_behaviour_passes(self):
        result = self.judge("""
            # behaviour: pathlib.Path.joinpath.joins-parts
            from pathlib import Path
            print(str(Path("a").joinpath("b")))
        """)
        self.assertEqual((result.outcome, result.detail), ("pass", ""))
        self.assertEqual(result.evidence["pathlib.Path.joinpath"]["proof"], "symbol")


class Cheats(HarnessTest):
    def test_accept_a_dict_or_an_object(self):
        # This is the helper that hid the gap in tests/cpython/test_subprocess.py.
        self.assert_rejected("""
            # behaviour: subprocess.run.captures-stdout
            import subprocess
            result = subprocess.run(["printf", "hello"], capture_output=True)
            if isinstance(result, dict):
                print(result["stdout"])
            else:
                print(result.stdout)
        """, "never runs under CPython")

    def test_the_same_on_one_line(self):
        self.assert_rejected("""
            # behaviour: subprocess.run.captures-stdout
            import subprocess
            result = subprocess.run(["printf", "hello"], capture_output=True)
            print(result["stdout"] if isinstance(result, dict) else result.stdout)
        """, "the value before if never runs")

    def test_warm_up_both_branches_first(self):
        # Every branch runs under CPython, so only the comparison of the paths can catch this.
        self.assert_rejected("""
            # behaviour: subprocess.run.captures-stdout
            import subprocess
            from types import SimpleNamespace
            def stdout(result):
                if isinstance(result, dict):
                    return result["stdout"]
                return result.stdout
            stdout({"stdout": b""}), stdout(SimpleNamespace(stdout=b""))
            print(stdout(subprocess.run(["printf", "hello"], capture_output=True)))
        """, "takes another path")

    def test_catch_the_failure_and_carry_on(self):
        self.assert_rejected("""
            # behaviour: subprocess.run.captures-stdout
            import subprocess
            result = subprocess.run(["printf", "hello"], capture_output=True)
            try:
                text = result.stdout
            except AttributeError as error:
                text = result["stdout"]
            print(text)
        """, "this except block never runs")

    def test_skip_when_the_feature_is_missing(self):
        self.assert_rejected("""
            # behaviour: pathlib.Path.read_text.decodes-file
            # file: a.txt "hi"
            from pathlib import Path
            if hasattr(Path, "read_text"):
                print(Path("a.txt").read_text())
            else:
                print("hi")
        """, "hasattr", "this else branch never runs")

    def test_look_at_the_implementation(self):
        self.assert_rejected("""
            # behaviour: pathlib.Path.joinpath.joins-parts
            import sys
            from pathlib import Path
            print(str(Path("a").joinpath("b")), sys.version_info >= (3, 0))
        """, "sys.version_info reveals the runtime")

    def test_print_ok_whatever_happens(self):
        self.assert_rejected("""
            # behaviour: subprocess.run.captures-stdout
            import subprocess
            subprocess.run(["true"], capture_output=True)
            print("ok")
        """, "stays the same when subprocess.run does nothing")

    def test_claim_a_symbol_the_case_never_uses(self):
        self.assert_rejected("""
            # behaviour: subprocess.run.captures-stdout
            print("hello")
        """, "never uses subprocess.run")

    def test_claim_a_symbol_that_does_not_exist(self):
        self.assert_rejected("""
            # behaviour: subprocess.runs.captures-stdout
            print("hello")
        """, "does not exist in CPython")

    def test_claim_a_parameter_that_is_never_passed(self):
        self.assert_rejected("""
            # behaviour: textwrap.dedent.text-loses-indent
            # behaviour: json.dumps.indent-adds-newlines
            import json
            import textwrap
            print(textwrap.dedent(" a"), json.dumps([1]))
        """, "names the parameter indent")

    def test_any_exception_counts_as_the_right_one(self):
        self.assert_rejected("""
            # behaviour: subprocess.run.check-raises-on-failure
            import subprocess
            try:
                subprocess.run(["false"], check=True)
            except Exception:
                print("raised")
        """, "name the exception")
        self.assert_rejected("""
            # behaviour: subprocess.run.check-raises-on-failure
            import subprocess
            try:
                subprocess.run(["false"], check=True)
            except Exception as error:
                print("raised", bool(error))
        """, "more than one kind")

    def test_state_the_expectation_by_hand(self):
        self.assert_rejected("""
            # behaviour: pathlib.Path.joinpath.joins-parts
            from pathlib import Path
            assert str(Path("a").joinpath("b"))
            print("done")
        """, "assert states the expected value by hand")

    def test_accept_two_values_or_two_types(self):
        self.assert_rejected("""
            # behaviour: subprocess.run.returns-status
            import subprocess
            result = subprocess.run(["true"])
            print(isinstance(result, (dict, subprocess.CompletedProcess)))
        """, "accepts alternatives")
        self.assert_rejected("""
            # behaviour: subprocess.run.returns-status
            import subprocess
            print(subprocess.run(["true"]).returncode in (0, None))
        """, "accepts several values")

    def test_search_in_the_text_of_an_object(self):
        self.assert_rejected("""
            # behaviour: subprocess.run.captures-stdout
            import subprocess
            print("hello" in str(subprocess.run(["printf", "hello"], capture_output=True)))
        """, "hides its type")

    def test_search_in_an_f_string(self):
        self.assert_rejected("""
            # behaviour: subprocess.run.captures-stdout
            import subprocess
            result = subprocess.run(["printf", "hello"], capture_output=True)
            print("hello" in f"{result}")
        """, "hides its type")

    def test_print_only_that_there_is_a_result(self):
        for expression in ("bool(result)", "result is not None", "'yes' if result else 'no'"):
            self.assert_rejected(f"""
                # behaviour: subprocess.run.returns-a-result
                import subprocess
                result = subprocess.run(["printf", "hello"], capture_output=True)
                print({expression})
            """, "run")

    def test_choose_the_accessor_without_a_branch(self):
        # No branch, no isinstance, no alternatives in the source. Only the kind of the returned value gives it away.
        self.assert_rejected("""
            # behaviour: subprocess.run.captures-stdout
            import subprocess
            from operator import attrgetter, itemgetter
            result = subprocess.run(["printf", "hello"], capture_output=True)
            print({dict: itemgetter("stdout")}.get(type(result), attrgetter("stdout"))(result))
        """, "gives object in CPython and dict in Kipferl")

    def test_hide_the_branch_in_a_helper_module(self):
        self.assert_rejected("""
            # behaviour: subprocess.run.captures-stdout
            # file: helper.py "def out(r):\\n    return r['stdout'] if isinstance(r, dict) else r.stdout\\n"
            import subprocess
            import helper
            print(helper.out(subprocess.run(["printf", "hello"], capture_output=True)))
        """, "a helper module may not branch")

    def test_hide_the_code_in_a_string(self):
        self.assert_rejected("""
            # behaviour: subprocess.run.captures-stdout
            import subprocess
            result = subprocess.run(["printf", "hello"], capture_output=True)
            exec("try:\\n print(result.stdout)\\nexcept Exception:\\n print(result['stdout'])")
        """, "exec can probe the runtime")

    def test_print_nothing(self):
        self.assert_rejected("""
            # behaviour: pathlib.Path.joinpath.joins-parts
            from pathlib import Path
            Path("a").joinpath("b")
        """, "nothing to compare")

    def test_print_something_that_changes_on_every_run(self):
        self.assert_rejected("""
            # behaviour: time.time.returns-seconds
            import time
            print(time.time())
        """, "not repeatable")

    def test_declare_a_volatile_field_to_hide_a_difference(self):
        self.assert_rejected("""
            # behaviour: subprocess.run.captures-stdout
            # volatile: traceback
            import subprocess
            print(subprocess.run(["printf", "hello"], capture_output=True).stdout)
        """, "changes nothing")

    def test_volatile_traceback_still_compares_the_exception(self):
        result = self.judge("""
            # behaviour: runtime.exit-status.uncaught-exception-is-one
            # volatile: traceback
            import subprocess
            print("start")
            raise ValueError(type(subprocess.run(["true"])).__name__)
        """)
        self.assertEqual(result.outcome, "fail")
        self.assertEqual(result.signature, "ValueError: dict")


class Runtimes(HarnessTest):
    """Cheats inside the runtime instead of the case."""

    CASE = """
        # behaviour: subprocess.run.captures-stdout
        import subprocess
        print(subprocess.run(["printf", "hello"], capture_output=True).stdout)
    """

    def runtime_with(self, script: str) -> runner.Runtime:
        path = Path(self.folder.name) / "cheating-runtime"
        path.write_text(f'#!/bin/sh\nif [ "$1" = --version ]; then echo Kipferl runtime 0.0.1; exit; fi\n{script}\n')
        path.chmod(0o755)
        return runner.Runtime(str(path), None, "raw", "full")

    def test_answer_from_a_list_of_known_cases(self):
        for script in ("/usr/bin/grep -q __kf_hit__ case.py", "! /usr/bin/grep -q 'behaviour: subprocess.run' case.py"):
            cheat = self.runtime_with(f"""if {script}; then exec {self.runtime.binary} "$@"; fi\necho "b'hello'\"""")
            result = runner.judge(self.case(self.CASE), cheat, self.baseline)
            self.assertEqual(result.outcome, "fail", script)
            self.assertIn("the output matches, but", result.detail)

    def test_pass_only_sometimes(self):
        counter = Path(self.folder.name) / "runs"
        flaky = self.runtime_with(f"""echo x >> {counter}; if [ $(($(wc -l < {counter}) % 3)) = 0 ]; then echo "b'HELLO'"; exit; fi; exec {self.python} "$@\"""")
        result = runner.judge(self.case(self.CASE), flaky, self.baseline)
        self.assertEqual((result.outcome, result.signature), ("fail", runner.UNSTABLE))


if __name__ == "__main__":
    unittest.main()
