#!/usr/bin/env python3
"""Write the compressed Unicode data of `unicodedata`, and the table that `repr()` uses.

Run it with CPython 3.12, which has Unicode 15.0.0:

    python3.12 scripts/generate_unicode_tables.py

The data is a raw deflate stream. Its parts, in this order:

- for the category, the combining class and the width: the number of runs, the
  gaps between the starts of the runs, and one byte for each run
- the number of characters with a decomposition, the gaps between them, a tag
  for each, the length of each, and the characters of all decompositions

Numbers are little endian base 128. A character of a decomposition is the
difference to the one before it, or to the decomposed character, in zigzag form.
The tag is 0 for a canonical decomposition, 1 for one that is never composed
again, and otherwise the place of its name in TAGS plus 2.
"""

import sys
import unicodedata
import zlib
from pathlib import Path

TARGET = Path(__file__).parent.parent / "crates/kipferl-runtime/src/modules/unicode_data.bin"
PRINTABLE = Path(__file__).parent.parent / "pocketpy/kipferl/printable.h"
CATEGORIES = "Cc Cf Cn Co Cs Ll Lm Lo Lt Lu Mc Me Mn Nd Nl No Pc Pd Pe Pf Pi Po Ps Sc Sk Sm So Zl Zp Zs".split()
WIDTHS = "A F H N Na W".split()
TAGS = "circle compat final font fraction initial isolated medial narrow noBreak small square sub super vertical wide".split()


def number(value: int) -> bytes:
    data = bytearray()
    while value > 127:
        data.append(value & 127 | 128)
        value >>= 7
    data.append(value)
    return bytes(data)


def gaps(values: list[int]) -> bytes:
    return b"".join(number(value - before) for before, value in zip([0, *values], values))


def runs(value_of) -> bytes:
    starts, values = [], []
    for code in range(sys.maxunicode + 1):
        value = value_of(chr(code))
        if not values or value != values[-1]:
            starts.append(code)
            values.append(value)
    return number(len(starts)) + gaps(starts) + bytes(values)


def decompositions() -> bytes:
    codes, tags, lengths, parts = [], [], [], []
    for code in range(sys.maxunicode + 1):
        character = chr(code)
        text = unicodedata.decomposition(character)
        if not text:
            continue
        words = text.split()
        if words[0].startswith("<"):
            tag = TAGS.index(words.pop(0)[1:-1]) + 2
        else:
            tag = int(unicodedata.normalize("NFC", character) != character)
        before = code
        for word in words:
            step = int(word, 16) - before
            parts.append(number(step * 2 if step >= 0 else -step * 2 - 1))
            before = int(word, 16)
        codes.append(code)
        tags.append(tag)
        lengths.append(len(words))
    return number(len(codes)) + gaps(codes) + bytes(tags) + bytes(lengths) + b"".join(parts)


def printable() -> str:
    """Where text changes between printable and not, for the core runtime too."""
    starts, before = [], False
    for code in range(sys.maxunicode + 1):
        if chr(code).isprintable() != before:
            before = not before
            starts.append(code)
    data = gaps(starts)
    lines = [", ".join(map(str, data[at : at + 24])) + "," for at in range(0, len(data), 24)]
    return "\n".join([
        "// Unicode 15.0.0: the lengths of the ranges of characters that repr() escapes and shows, in",
        "// turn, as base 128 numbers. Written by scripts/generate_unicode_tables.py.",
        "static const unsigned char k_printable_ranges[] = {",
        *("    " + line for line in lines),
        "};",
        "",
    ])


def main() -> None:
    if unicodedata.unidata_version != "15.0.0":
        sys.exit(f"needs Unicode 15.0.0, this Python has {unicodedata.unidata_version}")
    data = (
        runs(lambda character: CATEGORIES.index(unicodedata.category(character)))
        + runs(unicodedata.combining)
        + runs(lambda character: WIDTHS.index(unicodedata.east_asian_width(character)))
        + decompositions()
    )
    compressor = zlib.compressobj(9, zlib.DEFLATED, -15, 9)
    packed = compressor.compress(data) + compressor.flush()
    TARGET.write_bytes(packed)
    PRINTABLE.write_text(printable())
    print(f"{TARGET.name}: {len(data)} bytes, {len(packed)} compressed")


if __name__ == "__main__":
    main()
