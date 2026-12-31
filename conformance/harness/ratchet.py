"""Compare with an earlier commit and refuse to lose ground.

The base is the last release tag that has a status.json, or the branch a pull request goes to. The old cases are taken from
the base and run again, so editing or deleting a case cannot hide a regression.
"""

import io
import json
import subprocess
import sys
import tarfile
import tempfile
import tomllib
from collections.abc import Iterable
from pathlib import Path

from . import corpus, forms, inventory, matrix_status, runner
from .case import ROOT, CaseError, parse, sentence
from .status import places

RETIRED = ROOT / "conformance" / "retired.toml"
LOCK = ROOT / "conformance" / "corpus.lock.json"
RUNTIME_PATHS = ("crates/", "pocketpy/", "Cargo.lock", "Cargo.toml")
CASES_PATH = "conformance/cases/"
# What decides whether the gate is green. differences.toml says how bad a difference is, and the workflows and build.sh say what runs.
REVIEWED = "conformance/reviewed-claims.toml"
JUDGE_PATHS = (
    "conformance/harness/", "conformance/run.py", "conformance/differences.toml", REVIEWED, "conformance/build.sh",
    ".github/workflows/conformance.yml", ".github/workflows/release.yml",
)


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
    """The newest earlier release tag that carries a status file. On a release commit its own tag would compare the release with itself."""
    own = git("tag", "--points-at", "HEAD").decode().split()
    for tag in git("tag", "--merged", "HEAD", "--sort=-version:refname", "v*").decode().split():
        if tag not in own and show(tag, "conformance/status.json") is not None:
            return tag
    return ""


def _retired_entries() -> list[dict[str, str]]:
    if not RETIRED.exists():
        return []
    entries = tomllib.loads(RETIRED.read_text()).get("retired", [])
    for entry in entries:
        if set(entry) - {"sha256"} != {"name", "reason", "since"} or not sentence(entry["reason"]):
            raise SystemExit(f"{RETIRED.name}: each entry needs name, since and a reason in words: {entry}")
        if "sha256" in entry and not entry["name"].startswith("corpus/"):
            raise SystemExit(f"{RETIRED.name}: only a corpus script can have a sha256: {entry}")
    return entries


def retired() -> dict[str, str]:
    """Behaviours and corpus scripts that people agreed to give up or change, each with a reason."""
    return {entry["name"]: entry["reason"] for entry in _retired_entries() if "sha256" not in entry}


def accepted_versions() -> set[tuple[str, str]]:
    """Corpus scripts that may change to exactly this content. They must still pass, and the next change needs its own reason."""
    return {(entry["name"], entry["sha256"]) for entry in _retired_entries() if "sha256" in entry}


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


def _unexplained(changed: list[str], new: dict, waivers: dict[str, str], accepted: set[tuple[str, str]]) -> list[str]:
    """The changed scripts that no entry of retired.toml covers."""
    digests = {**new.get("scripts", {}), "validate.py": new.get("validate.py")}
    return [name for name in changed if f"corpus/{name}" not in waivers and (f"corpus/{name}", digests.get(name)) not in accepted]


def check_corpus(base: str, waivers: dict[str, str], accepted: set[tuple[str, str]]) -> list[str]:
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
        new = json.loads(after) if after else {}
        changed = _lock_changes(json.loads(before), new) if after else ["the lock file"]
        if changed:
            touched = git("show", "--format=", "--name-only", commit).decode().split()
            if any(path.startswith(RUNTIME_PATHS) for path in touched):
                problems.append(f"{commit[:10]} changes the corpus ({', '.join(changed)}) together with the runtime")
            problems += [f"{commit[:10]} changes {name} without a reason in retired.toml" for name in _unexplained(changed, new, waivers, accepted)]
    before = show(base, "conformance/corpus.lock.json") if base else None
    if before:
        changed = _lock_changes(json.loads(before), actual)
        problems += [f"corpus/{name} changed since {base} without a reason in retired.toml" for name in _unexplained(changed, actual, waivers, accepted)]
        if changed and any(path.startswith(RUNTIME_PATHS) for path in git("diff", "--name-only", f"{base}...HEAD").decode().split()) and base != last_release():
            problems.append("this branch changes the corpus and the runtime. Send the corpus change on its own")
    return problems


def _reviewed(content: bytes | None) -> dict[tuple[str, str, str], str | None]:
    """File, reason and text of each reviewed sentence, with the version until which it may be needless."""
    entries = tomllib.loads((content or b"").decode()).get("reviewed", [])
    return {(entry["file"], entry["reason"], text): entry.get("until") for entry in entries for text in entry["sentences"]}


def only_removes(before: bytes | None, after: bytes | None) -> bool:
    """Whether this change of reviewed-claims.toml only takes sentences or `until` away. That makes the judge stricter, so it can hide nothing."""
    try:
        old, new = _reviewed(before), _reviewed(after)
    except (UnicodeDecodeError, tomllib.TOMLDecodeError, KeyError):
        return False  # nobody can tell what a broken file takes away
    return all(key in old and until in {None, old[key]} for key, until in new.items())


