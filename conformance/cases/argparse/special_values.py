# behaviour: argparse.SUPPRESS.hides-help-and-leaves-the-name-out
# behaviour: argparse.REMAINDER.takes-everything-that-follows
# behaviour: argparse.BooleanOptionalAction.adds-a-no-form
# behaviour: argparse.ArgumentTypeError.gives-the-message-of-the-type
# behaviour: argparse.ArgumentParser.parse_intermixed_args.takes-options-between-the-files
import argparse


def even(text):
    if int(text) % 2:
        raise argparse.ArgumentTypeError(f"{text} is odd")
    return int(text)


parser = argparse.ArgumentParser(prog="tool")
parser.add_argument("--secret", help=argparse.SUPPRESS)
parser.add_argument("--maybe", default=argparse.SUPPRESS)
parser.add_argument("--color", action=argparse.BooleanOptionalAction, default=True, help="use colours")
parser.add_argument("--size", type=even)
parser.add_argument("command", nargs=argparse.REMAINDER)
print(parser.format_help())
print(repr(argparse.SUPPRESS), repr(argparse.REMAINDER))
for words in ([], ["--maybe", "1", "--no-color", "ls", "-l", "--color"], ["--color", "--size", "4", "--secret", "x"]):
    print(parser.parse_args(words))
for wrong in (["--size", "3"], ["--size", "x"], ["--no-color=1"]):
    try:
        parser.parse_args(wrong)
    except SystemExit as stop:
        print(wrong, "exit", stop.code)
mixed = argparse.ArgumentParser(prog="mixed")
mixed.add_argument("-v", action="store_true")
mixed.add_argument("first")
mixed.add_argument("rest", nargs="*")
print(mixed.parse_intermixed_args(["a", "-v", "b", "c"]))
try:
    print(mixed.parse_intermixed_args([]))
except SystemExit as stop:
    print("exit", stop.code)
