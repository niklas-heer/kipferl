"""A deliberately wrong runtime, so that the tests need no Kipferl build.

It is CPython with `subprocess.run` returning a dict, as Kipferl 0.9 did, and `Path.read_text` missing.
"""

import sys
import tempfile
import textwrap
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from harness import runner  # noqa: E402
from harness.case import parse  # noqa: E402
from harness.execute import Cache, find_python  # noqa: E402

FAKE = """
import pathlib, subprocess, sys
real = subprocess.run
def run(*args, **keywords):
    if "text" in keywords:
        raise TypeError("'text' is an invalid keyword argument for run()")
    result = real(*args, **keywords)
    return {"returncode": result.returncode, "stdout": result.stdout, "stderr": result.stderr}
subprocess.run = run
del pathlib.Path.read_text
sys.argv = sys.argv[1:]
sys.path[0] = ""
import types
main = types.ModuleType("__main__")
sys.modules["__main__"] = main
exec(compile(open(sys.argv[0]).read(), sys.argv[0], "exec"), main.__dict__)
"""

# `kipferl run case.py ...` and `kipferl build case.py -o APP --mode universal`
FAKE_CLI = """#!/bin/sh
case "$1" in
--version) echo Kipferl 0.0.1 ;;
run) shift; exec RUNTIME "$@" ;;
build)
  /bin/cp "$2" "$4.py"
  printf '#!/bin/sh\\nexec RUNTIME "%s" "$@"\\n' "$4.py" >"$4"
  /bin/chmod +x "$4" ;;
esac
"""


class HarnessTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.python = find_python()
        cls.folder = tempfile.TemporaryDirectory()
        cls.addClassCleanup(cls.folder.cleanup)
        folder = Path(cls.folder.name)
        (folder / "fake.py").write_text(FAKE)
        fake = folder / "fake-runtime"
        fake.write_text(f'#!/bin/sh\nif [ "$1" = --version ]; then echo Kipferl runtime 0.0.1; exit; fi\nexec {cls.python} -B {folder}/fake.py "$@"\n')
        fake.chmod(0o755)
        cls.baseline = runner.Baseline(cls.python, Cache(cls.python, enabled=False))
        cls.runtime = runner.Runtime(str(fake), None, "raw", "full")
        cli = folder / "fake-cli"
        cli.write_text(FAKE_CLI.replace("RUNTIME", str(fake)))
        cli.chmod(0o755)
        cls.cli = str(cli)

    def case(self, source: str, name: str = "area/example"):
        text = textwrap.dedent(source).lstrip("\n").encode()
        return parse(text, Path(self.folder.name) / "example.py", name)

    def judge(self, source: str) -> runner.Result:
        return runner.judge(self.case(source), self.runtime, self.baseline)

    def assert_rejected(self, source: str, *words: str) -> None:
        result = self.judge(source)
        self.assertNotIn(result.outcome, runner.GOOD, f"accepted a cheat: {result}")
        for word in words:
            self.assertIn(word, result.detail)
