#!/usr/bin/env python3
"""Check that `kipferl build` puts bytecode of the current runtime into an app, the way a user gets the CLI.

Without bytecode an app still works, only slower, and the build says little or nothing about it. So a job has to look into the app:

  app_bytecode.py build CLI --components DIR --target linux-x86_64 --output APPS   build, check, and run if this computer can
  app_bytecode.py run APPS --target macos-aarch64                                  check and run apps that another computer built

`build` starts the CLI with an empty HOME and without any KIPFERL_* variable. DIR holds the runtimes of the same commit. An app contains the
runtime that the CLI embeds, so the comparison also finds a CLI that embeds an old one. For another target the CLI would download the
runtime of its release, which does not exist yet. Only then KIPFERL_RUNTIME_DIR names a folder, and it holds nothing but that runtime.
"""

import argparse
import os
import platform
import shutil
import struct
import subprocess
import sys
import tempfile
import zlib
from pathlib import Path

# One app on each runtime. Each has a second module, because the CLI compiles every module on its own.
APPS = {
    "core": ("pocketpy-kipferl-core", "import json\nimport helper\n\nprint(json.dumps({'sum': helper.add(2, 3)}))\n", '{"sum": 5}\n'),
    "full": ("pocketpy-kipferl", "import sqlite3\nimport helper\n\nprint(sqlite3.connect(':memory:').execute('SELECT 2').fetchone()[0] + helper.add(2, 3))\n", "7\n"),
}
HELPER = "def add(a, b):\n    return a + b\n"
TRAILER, PAYLOAD, FINGERPRINT = b"KPFRL002", b"KPFRLP02", b"KPFRLBC1"
MACH_O = b"\xcf\xfa\xed\xfe"
SEALED = b"KPFRLAPPMODE001:"


class Problem(Exception):
    pass


def host() -> str:
    system = {"Darwin": "macos", "Linux": "linux"}.get(platform.system(), platform.system())
    return f"{system}-{ {'arm64': 'aarch64', 'AMD64': 'x86_64'}.get(platform.machine(), platform.machine()) }"


def section(program: bytes, segment: bytes, name: bytes) -> bytes:
    """A section of a 64-bit Mach-O file, or nothing."""
    count, offset = struct.unpack_from("<I", program, 16)[0], 32
    for _ in range(count):
        command, size = struct.unpack_from("<II", program, offset)
        if command == 0x19 and program[offset + 8 : offset + 24].rstrip(b"\0") == segment:
            for index in range(struct.unpack_from("<I", program, offset + 64)[0]):
                place = offset + 72 + 80 * index
                if program[place : place + 16].rstrip(b"\0") == name:
                    length, start = struct.unpack_from("<QI", program, place + 40)
                    return program[start : start + length]
        offset += size
    return b""


def payload(app: bytes) -> bytes:
    if app.startswith(MACH_O):
        found = section(app, b"__KIPFERL", b"__payload")
    else:
        first, start, size, last = struct.unpack("<8sQQ8s", app[-32:])
        found = app[start : start + size] if first == last == TRAILER else b""
    if not found.startswith(PAYLOAD):
        raise Problem("the app has no payload of version 2, so the CLI embeds a runtime from before 0.10")
    return found


def bytecode(data: bytes) -> tuple:
    """The fingerprint, the bytecode of the program and the bytecode of each module. crates/kipferl-format/src/v2.rs describes the format."""
    flags, checksum = struct.unpack_from("<II", data, 12)
    if zlib.crc32(data[20:]) != checksum:
        raise Problem("the payload is damaged")
    if not flags & 1:
        raise Problem("the app contains no bytecode, so it compiles its source at every start")
    place = 20

    def number() -> int:
        nonlocal place
        place += 4
        return struct.unpack_from("<I", data, place - 4)[0]

    def take(length: int) -> bytes:
        nonlocal place
        if place + length > len(data):
            raise Problem("the payload is cut off")
        place += length
        return data[place - length : place]

    name, source, modules, directories, files = (number() for _ in range(5))
    take(name + source)
    names = []
    for _ in range(modules):
        lengths = [number() for _ in range(3)]
        take(1)
        names.append(take(lengths[0]).decode())
        take(lengths[1] + lengths[2])
    for _ in range(directories):
        take(number())
    for _ in range(files):
        lengths = [number(), number()]
        take(sum(lengths))
    fingerprint, program = take(32), take(number())
    return fingerprint, program, {module: take(number()) for module in names}


