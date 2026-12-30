"""Compare with an earlier commit and refuse to lose ground.

The base is the last release tag that has a status.json, or the branch a pull request goes to. The old cases are taken from
the base and run again, so editing or deleting a case cannot hide a regression.
"""

import json
import subprocess
import tempfile
import tomllib
from pathlib import Path

from . import corpus, runner
from .case import ROOT, CaseError, parse

RETIRED = ROOT / "conformance" / "retired.toml"
LOCK = ROOT / "conformance" / "corpus.lock.json"
RUNTIME_PATHS = ("crates/", "pocketpy/", "Cargo.lock", "Cargo.toml")
CASES_PATH = "conformance/cases/"
JUDGE_PATHS = ("conformance/harness/", "conformance/run.py")


def git(*arguments: str, check: bool = True) -> bytes:
    done = subprocess.run(["git", "-C", str(ROOT), *arguments], capture_output=True, check=False)
    if done.returncode:
        if check:
            raise SystemExit(f"git {' '.join(arguments)}: {done.stderr.decode().strip()}")
        return b""
    return done.stdout


def show(reference: str, path: str) -> bytes | None:
    found = subprocess.run(["git", "-C", str(ROOT), "show", f"{reference}:{path}"], capture_output=True, check=False)
    return found.stdout if found.returncode == 0 else None


def last_release() -> str:
    """The newest reachable release tag that already carries a status file."""
    for tag in git("tag", "--merged", "HEAD", "--sort=-version:refname", "v*").decode().split():
        if show(tag, "conformance/status.json") is not None:
            return tag
    return ""


def retired() -> dict[str, str]:
    """Behaviours and corpus scripts that people agreed to give up or change, each with a reason."""
    if not RETIRED.exists():
        return {}
    entries = tomllib.loads(RETIRED.read_text()).get("retired", [])
    for entry in entries:
        if set(entry) != {"name", "reason", "since"} or len(entry["reason"].split()) < 4:
            raise SystemExit(f"{RETIRED.name}: each entry needs name, since and a reason in words: {entry}")
    return {entry["name"]: entry["reason"] for entry in entries}


def lock() -> dict:
    return json.loads(LOCK.read_text())


def fresh_lock() -> dict:
    import hashlib

    validator = hashlib.sha256((corpus.CORPUS / "validate.py").read_bytes()).hexdigest()
    return {"scripts": {name: corpus.content_hash(name) for name in corpus.names()}, "validate.py": validator}


def _lock_changes(old: dict, new: dict) -> list[str]:
    """Scripts that changed or disappeared. New ones are welcome."""
    names = [name for name, digest in old["scripts"].items() if new["scripts"].get(name) != digest]
    return names + (["validate.py"] if old["validate.py"] != new["validate.py"] else [])


def check_corpus(base: str, waivers: dict[str, str]) -> list[str]:
    if not LOCK.exists():
        return ["conformance/corpus.lock.json is missing"]
    locked, actual = lock(), fresh_lock()
    problems = []
    if locked != actual:
        names = _lock_changes(locked, actual) or sorted(set(actual["scripts"]) - set(locked["scripts"]))
        problems.append(f"the corpus differs from corpus.lock.json: {', '.join(names)}. Restore it, or give a reason in retired.toml and run: python3 conformance/run.py ratchet --lock-corpus")
    # Every commit since the base counts, so a change cannot hide behind a later one.
    history = git("log", "--format=%H", f"{base}..HEAD" if base else "HEAD", "--", "conformance/corpus.lock.json").decode().split()
    for commit in history:
        before, after = show(f"{commit}^", "conformance/corpus.lock.json"), show(commit, "conformance/corpus.lock.json")
        if before is None:
            continue
        changed = _lock_changes(json.loads(before), json.loads(after)) if after else ["the lock file"]
        if changed:
            touched = git("show", "--format=", "--name-only", commit).decode().split()
            if any(path.startswith(RUNTIME_PATHS) for path in touched):
                problems.append(f"{commit[:10]} changes the corpus ({', '.join(changed)}) together with the runtime")
            problems += [f"{commit[:10]} changes {name} without a reason in retired.toml" for name in changed if f"corpus/{name}" not in waivers]
    before = show(base, "conformance/corpus.lock.json") if base else None
    if before:
        changed = _lock_changes(json.loads(before), actual)
        problems += [f"corpus/{name} changed since {base} without a reason in retired.toml" for name in changed if f"corpus/{name}" not in waivers]
        if changed and any(path.startswith(RUNTIME_PATHS) for path in git("diff", "--name-only", f"{base}...HEAD").decode().split()) and base != last_release():
            problems.append("this branch changes the corpus and the runtime. Send the corpus change on its own")
    return problems


