"""Run the example of every difference that a page tells people about.

People write the sentences about differences. The engine gets better, and then a sentence is wrong and nothing notices: `type(1j) is complex`
stood in the list for weeks after it was fixed. So each sentence has examples, and this runs them in CPython and in Kipferl. An example that no
longer differs fails the gate, and so does one that shows another result, or a smaller effect, than the file says.
"""

import json
from typing import NamedTuple

from . import matrix, matrix_causes, matrix_compare, matrix_values
from .compare import MESSAGE
from .differences import Cause
from .execute import Program


class Answer(NamedTuple):
    effect: str | None  # None if both programs give the same
    python: str
    kipferl: str


def shown(answer: str) -> str:
    """`str: 'a'` as 'a', and `TypeError no` as TypeError: no. The type is in the way where the value shows it."""
    text = matrix_compare.readable(answer)
    if answer[0] == "R":
        return text.partition(": ")[2]
    name, space, message = text.partition(" ")
    return f"{name}: {message}" if space else name


def ask(python: Program, kipferl: Program, codes: list[str], jobs: int = 1) -> dict[str, Answer]:
    codes = list(dict.fromkeys(codes))
    tables = [matrix.Table("CALL", (tuple(codes),), "functions")]
    theirs, ours = ([text for row in matrix.answers(host, tables, jobs).values() for text in row] for host in (python, kipferl))
    found = {}
    for code, left, right in zip(codes, theirs, ours, strict=True):
        kind = matrix_compare.kind_of(left, right)
        effect = matrix_causes.effect_of(matrix_causes.Difference("CALL", (code,), kind, matrix_compare.readable(left), matrix_compare.readable(right))) if kind else MESSAGE if left != right else None
        found[code] = Answer(effect, shown(left), shown(right))
    return found


def problems(python: Program, kipferl: Program, causes: dict[str, Cause], matrix_examples: dict[str, tuple[str, ...]] = matrix_values.EXAMPLES, jobs: int = 1) -> list[str]:
    written = {key: cause.example for key, cause in causes.items() if cause.example}
    answers = ask(python, kipferl, [code for code, *_ in written.values()] + [code for codes in matrix_examples.values() for code in codes], jobs)
    lines = []
    for key, (code, theirs, ours) in written.items():
        found = answers[code]
        if found.effect is None:
            lines.append(f"differences.toml: {key}: the example no longer differs, both give {found.python}. Correct `about`, or remove the cause: {code!r}")
        elif found.effect != causes[key].effect:
            lines.append(f"differences.toml: {key}: `effect` is {causes[key].effect}, but the example shows {found.effect}: {found.kipferl} instead of {found.python}")
        elif (found.python, found.kipferl) != (theirs, ours):
            lines.append(f"differences.toml: {key}: the results are others now. Write: example = {json.dumps([code, found.python, found.kipferl], ensure_ascii=False)}")
    for key, codes in matrix_examples.items():
        lines += [f"matrix_values.py: {key}: this example no longer differs. Correct the sentence in matrix_causes.py and move the example to FIXED: {code!r}" for code in codes if answers[code].effect in (None, MESSAGE)]
    return lines