def _warnings(sources: Iterable[bytes | None]) -> dict[tuple[str, str], dict[tuple[str, ...], set[tuple[str, ...]]]]:
    """The condition and words that hold for each behaviour and signature, in every runtime where the case runs.

    The tags and the place of a header say nothing here, because the same warning can be written in many ways."""
    found: dict[tuple[str, str], dict[tuple[str, ...], set[tuple[str, ...]]]] = {}
    for source in filter(None, sources):
        try:
            case = parse(source, Path("case.py"), "case")
        except CaseError:
            continue  # a case that nobody can read fails elsewhere
        systems = [system for system in (("linux",), ("linux", runner.MUSL), ("macos",)) if system[0] in case.targets]
        for runtime in ((mode, profile, *system) for mode in case.modes for profile in case.profiles for system in systems):
            if known := case.known_for(set(runtime)):
                for behaviour in case.behaviours:
                    places = found.setdefault((behaviour, known.signature), {})
                    places.setdefault(runtime, set()).add((known.when, *sorted(known.words)))
    return found


def weaker_warnings(before: Iterable[bytes | None], after: Iterable[bytes | None]) -> list[str]:
    """Behaviours whose known failure got another condition. `kipferl check` warns less about a difference with one, so nobody may add it together
    with a change of the runtime. A failure that is new or fails in another way brings its own, and a condition may go: then the check warns more."""
    old, new = _warnings(before), _warnings(after)
    weaker = set()
    for key, runtimes in new.items():
        everywhere = set().union(*old.get(key, {}).values())
        for runtime, conditions in runtimes.items():
            # A runtime that the case did not have before is measured against the others.
            known = old.get(key, {}).get(runtime, everywhere)
            if known and any(condition[0] and condition not in known for condition in conditions):
                weaker.add(key[0])
    return sorted(weaker)


def check_judge(base: str) -> list[str]:
    """The program that judges the runtime may not change together with the runtime. A reviewer must see such a change alone.

    Old sentences may leave with the runtime. A new version is a change of the runtime, and it makes the sentences about the last one needless.
    """
    if not base:
        return []

    def both(paths: list[str], old: str, new: str) -> bool:
        if not any(path.startswith(RUNTIME_PATHS) for path in paths):
            return False
        judge = {path for path in paths if path.startswith(JUDGE_PATHS)}
        if REVIEWED in judge and only_removes(show(old, REVIEWED), show(new, REVIEWED)):
            judge.remove(REVIEWED)
        cases = [path for path in paths if path.startswith(CASES_PATH)]
        return bool(judge) or bool(weaker_warnings((show(old, path) for path in cases), (show(new, path) for path in cases)))

    problems = []
    for commit in git("log", "--no-merges", "--format=%H", f"{base}..HEAD", "--", *JUDGE_PATHS, CASES_PATH).decode().split():
        if both(git("show", "--format=", "--name-only", "--no-renames", commit).decode().split(), f"{commit}^", commit):
            problems.append(f"{commit[:10]} changes the conformance harness, or the condition of a known failure, together with the runtime. Split it")
    if base != last_release():
        start = git("merge-base", base, "HEAD").decode().strip()
        if both(git("diff", "--name-only", "--no-renames", start, "HEAD").decode().split(), start, "HEAD"):
            problems.append("this branch changes the conformance harness, or the condition of a known failure, and the runtime. Send that change on its own")
    return problems


def check_matrix(base: str, before: dict | None, after: dict | None, runtimes: "Runtimes", jobs: int, waivers: dict[str, str]) -> list[str]:
    """A combination that matched once must match for ever. If the generator changed, the old one runs again, so an edit cannot hide a loss."""
    if before is None:
        return []
    if after is None:
        return [f"the matrix of {base} is gone from the status"]
    waived = lambda form: f"matrix/{form}" in waivers
    problems = [f"matrix/{form} tries fewer combinations than at {base}. Restore them, or give a reason in retired.toml" for form in matrix_status.smaller(before, after) if not waived(form)]
    if (after["core_differs_from_full"] or 0) > (before["core_differs_from_full"] or 0):
        problems.append(f"the core and the full runtime differ in {after['core_differs_from_full']} combinations, at {base} in {before['core_differs_from_full']}")
    if before["generator_sha256"] != after["generator_sha256"]:
        runtime = runtimes.get(("raw", "full"))
        if runtime is None:
            return [*problems, "the generator of the matrix changed, and there is no full runtime to run the old one with"]
        after = _old_matrix(base, runtime.binary, jobs)
    for form, lost in sorted(matrix_status.worse(before, after).items()):
        if not waived(form):
            problems.append(f"matrix/{form}: {len(lost)} combinations matched at {base}: {'; '.join(lost[:3])}{' and more' if len(lost) > 3 else ''}")
    return problems


