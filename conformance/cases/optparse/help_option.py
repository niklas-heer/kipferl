# behaviour: optparse.OptionParser.help-option-ends-the-program
# profiles: full
# argv: --help
import optparse

parser = optparse.OptionParser("%prog [-a]")
parser.add_option("-a", action="store_true", help="all")
print(parser.parse_args())
