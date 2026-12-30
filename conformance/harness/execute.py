"""Run a program in a fresh sandbox and record everything it did."""

import atexit
import base64
import functools
import hashlib
import json
import os
import resource
import shutil
import signal
import stat
import subprocess
import sys
import tempfile
import tomllib
from dataclasses import asdict, dataclass, field
from pathlib import Path

from . import HARNESS_VERSION
from .case import ROOT, Case

CACHE = ROOT / "target" / "conformance"
# The only external commands on PATH. Both runtimes see the same programs.
COMMANDS = ("sh", "cat", "echo", "env", "false", "head", "ls", "printf", "pwd", "sleep", "sort", "tail", "touch", "tr", "true", "wc")
OUTPUT_LIMIT = 64 * 1024 * 1024
INLINE_LIMIT = 64 * 1024


@dataclass
class Observation:
    """What a program did. Bytes are stored as latin-1 text so that JSON keeps them exactly."""

    status: str  # exit:0, signal:SIGSEGV, timeout
    stdout: str
    stderr: str
    files: dict[str, str] = field(default_factory=dict)

    @property
    def empty(self) -> bool:
        return self.status == "exit:0" and not (self.stdout or self.stderr or self.files)


def prepare_process() -> None:
    """Limits and permissions that every child inherits."""
    os.umask(0o022)
    resource.setrlimit(resource.RLIMIT_CORE, (0, 0))
    hard = resource.getrlimit(resource.RLIMIT_FSIZE)[1]
    resource.setrlimit(resource.RLIMIT_FSIZE, (OUTPUT_LIMIT, hard))


def pinned_version() -> str:
    return tomllib.loads((ROOT / "mise.toml").read_text())["tools"]["python"]


def find_python() -> str:
    """The pinned CPython. Another version is refused, because it would be another baseline."""
    wanted = pinned_version()
    candidates = [os.environ.get("KIPFERL_CONFORMANCE_PYTHON"), sys.executable]
    data = os.environ.get("MISE_DATA_DIR") or os.path.expanduser("~/.local/share/mise")
    candidates += [f"{data}/installs/python/{wanted}/bin/python3", shutil.which("python3.12")]
    for candidate in candidates:
        if candidate and os.access(candidate, os.X_OK):
            probe = subprocess.run([candidate, "-c", "import platform; print(platform.python_implementation(), platform.python_version())"], capture_output=True, text=True, check=False)
            if probe.stdout.split() == ["CPython", wanted]:
                return candidate
    raise SystemExit(f"conformance needs CPython {wanted}. Run: mise install python")


def command_directory() -> Path:
    directory = CACHE / "bin"
    if not directory.is_dir():
        temporary = Path(tempfile.mkdtemp(prefix="bin-", dir=_made(CACHE)))
        for command in COMMANDS:
            found = shutil.which(command, path="/usr/bin:/bin")
            if found:
                (temporary / command).symlink_to(found)
        temporary.chmod(0o755)
        try:
            temporary.rename(directory)
        except OSError:  # another run was faster
            shutil.rmtree(temporary)
    return directory


def _made(path: Path) -> Path:
    path.mkdir(parents=True, exist_ok=True)
    return path


def environment(case: Case, sandbox: Path, hash_seed: str = "0") -> dict[str, str]:
    cache = _private_cache()
    return {
        "PATH": str(command_directory()),
        "HOME": str(sandbox / "home"),
        "TMPDIR": str(sandbox / "tmp"),
        "LANG": "C.UTF-8",
        "LC_ALL": "C.UTF-8",
        "TZ": "UTC",
        "COLUMNS": "80",
        "LINES": "24",
        "TERM": "dumb",
        "NO_COLOR": "1",
        "PYTHONHASHSEED": hash_seed,
        "PYTHONDONTWRITEBYTECODE": "1",
        "KIPFERL_CACHE_DIR": str(cache),
        "KIPFERL_RUNTIME_CACHE_DIR": str(cache),
        **case.env,
    }


@functools.lru_cache(maxsize=1)
def _private_cache() -> Path:
    """Where Kipferl unpacks apps. New for every run, so that no stale file can answer for the binary under test."""
    directory = tempfile.mkdtemp(prefix="kfc-cache-")
    atexit.register(shutil.rmtree, directory, ignore_errors=True)
    return Path(directory)


def _describe(path: Path) -> str:
    info = path.lstat()
    if stat.S_ISLNK(info.st_mode):
        return f"link {os.readlink(path)}"
    mode = f"{stat.S_IMODE(info.st_mode):o}"
    if stat.S_ISDIR(info.st_mode):
        return f"directory {mode}"
    if not stat.S_ISREG(info.st_mode):
        return f"special {mode}"
    if not os.access(path, os.R_OK):
        return f"file {mode} unreadable"
    data = path.read_bytes()
    if len(data) > INLINE_LIMIT:
        return f"file {mode} sha256 {hashlib.sha256(data).hexdigest()}"
    return f"file {mode} base64 {base64.b64encode(data).decode()}"


