#!/usr/bin/env python3
"""Write kipferl-demo.json: the chapters of the tape with their times in the video.

Every chapter starts with a cleared screen, so its time is the first picture that
has nothing below the first line. Prints the time of the poster picture.
"""

import json
import sys
from fractions import Fraction
from pathlib import Path

WIDTH, HEIGHT = 64, 40
FIRST_LINE_END = 5  # rows of the small picture that hold the padding and line one
CONTRAST = 12


def cleared_screens(pixels: bytes) -> list[int]:
    size = WIDTH * HEIGHT
    starts = []
    was_blank = False
    for index in range(len(pixels) // size):
        below = pixels[index * size + FIRST_LINE_END * WIDTH : (index + 1) * size]
        blank = max(below) - min(below) < CONTRAST
        if blank and not was_blank:
            starts.append(index)
        was_blank = blank
    return starts


def main() -> None:
    tape, work, version = Path(sys.argv[1]), Path(sys.argv[2]), sys.argv[3]
    chapters: list[dict[str, object]] = []
    poster = None
    for line in tape.read_text(encoding="utf-8").splitlines():
        if line.startswith("# Chapter: "):
            title, detail = line.removeprefix("# Chapter: ").split(" | ")
            chapters.append({"title": title, "detail": detail})
        elif line == "# Poster":
            poster = len(chapters)

    pixels = (work / "frames.gray").read_bytes()
    rate = Fraction((work / "rate").read_text().strip())
    starts = cleared_screens(pixels)
    if len(starts) != len(chapters) or starts[0] != 0:
        times = [round(float(start / rate), 2) for start in starts]
        sys.exit(f"{len(chapters)} chapters in the tape, cleared screens at {times}")
    seconds = float(len(pixels) // (WIDTH * HEIGHT) / rate)
    for chapter, start in zip(chapters, starts):
        chapter["time"] = round(float(start / rate), 2)

    result = {"version": version, "seconds": round(seconds), "chapters": chapters}
    (work / "kipferl-demo.json").write_text(
        json.dumps(result, indent=2) + "\n", encoding="utf-8"
    )
    if poster is None:
        sys.exit("The tape has no '# Poster' line")
    end = float(starts[poster] / rate) if poster < len(starts) else seconds
    print(round(end - 0.4, 2))


if __name__ == "__main__":
    main()
