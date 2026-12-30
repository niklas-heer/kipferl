"""Rewrite the known-failure lines in a case header."""

import re

from .case import Case, split_header


def _write(case: Case, extra: list[str], selector: str) -> None:
    header, body = split_header(case.source)
    drop = re.compile(rb"#\s?known-(failure|signature)" + (re.escape(f"[{selector}]").encode() if selector else b"") + rb":")
    kept = [line for line in header if not drop.match(line)]
    if kept and not kept[-1].endswith(b"\n"):
        kept[-1] += b"\n"
    case.path.write_bytes(b"".join(kept) + "".join(f"# {line}\n" for line in extra).encode() + body)


def record_known(case: Case, reason: str, signature: str, selector: str = "") -> None:
    tags = f"[{selector}]" if selector else ""
    _write(case, [f"known-failure{tags}: {' '.join(reason.split())}", f"known-signature{tags}: {signature}"], selector)


def promote(case: Case, selector: str = "") -> bool:
    """Return False if the header has no known failure with exactly this tag."""
    before = case.path.read_bytes()
    _write(case, [], selector)
    return case.path.read_bytes() != before
