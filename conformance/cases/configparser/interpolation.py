# behaviour: configparser.ConfigParser.get.expands-references
# known-failure: %(name)s references are not expanded
# known-signature: stdout line 1: expected '/srv/data', got '%(root)s/data'
import configparser

parser = configparser.ConfigParser()
parser.read_string("[paths]\nroot = /srv\ndata = %(root)s/data\nshare = 50%%\n")
print(parser.get("paths", "data"))
print(parser.get("paths", "share"))
