# behaviour: argparse.HelpFormatter.every-formatter-class
import argparse

DESCRIPTION = """First line.

    indented   text
  * a list
"""
for formatter in (
    argparse.HelpFormatter,
    argparse.RawDescriptionHelpFormatter,
    argparse.RawTextHelpFormatter,
    argparse.ArgumentDefaultsHelpFormatter,
    argparse.MetavarTypeHelpFormatter,
):
    parser = argparse.ArgumentParser(prog="tool", description=DESCRIPTION, epilog="End:\n  one\n  two", formatter_class=formatter)
    parser.add_argument("name", type=str, help="line one\nline two")
    parser.add_argument("--count", type=int, default=3, help="how many")
    parser.add_argument("--flag", action="store_true", help="a flag")
    parser.add_argument("--given", type=str, default="x", help="given as %(default)s")
    print(formatter.__name__)
    print(parser.format_help())

parser = argparse.ArgumentParser(prog="tool", formatter_class=lambda prog: argparse.HelpFormatter(prog, max_help_position=40, width=60))
parser.add_argument("--a-rather-long-option", metavar="VALUE", help="explained with quite a few words so that it wraps")
print(parser.format_help())
