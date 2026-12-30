# behaviour: argparse.ArgumentParser.format_usage.wraps-long-usage
import argparse

parser = argparse.ArgumentParser(prog="a-program-with-a-name")
for name in ("alpha", "bravo", "charlie", "delta", "echo"):
    parser.add_argument(f"--{name}", metavar=name.upper())
parser.add_argument("first")
parser.add_argument("second", nargs="*")
parser.add_argument("third", nargs="?")
print(parser.format_usage())

parser = argparse.ArgumentParser(prog="p" * 70)
parser.add_argument("--option-one")
parser.add_argument("--option-two")
parser.add_argument("one")
print(parser.format_usage())

parser = argparse.ArgumentParser(prog="tool", usage="%(prog)s [options] FILE...")
parser.add_argument("files", nargs="*")
print(parser.format_usage())
print(parser.format_help())
print(argparse.ArgumentParser(prog="x", usage=argparse.SUPPRESS).format_help())
print(argparse.ArgumentParser(prog="x", add_help=False).format_help())
