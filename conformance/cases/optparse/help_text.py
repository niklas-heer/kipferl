# behaviour: optparse.OptionParser.print_help.layout-of-the-text
# profiles: full
# env: COLUMNS=80
from optparse import SUPPRESS_HELP, OptionGroup, OptionParser, TitledHelpFormatter

parser = OptionParser(
    usage="usage: %prog [options] file...",
    version="%prog 1.2",
    description="Do things with files. " * 6,
    epilog="The end.",
    prog="tool",
)
parser.add_option("-v", "--verbose", action="store_true", help="say more")
parser.add_option(
    "-f",
    "--file",
    metavar="FILE",
    default="out.txt",
    help="write the report to FILE and keep a very long help text here to wrap the line [default: %default]",
)
parser.add_option("--number", type="int", help="none: %default")
parser.add_option("--secret", help=SUPPRESS_HELP)
group = OptionGroup(parser, "Dangerous Options", "Use at your own risk.")
group.add_option("-g", action="store_true", help="Group option.")
parser.add_option_group(group)
parser.print_help()
print(repr(parser.get_usage()), parser.get_version(), parser.has_option("-g"), parser.get_option("-f").dest)

resolved = OptionParser(prog="r", conflict_handler="resolve")
resolved.add_option("-n", "--dry", help="old")
resolved.add_option("-n", "--noisy", help="new")
resolved.print_help()
titled = OptionParser(prog="t", formatter=TitledHelpFormatter(), usage="%prog a", add_help_option=False)
titled.add_option("--x", help="ex")
titled.print_help()
