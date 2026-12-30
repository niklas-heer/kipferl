# behaviour: optparse.OptionParser.parse_args.actions-and-types
# profiles: full
from optparse import OptionParser


def parser():
    options = OptionParser(prog="tool")
    options.add_option("-v", "--verbose", action="store_true", dest="verbose", default=False)
    options.add_option("-q", action="store_false", dest="verbose")
    options.add_option("-f", "--file", metavar="FILE", default="out.txt")
    options.add_option("-n", "--number", type="int")
    options.add_option("--ratio", type="float", default=0.5)
    options.add_option("-i", action="append", dest="include")
    options.add_option("-c", "--count", action="count")
    options.add_option("--mode", type="choice", choices=["fast", "slow"], default="fast")
    options.add_option("-p", "--point", nargs=2, type="int")
    options.add_option("--answer", action="store_const", const=42)
    options.add_option("--more", action="append_const", const=1)
    return options


for arguments in (
    [],
    ["-v", "a", "-n", "12", "b"],
    ["-qfx.txt", "--ratio=2.5", "-n0x1f"],
    ["-ia", "-i", "b", "-ccc"],
    ["--mo", "slow", "--po", "1", "-2", "3"],
    ["--answer", "--more", "--more"],
    ["-v", "--", "-v"],
    ["-", "--file=", "-n", "0b101"],
):
    values, rest = parser().parse_args(arguments)
    print(sorted(values.__dict__.items()), rest)
stops = parser()
stops.disable_interspersed_args()
print(stops.parse_args(["-v", "a", "-q"])[1])
print(repr(values), values == values.__dict__, values.ensure_value("extra", 3), values.extra)
