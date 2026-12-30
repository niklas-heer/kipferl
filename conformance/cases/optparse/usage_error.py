# behaviour: optparse.OptionParser.status-after-a-mistake
# profiles: full
# argv: -n x
import optparse

parser = optparse.OptionParser(prog="tool")
parser.add_option("-n", type="int")
print(parser.parse_args())
