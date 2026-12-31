"""The module lists in the documentation have to agree with the runtime."""
from pathlib import Path
import re
import unittest

ROOT = Path(__file__).resolve().parents[1]
DOCS = ROOT / "website/content/docs"
SOURCE = ROOT / "crates/kipferl-cli/src/generated_modules.rs"
# Parents of the documented modules, and parts of PocketPy that we don't document.
UNLISTED = {
    "__future__", "array2d", "builtins", "conio", "easing", "http", "json.decoder", "json.encoder", "pkpy",
    "posixpath", "urllib", "vmath", "xml", "xml.etree", "xml.etree.ElementPath",
}


def modules():
    entries = re.findall(r'^    \("([\w.]+)", (None|Some\()', SOURCE.read_text(), re.MULTILINE)
    core = {name for name, feature in entries if feature == "None"}
    return core, {name for name, _ in entries} - core


def names(text):
    return re.findall(r"`([\w.]+)`", text)


class ModuleListTests(unittest.TestCase):
    maxDiff = None

    def test_module_page_lists_every_module(self):
        page = (DOCS / "modules/index.mdx").read_text()
        for profile, expected in zip(("core", "full"), modules()):
            with self.subTest(profile):
                block = re.search(r"\{/\* modules: " + profile + r" \*/\}(.*?)\{/\* /modules \*/\}", page, re.DOTALL)
                self.assertIsNotNone(block)
                self.assertEqual(names(block[1]), sorted(expected - UNLISTED))

    def test_build_page_lists_what_needs_the_larger_runtime(self):
        page = (DOCS / "commands/build.mdx").read_text()
        table = re.search(r"^\| Capability \| Imports \|\n(.*?)\n\n", page, re.DOTALL | re.MULTILINE)
        self.assertIsNotNone(table)
        self.assertEqual(sorted(names(table[1])), sorted(modules()[1] - UNLISTED))


if __name__ == "__main__":
    unittest.main()
