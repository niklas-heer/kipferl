# behaviour: argparse.ArgumentParser.add_argument_group.help-and-mutual-exclusion
# known-failure: vars() lists attributes in an order that changes from run to run, so Namespace prints them unsorted
# known-signature: gives another result from run to run
import argparse

parser = argparse.ArgumentParser(prog="tool", description="Groups.")
group = parser.add_argument_group("network", "How to connect.")
group.add_argument("--host", default="localhost", help="name of the server")
group.add_argument("--port", type=int)
untitled = parser.add_argument_group(description="Only a description.")
untitled.add_argument("--thing")
empty = parser.add_argument_group("empty")
either = parser.add_mutually_exclusive_group()
either.add_argument("--json", action="store_true", help="write JSON")
either.add_argument("--csv", action="store_true", help="write CSV")
needed = parser.add_mutually_exclusive_group(required=True)
needed.add_argument("--file")
needed.add_argument("--url")
parser.print_help()
for arguments in (
    ["--file", "f"],
    ["--url", "u", "--json"],
    [],
    ["--file", "f", "--url", "u"],
    ["--file", "f", "--json", "--csv"],
):
    try:
        print(arguments, parser.parse_args(arguments))
    except SystemExit as error:
        print(arguments, "exit", repr(error.code))

parser = argparse.ArgumentParser(prog="tool")
nested = parser.add_argument_group("choice").add_mutually_exclusive_group(required=True)
nested.add_argument("-a", action="store_true")
nested.add_argument("target", nargs="?")
print(parser.format_help())
