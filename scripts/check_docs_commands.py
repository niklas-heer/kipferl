#!/usr/bin/env python3
"""Run the commands that the README and the first pages of the documentation show.

A comment in front of a code block says what to do with it. Readers don't see it:

    <!-- docs: run -->     in Markdown
    {/* docs: run */}      in MDX

| Comment | Meaning of the block below it |
| --- | --- |
| `docs: run` | Commands. Each one has to succeed |
| `docs: run exit=1` | One command that has to end with this status |
| `docs: output` | Exactly what the commands before it print. A line `...` stands for any lines |
| `docs: ends` | The last lines of what they print |
| `docs: file NAME` | Write this file |
| `docs: same NAME` | This file exists and has exactly this content |
| `docs: in NAME` | This text stands in the file |
| `docs: skip REASON` | Don't run it, for example because it needs the network |

Each page starts in an empty folder with an empty home folder. It keeps its files and
its current folder from block to block. A block that starts Kipferl or a built app
needs a comment, and so does a `text` block, so nobody can forget a new one.
`kipferl dev` never ends by itself: it gets Ctrl-C when the app has run once.

Only the programs in ALLOWED run, and never a command that installs, removes, downloads
or publishes something. On Linux the commands have no network at all if the system
allows that. Everywhere else, a proxy that does not exist stops the usual requests.
"""

import argparse
from concurrent.futures import ThreadPoolExecutor
import os
from pathlib import Path
import re
import shlex
import shutil
import signal
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
PAGES = (
    "README.md",
    "website/content/docs/index.mdx",
    "website/content/docs/getting-started/quick-start.mdx",
    "website/content/docs/commands/projects.mdx",
    "website/content/docs/commands/build.mdx",
    "website/content/docs/commands/check.mdx",
    "website/content/docs/commands/release.mdx",
    "website/content/docs/guides/packaging.mdx",
)
KINDS = {"run", "output", "ends", "file", "same", "in", "skip"}
MARK = re.compile(r"^[ \t]*(?:<!--|\{/\*)[ \t]*docs:[ \t]*(?P<text>.*?)[ \t]*(?:-->|\*/\})[ \t]*$")
FENCE = re.compile(r"^```(?P<language>\w*)[^\n]*$")
SHELLS = {"bash", "sh", "console", "shell"}
STARTS_KIPFERL = re.compile(r"^\s*(?:\$ )?(?:kipferl\s|\./)", re.MULTILINE)
STYLE = re.compile(r"\x1b\[[0-9;?]*[A-Za-z]")

ALLOWED = {"kipferl", "cd", "ls", "mkdir", "cp", "cat", "echo", "printf"}
KIPFERL_COMMANDS = {"--version", "--help", "new", "init", "run", "dev", "check", "build", "test", "release", "completions"}
# They publish, or allow a download without asking.
FORBIDDEN_OPTIONS = {"--github", "--confirm", "--yes", "-y"}
TIMEOUT = 60
DEV_READY = "Waiting for changes"


class DocsError(Exception):
    pass


class Block:
    def __init__(self, page, line, kind, argument, language, text):
        self.page, self.line, self.kind = page, line, kind
        self.argument, self.language, self.text = argument, language, text

    def __str__(self):
        return f"{self.page}:{self.line}"


def read_blocks(page, content):
    """Every code block with its comment. kind is None for a block without one."""
    blocks, mark, lines = [], None, content.splitlines()
    index = 0
    while index < len(lines):
        line = lines[index]
        index += 1
        found = MARK.match(line)
        if found:
            if mark:
                raise DocsError(f"{page}:{mark[0]}: no code block follows this comment")
            mark = (index, found["text"])
            continue
        fence = FENCE.match(line)
        if not fence:
            if line.strip() and mark:
                raise DocsError(f"{page}:{mark[0]}: no code block follows this comment")
            continue
        start = index
        while index < len(lines) and lines[index].rstrip() != "```":
            index += 1
        if index == len(lines):
            raise DocsError(f"{page}:{start}: this code block has no end")
        text = "".join(f"{part}\n" for part in lines[start:index])
        index += 1
        kind, _, argument = (mark[1] if mark else "").partition(" ")
        if mark and kind not in KINDS:
            raise DocsError(f"{page}:{mark[0]}: unknown comment 'docs: {mark[1]}'")
        if kind in {"file", "same", "in", "skip"} and not argument.strip():
            raise DocsError(f"{page}:{mark[0]}: 'docs: {kind}' needs a {'reason' if kind == 'skip' else 'file name'}")
        blocks.append(Block(page, start, kind or None, argument.strip(), fence["language"], text))
        mark = None
    if mark:
        raise DocsError(f"{page}:{mark[0]}: no code block follows this comment")
    for block in blocks:
        if block.kind is None and block.language in SHELLS and STARTS_KIPFERL.search(block.text):
            raise DocsError(f"{block}: this block starts Kipferl or a built app. Add 'docs: run', or 'docs: skip' and a reason")
        if block.kind is None and block.language == "text":
            raise DocsError(f"{block}: this block shows output. Add 'docs: output' or 'docs: ends', or 'docs: skip' and a reason")
    return blocks


