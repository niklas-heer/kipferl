# behaviour: argparse.ArgumentParser.add_argument.nargs-question-mark-is-optional
# known-failure: positional arguments ignore nargs="?"
# known-signature: SystemExit: required positional missing
import argparse

parser = argparse.ArgumentParser(prog="tool")
parser.add_argument("root", nargs="?", default=".")
parser.add_argument("--level", nargs="?", const=5, default=1, type=int)
for arguments in ([], ["src"], ["src", "--level"], ["--level", "3", "src"]):
    print(sorted(parser.parse_args(arguments)._get_kwargs()))
print(parser.format_usage(), end="")
