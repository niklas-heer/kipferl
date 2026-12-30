# behaviour: argparse.ArgumentParser.error.text-and-exit-status
# known-failure: vars() lists attributes in an order of its own, so Namespace prints them in another order
# known-signature: stdout line 16: expected "['x', '--path', 'p', '-c4', '2'] Namespace(name='x', extra=2, count=4, color=None, colour_depth=None, path=PosixPath('p'), flag=False)", got "['x', '--path', 'p', '-c4', '...
import argparse
from pathlib import Path


def positive(text):
    value = int(text)
    if value <= 0:
        raise argparse.ArgumentTypeError(f"{text} is not positive")
    return value


def build():
    parser = argparse.ArgumentParser(prog="tool")
    parser.add_argument("name")
    parser.add_argument("extra", nargs="?", type=int)
    parser.add_argument("--count", "-c", type=positive)
    parser.add_argument("--color", choices=["red", "green"])
    parser.add_argument("--colour-depth", type=int, choices=range(1, 4))
    parser.add_argument("--path", type=Path, required=True)
    parser.add_argument("--flag", action="store_true")
    return parser


for arguments in (
    [],
    ["x"],
    ["--path", "p"],
    ["x", "--path"],
    ["x", "--path", "p", "--count", "0"],
    ["x", "--path", "p", "--count", "abc"],
    ["x", "--path", "p", "-c", "-4"],
    ["x", "--path", "p", "--color", "blue"],
    ["x", "--path", "p", "--colour-depth", "9"],
    ["x", "--path", "p", "--unknown"],
    ["x", "--path", "p", "3", "4", "5"],
    ["x", "seven", "--path", "p"],
    ["x", "--path", "p", "--flag=1"],
    ["x", "--path", "p", "--col", "red"],
    ["x", "--path", "p", "-z"],
    ["x", "--path", "p", "-c4", "2"],
    ["-h"],
):
    try:
        print(arguments, build().parse_args(arguments))
    except SystemExit as error:
        print(arguments, "exit", repr(error.code))

for call in (lambda: build().error("wrong thing"), lambda: build().exit(), lambda: build().exit(3, "bye\n")):
    try:
        call()
    except SystemExit as error:
        print("exit", repr(error.code))
