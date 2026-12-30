# behaviour: configparser.ConfigParser.get.rejects-a-lone-percent-sign
import configparser

parser = configparser.ConfigParser()
parser.read_string("[disk]\nlimit = 50%\n")
try:
    print(parser.get("disk", "limit"))
except configparser.Error as error:
    print(type(error).__name__, error.args)