def fingerprints(program: bytes) -> set:
    """The runtime versions whose bytecode a program can run. A record counts only with the right checksum."""
    found, place = set(), program.find(FINGERPRINT)
    while place >= 0:
        record = program[place : place + 44]
        if len(record) == 44 and zlib.crc32(record[:40]) == struct.unpack("<I", record[40:])[0]:
            found.add(record[8:40])
        place = program.find(FINGERPRINT, place + 1)
    return found


def check(app: bytes, runtime: bytes = b"") -> str:
    """Return what the app contains, or raise. With `runtime`, the app has to contain exactly this one."""
    fingerprint, program, modules = bytecode(payload(app))
    empty = [name for name, code in modules.items() if not code]
    if not program or empty:
        raise Problem(f"no bytecode for {', '.join(empty) or 'the program itself'}")
    if fingerprints(app) != {fingerprint}:
        raise Problem("the bytecode is for another runtime than the one in the app, so the app ignores it")
    if runtime:
        if fingerprints(runtime) != {fingerprint}:
            raise Problem("the CLI embeds a runtime of another commit")
        if app.startswith(MACH_O):  # the build adds a section and a signature, the code stays
            same = section(app, b"__TEXT", b"__text") == section(runtime, b"__TEXT", b"__text") != b""
        else:  # the build sets one byte, which says that this is an app
            place = runtime.find(SEALED) + len(SEALED)
            same = app[:place] == runtime[:place] and app[place + 1 : len(runtime)] == runtime[place + 1 :]
        if not same:
            raise Problem("the CLI embeds another build of the runtime than the one next to it")
    return f"{len(program)} bytes of bytecode and {len(modules)} compiled modules"


def clean_environment(home: Path) -> dict:
    kept = {name: value for name, value in os.environ.items() if not name.startswith("KIPFERL_") and name != "XDG_CACHE_HOME"}
    return {**kept, "HOME": str(home)}


def start(app: Path, expected: str) -> None:
    app.chmod(0o755)  # an uploaded artifact loses it
    if sys.platform == "darwin":
        subprocess.run(["codesign", "--verify", "--deep", "--strict", str(app)], check=True)
    with tempfile.TemporaryDirectory() as home:
        result = subprocess.run([str(app.resolve())], capture_output=True, text=True, timeout=60, env=clean_environment(Path(home)), check=False)
    if (result.returncode, result.stdout) != (0, expected):
        raise Problem(f"the app ends with {result.returncode} and prints {result.stdout!r} instead of {expected!r}: {result.stderr[-300:]}")


def build(cli: Path, components: Path, target: str, output: Path) -> None:
    output.mkdir(parents=True, exist_ok=True)
    for name, (component, source, expected) in APPS.items():
        runtime, app = components / f"{component}-{target}", output / f"{name}-{target}"
        with tempfile.TemporaryDirectory() as folder:
            home, project = Path(folder) / "home", Path(folder) / "project"
            home.mkdir()
            project.mkdir()
            (project / "app.py").write_text(source)
            (project / "helper.py").write_text(HELPER)
            environment = clean_environment(home)
            if target != host():
                foreign = Path(folder) / "foreign"
                foreign.mkdir()
                for path in components.glob(f"*-{target}"):
                    shutil.copy(path, foreign)
                environment["KIPFERL_RUNTIME_DIR"] = str(foreign)
            command = [str(cli.resolve()), "build", "app.py", "-o", str(app.resolve()), "--target", target]
            result = subprocess.run(command, cwd=project, env=environment, capture_output=True, text=True, timeout=120, check=False)
        if result.returncode:
            raise Problem(f"{name}: the build fails: {result.stderr[-600:]}")
        try:
            print(f"{app.name}: {check(app.read_bytes(), runtime.read_bytes())}")
            if target == host():
                start(app, expected)
        except Problem as problem:
            raise Problem(f"{app.name}: {problem}\n{result.stderr[-600:]}") from None


def run(apps: Path, target: str) -> None:
    if target != host():
        raise Problem(f"this computer is {host()}, so it cannot run an app for {target}")
    for name, (_, _, expected) in APPS.items():
        app = apps / f"{name}-{target}"
        print(f"{app.name}: {check(app.read_bytes())}")
        start(app, expected)
        print(f"{app.name}: runs")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    for command, first in (("build", "cli"), ("run", "apps")):
        added = commands.add_parser(command)
        added.add_argument(first, type=Path)
        added.add_argument("--target", required=True)
        if command == "build":
            added.add_argument("--components", type=Path, required=True)
            added.add_argument("--output", type=Path, required=True)
    options = parser.parse_args()
    try:
        if options.command == "build":
            build(options.cli, options.components, options.target, options.output)
        else:
            run(options.apps, options.target)
    except (Problem, OSError, struct.error, subprocess.SubprocessError) as error:
        print(f"app bytecode: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
