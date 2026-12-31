# behaviour: optparse.OptionParser.add_option.takes-names-actions-and-defaults
# profiles: full
import optparse

parser = optparse.OptionParser(prog="tool", usage="%prog [options] file")
option = parser.add_option("-n", "--number", type="int", default=3, dest="amount", metavar="N", help="how many [default: %default]")
parser.add_option("-v", action="count", default=0, dest="level")
parser.add_option("-q", "--quiet", action="store_false", dest="talk", default=True)
parser.add_option("--add", action="append", type="choice", choices=["a", "b"])
print(option, option.dest, parser.has_option("--add"))
for words in ([], ["-n5", "-vv", "file", "-q"], ["--number=7", "--add", "a", "--add=b", "--", "-v"]):
    options, rest = parser.parse_args(words)
    print(options, rest)
print(parser.format_help())
for wrong in (("--number",), ("bad",), ("-abc",)):
    try:
        parser.add_option(*wrong)
    except (optparse.OptionConflictError, optparse.OptionError) as error:
        print(type(error).__name__, error)
