# behaviour: argparse.ArgumentParser.set_defaults.connects-a-command-with-its-function
# behaviour: argparse.ArgumentParser.set_defaults.replaces-the-default-of-an-argument
# behaviour: argparse.SubParsersAction.add_parser.gives-each-command-its-own-arguments
import argparse


def greet(args):
    return f"Hello {args.name}" + "!" * args.loud


def total(args):
    return sum(args.numbers)


parser = argparse.ArgumentParser(prog="tool")
parser.add_argument("--level", type=int, default=1)
parser.set_defaults(level=5, extra="only a default")
commands = parser.add_subparsers(dest="command", required=True)
one = commands.add_parser("greet", help="say hello", description="Says hello.", epilog="Bye.")
one.add_argument("name", nargs="?", default="World")
one.add_argument("--loud", action="count", default=0)
one.set_defaults(run=greet)
two = commands.add_parser("total", aliases=["sum"], prog="tool-total", help="add numbers")
two.add_argument("numbers", type=float, nargs="*")
two.set_defaults(run=total, level=7)
for words in (["greet"], ["greet", "Ada", "--loud", "--loud"], ["--level", "2", "greet"], ["total", "1", "2.5"], ["sum"]):
    args = parser.parse_args(words)
    print(args.command, args.level, args.extra, args.run(args))
print(parser.get_default("level"), one.get_default("run") is greet, two.get_default("missing"))
print(one.format_help())
print(two.format_usage())
parser.print_help()
for wrong in (["total", "x"], ["greet", "a", "b"], ["other"]):
    try:
        parser.parse_args(wrong)
    except SystemExit as stop:
        print(wrong, "exit", stop.code)
