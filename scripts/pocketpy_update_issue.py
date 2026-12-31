#!/usr/bin/env python3
"""Keep at most one open issue for a PocketPy update, through the gh CLI.

An issue for exactly the latest version, open or closed, means there is nothing
to do: a closed one records that the version was declined. Otherwise an open
issue for an older version is changed to the latest one. Only when there is
none, a new issue is opened.
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess

LABEL = "pocketpy-update"
TITLE = "Update PocketPy to v"
VERSION = re.compile(r"(\d+)\.(\d+)\.(\d+)", re.ASCII)

BODY = """\
A new version of PocketPy is available.

**Current version:** v{current}
**Latest version:** v{latest}
**Release notes:** https://github.com/pocketpy/pocketpy/releases/tag/v{latest}

To skip this version, close this issue. The weekly check opens a new one only for a newer version.

## Update steps

[pocketpy/README.md](https://github.com/{repository}/blob/main/pocketpy/README.md#updating-pocketpy) explains each step.

1. Download the release and apply the patches of `pocketpy.c`:
   ```bash
   ./scripts/check-pocketpy-version.sh --update
   ```
   The script stops at the first patch that does not apply. Correct that patch file for the new source, then apply it and the ones after it in order with `git apply`. Remove patches that the release makes unnecessary, also from `pocketpy/patches/manifest.json`.

2. Apply the patches of `pocketpy.h`:
   ```bash
   git apply pocketpy/patches/header/*.patch
   ```

3. Check that the patches rebuild the vendored source, and regenerate the Rust declarations if the C API changed:
   ```bash
   mise run check-pocketpy
   mise run bindings
   ```

4. Build and run all checks. This also refreshes the embedded runtime of your computer:
   ```bash
   mise run test
   mise run lint-audit
   mise run conformance-gate
   ```

The release workflow builds the embedded runtimes for the other targets.
"""


def parse_version(text: str) -> tuple[int, ...] | None:
    match = VERSION.fullmatch(text)
    return tuple(int(part) for part in match.groups()) if match else None


def version_argument(text: str) -> str:
    if parse_version(text) is None:
        raise argparse.ArgumentTypeError(f"not a version: {text!r}")
    return text


def gh(*arguments: str, text: str | None = None) -> str:
    return subprocess.run(
        ["gh", *arguments], input=text, stdout=subprocess.PIPE, text=True, check=True
    ).stdout


def update_issue(repository: str, current: str, latest: str) -> str:
    """Bring the issues in line with the latest version and say what happened."""
    listed = json.loads(
        gh("issue", "list", "--repo", repository, "--label", LABEL, "--state", "all",
           "--limit", "1000", "--json", "number,state,title")
    )
    target = parse_version(latest)
    still_open = []
    for issue in listed:
        if not issue["title"].startswith(TITLE):
            continue
        # A title without a version, such as "vnull", sorts before every version.
        version = parse_version(issue["title"].removeprefix(TITLE).strip()) or ()
        if version == target:
            state = "open" if issue["state"] == "OPEN" else "closed, so the version was declined"
            return f"Issue #{issue['number']} for v{latest} is {state}. Nothing to do."
        if issue["state"] == "OPEN":
            still_open.append((version, issue["number"]))

    title = TITLE + latest
    body = BODY.format(current=current, latest=latest, repository=repository)
    if still_open:
        version, number = max(still_open)
        if version > target:
            return f"Issue #{number} is for a newer version than v{latest}. Nothing to do."
        gh("issue", "edit", str(number), "--repo", repository, "--title", title,
           "--body-file", "-", text=body)
        return f"Changed issue #{number} to v{latest}."
    url = gh("issue", "create", "--repo", repository, "--title", title, "--body-file", "-",
             "--label", LABEL, "--label", "dependencies", text=body)
    return f"Opened {url.strip()} for v{latest}."


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repository", required=True, help="owner/name")
    parser.add_argument("--current", required=True, type=version_argument)
    parser.add_argument("--latest", required=True, type=version_argument)
    arguments = parser.parse_args()
    print(update_issue(arguments.repository, arguments.current, arguments.latest))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