def commands(block):
    """The commands of a block. A backslash at the end of a line joins it with the next one."""
    found = []
    for line in block.text.replace("\\\n", " ").splitlines():
        words = split(block, line)
        if words:
            check_allowed(block, line, words)
            found.append((line.strip(), words))
    if not found:
        raise DocsError(f"{block}: no command in this block")
    return found


def split(block, line):
    lexer = shlex.shlex(line, posix=True, punctuation_chars=True)
    lexer.whitespace_split = True
    try:
        return list(lexer)
    except ValueError as error:
        raise DocsError(f"{block}: cannot read the command {line!r}: {error}") from error


def check_allowed(block, line, words):
    problem = None
    if "`" in line or "$" in line or any(set(word) <= set("();&|<") for word in words):
        problem = "use one simple command in each line"
    elif words[0].startswith("./"):
        problem = "a program has to be inside the folder" if ".." in Path(words[0]).parts else None
    elif words[0] not in ALLOWED:
        problem = f"{words[0]} is not in the list of allowed programs"
    elif words[0] == "kipferl" and (len(words) < 2 or words[1] not in KIPFERL_COMMANDS):
        problem = "this Kipferl command is not in the list of allowed commands"
    elif words[0] == "kipferl" and FORBIDDEN_OPTIONS & {word.partition("=")[0] for word in words}:
        problem = "it could publish or download something"
    if problem:
        raise DocsError(f"{block}: refused to run {line.strip()!r}: {problem}")


def clean(text):
    """Without colours, spaces at the end of a line and empty lines around the text."""
    text = STYLE.sub("", text).replace("\r\n", "\n")
    return "\n".join(line.rstrip() for line in text.splitlines()).strip("\n")


def matches(shown, printed, end=False):
    before = r"(?:.*\n)*" if end else ""
    pattern = before + "\n".join(r"(?:.*\n)*?.*" if line.strip() == "..." else re.escape(line) for line in clean(shown).splitlines())
    return re.fullmatch(pattern, clean(printed)) is not None


def isolation():
    """A prefix that takes the network away, if this system has one."""
    prefix = ["unshare", "--map-current-user", "--net"]
    if sys.platform != "linux" or not shutil.which("unshare"):
        return []
    try:
        works = subprocess.run([*prefix, "true"], capture_output=True, timeout=10).returncode == 0
    except (OSError, subprocess.TimeoutExpired):
        works = False
    return prefix if works else []


