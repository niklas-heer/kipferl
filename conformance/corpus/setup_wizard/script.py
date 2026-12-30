#!/usr/bin/env python3
"""Ask a few questions and write a project configuration file."""

import json
import re
import sys
from dataclasses import asdict, dataclass, field
from enum import Enum
from pathlib import Path
from typing import Callable, TypeVar

T = TypeVar("T")


class License(Enum):
    MIT = "MIT"
    APACHE = "Apache-2.0"
    NONE = "none"


@dataclass
class Project:
    name: str
    description: str = ""
    license: License = License.MIT
    python: str = "3.12"
    features: list[str] = field(default_factory=list)
    port: int = 8000


def ask(question: str, convert: Callable[[str], T], default: str | None = None) -> T:
    suffix = f" [{default}]" if default else ""
    while True:
        answer = input(f"{question}{suffix}: ").strip() or default or ""
        try:
            return convert(answer)
        except ValueError as err:
            print(f"  ! {err}")


def project_name(text: str) -> str:
    if not re.fullmatch(r"[a-z][a-z0-9_-]*", text):
        raise ValueError("use lowercase letters, digits, - and _")
    return text


def port_number(text: str) -> int:
    port = int(text)
    if port not in range(1024, 65536):
        raise ValueError(f"{port} is not between 1024 and 65535")
    return port


def choose(question: str, options: type[Enum]) -> Enum:
    print(question)
    members = list(options)
    for number, member in enumerate(members, 1):
        print(f"  {number}) {member.value}")

    def pick(text: str) -> Enum:
        if text.isdecimal() and 1 <= int(text) <= len(members):
            return members[int(text) - 1]
        raise ValueError(f"enter a number from 1 to {len(members)}")

    return ask("Choice", pick, "1")


def confirm(question: str, default: bool = True) -> bool:
    answers = {"y": True, "yes": True, "n": False, "no": False, "": default}

    def convert(text: str) -> bool:
        try:
            return answers[text.lower()]
        except KeyError:
            raise ValueError("please answer yes or no") from None

    return ask(f"{question} ({'Y/n' if default else 'y/N'})", convert)


def main() -> int:
    target = Path(sys.argv[1] if len(sys.argv) > 1 else "project.json")
    print(f"This will create {target}.\n")
    try:
        if target.exists() and not confirm(f"{target} exists. Overwrite it?", default=False):
            print("Nothing changed.")
            return 0
        project = Project(
            name=ask("Project name", project_name),
            description=ask("Description", str),
            license=choose("License", License),
        )
        project.features = [f for f in ("tests", "docs", "docker") if confirm(f"Add {f}?")]
        project.port = ask("Port", port_number, "8000")
    except (EOFError, KeyboardInterrupt):
        print("\nAborted.")
        return 130

    data = asdict(project) | {"license": project.license.value}
    text = json.dumps(data, indent=4)
    print(f"\n{text}\n")
    if not confirm("Save?"):
        print("Discarded.")
        return 1
    target.write_text(text + "\n")
    print(f"Wrote {target} ({target.stat().st_size} bytes).")
    return 0


if __name__ == "__main__":
    sys.exit(main())
