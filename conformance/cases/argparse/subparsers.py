# behaviour: argparse.ArgumentParser.add_subparsers.runs-commands
# known-failure: vars() lists attributes in an order that changes from run to run, so Namespace prints them unsorted
# known-signature: gives another result from run to run
import argparse


def run_add(args):
    return args.left + args.right


parser = argparse.ArgumentParser(prog="tool", description="Commands.")
parser.add_argument("--debug", action="store_true")
commands = parser.add_subparsers(dest="command", required=True, title="commands", metavar="COMMAND", help="what to do")
add = commands.add_parser("add", help="add two numbers", aliases=["plus"], description="Adds.")
add.add_argument("left", type=int)
add.add_argument("right", type=int)
add.set_defaults(function=run_add)
show = commands.add_parser("show", help="show a thing")
show.add_argument("--all", action="store_true")
commands.add_parser("silent")

args = parser.parse_args(["--debug", "add", "2", "3"])
print(args.command, args.debug, args.function(args))
print(parser.parse_args(["plus", "1", "2"]).command)
print(parser.parse_args(["show", "--all"]))
parser.print_help()
add.print_help()
for arguments in ([], ["nope"], ["add", "1"], ["add", "1", "x"], ["show", "extra"], ["add", "-h"], ["show", "--debug"]):
    try:
        print(parser.parse_args(arguments))
    except SystemExit as error:
        print(arguments, "exit", repr(error.code))

plain = argparse.ArgumentParser(prog="tool")
plain.add_argument("where")
choices = plain.add_subparsers()
choices.add_parser("one", help="first")
choices.add_parser("two")
print(plain.parse_args(["here"]))
print(plain.format_help())
choices.choices["one"].print_usage()
