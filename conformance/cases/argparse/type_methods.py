# behaviour: argparse.ArgumentParser.add_argument.converts-with-a-class-method
import argparse
from datetime import date

parser = argparse.ArgumentParser(prog="tool")
parser.add_argument("--since", type=date.fromisoformat, default=date(2024, 1, 2))
parser.add_argument("--join", type=", ".join, default="")
print(parser.parse_args([]), parser.parse_args(["--since", "2024-05-06", "--join", "abc"]))
try:
    parser.parse_args(["--since", "soon"])
except SystemExit as error:
    print(error.code)
