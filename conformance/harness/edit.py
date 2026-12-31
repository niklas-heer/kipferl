"""Rewrite the known-failure lines in a case header."""

import re

from .case import Case, split_header


def _write(case: Case, extra: list[str], selector: str) -> None:
    header, body = split_header(case.source)
    drop = re.compile(rb"#\s?known-(failure|signature|about|when|words)" + (re.escape(f"[{selector}]").encode() if selector else b"") + rb":")
    kept = [line for line in header if not drop.match(line)]
    if kept and not kept[-1].endswith(b"\n"):
        kept[-1] += b"\n"
    case.path.write_bytes(b"".join(kept) + "".join(f"# {line}\n" for line in extra).encode() + body)


def record_known(case: Case, reason: str, signature: str, selector: str = "", about: str = "") -> None:
    tags = f"[{selector}]" if selector else ""
    before = case.known.get(tuple(sorted(selector.split(","))) if selector else ())
    about = about or ", ".join(before.about if before else [])
    lines = [f"known-failure{tags}: {' '.join(reason.split())}", f"known-signature{tags}: {signature}", *([f"known-about{tags}: {about}"] if about else [])]
    if before and before.when:
        lines.append(f"known-when{tags}: {before.when}")
    if before and before.words:
        lines.append(f"known-words{tags}: {', '.join(before.words)}")
    _write(case, lines, selector)


def promote(case: Case, selector: str = "") -> bool:
    """Return False if the header has no known failure with exactly this tag."""
    _write(case, [], selector)
    return case.path.read_bytes() != case.source