def _old_matrix(base: str, binary: str, jobs: int) -> dict:
    """What the generator of the base says about the runtime of today."""
    archive = git("archive", base, "conformance/run.py", "conformance/harness", "conformance/surface", "mise.toml")
    with tempfile.TemporaryDirectory() as folder:
        with tarfile.open(fileobj=io.BytesIO(archive)) as files:
            files.extractall(folder, filter="data")
        result = Path(folder) / "matrix.json"
        done = subprocess.run([sys.executable, f"{folder}/conformance/run.py", "matrix", "--runtime", str(Path(binary).resolve()), "--jobs", str(jobs), "--json", str(result)], capture_output=True, text=True, check=False)
        if done.returncode or not result.exists():
            raise SystemExit(f"the matrix of {base} does not run: {done.stdout[-300:]}{done.stderr[-600:]}")
        return json.loads(result.read_text())


class Runtimes:
    """The program for each (mode, profile). Most runs need none, so each is prepared when it is needed."""

    def __init__(self, make: dict):
        self.make = make
        self.ready: dict = {}

    def get(self, place: tuple[str, str]) -> runner.Runtime | None:
        if place not in self.ready:
            self.ready[place] = self.make[place]() if place in self.make else None
        return self.ready[place]


def check(base: str, current: dict, runtimes: Runtimes, baseline: runner.Baseline, jobs: int) -> list[str]:
    """Return everything that is worse than at the base."""
    waivers = retired()
    problems = check_corpus(base, waivers, accepted_versions())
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
        for place, result in places(entry).items():
            found = places(now).get(place, "not tested")
            if result == "pass" and found != "pass" or result == "fail" and found in ("not-applicable", "not tested"):
                before = "passed" if result == "pass" else "was tested"
                problems.append(f"{name} {before} at {base} and is now {found.replace('not-applicable', 'not tested')} [{', '.join(place)}]")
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
    problems += check_matrix(base, old.get("matrix"), current.get("matrix"), runtimes, jobs, waivers)
    problems += check_forms(base, old, current, waivers)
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
    problems += _replay(base, old, changed, current, runtimes, baseline, jobs, waivers)
    return problems


def check_forms(base: str, old: dict, current: dict, waivers: dict[str, str]) -> list[str]:
    """A form of a call that had a case needs one for ever, and the inventory may not forget a form. So the list of untested forms only shrinks."""
    path = inventory.surface_path(runner.target_os())
    before = show(base, path.relative_to(runner.ROOT).as_posix())
    if before is None or "forms" not in old.get("summary", {}):
        return []
    return [f"{name} was better at {base}: {problem}" for name, problem in forms.lost(old, json.loads(before), current, json.loads(path.read_text())) if name not in waivers]


def _replay(base: str, old: dict, changed: list, current: dict, runtimes: Runtimes, baseline: runner.Baseline, jobs: int, waivers: dict[str, str]) -> list[str]:
    """Run the old text of every case that was edited or removed. It may break a newer lint rule, so only the comparison counts.

    It must pass wherever it passed before or passes now. Where it is still a known failure, it must fail the way it did.
    """
    problems: list[str] = []
    waiting: dict[tuple[str, str], list] = {}
    with tempfile.TemporaryDirectory() as folder:
        for name, entry in changed:
            if all(behaviour in waivers for behaviour in entry["behaviours"]):
                continue
            text = show(base, f"{CASES_PATH}{name}.py") or b""
            before, now = ({} for _ in range(2))
            for behaviour in entry["behaviours"]:
                before.update(places(old["behaviours"][behaviour]))
                now.update({place: result for place, result in places(current["behaviours"].get(behaviour, {"results": {}})).items() if now.get(place) != "pass"})
            explained = [known["reason"] for known in entry.get("known_failures", {}).values()]
            after = next((current["behaviours"][behaviour]["case"] for behaviour in entry["behaviours"] if behaviour in current["behaviours"]), name)
            new_reasons = [known["reason"] for known in current["cases"].get(after, {}).get("known_failures", {}).values()]
            for place in sorted(before):
                if before.get(place) not in ("pass", "fail"):
                    continue  # it never ran there, so there is nothing to lose
                must_pass = "pass" in (before[place], now.get(place))
                if not must_pass and new_reasons != explained:
                    continue  # the author looked at the failure again and gave another reason
                try:
                    case = parse(text, Path(folder) / "case.py", name)
                except CaseError as error:
                    problems.append(f"{name} was edited, and its old text cannot be read any more: {error}")
                    break
                if must_pass:
                    case.known = {}
                waiting.setdefault(place, []).append(case)
        for place, cases in waiting.items():
            runtime = runtimes.get(place)
            if runtime is None:
                problems.append(f"{', '.join(case.name for case in cases)}: edited, but there is no program to run the old text with [{', '.join(place)}]")
                continue
            for result in runner.run_all(cases, runtime, baseline, jobs, lint_cases=False):
                if result.outcome in runner.GOOD or result.outcome == "unexpected-pass":
                    continue
                if result.outcome == "invalid":
                    what = f"was edited, and CPython cannot run its text from {base}: {result.detail.strip()}"
                elif result.case.known:
                    what = f"was edited, and its text from {base} fails in a new way, but the reason is the old one: {result.signature}"
                else:
                    what = f"was edited, and its text from {base} fails now, so the edit weakened it: {result.signature}"
                problems.append(f"{result.name} {what} [{', '.join(place)}]")
    return problems
