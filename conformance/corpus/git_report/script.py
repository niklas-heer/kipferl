#!/usr/bin/env python3
"""Print an activity report for a git repository."""

from __future__ import annotations

import argparse
import subprocess
import sys
from collections import Counter, defaultdict
from dataclasses import dataclass, field
from datetime import datetime, timedelta
from pathlib import Path

SEP = "\x1f"
RECORD = "\x1e"


@dataclass
class Commit:
    sha: str
    author: str
    date: datetime
    subject: str
    added: int = 0
    removed: int = 0
    files: list[str] = field(default_factory=list)


@dataclass
class AuthorStats:
    commits: int = 0
    added: int = 0
    removed: int = 0

    def add(self, commit: Commit) -> None:
        self.commits += 1
        self.added += commit.added
        self.removed += commit.removed


def git(repo: Path, *args: str) -> str:
    result = subprocess.run(["git", "-C", str(repo), *args], capture_output=True, text=True, check=True)
    return result.stdout


def read_commits(repo: Path, since: str | None) -> list[Commit]:
    fmt = RECORD + SEP.join(["%h", "%an", "%aI", "%s"])
    args = ["log", "--numstat", f"--format={fmt}"]
    if since:
        args.append(f"--since={since}")
    commits = []
    for record in git(repo, *args).split(RECORD)[1:]:
        head, _, body = record.partition("\n")
        sha, author, date, subject = head.split(SEP)
        commit = Commit(sha, author, datetime.fromisoformat(date), subject)
        for line in filter(None, body.splitlines()):
            added, removed, name = line.split("\t", 2)
            # Binary files show "-" instead of numbers.
            commit.added += int(added) if added.isdigit() else 0
            commit.removed += int(removed) if removed.isdigit() else 0
            commit.files.append(name)
        commits.append(commit)
    return commits


def report(repo: Path, commits: list[Commit], limit: int) -> None:
    branch = git(repo, "rev-parse", "--abbrev-ref", "HEAD").strip()
    dirty = git(repo, "status", "--porcelain").splitlines()
    first, last = min(c.date for c in commits), max(c.date for c in commits)
    print(f"Branch {branch}: {len(commits)} commits from {first:%d %b %Y} to {last:%d %b %Y}")
    print(f"Working tree: {f'{len(dirty)} changed files' if dirty else 'clean'}")

    authors: dict[str, AuthorStats] = defaultdict(AuthorStats)
    for commit in commits:
        authors[commit.author].add(commit)
    width = max(map(len, authors))
    print("\nAuthors")
    for name, stats in sorted(authors.items(), key=lambda item: (-item[1].commits, item[0])):
        print(f"  {name:<{width}}  {stats.commits:>3} commits  +{stats.added} -{stats.removed}")

    print("\nMost changed files")
    for name, count in Counter(f for c in commits for f in c.files).most_common(limit):
        print(f"  {count:>3}  {name}")

    print("\nCommits per week")
    weeks = Counter(c.date.date() - timedelta(days=c.date.weekday()) for c in commits)
    week = min(weeks)
    while week <= max(weeks):
        print(f"  {week}  {'#' * weeks[week]}")
        week += timedelta(weeks=1)

    print("\nLatest")
    for commit in commits[:limit]:
        print(f"  {commit.sha}  {commit.subject}")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("repo", nargs="?", default=Path("."), type=Path)
    parser.add_argument("--since", help="only commits after this date")
    parser.add_argument("--limit", type=int, default=3)
    args = parser.parse_args()
    try:
        commits = read_commits(args.repo, args.since)
        if not commits:
            print("No commits found.")
            return 0
        report(args.repo, commits, args.limit)
    except FileNotFoundError:
        sys.exit("git is not installed")
    except subprocess.CalledProcessError as err:
        print(f"git failed: {err.stderr.strip().splitlines()[0]}", file=sys.stderr)
        return err.returncode
    return 0


if __name__ == "__main__":
    sys.exit(main())
