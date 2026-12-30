#!/usr/bin/env python3
"""__APP_NAME__ - Built with kipferl"""
import argparse
import sys
from pathlib import Path

import input
import tui

CLOTHES = {
    "Sunny": ["T-shirts", "Sunglasses", "Sunscreen"],
    "Rainy": ["Rain jacket", "Umbrella", "Spare socks"],
    "Snowy": ["Warm coat", "Gloves", "Boots"],
}
EXTRAS = ["Laptop", "Camera", "Book", "Swimwear"]


def packing_list(weather, extras):
    return ["Passport", "Toothbrush"] + CLOTHES[weather] + extras


def as_markdown(place, items):
    return f"# Trip to {place}\n\n" + "".join(f"- [ ] {item}\n" for item in items)


def parse(arguments):
    parser = argparse.ArgumentParser(description="Answer three questions and get a packing list.")
    parser.add_argument("-o", "--output", default="packing-list.md", help="file to write (default: %(default)s)")
    args = parser.parse_args(arguments)
    if not sys.stdin.isatty():
        parser.error("this program asks questions, so start it in a terminal")
    return args


def main():
    args = parse(sys.argv[1:])
    tui.box("Three questions, one packing list.", title="__APP_NAME__", border_color="cyan")
    place = input.prompt("Where are you going?", default="Vienna")
    weather = input.select("What will the weather be like?", list(CLOTHES))
    if weather is None:
        sys.exit("Cancelled.")
    items = packing_list(weather, input.multiselect("What else do you need?", EXTRAS))

    tui.table([[f"Trip to {place}"]] + [[item] for item in items], headers=True, border_color="cyan")
    if input.confirm(f"Save this list as {args.output}?"):
        Path(args.output).write_text(as_markdown(place, items))
        tui.success(f"Saved {args.output}. Have a good trip!")


if __name__ == "__main__":
    main()
