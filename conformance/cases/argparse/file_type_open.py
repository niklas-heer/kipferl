# behaviour: argparse.FileType.opens-the-named-file
# file: in.txt "one\ntwo\n"
import argparse

parser = argparse.ArgumentParser(prog="tool")
parser.add_argument("source", type=argparse.FileType("r"))
parser.add_argument("--out", type=argparse.FileType("w"), default="-")
args = parser.parse_args(["in.txt", "--out", "copy.txt"])
print(args.source.name, args.source.mode, args.out.name)
for line in args.source:
    args.out.write(line.upper())
args.source.close()
args.out.close()
print(open("copy.txt").read())
args = parser.parse_args(["in.txt"])
args.out.write("to the screen\n")
args.source.close()
print(repr(argparse.FileType("rb", 0)))
try:
    parser.parse_args(["missing.txt"])
except SystemExit as stop:
    print("exit", stop.code)
