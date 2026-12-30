# behaviour: argparse.ArgumentParser.parse_known_args.and-intermixed
# known-failure: vars() lists attributes in an order that changes from run to run, so Namespace prints them unsorted
# known-signature: gives another result from run to run
import argparse

parser = argparse.ArgumentParser(prog="tool")
parser.add_argument("--flag", action="store_true")
parser.add_argument("-x")
parser.add_argument("names", nargs="*")
print(parser.parse_known_args(["a", "--other", "b", "--flag", "-y", "--key=value"]))
print(parser.parse_known_args(["-xvalue", "--", "-z"]))
print(parser.parse_intermixed_args(["a", "--flag", "b", "-x", "1", "c"]))
print(parser.parse_known_intermixed_args(["a", "--flag", "b", "--what"]))
space = argparse.Namespace(flag="kept", extra=1)
print(parser.parse_args(["n"], namespace=space) is space, space)
short = argparse.ArgumentParser(prog="tool")
short.add_argument("-a", action="store_true")
short.add_argument("-b", action="store_true")
short.add_argument("-c")
print(short.parse_args(["-abc", "value"]))
print(short.parse_args(["-abcvalue"]))
print(short.parse_args(["-ac=value"]))
numbers = argparse.ArgumentParser(prog="tool")
numbers.add_argument("value", type=float)
print(numbers.parse_args(["-1.5"]))
