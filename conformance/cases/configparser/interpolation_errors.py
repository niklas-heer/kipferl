# behaviour: configparser.ConfigParser.get.reports-unknown-names-and-loops
# behaviour: configparser.InterpolationMissingOptionError.names-the-reference
import configparser

texts = ("[a]\nx = %(y)s", "[a]\nx = %(x)s", "[a]\nx = %y", "[a]\nx = %(y", "[a]\nx = 100%", "[a]\nx = %(y)s\ny = %(z)s\nz = ok%%")
for text in texts:
    parser = configparser.ConfigParser()
    parser.read_string(text)
    try:
        print(parser.get("a", "x"))
    except configparser.InterpolationError as error:
        print(type(error).__name__, error.args)
    print(parser.get("a", "x", raw=True))
try:
    parser.set("a", "x", "50%")
except ValueError as error:
    print(type(error).__name__, error.args)
try:
    configparser.ConfigParser({"y": "1"}).get("DEFAULT", "y", vars={"y": "%(q)s"})
except configparser.InterpolationMissingOptionError as error:
    print(error.option, error.section, error.reference)
plain = configparser.ConfigParser(interpolation=None)
plain.read_string("[a]\nx = %(y)s 50%")
print(plain["a"]["x"], configparser.RawConfigParser({"r": "%(s)s"})["DEFAULT"]["r"])
