# behaviour: argparse.ArgumentParser.print_help.layout-and-wrapping
import argparse
from pathlib import Path

parser = argparse.ArgumentParser(
    prog="tool",
    description="Copy files from one place to another, and keep a log of everything that happened while it was running.",
    epilog="Report problems at the address in the manual. 100% of them are read.",
)
parser.add_argument("source", type=Path, help="where to read from")
parser.add_argument("targets", nargs="+", metavar="TARGET", help="one or more places to write to")
parser.add_argument("-v", "--verbose", action="store_true", help="say more")
parser.add_argument("-n", "--dry-run", action="store_true")
parser.add_argument("--level", type=int, default=3, choices=[1, 2, 3], help="how hard to try (default: %(default)s)")
parser.add_argument("--mode", choices=["fast", "slow"], help="one of %(choices)s for %(prog)s")
parser.add_argument("-o", "--output-directory-with-a-long-name", metavar="DIR", help="a long option goes on its own line")
parser.add_argument("--size", nargs=2, type=int, metavar=("WIDTH", "HEIGHT"), help="two numbers")
parser.add_argument("--maybe", nargs="?", const="yes", help="optional value")
parser.add_argument("--many", nargs="*", help="any number of values")
parser.add_argument("--hidden", help=argparse.SUPPRESS)
parser.add_argument("--ratio", type=float, help="this help text is long enough that it has to be wrapped onto a second line, "
                    "and perhaps even onto a third one if the terminal is narrow")
parser.print_help()
print(repr(parser.format_usage()))
parser.print_usage()
