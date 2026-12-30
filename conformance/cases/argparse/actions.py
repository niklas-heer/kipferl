# behaviour: argparse.ArgumentParser.add_argument.built-in-actions
# known-failure: vars() lists attributes in an order that changes from run to run, so Namespace prints them unsorted
# known-signature: gives another result from run to run
import argparse

parser = argparse.ArgumentParser(prog="tool")
parser.add_argument("--store", action="store")
parser.add_argument("--const", action="store_const", const=42)
parser.add_argument("--on", action="store_true")
parser.add_argument("--off", action="store_false")
parser.add_argument("--item", action="append", type=int)
parser.add_argument("--with-default", action="append", default=["base"])
parser.add_argument("--int", dest="types", action="append_const", const=int)
parser.add_argument("--str", dest="types", action="append_const", const=str)
parser.add_argument("--more", action="extend", nargs="+", default=[])
parser.add_argument("-v", "--verbose", action="count", default=0)
parser.add_argument("-q", action="count")
parser.add_argument("--color", action=argparse.BooleanOptionalAction, help="use color")
parser.add_argument("--pager", action=argparse.BooleanOptionalAction, default=True)
parser.add_argument("--version", "-V", action="version", version="%(prog)s 1.2.3")
print(parser.parse_args([]))
print(parser.parse_args(["--store", "x", "--const", "--on", "--off"]))
print(parser.parse_args(["--item", "1", "--item=2", "--with-default", "more"]))
print(parser.parse_args(["--with-default", "again"]).with_default)
print(parser.parse_args(["--int", "--str"]).types)
print(parser.parse_args(["--more", "a", "b", "--more", "c"]).more)
print(parser.parse_args(["-vvv", "-v", "--verbose", "-q"]))
print(parser.parse_args(["--no-color", "--no-pager"]))
print(parser.parse_args(["--color"]).color)
parser.print_help()
for option in ("--version", "-V"):
    try:
        parser.parse_args([option])
    except SystemExit as error:
        print("exit", repr(error.code))
