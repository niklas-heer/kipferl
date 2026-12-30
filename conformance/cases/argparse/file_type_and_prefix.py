# behaviour: argparse.ArgumentParser.fromfile-prefix-and-file-type
# known-failure: vars() lists attributes in an order that changes from run to run, so Namespace prints them unsorted
# known-signature: gives another result from run to run
import argparse
import sys
from pathlib import Path

Path("arguments.txt").write_text("--name\nfrom file\nvalue\n")
parser = argparse.ArgumentParser(prog="tool", fromfile_prefix_chars="@")
parser.add_argument("--name")
parser.add_argument("value")
print(parser.parse_args(["@arguments.txt"]))
try:
    parser.parse_args(["@missing.txt"])
except SystemExit as error:
    print("exit", repr(error.code))

parser = argparse.ArgumentParser(prog="tool")
parser.add_argument("source", type=argparse.FileType("r"), nargs="?", default=sys.stdin)
with parser.parse_args(["arguments.txt"]).source as stream:
    print(repr(stream.read()))
print(parser.parse_args([]).source is sys.stdin, parser.parse_args(["-"]).source is sys.stdin)
print(repr(argparse.FileType("w")))
try:
    parser.parse_args(["missing.txt"])
except SystemExit as error:
    print("exit", repr(error.code))

windows = argparse.ArgumentParser(prog="tool", prefix_chars="-/")
windows.add_argument("/x", "--ex")
print(windows.parse_args(["/x", "1"]))
