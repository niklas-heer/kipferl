"""Write source with a name that is missing, and expect the check to find it. CPython plays the build."""

import tempfile
import textwrap
import unittest
from pathlib import Path

from .support import HarnessTest  # First, because it makes `harness` importable.

from harness import undefined  # isort: skip
from harness.execute import python_program


class Undefined(HarnessTest):
    def found(self, text: str, module: str = "textwrap", allowed: dict[str, str] | None = None) -> list[str]:
        source = undefined.Source("a.py", (module,), textwrap.dedent(text))
        return undefined.problems(python_program(self.python), [source], allowed or {})

    def test_what_argparse_did(self):
        self.assertEqual(self.found("def f():\n    if later:\n        warnings.warn('a')"), ["a.py:2: textwrap has no global name later", "a.py:3: textwrap has no global name warnings"])
        self.assertEqual(self.found("import warnings\ndef f(): warnings._never(1)", "argparse"), ["a.py:2: warnings._never: there is no _never"])

    def test_names_that_exist(self):
        for text in (
            "def f(): return re, len, dedent, __name__",  # a global name of the module, and built-in names
            "def f():\n    import os\n    return os.path.join, [os for os in ()]",
            "def f(a, *b, **c):\n    d = lambda e: (a, b, c, e)\n    return d, [x for x in a if x], {y: z for y, z in b}",
            "def f():\n    global _later\n    _later = 1\ndef g(): return _later",
            "class A:\n    size = 1\n    other = size\n    def f(self): return __class__",
            "import os\ndel os",
            "for number in ():\n    print(number)",
        ):
            self.assertEqual(self.found(text), [], text)

    def test_a_name_that_the_module_removes(self):
        self.assertEqual(self.found("_table = {}\ndef f(): return _table\ndel _table"), ["a.py:2: textwrap has no global name _table"])

    def test_every_kind_of_scope(self):
        for text in ("def f(): return [never for x in ()]", "def f():\n  class A:\n    x = never", "f = lambda: never", "class A:\n  def f(self): return never", "if False:\n  never", "async def f(): await never"):
            self.assertEqual([line.partition(": ")[2] for line in self.found(text)], ["textwrap has no global name never"], text)

    def test_attributes(self):
        for text, name in (
            ("import os\ndef f(): return os.path.never", "os.path.never: there is no never"),
            ("def f():\n    import os.path as p\n    p.never()", "os.path.never: there is no never"),
            ("def f():\n    from os import never", "os.never: there is no never"),
            ("def f():\n    import never_here", "never_here: there is no never_here"),
            ("def f():\n    from collections import OrderedDict\n    OrderedDict.never", "collections.OrderedDict.never: there is no never"),
        ):
            self.assertIn(name, [line.partition(": ")[2] for line in self.found(text)], text)

    def test_attributes_that_nobody_can_know(self):
        for text in (
            "import os\ndef f(os): return os.never",  # another value with the name of a module
            "def f():\n    import os\n    os = len(())\n    return os.never",
            "def f():\n    import os\n    return os.environ.never",  # an attribute of an object can come later
            "def f():\n    import os\n    os.never = 1",
            "def f():\n    import os\n    if hasattr(os, 'never'): return os.never",
            "def f():\n    try:\n        import never\n        never.x, unknown\n    except (ImportError, NameError): pass",
        ):
            self.assertEqual(self.found(text), [], text)

    def test_exceptions_need_a_reason_and_a_use(self):
        text = "def f(): return never"
        self.assertEqual(self.found(text, allowed={"a.py: never": "a reason"}), [])
        self.assertEqual(self.found("", allowed={"a.py: never": "a reason"}), ["a.py: never exists or is gone. Remove it from ALLOWED"])

    def test_a_file_without_a_module(self):
        self.assertIn("a.py: Kipferl has no module never_here", self.found("def f(): return len", "never_here")[0])

    def test_where_the_source_is(self):
        with tempfile.TemporaryDirectory() as folder:
            place = Path(folder)
            (place / "python").mkdir()
            (place / "python" / "structseq.py").write_text("a = 1\n")
            (place / "hmac.rs").write_text('use a;\nconst SOURCE: &str = r#"\nimport os\nx = "é"\n"#;\nconst OTHER: &str = r"no python (";\n')
            (place / "p.c").write_text('const char kPythonLibs_cmath[] = "def f():\\n    return \\"a\\"\\n";\n')
            found = undefined.sources(place, place / "p.c")
        self.assertEqual([(item.file, item.modules, item.line) for item in found], [("structseq.py", ("_structseq",), 0), ("hmac.rs", ("hmac",), 1), ("pocketpy.c, cmath", ("cmath",), 0)])
        self.assertEqual(found[2].text, 'def f():\n    return "a"\n')

    def test_the_real_source(self):
        found = undefined.sources()
        self.assertGreater(sum(item.file.endswith(".py") for item in found), 50)
        self.assertGreater(sum(item.file.endswith(".rs") for item in found), 15)
        self.assertEqual({item.modules[0] for item in found if item.file.startswith("pocketpy.c")} - undefined.REPLACED, {"bisect", "builtins", "cmath", "collections", "functools", "inspect", "long_v1", "operator", "typing"})


if __name__ == "__main__":
    unittest.main()
