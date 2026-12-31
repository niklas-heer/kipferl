# behaviour: argparse.ArgumentParser.parse_args.fills-a-namespace-from-argv
# behaviour: argparse.ArgumentParser.parse_args.takes-every-way-to-write-an-option
# behaviour: argparse.ArgumentParser.parse_args.stops-at-wrong-input-with-status-2
# behaviour: argparse.ArgumentParser.add_argument.converts-and-checks-values
# argv: notes.txt more.txt --count 3 -v -v --name=Ada
import argparse

parser = argparse.ArgumentParser(prog="tool", description="Reads files.")
parser.add_argument("files", nargs="+", help="what to read")
parser.add_argument("-c", "--count", type=int, default=1, help="how often (default: %(default)s)")
parser.add_argument("-v", "--verbose", action="count", default=0)
parser.add_argument("--name")
parser.add_argument("--mode", choices=["fast", "slow"], default="slow")
parser.add_argument("--dry-run", action="store_true")
args = parser.parse_args()
print(args)
print(args.files, args.count + 1, args.verbose, args.name, args.mode, args.dry_run)
for words in [
    ["a", "-c5", "-vvv"],
    ["a", "b", "-c", "5", "--dry-run"],
    ["--name", "x y", "--", "-v", "--name"],
    ["a", "--verb", "--na=", "--count=-4"],
    ["a", "--name", "one", "--name", "two"],
]:
    print(parser.parse_args(words))
space = argparse.Namespace(kept=True, count=9)
print(parser.parse_args(["a"], namespace=space) is space, space)
for wrong in ([], ["a", "-v", "b"], ["a", "--count", "many"], ["a", "--mode", "best"], ["a", "--nope"], ["a", "--name"], ["a", "--dry-run=1"], ["--help"]):
    try:
        print(parser.parse_args(wrong))
    except SystemExit as stop:
        print(wrong, "exit", stop.code)
