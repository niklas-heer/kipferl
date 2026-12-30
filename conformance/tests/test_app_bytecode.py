"""An app without usable bytecode still works. The check has to see it, on Linux and on macOS."""

import struct
import tempfile
import unittest
import zlib
from pathlib import Path
from unittest import mock

from .support import HarnessTest  # First, because it makes the folder importable.

import app_bytecode as check  # isort: skip

ONE, OTHER = b"\1" * 32, b"\2" * 32


def record(fingerprint: bytes) -> bytes:
    body = check.FINGERPRINT + fingerprint
    return body + struct.pack("<I", zlib.crc32(body))


def runtime(fingerprint: bytes = ONE, code: bytes = b"machine code") -> bytes:
    return b"\x7fELF" + code + check.FINGERPRINT + b" is no record" + record(fingerprint) + check.SEALED + b"\0:END001"


def payload(fingerprint: bytes = ONE, program: bytes = b"code", module: bytes = b"code", flags: int = 1) -> bytes:
    text = lambda *parts: b"".join(struct.pack("<I", len(part)) for part in parts)
    body = text(b"app.py", b"import helper\n") + struct.pack("<III", 1, 1, 1) + b"app.pyimport helper\n"
    body += text(b"helper", b"helper.py", b"x = 1\n") + b"\0" + b"helperhelper.pyx = 1\n" + text(b"data") + b"data" + text(b"data/a", b"abc") + b"data/aabc"
    if flags & 1:
        body += fingerprint + text(program) + program + text(module) + module
    return check.PAYLOAD + struct.pack("<III", 2, flags, zlib.crc32(body)) + body


def elf(program: bytes, data: bytes) -> bytes:
    sealed = program.replace(check.SEALED + b"\0", check.SEALED + b"\1")
    return sealed + data + struct.pack("<8sQQ8s", check.TRAILER, len(sealed), len(data), check.TRAILER)


def mach_o(code: bytes, data: bytes, fingerprint: bytes = ONE) -> bytes:
    """A header with the segments __TEXT and __KIPFERL, each with one section, and the record behind them."""
    commands, contents = b"", b""
    start = 32 + 2 * (72 + 80) + 8
    for segment, name, content in ((b"__TEXT", b"__text", code), (b"__KIPFERL", b"__payload", data)):
        place = struct.pack("<QQI", 0, len(content), start + len(contents)).ljust(48, b"\0")
        commands += struct.pack("<II16s", 0x19, 72 + 80, segment).ljust(64, b"\0") + struct.pack("<II", 1, 0) + struct.pack("<16s16s", name, segment) + place
        contents += content
    commands = struct.pack("<II", 0x2, 8) + commands  # another command stands in front
    return check.MACH_O + bytes(12) + struct.pack("<I", 3) + bytes(12) + commands + contents + record(fingerprint)


class Check(unittest.TestCase):
    def refused(self, words: str, app: bytes, component: bytes = b"") -> None:
        with self.assertRaisesRegex(check.Problem, words):
            check.check(app, component)

    def test_good_apps(self):
        self.assertIn("1 compiled modules", check.check(elf(runtime(), payload()), runtime()))
        self.assertIn("1 compiled modules", check.check(mach_o(b"code", payload()), mach_o(b"code", b"KPFRLV2\0")))

    def test_no_bytecode(self):
        for app in (elf(runtime(), payload(flags=0)), mach_o(b"code", payload(flags=0))):
            self.refused("no bytecode, so it compiles", app)

    def test_one_part_was_not_compiled(self):
        self.refused("no bytecode for helper", elf(runtime(), payload(module=b"")))
        self.refused("no bytecode for the program", elf(runtime(), payload(program=b"")))

    def test_bytecode_that_the_app_ignores(self):
        self.refused("another runtime than the one in the app", elf(runtime(), payload(OTHER)))
        self.refused("another runtime than the one in the app", mach_o(b"code", payload(OTHER)))

    def test_the_cli_embeds_an_old_runtime(self):
        self.refused("of another commit", elf(runtime(), payload()), runtime(OTHER))
        self.refused("another build", elf(runtime(), payload()), runtime(code=b"machine c0de"))
        self.refused("another build", mach_o(b"code", payload()), mach_o(b"c0de", b""))
        self.refused("before 0.10", b"\x7fELF" + b"MCHARM01" * 6)
        self.refused("before 0.10", mach_o(b"code", b"KPFRLV2\0"))

    def test_damage(self):
        app = elf(runtime(), payload())
        self.refused("damaged", app.replace(b"x = 1", b"x = 2"))


class Build(HarnessTest):
    """A stand-in for the CLI writes down what it gets."""

    def build(self, script: str, target: str) -> None:
        with tempfile.TemporaryDirectory() as folder, mock.patch.dict("os.environ", {"KIPFERL_RUNTIME_DIR": "/old", "KIPFERL_CACHE_DIR": "/old", "XDG_CACHE_HOME": "/old"}):
            cli, components = Path(folder) / "cli", Path(folder) / "components"
            components.mkdir()
            for name in ("pocketpy-kipferl", "pocketpy-kipferl-core"):
                for suffix in ("linux-x86_64", "other-cpu"):
                    (components / f"{name}-{suffix}").write_bytes(runtime())
            cli.write_text(f"#!/bin/sh\n{script}\n")
            cli.chmod(0o755)
            check.build(cli, components, target, Path(folder) / "apps")

    def test_a_user_has_no_variables_and_an_empty_home(self):
        with mock.patch.object(check, "host", return_value="linux-x86_64"), self.assertRaisesRegex(check.Problem, "seen: 0 variables, 0 files, no folder"):
            self.build('echo "seen: $(env | grep -c "KIPFERL_\\|XDG_CACHE_HOME") variables, $(ls -A "$HOME" | wc -l) files, ${KIPFERL_RUNTIME_DIR:-no folder}" >&2; exit 1', "linux-x86_64")

    def test_another_target_gets_nothing_but_its_own_runtimes(self):
        with mock.patch.object(check, "host", return_value="linux-x86_64"), self.assertRaisesRegex(check.Problem, "seen: pocketpy-kipferl-core-other-cpu pocketpy-kipferl-other-cpu"):
            self.build('echo "seen:" $(ls "$KIPFERL_RUNTIME_DIR") >&2; exit 1', "other-cpu")

    def test_an_app_for_another_computer_does_not_run_here(self):
        with self.assertRaisesRegex(check.Problem, "cannot run an app"):
            check.run(Path("."), "other-cpu")
