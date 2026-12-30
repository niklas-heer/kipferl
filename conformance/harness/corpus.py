"""Score Kipferl on whole scripts. The scripts and their format belong to conformance/corpus."""

import collections
import concurrent.futures
import hashlib
import json
import os
import sys
import tempfile
from pathlib import Path

from .case import ROOT
from .execute import CACHE, digest, find_python

CORPUS = ROOT / "conformance" / "corpus"


def _validator():
    sys.path.insert(0, str(CORPUS))
    try:
        import validate
    finally:
        sys.path.pop(0)
    return validate


def content_hash(name: str) -> str:
    """Hash of everything that decides what a script does: its code, its runs and its input files."""
    total = hashlib.sha256()
    folder = CORPUS / name
    for path in sorted(folder.rglob("*")):
        if "__pycache__" in path.parts or path.is_dir() and not path.is_symlink():
            continue
        relative = path.relative_to(folder).as_posix()
        content = os.readlink(path).encode() if path.is_symlink() else path.read_bytes()
        executable = "x" if not path.is_symlink() and os.access(path, os.X_OK) else "-"
        total.update(f"{relative}\0{executable}\0{len(content)}\0".encode() + content)
    return total.hexdigest()


def names() -> list[str]:
    return sorted(path.parent.name for path in CORPUS.glob("*/case.toml"))


def score(command: list[str], wanted: list[str] | None = None, jobs: int = 4, timeout: float = 20, cached: bool = True) -> dict[str, dict]:
    """Run the scripts and return, for each one, how many runs match CPython and the first error."""
    validate = _validator()
    python = find_python()
    identity = f"{digest(os.path.realpath(python))} {digest(str(CORPUS / 'validate.py'))}"
    chosen = wanted or names()
    hashes = {name: content_hash(name) for name in chosen}
    runs = [run for name in chosen for run in validate.load_runs(CORPUS / name)]

    def expected(run) -> dict:
        key = hashlib.sha256(f"{identity} {hashes[run.script]} {run.script} {run.name}".encode()).hexdigest()
        path = CACHE / "corpus" / f"{key}.json"
        if cached and path.exists():
            return json.loads(path.read_text())
        result = validate.execute([python], run, "a", "1", timeout)
        if result["exit_code"] == "timeout":
            raise SystemExit(f"{run.script}/{run.name}: CPython itself timed out; the score would be wrong")
        result = json.loads(json.dumps(result))
        if cached:
            path.parent.mkdir(parents=True, exist_ok=True)
            with tempfile.NamedTemporaryFile("w", dir=path.parent, delete=False) as handle:
                json.dump(result, handle)
            os.replace(handle.name, path)
        return result

    def check(run) -> dict:
        oracle = expected(run)
        actual = json.loads(json.dumps(validate.execute(command, run, "second", "1", timeout)))
        different = validate.differences(run, oracle, actual)
        return {"name": run.name, "pass": not different, "error": validate.first_error(run, oracle, actual) if different else ""}

    with concurrent.futures.ThreadPoolExecutor(max(1, jobs)) as pool:
        results = list(pool.map(check, runs))
    scripts: dict[str, dict] = {}
    for run, result in zip(runs, results):
        entry = scripts.setdefault(run.script, {"passed": 0, "total": 0, "first_error": "", "sha256": hashes[run.script]})
        entry["total"] += 1
        entry["passed"] += result["pass"]
        entry["first_error"] = entry["first_error"] or (f"{result['name']}: {result['error']}" if not result["pass"] else "")
    return scripts


def passes(entry: dict) -> bool:
    return entry["total"] > 0 and entry["passed"] == entry["total"]


def summary(scripts: dict[str, dict]) -> str:
    return f"{sum(map(passes, scripts.values()))} of {len(scripts)} scripts"


def blockers(scripts: dict[str, dict]) -> list[tuple[str, int]]:
    """The first errors that stop the most scripts."""
    return collections.Counter(entry["first_error"].partition(": ")[2] for entry in scripts.values() if not passes(entry)).most_common(10)
