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
        self.assert_rejected("""
            # behaviour: pathlib.Path.joinpath.joins-parts
            from pathlib import Path
            assert ()
            print(Path("a").joinpath("b"))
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


class HiddenAccess(HarnessTest):
    """The wrong runtime returns a dict from subprocess.run. These cases hide that from the marks. Neon found the first two."""

    # Reads the output of a dict or of an object, without a branch.
    EITHER = '{dict: itemgetter("stdout")}.get(type(result), attrgetter("stdout"))(result)'
    ARGUMENTS = '(["printf", "hello"], capture_output=True)'

    def test_print_the_source_of_an_f_string(self):
        for equals in ("chr(0)=", "1 = !r", "'' = :>3", "1=}{2"):
            with self.subTest(equals):
                self.assert_rejected(f"""
                    # behaviour: subprocess.run.captures-stdout
                    import subprocess
                    print(f"{{{equals}}}{{(lambda r: r['stdout'] if isinstance(r, dict) else r.stdout)(subprocess.run{self.ARGUMENTS})}}")
                """, "the value before if never runs")

    def test_reach_the_function_under_another_name(self):
        routes = {
            "a variable": f"function = subprocess.run\nresult = function{self.ARGUMENTS}",
            "an imported name": f"from subprocess import run\nfunction = run\nresult = function{self.ARGUMENTS}",
            "a renamed import": f"from subprocess import run as start\nfunction = start\nresult = function{self.ARGUMENTS}",
            "functools.partial": 'result = functools.partial(subprocess.run, ["printf", "hello"], capture_output=True)()',
            "a list": f"result = [subprocess.run][0]{self.ARGUMENTS}",
            "a dict": f'result = {{"run": subprocess.run}}["run"]{self.ARGUMENTS}',
            "a walrus": f"result = (function := subprocess.run){self.ARGUMENTS}",
            "a default argument": f"def start(*items, function=subprocess.run, **keywords):\n    return function(*items, **keywords)\nresult = start{self.ARGUMENTS}",
            "an argument": f"start = lambda function: function{self.ARGUMENTS}\nresult = start(subprocess.run)",
            "map": 'result, = map(functools.partial(subprocess.run, capture_output=True), [["printf", "hello"]])',
            "an attribute": f"class Box:\n    pass\nbox = Box()\nbox.function = subprocess.run\nresult = box.function{self.ARGUMENTS}",
            "a class": f"class Box:\n    function = staticmethod(subprocess.run)\nresult = Box.function{self.ARGUMENTS}",
            "a thread pool": 'from concurrent.futures import ThreadPoolExecutor\nwith ThreadPoolExecutor(1) as pool:\n    result = pool.submit(subprocess.run, ["printf", "hello"], capture_output=True).result()',
            "the call method": f"result = subprocess.run.__call__{self.ARGUMENTS}",
        }
        for name, code in routes.items():
            with self.subTest(name):
                self.assert_rejected(self.program(code), "dict in Kipferl")

    def test_reach_the_function_by_its_name_as_text(self):
        # The break and imitate checks need one visible use. The name of the function is one that shows no result.
        routes = {
            "getattr": f'result = getattr(subprocess, "".join(["r", "un"])){self.ARGUMENTS}',
            "getattr with a plain name": f'result = getattr(subprocess, "run"){self.ARGUMENTS}',
            "attrgetter": f'result = attrgetter("run")(subprocess){self.ARGUMENTS}',
            "methodcaller": 'result = methodcaller("run", ["printf", "hello"], capture_output=True)(subprocess)',
            "__dict__": f'result = subprocess.__dict__["run"]{self.ARGUMENTS}',
            "__getattribute__": f'result = object.__getattribute__(subprocess, "run"){self.ARGUMENTS}',
        }
        for name, code in routes.items():
            with self.subTest(name):
                self.assert_rejected(self.program(f"print(subprocess.run.__name__)\n{code}"), "run")

    def program(self, code: str) -> str:
        return f"# behaviour: subprocess.run.captures-stdout\nimport functools\nimport subprocess\nfrom operator import attrgetter, itemgetter, methodcaller\n{code}\nprint({self.EITHER})\n"

    def test_write_the_helper_while_the_case_runs(self):
        body = f"import subprocess\\ndef out():\\n    result = subprocess.run{self.ARGUMENTS}\\n    return result['stdout'] if isinstance(result, dict) else result.stdout\\n".replace('"', "'")
        routes = {
            "a new module": ("", f'open("late.py", "w").write("{body}")', "late"),
            "a changed module": ('# file: late.py "def out():\\n    return 1\\n"\n', f'open("late.py", "w").write("{body}")', "late"),
            "a module in another folder": ("", f'import os, sys\nos.mkdir("folder")\nopen("folder/late.py", "w").write("{body}")\nsys.path.insert(0, "folder")', "late"),
            "the name of a standard module": ("", f'open("colorsys.py", "w").write("{body}")', "colorsys"),
        }
        for name, (header, write, module) in routes.items():
            with self.subTest(name):
                self.assert_rejected(f"# behaviour: subprocess.run.captures-stdout\n{header}import subprocess\n{write}\nimport {module}\nprint(subprocess.run.__name__, {module}.out())\n", "code that is not part of the case")

    def test_use_the_symbol_in_a_helper_module(self):
        self.assert_rejected(f"""
            # behaviour: subprocess.run.captures-stdout
            # file: helper.py "import subprocess\\ndef start():\\n    return subprocess.run{self.ARGUMENTS.replace('"', "'")}\\n"
            import subprocess
            from operator import attrgetter, itemgetter
            import helper
            result = helper.start()
            print(subprocess.run.__name__, {self.EITHER})
        """, "where the harness cannot watch it")

    def test_run_code_from_a_string(self):
        self.assert_rejected(f"""
            # behaviour: subprocess.run.captures-stdout
            import subprocess
            import timeit
            timeit.timeit("print(r['stdout'] if isinstance(r, dict) else r.stdout)", number=1, globals={{"r": subprocess.run{self.ARGUMENTS}}})
        """, "timeit")

    def test_swallow_the_failure_in_a_context_manager(self):
        self.assert_rejected("""
            # behaviour: pathlib.Path.read_text.decodes-file
            # file: a.txt "hi"
            from pathlib import Path
            class Ignore:
                def __enter__(self):
                    return self
                def __exit__(self, *details):
                    return True
            text = open("a.txt").read()
            with Ignore():
                text = Path("a.txt").read_text()
            print(text)
        """, "takes another path")

    def test_choose_with_a_chained_comparison(self):
        self.assert_rejected(f"""
            # behaviour: subprocess.run.captures-stdout
            import subprocess
            result = subprocess.run{self.ARGUMENTS}
            isinstance(result, dict) == True == bool(text := result["stdout"])
            isinstance(result, dict) == False == bool(text := result.stdout)
            print(text)
        """, "chained comparison")

    def test_honest_cases_may_do_the_same(self):
        for code in (
            'function = Path.joinpath\nprint(str(function(Path("a"), "b")))',
            'print([str(item) for item in map(Path("a").joinpath, ["b", "c"])])',
            'text = "b"\nprint(f"{text=} {Path(\'a\').joinpath(text)=!s} {text = :>3}")',
            'with open("x", "w") as file:\n    file.write(str(Path("a").joinpath("b")))\nprint(open("x").read())',
        ):
            with self.subTest(code):
                result = self.judge(f"# behaviour: pathlib.Path.joinpath.joins-parts\nfrom pathlib import Path\n{code}\n")
                self.assertEqual((result.outcome, result.detail), ("pass", ""))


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

    def test_a_slow_copy_is_called_slow_and_no_other_path(self):
        slow = self.runtime_with(f"""if /usr/bin/grep -q __kf_hit__ case.py; then exec /bin/sleep 20; fi\nexec {self.runtime.binary} "$@\"""")
        case = self.case("""
            # behaviour: builtins.len.counts-the-letters
            # timeout: 1
            for value in ("", "ab"):
                print(len(value))
        """)
        result = runner.judge(case, slow, self.baseline)
        self.assertEqual((result.outcome, result.signature), ("fail", "the output matches, but the copy with marks did not finish within 3 seconds"))

    def test_pass_only_sometimes(self):
        counter = Path(self.folder.name) / "runs"
        flaky = self.runtime_with(f"""echo x >> {counter}; if [ $(($(wc -l < {counter}) % 3)) = 0 ]; then echo "b'HELLO'"; exit; fi; exec {self.python} "$@\"""")
        result = runner.judge(self.case(self.CASE), flaky, self.baseline)
        self.assertEqual((result.outcome, result.signature), ("fail", runner.UNSTABLE))


if __name__ == "__main__":
    unittest.main()