def check_judge(base: str) -> list[str]:
    """The program that judges the runtime may not change together with the runtime. A reviewer must see such a change alone."""
    if not base:
        return []
    both = lambda paths: any(path.startswith(JUDGE_PATHS) for path in paths) and any(path.startswith(RUNTIME_PATHS) for path in paths)
    problems = []
    for commit in git("log", "--no-merges", "--format=%H", f"{base}..HEAD", "--", *JUDGE_PATHS).decode().split():
        if both(git("show", "--format=", "--name-only", commit).decode().split()):
            problems.append(f"{commit[:10]} changes the conformance harness together with the runtime. Split it")
    if base != last_release() and both(git("diff", "--name-only", f"{base}...HEAD").decode().split()):
        problems.append("this branch changes the conformance harness and the runtime. Send the harness change on its own")
    return problems


def check(base: str, current: dict, runtime: runner.Runtime, baseline: runner.Baseline, jobs: int) -> list[str]:
    """Return everything that is worse than at the base."""
    waivers = retired()
    problems = check_corpus(base, waivers)
    stored = show(base, "conformance/status.json") if base else None
    if stored is None:
        return problems
    problems += check_judge(base)
    old = json.loads(stored)
    listed = set(git("ls-tree", "-r", "--name-only", base, CASES_PATH).decode().split())

    for name, entry in old["behaviours"].items():
        if name in waivers:
            continue
        now = current["behaviours"].get(name)
        if now is None:
            problems.append(f"{name} was removed. Restore the case, or give a reason in retired.toml")
            continue
        for profile, result in entry["results"].items():
            if result == "pass" and now["results"].get(profile) != "pass":
                problems.append(f"{name} passed at {base} and is now {now['results'].get(profile, 'not tested')} [{profile}]")
    for name, entry in old["symbols"].items():
        if entry["status"] == "verified" and name not in waivers:
            now = current["symbols"].get(name, {"status": "not listed"})
            if now["status"] != "verified":
                problems.append(f"{name} was verified at {base} and is now {now['status']}: {'; '.join(now.get('reasons', now.get('failing', [])))[:160]}")
    for name, entry in old["corpus"].items():
        if entry["passes"] and not current["corpus"].get(name, {"passes": False})["passes"] and f"corpus/{name}" not in waivers:
            problems.append(f"corpus script {name} passed at {base} and fails now")
    for name, entry in old.get("fuzz", {}).items():
        now = current["fuzz"].get(name)
        # Compare shares, because a new generator may try other expressions.
        if now and now["different"] * entry["tried"] > entry["different"] * now["tried"] and name not in waivers:
            problems.append(f"{name}: random expressions differ more often than at {base}: {now['different']} of {now['tried']} instead of {entry['different']} of {entry['tried']}, such as {now['example']['source'][:100]}")
    shrunk = sorted(name for name, entry in old["symbols"].items() if name not in current["symbols"] and name not in waivers and not entry.get("passing") and not entry.get("failing"))
    if shrunk:
        problems.append(f"the inventory lost {len(shrunk)} names, such as {', '.join(shrunk[:5])}")

    changed = []
    for name, entry in old["cases"].items():
        now = current["cases"].get(name)
        if now and now["sha256"] == entry["sha256"]:
            known, before = now.get("known_failures", {}), entry.get("known_failures", {})
            for tags in known.keys() & before.keys():
                if known[tags]["fails_as"] != before[tags]["fails_as"] and known[tags]["reason"] == before[tags]["reason"]:
                    problems.append(f"{name} fails in a new way since {base}, but its reason is the old one. Say what is missing now")
        elif f"{CASES_PATH}{name}.py" in listed:
            changed.append((name, entry))
    problems += _replay(base, changed, current, runtime, baseline, jobs, waivers)
    return problems


def _replay(base: str, changed: list, current: dict, runtime: runner.Runtime, baseline: runner.Baseline, jobs: int, waivers: dict[str, str]) -> list[str]:
    """Run the old text of every case that was edited or removed. It may break a newer lint rule, so only the comparison counts."""
    problems, cases = [], []
    with tempfile.TemporaryDirectory() as folder:
        for name, entry in changed:
            if all(behaviour in waivers for behaviour in entry["behaviours"]):
                continue
            try:
                case = parse(show(base, f"{CASES_PATH}{name}.py") or b"", Path(folder) / "case.py", name)
            except CaseError as error:
                problems.append(f"{name} was edited, and its old text cannot be read any more: {error}")
                continue
            if case.known and not any("pass" in current["behaviours"].get(behaviour, {"results": {}})["results"].values() for behaviour in entry["behaviours"]):
                continue  # still a known failure
            case.known = {}  # it counts as fixed now, so its old text must pass
            cases.append(case)
        for result in runner.run_all(cases, runtime, baseline, jobs, lint_cases=False):
            if result.outcome != "pass":
                problems.append(f"{result.name} was edited, and its text from {base} fails now, so the edit weakened it: {result.signature}")
    return problems
