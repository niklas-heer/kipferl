# behaviour: argparse.ArgumentParser.parents-defaults-and-abbreviations
# known-failure: vars() lists attributes in an order that changes from run to run, so Namespace prints them unsorted
# known-signature: gives another result from run to run
import argparse

common = argparse.ArgumentParser(add_help=False)
common.add_argument("--verbose", action="store_true", help="say more")
common.add_argument_group("shared").add_argument("--config", default="tool.ini")
parser = argparse.ArgumentParser(prog="tool", parents=[common], conflict_handler="resolve")
parser.add_argument("--number", type=int, default="12")
parser.add_argument("--numeral")
parser.set_defaults(number="13", other=[1])
print(parser.parse_args([]))
print(parser.get_default("number"), parser.get_default("config"), parser.get_default("missing"))
print(parser.parse_args(["--verb", "--conf", "x"]))
try:
    parser.parse_args(["--num", "3"])
except SystemExit as error:
    print("exit", repr(error.code))
parser.print_help()

strict = argparse.ArgumentParser(prog="tool", allow_abbrev=False)
strict.add_argument("--verbose", action="store_true")
print(strict.parse_known_args(["--verb", "rest"]))

quiet = argparse.ArgumentParser(prog="tool", argument_default=argparse.SUPPRESS)
quiet.add_argument("--one")
quiet.add_argument("--two", default=2)
print(quiet.parse_args([]))

again = argparse.ArgumentParser(prog="tool")
again.add_argument("-x", "--ex")
try:
    again.add_argument("--ex")
except argparse.ArgumentError as error:
    print(type(error).__name__, error)
