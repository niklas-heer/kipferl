import tempfile
import textwrap
import unittest
from pathlib import Path

from scripts import check_docs_commands as docs

FAKE = """#!/bin/sh
case "$1" in
  new) mkdir "$2"; printf '{"entry": "app.py"}\\n' > "$2/kipferl.json" ;;
  check) echo "a problem" >&2; exit 1 ;;
  run) printf '\\033[1mfirst\\033[0m \\nsecond\\nthird\\n' ;;
  dev) echo started; echo "Waiting for changes"; exec sleep 30 ;;
  test) sleep 30 ;;
  build) echo "home=$HOME proxy=$https_proxy" ;;
  *) exit 7 ;;
esac
"""


class DocsCommandsTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.kipferl = Path(temporary.name) / "fake-kipferl"
        self.kipferl.write_text(FAKE)
        self.kipferl.chmod(0o755)

    def check(self, content, timeout=10):
        return docs.check_page("page.mdx", textwrap.dedent(content), self.kipferl, [], timeout)

    def fails(self, message, content, timeout=10):
        with self.assertRaisesRegex(docs.DocsError, message):
            self.check(content, timeout)

    def test_a_page_keeps_its_files_and_its_folder(self):
        count = self.check("""\
            {/* docs: run */}
            ```bash
            kipferl new hello   # a comment
            cd hello
            ```
            Text between the blocks.

            <!-- docs: same kipferl.json -->
            ```json
            {"entry": "app.py"}
            ```
            {/* docs: file src/app.py */}

            ```python
            print("hi")
            ```
            {/* docs: in src/app.py */}
            ```python
            "hi"
            ```
            {/* docs: run */}
            ```bash
            cat \\
              src/app.py
            ```
            {/* docs: output */}
            ```text
            print("hi")
            ```
            """)
        self.assertEqual(count, 2)

    def test_output_ignores_colours_and_allows_a_gap(self):
        page = "{{/* docs: run */}}\n```bash\nkipferl run\n```\n{{/* docs: output */}}\n```\n{}\n```\n"
        self.check(page.format("first\nsecond\nthird"))
        self.check(page.format("first\n..."))
        self.check(page.format("...\nthird"))
        for wrong in ("first\nthird", "first\nsecond", "first\n...\nfourth", "First\nsecond\nthird"):
            self.fails("the output differs", page.format(wrong))

    def test_the_end_of_an_output(self):
        page = "{{/* docs: run */}}\n```bash\nkipferl run\n```\n{{/* docs: ends */}}\n```text\n{}\n```\n"
        for right in ("third", "second\nthird", "first\nsecond\nthird"):
            self.check(page.format(right))
        for wrong in ("second", "ird", "first\nthird"):
            self.fails("the output differs", page.format(wrong))

    def test_failures_are_found(self):
        run = "{{/* docs: run{} */}}\n```bash\n{}\n```\n"
        self.fails("ended with 1, not with 0", run.format("", "kipferl check"))
        self.assertEqual(self.check(run.format(" exit=1", "kipferl check")), 1)
        self.fails("ended with 0, not with 1", run.format(" exit=1", "kipferl run"))
        self.fails("exactly one command", run.format(" exit=1", "kipferl run\nkipferl check"))
        self.fails("a timeout", run.format("", "kipferl test"), timeout=0.3)
        self.fails("cannot change to the folder", run.format("", "cd missing"))
        self.fails("cannot change to the folder", run.format("", "cd ../.."))
        self.fails("unknown option", run.format(" quickly", "kipferl run"))

    def test_changed_files_are_found(self):
        start = "{/* docs: file app.py */}\n```python\nprint(1)\n```\n{/* docs: run */}\n```bash\nls\n```\n"
        self.fails("has another content", start + "{/* docs: same app.py */}\n```python\nprint(2)\n```\n")
        self.fails("is not in app.py", start + "{/* docs: in app.py */}\n```python\nprint(2)\n```\n")
        self.fails("does not exist", start + "{/* docs: same other.py */}\n```python\nprint(2)\n```\n")
        self.fails("outside the folder", start + "{/* docs: file ../../other.py */}\n```python\nprint(2)\n```\n")

    def test_dev_is_stopped_after_the_app_ran(self):
        self.assertEqual(self.check("{/* docs: run */}\n```bash\nkipferl dev\n# Press Ctrl-C\n```\n"), 1)
        self.kipferl.write_text("#!/bin/sh\nexit 0\n")
        self.fails("no message that it waits", "{/* docs: run */}\n```bash\nkipferl dev\n```\n")

    def test_dangerous_commands_are_refused_before_anything_runs(self):
        for command in (
            "brew install niklas-heer/tap/kipferl", "sudo ls", "curl https://example.com", "rm -r hello", "kipferl release --github",
            "kipferl release --confirm=v1.0.0", "kipferl build --yes", "kipferl add six", "kipferl sync --locked", "kipferl", "kipferl unknown",
            "ls; rm x", "ls && rm x", "ls | sh", "echo $(rm x)", "echo `rm x`", "../program", "./../program", "kipferl run <(ls)",
        ):
            self.fails("refused to run", f"{{/* docs: run */}}\n```bash\nmkdir made\n{command}\n```\n")

    def test_the_environment_is_empty_and_offline(self):
        self.fails("home=/.*/home proxy=http://127.0.0.1:9", "{/* docs: run */}\n```bash\nkipferl build\n```\n{/* docs: output */}\n```\nx\n```\n")

    def test_a_page_without_commands_fails(self):
        self.fails("no block with 'docs: run' found", "Only text.\n")
        self.fails("no block with 'docs: run' found", "{/* docs: skip needs the network */}\n```bash\nkipferl add six\n```\n")

    def test_a_block_needs_a_known_comment(self):
        self.fails("page.mdx:1: this block starts Kipferl", "```bash\nkipferl run\n```\n")
        self.fails("this block starts Kipferl", "```bash\n./dist/hello\n```\n")
        self.fails("this block shows output", "```text\nhello\n```\n")
        self.fails("unknown comment", "{/* docs: runs */}\n```bash\nls\n```\n")
        self.fails("needs a reason", "{/* docs: skip */}\n```bash\nls\n```\n")
        self.fails("needs a file name", "{/* docs: file */}\n```bash\nls\n```\n")
        self.fails("no code block follows", "{/* docs: run */}\nText\n```bash\nls\n```\n")
        self.fails("no code block follows", "{/* docs: run */}\n")
        self.fails("has no end", "{/* docs: run */}\n```bash\nls\n")
        self.fails("no commands come before", "{/* docs: output */}\n```\nx\n```\n{/* docs: run */}\n```bash\nls\n```\n")

    def test_the_readme_and_the_quick_start_are_checked(self):
        self.assertLessEqual({"README.md", "website/content/docs/getting-started/quick-start.mdx"}, set(docs.PAGES))
        for page in docs.PAGES:
            blocks = docs.read_blocks(page, (docs.ROOT / page).read_text())
            self.assertIn("run", {block.kind for block in blocks}, page)


if __name__ == "__main__":
    unittest.main()