class Session:
    """The folder, the home folder and the environment of one page."""

    def __init__(self, folder, kipferl, prefix, timeout=TIMEOUT):
        self.prefix, self.timeout = prefix, timeout
        self.home, self.work, programs = folder / "home", folder / "work", folder / "bin"
        for path in (self.home, self.work, programs):
            path.mkdir()
        self.folder = self.work / "start"  # so that a page can also use the folder next to it
        self.folder.mkdir()
        (programs / "kipferl").symlink_to(kipferl)
        nowhere = "http://127.0.0.1:9"
        self.environment = {
            "PATH": f"{programs}:{os.environ.get('PATH', '/usr/bin:/bin')}",
            "HOME": str(self.home), "TMPDIR": str(folder), "LANG": "C.UTF-8", "NO_COLOR": "1", "TERM": "dumb",
            **{name: nowhere for name in ("http_proxy", "https_proxy", "HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY")},
        }
        self.printed = None

    def path(self, block):
        path = (self.folder / block.argument).resolve()
        if not path.is_relative_to(self.work.resolve()):
            raise DocsError(f"{block}: {block.argument} is outside the folder of the page")
        return path

    def do(self, block):
        if block.kind == "run":
            self.run(block)
        elif block.kind in {"output", "ends"}:
            self.compare(block)
        elif block.kind == "file":
            path = self.path(block)
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(block.text)
        elif block.kind in {"same", "in"}:
            path = self.path(block)
            if not path.is_file():
                raise DocsError(f"{block}: {block.argument} does not exist")
            content = path.read_text()
            if block.kind == "in" and block.text.strip() not in content:
                raise DocsError(f"{block}: this text is not in {block.argument}:\n{content}")
            if block.kind == "same" and clean(block.text) != clean(content):
                raise DocsError(f"{block}: {block.argument} has another content:\n{content}")

    def compare(self, block):
        if self.printed is None:
            raise DocsError(f"{block}: no commands come before this output")
        if not matches(block.text, self.printed, end=block.kind == "ends"):
            raise DocsError(f"{block}: the output differs.\n--- the page shows\n{clean(block.text)}\n--- the commands print\n{clean(self.printed)}")

    def run(self, block):
        expected = re.fullmatch(r"(?:exit=(\d+))?", block.argument)
        if not expected:
            raise DocsError(f"{block}: unknown option {block.argument!r}")
        found = commands(block)
        status = int(expected[1] or 0)
        if status and len(found) != 1:
            raise DocsError(f"{block}: a block with exit= needs exactly one command")
        self.printed = ""
        for line, words in found:
            result, printed = self.develop(line) if words[:2] == ["kipferl", "dev"] else self.start(line, words)
            self.printed += printed
            if result != status:
                raise DocsError(f"{block}: {line!r} ended with {result}, not with {status}:\n{clean(printed)}")

    def start(self, line, words):
        if words[0] == "cd":
            target = (self.folder / (words[1] if len(words) == 2 else ".")).resolve()
            if len(words) != 2 or not target.is_dir() or not target.is_relative_to(self.work.resolve()):
                return 1, f"cannot change to the folder in {line!r}"
            self.folder = target
            return 0, ""
        process = self.popen(line)
        try:
            printed, _ = process.communicate(timeout=self.timeout)
        except subprocess.TimeoutExpired:
            self.kill(process)
            printed, _ = process.communicate()
            return "a timeout", printed
        return process.returncode, printed

    def develop(self, line):
        """Start `kipferl dev`, wait until the app has run, and press Ctrl-C."""
        log = self.home / "dev.log"
        with log.open("w") as output:
            process = self.popen(line, output)
            end = time.monotonic() + self.timeout
            while process.poll() is None and DEV_READY not in log.read_text() and time.monotonic() < end:
                time.sleep(0.05)
            ready = DEV_READY in log.read_text()
            if process.poll() is None:
                os.killpg(process.pid, signal.SIGINT)
            try:
                process.wait(timeout=10)
            except subprocess.TimeoutExpired:
                self.kill(process)
                process.wait()
                return "a hang after Ctrl-C", log.read_text()
        printed = log.read_text()
        # 130 and -2 are the usual ways to end after Ctrl-C.
        return (0 if ready and process.returncode in {0, 130, -signal.SIGINT} else process.returncode or "no message that it waits for changes"), printed

    def popen(self, line, output=subprocess.PIPE):
        return subprocess.Popen(
            [*self.prefix, "bash", "-c", f"exec {line}" if output is not subprocess.PIPE else line],
            cwd=self.folder, env=self.environment, stdin=subprocess.DEVNULL, stdout=output, stderr=subprocess.STDOUT,
            text=True, errors="replace", start_new_session=True,
        )

    @staticmethod
    def kill(process):
        try:
            os.killpg(process.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass


def check_page(name, content, kipferl, prefix, timeout=TIMEOUT):
    """Return the number of blocks with commands that ran."""
    blocks = read_blocks(name, content)
    count = sum(block.kind == "run" for block in blocks)
    if not count:
        raise DocsError(f"{name}: no block with 'docs: run' found")
    for block in blocks:
        if block.kind == "run":
            commands(block)  # refuse everything that is not allowed before anything runs
    with tempfile.TemporaryDirectory(prefix="kipferl-docs-") as folder:
        session = Session(Path(folder).resolve(), kipferl, prefix, timeout)
        for block in blocks:
            session.do(block)
    return count


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--kipferl", type=Path, required=True, help="the CLI to test")
    parser.add_argument("pages", nargs="*", default=PAGES, help="only these files, relative to the repository")
    args = parser.parse_args()
    kipferl = args.kipferl.resolve()
    if not kipferl.is_file():
        parser.error(f"{kipferl} does not exist")
    prefix = isolation()

    def check(name):
        try:
            return check_page(name, (ROOT / name).read_text(), kipferl, prefix), None
        except (DocsError, OSError) as error:
            return 0, str(error)

    with ThreadPoolExecutor(max_workers=4) as pool:
        results = list(zip(args.pages, pool.map(check, args.pages)))
    for name, (count, error) in results:
        print(f"FAILED {error}" if error else f"ok {name}: {count} blocks with commands")
    print("The commands had no network." if prefix else "This system can't take the network away. A proxy that does not exist stopped the usual requests.")
    return int(any(error for _, (_, error) in results))


if __name__ == "__main__":
    sys.exit(main())