def snapshot(sandbox: Path) -> dict[str, str]:
    found = {}
    for directory, directories, files in os.walk(sandbox):
        for name in directories + files:
            path = Path(directory) / name
            found[path.relative_to(sandbox).as_posix()] = _describe(path)
    return found


def changes(before: dict[str, str], after: dict[str, str]) -> dict[str, str]:
    changed = {name: value for name, value in after.items() if before.get(name) != value}
    changed.update({name: "removed" for name in before if name not in after})
    return dict(sorted(changed.items()))


class Program:
    """How to start one runtime. `command` receives the script name inside the sandbox."""

    def __init__(self, command: list[str], argv0: str | None = None, tail: bool = True):
        self.command = command
        self.argv0 = argv0
        self.tail = tail


def run(case: Case, program: Program, source: bytes | None = None, hash_seed: str = "0", prefix: str = "kfc-") -> tuple[Observation, str]:
    """Run the case, or a rewritten `source`, and return what it did and where."""
    sandbox = Path(tempfile.mkdtemp(prefix=prefix)).resolve()
    try:
        work = sandbox / "work"
        for directory in (work, sandbox / "home", sandbox / "tmp"):
            directory.mkdir()
        for relative, content in case.files.items():
            target = work / relative
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(content)
        (work / "case.py").write_bytes(case.program if source is None else source)
        before = snapshot(sandbox)
        with tempfile.TemporaryFile() as stdin, tempfile.TemporaryFile() as stdout, tempfile.TemporaryFile() as stderr:
            stdin.write(case.stdin)
            stdin.seek(0)
            command = [*program.command, *case.argv]
            executable = None
            if program.argv0 is not None:
                executable, command[0] = command[0], program.argv0
            process = subprocess.Popen(command, executable=executable, cwd=work, env=environment(case, sandbox, hash_seed), stdin=stdin, stdout=stdout, stderr=stderr, start_new_session=True)
            try:
                code = process.wait(case.timeout)
                status = f"exit:{code}" if code >= 0 else f"signal:{signal.Signals(-code).name}"
            except subprocess.TimeoutExpired:
                status = "timeout"
            finally:
                try:
                    os.killpg(process.pid, signal.SIGKILL)
                except (ProcessLookupError, PermissionError):
                    pass
                process.wait()
            outputs = []
            for stream in (stdout, stderr):
                stream.seek(0)
                outputs.append(stream.read().decode("latin-1"))
        files = snapshot(sandbox)
        try:
            (sandbox / "space").write_bytes(b"x" * 65536)
        except OSError as error:
            raise SystemExit(f"{sandbox.parent} is full, so output may be lost. Free some space and run again: {error}") from error
        return Observation(status, *outputs, changes(before, files)), str(work)
    finally:
        _remove(sandbox)


def _remove(sandbox: Path) -> None:
    """Remove everything, also a folder that the case has locked."""
    for folder, names, _ in os.walk(sandbox):
        for name in names:
            path = os.path.join(folder, name)
            if not os.path.islink(path):  # its target may lie outside
                os.chmod(path, 0o700)
    shutil.rmtree(sandbox, ignore_errors=True)


def python_program(python: str) -> Program:
    return Program([python, "-B", "case.py"])


def digest(path: str) -> str:
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


class Cache:
    """Results from CPython only. A Kipferl result is never cached."""

    def __init__(self, python: str, enabled: bool = True):
        self.enabled = enabled
        self.directory = CACHE / "cpython"
        real = os.path.realpath(python)
        # The interpreter's own bytes are part of the key, not just its version number.
        self.identity = f"{pinned_version()} {os.uname().sysname} {os.uname().machine} {digest(real)} {_harness_digest()}"

    def path(self, case: Case, kind: str) -> Path:
        key = hashlib.sha256(f"{HARNESS_VERSION}\0{self.identity}\0{kind}\0{case.fingerprint()}".encode()).hexdigest()
        return self.directory / key[:2] / f"{key}.json"

    def get(self, case: Case, kind: str):
        if self.enabled:
            try:
                return json.loads(self.path(case, kind).read_text())
            except (OSError, ValueError):
                pass
        return None

    def put(self, case: Case, kind: str, value) -> None:
        if not self.enabled:
            return
        path = self.path(case, kind)
        path.parent.mkdir(parents=True, exist_ok=True)
        with tempfile.NamedTemporaryFile("w", dir=path.parent, delete=False) as handle:
            json.dump(value, handle)
        os.replace(handle.name, path)


def _harness_digest() -> str:
    total = hashlib.sha256()
    for path in sorted(Path(__file__).parent.glob("*.py")):
        total.update(path.read_bytes())
    return total.hexdigest()


def to_json(observation: Observation) -> dict:
    return asdict(observation)
