#!/usr/bin/env python3
"""A small time tracker that stores its data in SQLite."""

from __future__ import annotations

import argparse
import csv
import os
import sqlite3
import sys
from contextlib import closing, contextmanager
from datetime import datetime, timedelta
from pathlib import Path

SCHEMA = """
CREATE TABLE IF NOT EXISTS projects (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE COLLATE NOCASE
);
CREATE TABLE IF NOT EXISTS entries (
    id INTEGER PRIMARY KEY,
    project_id INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    start TEXT NOT NULL,
    stop TEXT,
    note TEXT NOT NULL DEFAULT ''
);
CREATE UNIQUE INDEX IF NOT EXISTS one_running ON entries ((stop IS NULL)) WHERE stop IS NULL;
"""


class TrackerError(Exception):
    pass


def format_duration(delta: timedelta) -> str:
    minutes, _ = divmod(int(delta.total_seconds()), 60)
    return "{}h {:02d}m".format(*divmod(minutes, 60))


class Tracker:
    def __init__(self, connection: sqlite3.Connection, now: datetime) -> None:
        self.db = connection
        self.now = now
        self.db.row_factory = sqlite3.Row
        self.db.execute("PRAGMA foreign_keys = ON")
        self.db.executescript(SCHEMA)

    def running(self) -> sqlite3.Row | None:
        return self.db.execute(
            "SELECT e.*, p.name FROM entries e JOIN projects p ON p.id = e.project_id WHERE stop IS NULL"
        ).fetchone()

    def start(self, project: str, note: str) -> str:
        with self.db:
            self.db.execute("INSERT INTO projects (name) VALUES (?) ON CONFLICT DO NOTHING", (project,))
            (project_id,) = self.db.execute("SELECT id FROM projects WHERE name = ?", (project,)).fetchone()
            try:
                self.db.execute(
                    "INSERT INTO entries (project_id, start, note) VALUES (:id, :start, :note)",
                    {"id": project_id, "start": self.now.isoformat(), "note": note},
                )
            except sqlite3.IntegrityError as err:
                raise TrackerError(f"{self.running()['name']} is already running") from err
        return f"Started {project} at {self.now:%H:%M}"

    def stop(self) -> str:
        if not (row := self.running()):
            raise TrackerError("nothing is running")
        duration = self.now - datetime.fromisoformat(row["start"])
        if duration < timedelta(0):
            raise TrackerError("stop time is before the start time")
        with self.db:
            self.db.execute("UPDATE entries SET stop = ? WHERE id = ?", (self.now.isoformat(), row["id"]))
        return f"Stopped {row['name']} after {format_duration(duration)}"

    def report(self):
        query = """
            SELECT p.name, count(*) AS n,
                   sum(strftime('%s', coalesce(e.stop, :now)) - strftime('%s', e.start)) AS seconds
            FROM entries e JOIN projects p ON p.id = e.project_id
            GROUP BY p.id ORDER BY seconds DESC, p.name
        """
        yield from self.db.execute(query, {"now": self.now.isoformat()})


@contextmanager
def open_tracker(path: Path, now: datetime):
    with closing(sqlite3.connect(path)) as connection:
        yield Tracker(connection, now)


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(prog="timetrack", description=__doc__)
    default_db = os.environ.get("TIMETRACK_DB", Path.home() / ".timetrack.db")
    parser.add_argument("--db", type=Path, default=default_db, help="database file")
    parser.add_argument("--now", type=datetime.fromisoformat, default=datetime.now(), help=argparse.SUPPRESS)
    commands = parser.add_subparsers(dest="command", required=True)
    start = commands.add_parser("start", help="start working on a project")
    start.add_argument("project")
    start.add_argument("note", nargs="*")
    commands.add_parser("stop", help="stop the running entry")
    commands.add_parser("status", help="show the running entry")
    commands.add_parser("report", help="show totals per project")
    commands.add_parser("export", help="write all entries as CSV")
    return parser


def main() -> int:
    args = build_parser().parse_args()
    try:
        with open_tracker(args.db, args.now) as tracker:
            match args.command:
                case "start":
                    print(tracker.start(args.project, " ".join(args.note)))
                case "stop":
                    print(tracker.stop())
                case "status":
                    if row := tracker.running():
                        elapsed = args.now - datetime.fromisoformat(row["start"])
                        print(f"{row['name']}: {format_duration(elapsed)} {row['note']}".rstrip())
                    else:
                        print("Nothing is running.")
                case "report":
                    total = 0
                    for row in tracker.report():
                        total += row["seconds"]
                        print(f"{row['name']:<16}{row['n']:>3}  {format_duration(timedelta(seconds=row['seconds'])):>9}")
                    print(f"{'Total':<21}{format_duration(timedelta(seconds=total)):>9}")
                case "export":
                    writer = csv.writer(sys.stdout)
                    cursor = tracker.db.execute(
                        "SELECT name, start, stop, note FROM entries JOIN projects ON projects.id = project_id ORDER BY start"
                    )
                    writer.writerow(column[0] for column in cursor.description)
                    writer.writerows(cursor)
    except TrackerError as err:
        print(f"timetrack: {err}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
