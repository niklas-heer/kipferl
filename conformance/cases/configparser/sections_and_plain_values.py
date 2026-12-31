# behaviour: configparser.ConfigParser.sections.leaves-out-the-default
# behaviour: configparser.BasicInterpolation.fills-in-other-options
import configparser

parser = configparser.ConfigParser(interpolation=configparser.BasicInterpolation())
print(parser.sections())
parser.read_string("[DEFAULT]\nroot = /srv\n[b]\npath = %(root)s/b\nhalf = 50%%\n[a]\n[ b ]\npath = %(missing)s\n")
print(parser.sections(), parser["b"]["path"], parser["b"]["half"], parser.get("b", "path", raw=True))
parser.add_section("new")
parser.remove_section("a")
print(parser.sections())
try:
    parser.get(" b ", "path")
except configparser.InterpolationMissingOptionError as error:
    print(error)
