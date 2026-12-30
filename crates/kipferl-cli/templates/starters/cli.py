#!/usr/bin/env python3
"""__APP_NAME__ - Built with kipferl"""
import argparse
import subprocess
import sys
from pathlib import Path

import tui

TOOLS = ["git", "python3", "node", "cargo", "docker"]


def version_of(tool):
    """Ask a program for its version. None means that it is not installed."""
    try:
        done = subprocess.run([tool, "--version"], capture_output=True, text=True)
    except FileNotFoundError:
        return None
    return done.stdout.strip().split("\n")[0]


def readable(size):
    for unit in ["B", "KB", "MB"]:
        if size < 1024:
            return f"{size:.0f} {unit}"
        size /= 1024
    return f"{size:.1f} GB"


def show_tools(args):
    rows = [["Tool", "Version"]]
    for number, tool in enumerate(args.names, start=1):
        rows.append([tool, version_of(tool) or "not installed"])
        if sys.stdout.isatty():  # Keep piped output clean.
            tui.progress(number, len(args.names), label="Checking")
    if sys.stdout.isatty():
        tui.progress_done()
    tui.table(rows, headers=True, border_color="cyan")


def show_files(args):
    files = [path for path in Path(args.folder).rglob("*") if path.is_file()]
    sizes = sorted(((path.stat().st_size, str(path)) for path in files), reverse=True)
    rows = [[readable(size), path] for size, path in sizes[: args.top]]
    tui.table([["Size", "File"]] + rows, headers=True, border_color="cyan")
    tui.success(f"{len(files)} files, {readable(sum(size for size, _ in sizes))}")


def parse(arguments):
    parser = argparse.ArgumentParser(description="Look around your computer.")
    commands = parser.add_subparsers(title="commands", metavar="COMMAND")

    tools = commands.add_parser("tools", help="show which programs are installed")
    tools.add_argument("names", nargs="*", default=TOOLS, help="programs to look for")
    tools.set_defaults(run=show_tools)

    files = commands.add_parser("files", help="show the largest files in a folder")
    files.add_argument("folder", nargs="?", default=".", help="where to look (default: here)")
    files.add_argument("-n", "--top", type=int, default=10, help="how many to show (default: 10)")
    files.set_defaults(run=show_files)

    return parser.parse_args(arguments or ["tools"])


if __name__ == "__main__":
    options = parse(sys.argv[1:])
    options.run(options)
