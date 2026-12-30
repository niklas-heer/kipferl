# behaviour: argparse.ArgumentParser.exit-on-error-false
import argparse

parser = argparse.ArgumentParser(prog="tool", exit_on_error=False)
parser.add_argument("--number", type=int)
try:
    parser.parse_args(["--number", "x"])
except argparse.ArgumentError as error:
    print(type(error).__name__, error, error.argument_name, error.message)
print(parser.parse_args(["--number", "4"]).number)
