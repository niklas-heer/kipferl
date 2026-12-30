#!/usr/bin/env python3
"""__APP_NAME__ - Built with kipferl"""
import argparse
import json
import sys
from http.client import HTTPSConnection

import tui

EXAMPLES = ["python/cpython", "rust-lang/rust", "niklas-heer/kipferl"]


def fetch(repository):
    """Ask GitHub about one repository."""
    connection = HTTPSConnection("api.github.com", timeout=15)
    headers = {"User-Agent": "kipferl-starter", "Accept": "application/json"}
    connection.request("GET", f"/repos/{repository}", headers=headers)
    response = connection.getresponse()
    body = response.read().decode()
    if response.status != 200:
        raise OSError(f"{repository}: HTTP {response.status} {response.reason}")
    return json.loads(body)


def table_row(data):
    language = data["language"] or "-"
    return [data["full_name"], f"{data['stargazers_count']:,}", language, data["pushed_at"][:10]]


def parse(arguments):
    parser = argparse.ArgumentParser(description="Compare GitHub repositories.")
    parser.add_argument("repositories", nargs="*", metavar="OWNER/NAME", default=EXAMPLES, help="what to compare")
    parser.add_argument("--json", action="store_true", help="print the full answers as JSON")
    args = parser.parse_args(arguments)
    for repository in args.repositories:
        if repository.count("/") != 1:
            parser.error(f"expected OWNER/NAME, got {repository}")
    return args


def main():
    args = parse(sys.argv[1:])
    answers = []
    for repository in args.repositories:
        try:
            answers.append(fetch(repository))
        except OSError as error:
            sys.exit(f"Request failed: {error}")
        if sys.stdout.isatty():  # Keep piped output clean.
            tui.progress(len(answers), len(args.repositories), label="Fetching")
    if sys.stdout.isatty():
        tui.progress_done()

    if args.json:
        print(json.dumps(answers, indent=2))
    else:
        rows = [["Repository", "Stars", "Language", "Last push"]]
        tui.table(rows + [table_row(data) for data in answers], headers=True, border_color="cyan")


if __name__ == "__main__":
    main()
