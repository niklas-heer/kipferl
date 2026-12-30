# behaviour: optparse.OptionParser.version-option-ends-the-program
# profiles: full
# argv: --version
import optparse

parser = optparse.OptionParser(prog="tool", version="%prog 2.0")
print(parser.parse_args())
