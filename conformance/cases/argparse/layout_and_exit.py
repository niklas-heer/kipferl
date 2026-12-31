# behaviour: argparse.RawDescriptionHelpFormatter.keeps-the-lines-of-the-description
# behaviour: argparse.RawTextHelpFormatter.keeps-the-lines-of-every-text
# behaviour: argparse.ArgumentParser.exit.prints-the-message-and-sets-the-status
# behaviour: argparse.ArgumentParser.prog.names-the-program-in-every-message
# behaviour: argparse.ArgumentGroup.add_argument.shows-options-under-their-own-title
# behaviour: argparse.ArgumentParser.add_mutually_exclusive_group.refuses-two-options-at-once
import argparse

ABOUT = """First line.
    Indented line.

Last line."""


def build(formatter):
    parser = argparse.ArgumentParser(prog="tool", description=ABOUT, epilog="Example:\n  tool --all", formatter_class=formatter)
    parser.add_argument("--all", action="store_true", help="one\ntwo")
    output = parser.add_argument_group("output", "Where to write.")
    output.add_argument("--file", metavar="PATH")
    output.add_argument("place", help="where")
    either = parser.add_mutually_exclusive_group()
    either.add_argument("--json", action="store_true")
    either.add_argument("--text", action="store_const", const="t")
    return parser


for formatter in (argparse.HelpFormatter, argparse.RawDescriptionHelpFormatter, argparse.RawTextHelpFormatter):
    print(build(formatter).format_help())
parser = build(argparse.HelpFormatter)
print(parser.parse_args(["here", "--json", "--file", "f"]))
parser.prog = "renamed"
print(parser.prog, parser.format_usage())
needs = argparse.ArgumentParser(prog="needs")
one = needs.add_mutually_exclusive_group(required=True)
one.add_argument("--a", type=int)
one.add_argument("--b", type=int)
print(needs.parse_args(["--b", "0"]), needs.format_usage())
for action in (
    lambda: parser.parse_args(["here", "--json", "--text"]),
    lambda: needs.parse_args([]),
    lambda: needs.parse_args(["--a", "1", "--b", "2"]),
    lambda: parser.exit(),
    lambda: parser.exit(3, "leaving\n"),
    lambda: parser.error("wrong input"),
):
    try:
        action()
    except SystemExit as stop:
        print("exit", repr(stop.code))
