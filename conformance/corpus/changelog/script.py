#!/usr/bin/env python3
"""Generate a changelog from conventional commits.

Reads the history of the current git repository, groups commits by type and
prints Markdown. Use --stdin to read "<sha> <subject>" lines instead.
"""

import argparse
import re
import subprocess
import sys
from collections import defaultdict
from dataclasses import dataclass
from datetime import date
from textwrap import dedent, indent

SECTIONS = {
    "feat": "Features",
    "fix": "Bug fixes",
    "perf": "Performance",
    "docs": "Documentation",
}
SUBJECT = re.compile(r"(?P<type>\w+)(?:\((?P<scope>[^)]+)\))?(?P<bang>!)?: (?P<text>.+)")
ISSUE = re.compile(r"(?<!\w)#(\d+)")


@dataclass
class Change:
    sha: str
    type: str
    scope: str | None
    text: str
    breaking: bool

    @classmethod
    def parse(cls, line: str) -> "Change | None":
        sha, _, subject = line.partition(" ")
        if not (m := SUBJECT.fullmatch(subject.strip())):
            return None
        return cls(sha[:7], m["type"].lower(), m["scope"], m["text"], bool(m["bang"]))

    def markdown(self, url: str | None) -> str:
        text = self.text[0].upper() + self.text[1:]
        if url:
            text = ISSUE.sub(rf"[#\1]({url}/issues/\1)", text)
        scope = f"**{self.scope}:** " if self.scope else ""
        sha = f"[{self.sha}]({url}/commit/{self.sha})" if url else self.sha
        return f"- {scope}{text} ({sha})"


def git_lines(revision_range: str) -> list[str]:
    cmd = ["git", "log", "--no-merges", "--format=%H %s", revision_range]
    try:
        return subprocess.check_output(cmd, text=True, stderr=subprocess.PIPE).splitlines()
    except subprocess.CalledProcessError as exc:
        sys.exit(f"changelog: {exc.stderr.strip().splitlines()[0]}")


def latest_tag() -> str | None:
    proc = subprocess.run(["git", "describe", "--tags", "--abbrev=0"], capture_output=True, text=True)
    return proc.stdout.strip() if proc.returncode == 0 else None


def render(version: str, day: date, changes: list[Change], url: str | None) -> str:
    groups = defaultdict(list)
    for change in changes:
        groups[change.type].append(change)
    lines = [f"## {version} ({day.isoformat()})", ""]
    if breaking := [c for c in changes if c.breaking]:
        lines += ["### Breaking changes", "", *(c.markdown(url) for c in breaking), ""]
    for key, title in SECTIONS.items():
        if key in groups:
            rows = sorted(groups[key], key=lambda c: (c.scope or "", c.text.lower()))
            lines += [f"### {title}", "", *(c.markdown(url) for c in rows), ""]
    return "\n".join(lines)


def main() -> None:
    parser = argparse.ArgumentParser(
        description=__doc__,
        formatter_class=argparse.RawDescriptionHelpFormatter,
        epilog=dedent("""\
            example:
              changelog.py v1.2.0 --date 2024-05-01 --url https://example.com/repo
        """),
    )
    parser.add_argument("version")
    parser.add_argument("--date", type=date.fromisoformat, default=date.today(), metavar="YYYY-MM-DD")
    parser.add_argument("--url", help="repository URL for links")
    parser.add_argument("--since", help="tag or commit to start from (default: latest tag)")
    parser.add_argument("--stdin", action="store_true")
    args = parser.parse_args()

    if args.stdin:
        lines = [line for line in sys.stdin.read().splitlines() if line]
    else:
        start = args.since or latest_tag()
        lines = git_lines(f"{start}..HEAD" if start else "HEAD")

    parsed = [(line, Change.parse(line)) for line in lines]
    ignored = [line for line, change in parsed if change is None]
    print(render(args.version, args.date, [c for _, c in parsed if c], args.url))
    if ignored:
        print("Ignored commits:\n" + indent("\n".join(ignored), "  "), file=sys.stderr)


if __name__ == "__main__":
    main()
