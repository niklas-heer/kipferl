# behaviour: configparser.ConfigParser.get.expands-references
import configparser

parser = configparser.ConfigParser()
parser.read_string("[paths]\nroot = /srv\ndata = %(root)s/data\nshare = 50%%\n")
print(parser.get("paths", "data"))
print(parser.get("paths", "share"))
